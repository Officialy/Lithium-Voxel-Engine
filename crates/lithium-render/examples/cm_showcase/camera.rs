//! Window-range flight. Each pixel requests the distance to its first
//! window wall, inset by one Q12 tick. The range is chosen before rounding
//! the displacement. Fixed-range perspective queries retain their own
//! endpoint rejection rules.

#[path = "../support/cm_flight.rs"]
mod flight;

use crate::Result;
use glam::{DVec3, IVec3, UVec2};
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_tree::ExportWindow;
use lithium_render::Camera;
use lithium_render::cm_camera::WidePerspectiveQ12;
use lithium_render::cm_gpu::{CmGpuError, Q12_TICKS_PER_CM, WideRayQ12};
use rayon::prelude::*;
use std::time::Duration;
use winit::keyboard::KeyCode;

const Q: i32 = Q12_TICKS_PER_CM as i32;
// Same nominal range cap as WidePerspectiveQ12.
const MAX_RANGE_CM: f64 = 12_288.0;

/// Local integer ticks are authoritative. The lens contributes angles and FOV.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    pub(super) ticks: IVec3,
    pub(super) lens: Camera,
}

impl Pose {
    /// Scene presets specify the eye and aim point in window-local centimetres.
    pub(super) fn look_at(eye: [i32; 3], target: [i32; 3]) -> Self {
        let direction = (IVec3::from_array(target).as_vec3() - IVec3::from_array(eye).as_vec3())
            .normalize_or_zero();
        let mut lens = Camera::new(
            DVec3::ZERO,
            (-direction.x).atan2(-direction.z),
            direction.y.asin(),
        );
        lens.fov_x = 80_f32.to_radians();
        lens.clamp_pitch();
        let ticks = IVec3::from_array(eye.map(|v| v.saturating_mul(Q)));
        Self { ticks, lens }
    }

    /// Prepare a full image in preallocated storage, or leave no uploadable rays.
    #[cfg(test)]
    pub(super) fn fill(
        self,
        window: ExportWindow,
        size: UVec2,
        work: u32,
        packets: &mut Vec<WideRayQ12>,
    ) -> Result<()> {
        WindowRays::new(self, window, size)
            .and_then(|rays| rays.prepared(work, packets, |packet| packet))
            .inspect_err(|_| packets.clear())
    }

    /// Pack just the displacement per pixel. The checked first ray supplies
    /// the origin and probe budget shared by the entire image.
    pub(super) fn compact(
        self,
        window: ExportWindow,
        size: UVec2,
        work: u32,
        deltas: &mut Vec<[i32; 4]>,
    ) -> Result<WideRayQ12> {
        WindowRays::new(self, window, size)
            .and_then(|rays| {
                let template = rays.packet(UVec2::ZERO, work)?;
                rays.prepared(work, deltas, |packet| {
                    let [x, y, z] = packet.displacement_q12();
                    [x, y, z, 0]
                })?;
                Ok(template)
            })
            .inspect_err(|_| deltas.clear())
    }

    /// Capture oracle using the same per-ray exact adapter as picking.
    pub(super) fn fill_reference(
        self,
        window: ExportWindow,
        size: UVec2,
        work: u32,
        packets: &mut Vec<WideRayQ12>,
    ) -> Result<()> {
        WindowRays::new(self, window, size)
            .and_then(|rays| rays.write(packets, |pixel| rays.packet(pixel, work)))
            .inspect_err(|_| packets.clear())
    }

    /// Reconstruct the centre pixel from the same encoded packet as the GPU.
    /// The caller supplies its own CPU traversal budget.
    pub(super) fn pick(self, window: ExportWindow, size: UVec2) -> Result<ExactRay> {
        let rays = WindowRays::new(self, window, size)?;
        Ok(rays.packet(size / 2, 0)?.to_exact(window)?)
    }
}

struct WindowRays {
    pose: Pose,
    window: ExportWindow,
    size: UVec2,
    origin: RayOrigin,
    negative: DVec3,
    positive: DVec3,
}

