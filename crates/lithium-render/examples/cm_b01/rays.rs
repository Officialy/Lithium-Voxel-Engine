//! Finite local Q12 segments and an independent horizontal-plane oracle.

use super::{CENTER, HALF_EDGE, Result};
use glam::{DVec3, UVec2};
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_tree::ExportWindow;
use lithium_render::Camera;
use lithium_render::cm_camera::WidePerspectiveQ12;
use lithium_render::cm_gpu::Q12_TICKS_PER_CM;

const Q: i64 = Q12_TICKS_PER_CM as i64;
pub(super) const SIZE: UVec2 = UVec2::new(33, 19);
// Sine and cosine in fifths keep every orbit origin integral in cm.
pub(super) const AZIMUTHS: [[i64; 2]; 8] = [
    [0, 5],
    [3, 4],
    [5, 0],
    [4, -3],
    [0, -5],
    [-3, -4],
    [-5, 0],
    [-4, 3],
];
pub(super) const COUNT: usize = SIZE.x as usize * SIZE.y as usize * AZIMUTHS.len();

#[derive(Clone, Copy, Debug)]
pub(super) struct Segment {
    pub start: [i64; 3],
    pub delta: [i32; 3],
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub cell: [i64; 3],
    pub normal: [i8; 3],
    pub num: u32,
    pub den: u32,
}

impl Entry {
    /// Entry parameter along the segment, `num / den` in [0, 1).
    pub fn fraction(&self) -> f64 {
        f64::from(self.num) / f64::from(self.den)
    }
}

impl Segment {
    /// Euclidean segment length in metres, from the integer ticks.
    pub fn length_m(self) -> f64 {
        let ticks = self.delta.map(f64::from);
        ticks.iter().map(|t| t * t).sum::<f64>().sqrt() / (Q as f64 * 100.0)
    }

    pub fn exact(self, window: ExportWindow) -> Result<ExactRay> {
        let mut world = window.anchor_cm();
        for (axis, c) in world.iter_mut().enumerate() {
            let end = self.start[axis] + i64::from(self.delta[axis]);
            let max = i64::from(window.extent_cm()[axis]) * Q;
            if !(0..max).contains(&self.start[axis]) || !(0..=max).contains(&end) {
                return Err(format!("segment leaves window on axis {axis}: {self:?}").into());
            }
            *c += self.start[axis].div_euclid(Q);
        }
        let cell = WorldVoxel::new(world)?;
        let fraction = self.start.map(|v| v.rem_euclid(Q) as f64 / Q as f64);
        Ok(ExactRay::segment(
            RayOrigin::new(cell, fraction)?,
            self.delta.map(|v| f64::from(v) / Q as f64),
        )?)
    }

    // Only for these downward rays. Requiring both horizontal endpoints
    // strictly inside the footprint rules out any earlier side entry.
    pub fn entry(self) -> Result<Option<Entry>> {
        for axis in [0, 2] {
            let start = self.start[axis];
            for p in [start, start + i64::from(self.delta[axis])] {
                if (p - CENTER[axis] * Q).abs() >= HALF_EDGE * Q {
                    return Err(format!("outside the top-face oracle: {self:?}").into());
                }
            }
        }
        let num = self.start[1] - CENTER[1] * Q;
        let den = -i64::from(self.delta[1]);
        if num <= 0 || den <= 0 {
            return Err("camera must look down from above the top face".into());
        }
        if num >= den {
            return Ok(None);
        }
        // Independent of Tree64 block exits. All factors are below 2^26.
        let mut cell = [0; 3];
        let mut normal = [0; 3];
        for axis in 0..3 {
            let d = i64::from(self.delta[axis]);
            let p = self.start[axis] * den + d * num;
            cell[axis] = p.div_euclid(Q * den);
            if p.rem_euclid(Q * den) == 0 {
                normal[axis] = -d.signum() as i8;
                cell[axis] -= i64::from(d < 0);
            }
        }
        Ok(Some(Entry {
            cell,
            normal,
            num: num as u32,
            den: den as u32,
        }))
    }
}

