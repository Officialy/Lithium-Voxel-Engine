//! Camera proposals for the bounded frame fixture. Only the owner can accept
//! a proposal, after every emitted finite segment passes containment.

use glam::{DVec3, IVec3, UVec2, Vec2, Vec3};
use lithium_core::centimetres::{CoordError, WorldVoxel};
use lithium_core::cm_ray::{RayError, RayOrigin};
use lithium_core::cm_tree::ExportWindow;
use lithium_render::Camera;
use lithium_render::cm_camera::{CameraRayError, PerspectiveQ12};
use lithium_render::cm_gpu::{CmRayQ12, Q12_TICKS_PER_CM};
use std::time::Duration;
use winit::keyboard::KeyCode;

const Q: i32 = Q12_TICKS_PER_CM as i32;
/// Reaches the far corner of the base from the initial position.
pub(super) const RANGE_CM: f64 = 410.0;
/// Full probe allowance used by the checked frame preview.
pub(super) const WORK: u32 = 8192;

/// Errors remain unboxed when a held control repeatedly reaches a boundary.
#[derive(Debug, thiserror::Error)]
pub(super) enum PoseError {
    #[error(transparent)]
    Coordinate(#[from] CoordError),
    #[error(transparent)]
    Origin(#[from] RayError),
    #[error(transparent)]
    Camera(#[from] CameraRayError),
    #[error("image exceeds the reserved camera packet capacity")]
    Capacity,
}

/// Only the orientation and horizontal field of view come from the lens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    /// Signed window-local position in 1/4096 cm ticks.
    pub(super) ticks: IVec3,
    /// Its metre position stays zero throughout navigation.
    pub(super) lens: Camera,
}

impl Default for Pose {
    fn default() -> Self {
        let ticks = IVec3::new(435, 605, 345) * Q + IVec3::new(Q / 8, Q / 4, Q / 2);
        let target = IVec3::new(560, 525, 560) * Q;
        let direction = (target - ticks).as_vec3().normalize();
        let mut lens = Camera::new(
            DVec3::ZERO,
            (-direction.x).atan2(-direction.z),
            direction.y.asin(),
        );
        lens.fov_x = 102_f32.to_radians();
        Self { ticks, lens }
    }
}

impl Pose {
    /// Split local ticks before translating to a potentially distant world cell.
    pub(super) fn perspective(
        self,
        window: ExportWindow,
        size: UVec2,
        range_cm: f64,
    ) -> Result<PerspectiveQ12, PoseError> {
        let ticks = self.ticks.to_array();
        let local = ticks.map(|t| i64::from(t.div_euclid(Q)));
        let fraction = ticks.map(|t| f64::from(t.rem_euclid(Q)) / f64::from(Q));
        let cell = WorldVoxel::new(window.anchor_cm())?.checked_offset(local)?;
        let origin = RayOrigin::new(cell, fraction)?;
        Ok(PerspectiveQ12::new(
            window, origin, self.lens, size, range_cm,
        )?)
    }

    /// Fill preallocated staging storage in row order. A rejected proposal
    /// leaves no partial packet set that could reach the upload.
    pub(super) fn fill(
        self,
        window: ExportWindow,
        size: UVec2,
        range_cm: f64,
        work: u32,
        packets: &mut Vec<CmRayQ12>,
    ) -> Result<(), PoseError> {
        packets.clear();
        let rays = self.perspective(window, size, range_cm)?;
        if (size.x as usize)
            .checked_mul(size.y as usize)
            .is_none_or(|count| count > packets.capacity())
        {
            return Err(PoseError::Capacity);
        }
        for y in 0..size.y {
            for x in 0..size.x {
                match rays.sample(UVec2::new(x, y), work) {
                    Ok(sample) => packets.push(sample.input),
                    Err(error) => {
                        packets.clear();
                        return Err(error.into());
                    }
                }
            }
        }
        Ok(())
    }
}

// Positive and negative keys for each axis, in proposal order.
const KEYS: [[KeyCode; 2]; 6] = [
    [KeyCode::KeyW, KeyCode::KeyS],
    [KeyCode::KeyD, KeyCode::KeyA],
    [KeyCode::KeyE, KeyCode::KeyQ],
    [KeyCode::ArrowLeft, KeyCode::ArrowRight],
    [KeyCode::ArrowUp, KeyCode::ArrowDown],
    [KeyCode::Minus, KeyCode::Equal],
];

/// Fixed held-key state and relative mouse motion since the last proposal.
#[derive(Default)]
pub(super) struct Input {
    held: [[bool; 2]; KEYS.len()],
    mouse: Vec2,
}

impl Input {
    /// Returns whether the key belongs to continuous camera controls.
    pub(super) fn key(&mut self, key: KeyCode, pressed: bool) -> bool {
        for (keys, held) in KEYS.iter().zip(&mut self.held) {
            if let Some(index) = keys.iter().position(|&code| code == key) {
                held[index] = pressed;
                return true;
            }
        }
        false
    }

    /// Accumulate captured relative mouse movement independently of frame rate.
    pub(super) fn motion(&mut self, delta: (f64, f64)) {
        self.mouse += Vec2::new(delta.0 as f32, delta.1 as f32);
    }

    /// Opposing keys cancel, so they need no continuous redraws.
    pub(super) fn active(&self) -> bool {
        self.mouse != Vec2::ZERO || self.held.iter().any(|[plus, minus]| plus != minus)
    }

    /// Drop pending mouse deltas as well as held keys on focus loss.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Integrate at most 50 ms of keyboard motion after a redraw stall.
    /// Round the displacement once, then add only integer ticks to the pose.
    pub(super) fn propose(&mut self, mut pose: Pose, dt: Duration) -> Pose {
        let seconds = dt.as_secs_f32().min(0.05);
        let [forward, strafe, rise, yaw, pitch, fov] = self
            .held
            .map(|[plus, minus]| f32::from(i8::from(plus) - i8::from(minus)));
        let turn = 75_f32.to_radians() * seconds;
        let mouse = std::mem::take(&mut self.mouse) * 0.0025;
        let lens = &mut pose.lens;
        lens.yaw = (lens.yaw + yaw * turn - mouse.x) % std::f32::consts::TAU;
        lens.pitch += pitch * turn - mouse.y;
        lens.clamp_pitch();
        lens.fov_x = (lens.fov_x + fov * 45_f32.to_radians() * seconds)
            .clamp(25_f32.to_radians(), 120_f32.to_radians());
        let right = lens.right();
        let direction = Vec3::Y.cross(right) * forward + right * strafe + Vec3::Y * rise;
        let delta = direction.normalize_or_zero() * (100.0 * Q as f32 * seconds);
        pose.ticks += delta.round().as_ivec3();
        pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::centimetres::RegionKey;

    fn window() -> ExportWindow {
        ExportWindow::new(RegionKey::new([-20_000_000, 0, 1]).unwrap(), [2; 3]).unwrap()
    }

    #[test]
    fn reset_pose_fits_extreme_aspects_and_retains_window_local_ticks() {
        let mut packets = Vec::with_capacity(96 * 54);
        let allocation = packets.as_ptr();
        for size in [
            UVec2::new(96, 54),
            UVec2::new(64, 48),
            UVec2::new(1, 513),
            UVec2::new(513, 1),
        ] {
            Pose::default()
                .fill(window(), size, RANGE_CM, WORK, &mut packets)
                .unwrap();
            assert_eq!(packets.as_ptr(), allocation);
            assert_eq!(packets.len(), (size.x * size.y) as usize);
            for ray in &packets {
                assert_eq!(ray.cell, [435, 605, 345]);
                assert_eq!(ray.fraction_q12, [512, 1024, 2048]);
                assert_eq!(ray.work, WORK);
                let origin = ray.to_exact(window()).unwrap().origin();
                assert_eq!(origin.fraction_cm(), [0.125, 0.25, 0.5]);
                assert_eq!(origin.cell().cm(), [-20_000_000 * 512_i64 + 435, 605, 857]);
            }
        }
    }

    #[test]
    fn centre_can_leave_by_one_tick_even_when_all_corners_fit() {
        let size = UVec2::splat(3);
        let mut pose = Pose {
            ticks: IVec3::new(512, 512, 410) * Q,
            lens: Camera::new(DVec3::ZERO, 0.0, 0.0),
        };
        let mut packets = Vec::with_capacity(9);
        pose.fill(window(), size, RANGE_CM, WORK, &mut packets)
            .unwrap();
        assert_eq!(packets[4].displacement_q12, [0, 0, -410 * Q]);
        pose.ticks.z -= 1;
        let rays = pose.perspective(window(), size, RANGE_CM).unwrap();
        for pixel in [UVec2::ZERO, UVec2::X * 2, UVec2::Y * 2, UVec2::splat(2)] {
            assert!(rays.sample(pixel, WORK).is_ok());
        }
        assert!(matches!(
            pose.fill(window(), size, RANGE_CM, WORK, &mut packets),
            Err(PoseError::Camera(CameraRayError::Endpoint { axis: 2 }))
        ));
        assert!(packets.is_empty());
        pose.ticks.z = -1;
        assert!(matches!(
            pose.fill(window(), size, RANGE_CM, WORK, &mut packets),
            Err(PoseError::Camera(CameraRayError::OriginOutside { axis: 2 }))
        ));
    }

    #[test]
    fn preparation_never_implicitly_grows_the_staging_buffer() {
        let pose = Pose::default();
        let mut packets = Vec::with_capacity(6);
        let allocation = packets.as_ptr();
        for size in [UVec2::new(7, 1), UVec2::splat(u32::MAX)] {
            assert!(matches!(
                pose.fill(window(), size, RANGE_CM, WORK, &mut packets),
                Err(PoseError::Capacity)
            ));
        }
        pose.fill(window(), UVec2::new(3, 2), RANGE_CM, 1, &mut packets)
            .unwrap();
        assert_eq!(packets.as_ptr(), allocation);
        assert_eq!(packets.len(), 6);
        assert!(packets.iter().all(|packet| packet.work == 1));
    }

    #[test]
    fn focus_loss_clears_held_keys_and_unconsumed_mouse_motion() {
        let mut input = Input::default();
        for key in [KeyCode::KeyW, KeyCode::ArrowLeft, KeyCode::Equal] {
            assert!(input.key(key, true));
        }
        input.motion((17.0, 5.0));
        assert!(input.active());
        input.clear();
        assert!(!input.active());
        let pose = Pose::default();
        assert_eq!(input.propose(pose, Duration::from_secs(1)), pose);
    }

    #[test]
    fn motion_is_consumed_once_and_a_stall_cannot_cause_a_large_step() {
        let mut input = Input::default();
        let pose = Pose::default();
        input.motion((20.0, -10.0));
        let turned = input.propose(pose, Duration::ZERO);
        assert!(turned.lens.yaw < pose.lens.yaw && turned.lens.pitch > pose.lens.pitch);
        assert_eq!(input.propose(turned, Duration::ZERO), turned);
        input.key(KeyCode::KeyE, true);
        input.key(KeyCode::Equal, true);
        let moved = input.propose(turned, Duration::from_secs(10));
        assert_eq!(moved.ticks - turned.ticks, IVec3::Y * (5 * Q));
        assert!(moved.lens.fov_x < turned.lens.fov_x);
        input.key(KeyCode::KeyE, false);
        input.key(KeyCode::Equal, false);
        assert!(!input.active());
    }

    #[test]
    fn keyboard_motion_follows_heading_and_preserves_opposing_keys() {
        let mut input = Input::default();
        let pose = Pose {
            ticks: IVec3::splat(512 * Q),
            lens: Camera::new(DVec3::ZERO, 0.0, 0.7),
        };
        let dt = Duration::from_millis(10);
        input.key(KeyCode::KeyW, true);
        input.key(KeyCode::KeyS, true);
        assert!(!input.active());
        assert_eq!(input.propose(pose, dt), pose);
        input.key(KeyCode::KeyS, false);
        let moved = input.propose(pose, dt);
        assert_eq!(moved.ticks, pose.ticks - IVec3::Z * Q);
        input.key(KeyCode::ArrowLeft, true);
        input.key(KeyCode::ArrowDown, true);
        let turned = input.propose(moved, dt);
        assert!(turned.lens.yaw > moved.lens.yaw && turned.lens.pitch < moved.lens.pitch);
        assert!(turned.ticks.x < moved.ticks.x);
        assert_eq!(turned.lens.position, DVec3::ZERO);
    }
}