impl WindowRays {
    fn new(pose: Pose, window: ExportWindow, size: UVec2) -> Result<Self> {
        let ticks = pose.ticks.to_array();
        let local = ticks.map(|t| i64::from(t.div_euclid(Q)));
        let fraction = ticks.map(|t| f64::from(t.rem_euclid(Q)) / f64::from(Q));
        let cell = WorldVoxel::new(window.anchor_cm())?.checked_offset(local)?;
        let origin = RayOrigin::new(cell, fraction)?;
        // Validate the common lens, image, split origin and V2 window once.
        WidePerspectiveQ12::new(window, origin, pose.lens, size, MAX_RANGE_CM)?;
        let extent = DVec3::from_array(window.extent_cm().map(f64::from)) * f64::from(Q);
        let negative = pose.ticks.as_dvec3() - DVec3::ONE;
        let positive = extent - pose.ticks.as_dvec3() - DVec3::ONE;
        // One tick for the inset and at least one more for nonzero travel.
        if negative.min(positive).min_element() < 1.0 {
            return Err("camera must stay at least two Q12 ticks inside the window".into());
        }
        Ok(Self {
            pose,
            window,
            size,
            origin,
            negative,
            positive,
        })
    }

    fn displacement(&self, d: DVec3) -> DVec3 {
        // Positive distances divided by |±0| become +infinity. A parallel
        // axis therefore imposes no limit on the pixel's requested distance.
        let wall = DVec3::select(d.cmpgt(DVec3::ZERO), self.positive, self.negative);
        let range_ticks = (wall / d.abs())
            .min_element()
            .min(MAX_RANGE_CM * f64::from(Q));
        d * range_ticks
    }

    fn packet(&self, pixel: UVec2, work: u32) -> std::result::Result<WideRayQ12, CmGpuError> {
        let d = self.pose.lens.pixel_dir(pixel, self.size).as_dvec3();
        let delta = self
            .displacement(d)
            .to_array()
            .map(|t| t.round_ties_even() / f64::from(Q));
        let ray = ExactRay::segment(self.origin, delta).map_err(|_| CmGpuError::WideRay)?;
        WideRayQ12::from_exact(self.window, &ray, work)
    }

    fn prepared<T: Copy + Send>(
        &self,
        work: u32,
        packets: &mut Vec<T>,
        pack: impl Fn(WideRayQ12) -> T + Sync,
    ) -> Result<()> {
        let direction = self.pose.lens.pixel_directions(self.size);
        let encode = WideRayQ12::tick_encoder(self.window, self.pose.ticks.to_array(), work)?;
        self.write(packets, |pixel| {
            let delta = self.displacement(direction(pixel).as_dvec3());
            if !delta.is_finite() {
                return Err(CmGpuError::WideRay);
            }
            // Endpoint bounds are below 2^26 ticks. A saturated cast always fails.
            encode(delta.to_array().map(|t| t.round_ties_even() as i32)).map(&pack)
        })
    }

    fn write<T: Copy + Send>(
        &self,
        packets: &mut Vec<T>,
        sample: impl Fn(UVec2) -> std::result::Result<T, CmGpuError> + Sync,
    ) -> Result<()> {
        let width = self.size.x as usize;
        let count = width
            .checked_mul(self.size.y as usize)
            .filter(|&n| n <= packets.capacity())
            .ok_or("image exceeds reserved showcase ray capacity")?;
        packets.resize(count, sample(UVec2::ZERO)?);
        // Each worker owns complete disjoint rows, in final image order.
        packets
            .par_chunks_mut(width)
            .with_min_len(8192_usize.div_ceil(width))
            .enumerate()
            .try_for_each(|(y, row)| {
                for (x, packet) in row.iter_mut().enumerate() {
                    *packet = sample(UVec2::new(x as u32, y as u32))?;
                }
                Ok::<_, CmGpuError>(())
            })?;
        Ok(())
    }
}

/// Shift accelerates the scene's normal flight speed while movement is held.
#[derive(Default)]
pub(super) struct Input {
    flight: flight::Input,
    shift: [bool; 2],
}

impl Input {
    /// Track both Shift keys independently and delegate the shared controls.
    pub(super) fn key(&mut self, key: KeyCode, pressed: bool) -> bool {
        match key {
            KeyCode::ShiftLeft => self.shift[0] = pressed,
            KeyCode::ShiftRight => self.shift[1] = pressed,
            _ => return self.flight.key(key, pressed),
        }
        true
    }