/// One prescribed orbit view: its camera and local start in whole cm.
pub(super) fn view(radius: i64, [sin, cos]: [i64; 2]) -> Result<(Camera, [i64; 3])> {
    let offset = [radius * 4 * sin / 25, radius * 3 / 5, radius * 4 * cos / 25];
    if offset.iter().map(|v| v * v).sum::<i64>() != radius * radius {
        return Err("orbit position changed the requested radius".into());
    }
    let yaw = (sin as f32).atan2(cos as f32);
    let mut camera = Camera::new(DVec3::ZERO, yaw, -3.0f32.atan2(4.0));
    camera.fov_x = 75.0f32.to_radians();
    Ok((
        camera,
        std::array::from_fn(|axis| CENTER[axis] + offset[axis]),
    ))
}

/// The same view as a wide perspective producer at an integer anchor.
/// Its nominal range is `5r/4`, as for the verification orbit.
pub(super) fn perspective(
    window: ExportWindow,
    radius: i64,
    azimuth: [i64; 2],
    size: UVec2,
) -> Result<WidePerspectiveQ12> {
    let (camera, start) = view(radius, azimuth)?;
    let cell = WorldVoxel::new(std::array::from_fn(|i| window.anchor_cm()[i] + start[i]))?;
    let origin = RayOrigin::new(cell, [0.0; 3])?;
    Ok(WidePerspectiveQ12::new(
        window,
        origin,
        camera,
        size,
        (radius * 5 / 4) as f64,
    )?)
}

pub(super) fn orbit(radius: i64) -> Result<Vec<Segment>> {
    let mut rays = Vec::with_capacity(COUNT);
    let range = radius * 5 / 4;
    for azimuth in AZIMUTHS {
        let (camera, start) = view(radius, azimuth)?;
        let start = start.map(|cm| cm * Q);
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let dir = camera.pixel_dir(UVec2::new(x, y), SIZE);
                if !dir.is_finite() || !dir.is_normalized() {
                    return Err("invalid perspective direction".into());
                }
                let delta = dir
                    .to_array()
                    .map(|v| (f64::from(v) * range as f64 * Q as f64).round_ties_even() as i32);
                rays.push(Segment { start, delta });
            }
        }
    }
    Ok(rays)
}

// Cross the 512 cm air root and the internal X=centre+1 cm plane at
// exactly the same time, then perturb X by a single tick on either side.
pub(super) fn seams() -> [Segment; 5] {
    let [x, y, z] = CENTER.map(|c| c * Q);
    let q = Q as i32;
    let start = [x + Q / 2, y + 512 * Q, z];
    [q - 1, q, q + 1, -q, q / 2].map(|dx| Segment {
        start,
        delta: [dx, if dx == q / 2 { -512 * q } else { -1024 * q }, 0],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_and_excluded_endpoint() -> Result<()> {
        let [before, tied, after, reverse, end] = seams();
        for (segment, x, nx) in [
            (before, 0, 0),
            (tied, 1, -1),
            (after, 1, 0),
            (reverse, -1, 1),
        ] {
            let hit = segment.entry()?.unwrap();
            assert_eq!(hit.cell, [CENTER[0] + x, CENTER[1] - 1, CENTER[2]]);
            assert_eq!(hit.normal, [nx, 1, 0]);
            assert_eq!(2 * hit.num, hit.den);
        }
        assert_eq!(end.entry()?, None);
        Ok(())
    }

    #[test]
    fn a_single_tick_beyond_the_window_is_rejected() -> Result<()> {
        let [window, _] = super::super::windows()?;
        let mut ray = seams()[0];
        ray.delta[1] = -i32::try_from(ray.start[1])?;
        ray.exact(window)?;
        ray.delta[1] -= 1;
        assert!(ray.exact(window).is_err());
        Ok(())
    }
}
