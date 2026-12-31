//! Finite segments in window-local Q12 ticks, and pixel-centre segments
//! of exact-lens view grids. The including crate supplies `Result` and
//! `cm_walk` at its root.

use super::Result;
use super::cm_walk::Q;
use glam::UVec2;
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_tree::ExportWindow;
use lithium_render::cm_camera::RationalLens;

/// A finite segment in window-local ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Segment {
    pub start: [i64; 3],
    pub delta: [i32; 3],
}

impl Segment {
    /// Euclidean segment length in metres, from the integer ticks.
    pub fn length_m(self) -> f64 {
        let ticks = self.delta.map(f64::from);
        ticks.iter().map(|t| t * t).sum::<f64>().sqrt() / (Q as f64 * 100.0)
    }

    /// The same segment at the window's anchor. It must lie inside the
    /// window, with the excluded endpoint allowed on its boundary.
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
}

/// The exact-lens views of one grid: yaw and pitch Pythagorean triples,
/// the image size and the rational half-angle tangent.
pub(super) struct Views<'a> {
    pub yaws: &'a [[i32; 3]],
    pub pitches: &'a [[i32; 3]],
    pub size: UVec2,
    pub tan_half_fov: [u32; 2],
}

/// Pixel-centre segments `range_cm` long, eye by eye, yaw by yaw, pitch by
/// pitch, x fastest within each view.
pub(super) fn grid(eyes: &[[i64; 3]], views: &Views, range_cm: i64) -> Result<Vec<Segment>> {
    let pixels = (views.size.x * views.size.y) as usize;
    let count = eyes.len() * views.yaws.len() * views.pitches.len() * pixels;
    let mut segments = Vec::with_capacity(count);
    for &start in eyes {
        for &yaw in views.yaws {
            for &pitch in views.pitches {
                let lens = RationalLens::from_triples(yaw, pitch, views.tan_half_fov)?;
                for y in 0..views.size.y {
                    for x in 0..views.size.x {
                        let dir = lens.pixel_dir(UVec2::new(x, y), views.size);
                        let delta = dir.to_array().map(|v| {
                            (f64::from(v) * (range_cm * Q) as f64).round_ties_even() as i32
                        });
                        segments.push(Segment { start, delta });
                    }
                }
            }
        }
    }
    Ok(segments)
}
