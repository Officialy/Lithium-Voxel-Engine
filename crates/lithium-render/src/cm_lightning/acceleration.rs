//! Conservative canonical edge bounds. These only cull finite plasma support.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::LightningSegment;

/// One canonical physical edge's expanded bounds and contiguous segment range.
/// WGSL twin `LightningEdgeBounds`, 48 bytes. Bounds include four core radii
/// plus one 1/1024 cm guard band for floating-point boundary arithmetic.
/// They never bound or truncate the infinite-falloff R07 surface light.
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct LightningEdgeBounds {
    /// Minimum window-local centimetres and a reserved zero word.
    pub minimum_cm: [f32; 4],
    /// Maximum window-local centimetres and a reserved zero word.
    pub maximum_cm: [f32; 4],
    /// First segment, segment count, physical edge index, reserved zero.
    pub range: [u32; 4],
}
const _: () = assert!(size_of::<LightningEdgeBounds>() == 48);

impl LightningEdgeBounds {
    pub(super) fn new(first: usize, segments: &[LightningSegment], edge: usize) -> Self {
        let mut minimum = Vec3::splat(f32::INFINITY);
        let mut maximum = Vec3::splat(f32::NEG_INFINITY);
        for segment in segments {
            let a = Vec3::from_slice(&segment.start_radius_cm[..3]);
            let b = Vec3::from_slice(&segment.end_fraction_cm[..3]);
            let support = Vec3::splat(4.0 * segment.start_radius_cm[3] + 1.0 / 1024.0);
            minimum = minimum.min(a.min(b) - support);
            maximum = maximum.max(a.max(b) + support);
        }
        Self {
            minimum_cm: [minimum.x, minimum.y, minimum.z, 0.0],
            maximum_cm: [maximum.x, maximum.y, maximum.z, 0.0],
            range: [first as u32, segments.len() as u32, edge as u32, 0],
        }
    }

    pub(super) fn intersects(self, origin: Vec3, delta: Vec3, limit: f32) -> bool {
        // Inclusive slab contacts only produce false positives. Do not shrink
        // the interval using hit rounding or discard a tangent intersection.
        let mut enter = 0.0f32;
        let mut exit = limit;
        for axis in 0..3 {
            if delta[axis] == 0.0 {
                if origin[axis] < self.minimum_cm[axis] || origin[axis] > self.maximum_cm[axis] {
                    return false;
                }
            } else {
                let a = (self.minimum_cm[axis] - origin[axis]) / delta[axis];
                let b = (self.maximum_cm[axis] - origin[axis]) / delta[axis];
                enter = enter.max(a.min(b));
                exit = exit.min(a.max(b));
                if enter > exit {
                    return false;
                }
            }
        }
        true
    }
}

/// Actual CPU oracle work, suitable for deterministic acceleration fixtures.
/// Counts closest-point evaluations separately from unavoidable surface terms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightningVisitCounts {
    /// Physical-edge slab tests for lit edges.
    pub edge_bounds: u32,
    /// Expensive ray/segment closest-point evaluations.
    pub closest_segments: u32,
    /// Infinite-falloff surface terms retained in canonical order.
    pub surface_segments: u32,
}