    /// Accumulate relative motion while the cursor is captured.
    pub(super) fn motion(&mut self, delta: (f64, f64)) {
        self.flight.motion(delta);
    }

    /// Shift alone does not need continuous frames.
    pub(super) fn active(&self) -> bool {
        self.flight.active()
    }

    /// Clear queued mouse motion and all held keys, including Shift.
    pub(super) fn clear(&mut self) {
        self.flight.clear();
        self.shift = [false; 2];
    }

    /// Integrate a proposal. The caller must validate it before publishing.
    pub(super) fn propose(&mut self, pose: Pose, dt: Duration, speed_cm_s: f32) -> Pose {
        let speed = if self.shift.contains(&true) {
            speed_cm_s * 3.0
        } else {
            speed_cm_s
        };
        self.flight.advance(pose, dt, speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::centimetres::RegionKey;

    fn window() -> Result<ExportWindow> {
        Ok(ExportWindow::new(
            RegionKey::new([-20_000_000, 2, -3])?,
            [24, 4, 24],
        )?)
    }

    #[test]
    fn prepared_packets_match_the_exact_adapter_at_every_pixel() -> Result<()> {
        let window = window()?;
        let mut fast = Vec::with_capacity(128 * 96);
        let mut reference = Vec::with_capacity(fast.capacity());
        let mut pose = Pose::look_at([10; 3], [10, 10, 0]);
        for size in [UVec2::new(128, 96), UVec2::new(79, 51), UVec2::new(1, 513)] {
            for (ticks, yaw, pitch, roll, fov) in [
                ([2, 2, 2], 0.0, 0.0, 0.0, 0.01),
                ([12288 * Q - 2, 2048 * Q - 2, 7], -2.9, 1.55, 0.2, 4.0),
                ([17 * Q + 1, Q / 2, Q - 1], 1.51, -1.4, -0.35, 1.23),
                ([2, 1024 * Q, 2], -2.4, 0.0, 0.0, 1.0),
            ] {
                pose.ticks = IVec3::from_array(ticks);
                pose.lens.yaw = yaw;
                pose.lens.pitch = pitch;
                pose.lens.roll = roll;
                pose.lens.fov_x = fov;
                pose.fill(window, size, u32::MAX, &mut fast)?;
                pose.fill_reference(window, size, u32::MAX, &mut reference)?;
                assert_eq!(fast.len(), (size.x * size.y) as usize);
                assert_eq!(fast.len(), reference.len());
                for (i, (packet, exact)) in fast.iter().zip(&reference).enumerate() {
                    assert_eq!(packet, exact, "pixel {i} at {size:?}, pose {pose:?}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn compact_upload_keeps_exact_ticks_and_clears_on_failure() -> Result<()> {
        let mut pose = Pose::look_at([512; 3], [155, 21, 91]);
        pose.ticks += IVec3::new(1, 2048, 4095);
        let mut compact = Vec::with_capacity(321 * 181);
        let mut full = Vec::with_capacity(compact.capacity());
        let grid = window()?;
        for size in [UVec2::new(321, 181), UVec2::new(320, 180), UVec2::ONE] {
            let template = pose.compact(grid, size, 37, &mut compact)?;
            pose.fill_reference(grid, size, 37, &mut full)?;
            assert_eq!(template, full[0]);
            assert_eq!(compact.len(), full.len());
            for (delta, packet) in compact.iter().zip(&full) {
                let [x, y, z] = packet.displacement_q12();
                assert_eq!(*delta, [x, y, z, 0]);
                assert_eq!(packet.cell(), template.cell());
                assert_eq!(packet.fraction_q12(), template.fraction_q12());
                assert_eq!(packet.work(), template.work());
            }
        }
        pose.ticks.z = 0;
        assert!(pose.compact(grid, UVec2::ONE, 37, &mut compact).is_err());
        assert!(compact.is_empty());
        Ok(())
    }

    #[test]
    fn every_endpoint_is_inset_and_picking_reconstructs_the_centre_packet() -> Result<()> {
        let window = window()?;
        let extent = IVec3::from_array(window.extent_cm().map(|x| x as i32)) * Q;
        let mut packets = Vec::with_capacity(320 * 180);
        let allocation = packets.as_ptr();
        for size in [UVec2::new(320, 180), UVec2::new(53, 31), UVec2::new(1, 257)] {
            let mut pose = Pose::look_at([30, 20, 70], [12, 17, 60]);
            pose.ticks += IVec3::new(1, Q / 2, Q - 1);
            pose.fill(window, size, 8192, &mut packets)?;
            assert_eq!(packets.as_ptr(), allocation);
            assert_eq!(packets.len(), (size.x * size.y) as usize);
            for ray in &packets {
                let end = pose.ticks + IVec3::from_array(ray.displacement_q12());
                assert!(end.cmpgt(IVec3::ZERO).all() && end.cmplt(extent).all());
                assert_eq!(ray.work(), 8192);
            }
            let centre = (size.x / 2 + size.x * (size.y / 2)) as usize;
            let pick = pose.pick(window, size)?;
            assert_eq!(
                pick.origin().cell().cm(),
                [-20_000_000 * 512_i64 + 30, 1044, -1466]
            );
            assert_eq!(
                WideRayQ12::from_exact(window, &pick, 8192)?,
                packets[centre]
            );
        }
        Ok(())
    }

    #[test]
    fn window_range_is_chosen_before_rounding_and_fixed_range_still_rejects() -> Result<()> {
        let window = window()?;
        let mut pose = Pose::look_at([1024, 512, 10], [1024, 512, 0]);
        pose.ticks.z = 2;
        let mut packets = Vec::with_capacity(1);
        pose.fill(window, UVec2::ONE, 0, &mut packets)?;
        assert_eq!(packets[0].displacement_q12(), [0, 0, -1]);
        assert_eq!(packets[0].work(), 0);
        let origin = packets[0].to_exact(window)?.origin();
        let fixed = WidePerspectiveQ12::new(window, origin, pose.lens, UVec2::ONE, 1.0)?;
        assert!(fixed.sample(UVec2::ZERO, 0).is_err());
        Ok(())
    }

    #[test]
    fn refused_camera_or_image_cannot_publish_partial_packets() -> Result<()> {
        let window = window()?;
        let pose = Pose::look_at([10; 3], [10, 10, 0]);
        let mut packets = Vec::with_capacity(6);
        let allocation = packets.as_ptr();
        for size in [UVec2::ZERO, UVec2::new(7, 1), UVec2::splat(u32::MAX)] {
            pose.fill(window, UVec2::new(2, 3), 9, &mut packets)?;
            assert!(pose.fill(window, size, 9, &mut packets).is_err());
            assert!(packets.is_empty());
            assert_eq!(packets.as_ptr(), allocation);
        }
        for x in [-1, 0, 1, 12288 * Q - 1, 12288 * Q] {
            let mut outside = pose;
            outside.ticks.x = x;
            assert!(outside.fill(window, UVec2::ONE, 9, &mut packets).is_err());
            assert!(outside.pick(window, UVec2::ONE).is_err());
            assert!(packets.is_empty());
        }
        Ok(())
    }

    #[test]
    fn boost_is_a_modifier_and_focus_loss_clears_all_input() {
        let pose = Pose::look_at([512; 3], [512, 512, 0]);
        let dt = Duration::from_secs(1);
        let mut input = Input::default();
        input.key(KeyCode::ShiftRight, true);
        assert!(!input.active());
        input.key(KeyCode::KeyW, true);
        let moved = input.propose(pose, dt, 200.0);
        assert_eq!(moved.ticks.z, pose.ticks.z - 30 * Q);
        input.key(KeyCode::Equal, true);
        input.key(KeyCode::ArrowUp, true);
        input.motion((12.0, -9.0));
        input.clear();
        assert!(!input.active());
        assert_eq!(input.propose(pose, dt, 200.0), pose);
        input.key(KeyCode::KeyE, true);
        assert_eq!(
            input.propose(pose, dt, 200.0).ticks.y,
            pose.ticks.y + 10 * Q
        );
    }
}
