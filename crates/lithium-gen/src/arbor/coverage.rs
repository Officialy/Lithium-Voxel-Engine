//! Closed-cell overlap for a segment swept by a linearly varying ball.

use glam::{DVec3, Vec3};

/// The exact query lattice is shared by every crop, including negative cells.
#[derive(Clone, Copy)]
pub(super) struct Cell {
    pub(super) lo: DVec3,
    pub(super) hi: DVec3,
    pub(super) centre: Vec3,
}

impl Cell {
    pub(super) fn new(coordinate: [i64; 3]) -> Self {
        Self {
            lo: DVec3::from_array(coordinate.map(|v| v as f64 / 100.0)),
            hi: DVec3::from_array(coordinate.map(|v| (v as f64 + 1.0) / 100.0)),
            centre: Vec3::from_array(coordinate.map(|v| ((v as f64 + 0.5) / 100.0) as f32)),
        }
    }
}

/// A radial roundoff allowance, also included in the broad-phase bounds.
///
/// This is below 3e-11 m throughout the validated branch-coordinate domain;
/// it is not a minimum geometric radius or a sub-voxel visibility threshold.
pub(super) fn roundoff(a: Vec3, b: Vec3, radius: f32) -> f64 {
    64.0 * f64::EPSILON
        * (1.0
            + f64::from(a.abs().max_element())
            + f64::from(b.abs().max_element())
            + f64::from(radius))
}

/// Closed segment/cell intersection for foliage ribs and selected feather axes.
pub(super) fn segment_touches(cell: Cell, a: Vec3, b: Vec3) -> bool {
    let start = a.as_dvec3() - cell.lo;
    let delta = b.as_dvec3() - a.as_dvec3();
    let extent = cell.hi - cell.lo;
    let guard = roundoff(a, b, 0.0);
    let (mut enter, mut exit) = (0.0_f64, 1.0_f64);
    for axis in 0..3 {
        if delta[axis] == 0.0 {
            if start[axis] < -guard || start[axis] > extent[axis] + guard {
                return false;
            }
            continue;
        }
        let near = (-guard - start[axis]) / delta[axis];
        let far = (extent[axis] + guard - start[axis]) / delta[axis];
        enter = enter.max(near.min(far));
        exit = exit.min(near.max(far));
        if enter > exit {
            return false;
        }
    }
    true
}

/// Whether any ball in the linear sweep touches the closed centimetre cell.
///
/// Point-to-box distance is quadratic between the six possible axis-plane
/// crossings. Each interval needs its endpoints and at most one stationary
/// point. No iterative search, square root or heap allocation is required.
pub(super) fn swept_ball_touches(
    cell: Cell,
    a: Vec3,
    b: Vec3,
    radius_a: f32,
    radius_b: f32,
) -> bool {
    // Promote the original endpoints before subtraction: reconstructing b from
    // a stored f32 delta would lose the supplied endpoint on long segments.
    let start = a.as_dvec3() - cell.lo;
    let delta = b.as_dvec3() - a.as_dvec3();
    let extent = cell.hi - cell.lo;
    let ra = f64::from(radius_a);
    let dr = f64::from(radius_b) - ra;
    let guard = roundoff(a, b, radius_a.max(radius_b));
    let touches = |t: f64| {
        let point = start + delta * t;
        let distance = point - point.clamp(DVec3::ZERO, extent);
        let radius = ra + dr * t + guard;
        distance.length_squared() <= radius * radius
    };
    let length_squared = delta.length_squared();
    if length_squared > 0.0 {
        // The axis point closest to the cell centre is a cheap valid witness;
        // a negative result still needs the complete variable-radius solve.
        let t = ((extent * 0.5 - start).dot(delta) / length_squared).clamp(0.0, 1.0);
        if touches(t) {
            return true;
        }
    }
    if touches(0.0) || touches(1.0) {
        return true;
    }

    let mut cuts = [0.0; 8];
    cuts[1] = 1.0;
    let mut count = 2;
    for axis in 0..3 {
        if delta[axis] == 0.0 {
            continue;
        }
        for plane in [0.0, extent[axis]] {
            let t = (plane - start[axis]) / delta[axis];
            if t > 0.0 && t < 1.0 {
                cuts[count] = t;
                count += 1;
            }
        }
    }
    cuts[..count].sort_unstable_by(f64::total_cmp);
    for interval in cuts[..count].windows(2) {
        let [lo, hi] = [interval[0], interval[1]];
        if lo == hi {
            continue;
        }
        if touches(lo) || touches(hi) {
            return true;
        }
        let middle = start + delta * ((lo + hi) * 0.5);
        let at_start = start + delta * lo;
        let radius = ra + dr * lo + guard;
        let mut quadratic = -dr * dr;
        let mut linear_half = -radius * dr;
        for axis in 0..3 {
            let nearest = if middle[axis] < 0.0 {
                0.0
            } else if middle[axis] > extent[axis] {
                extent[axis]
            } else {
                continue;
            };
            quadratic += delta[axis] * delta[axis];
            linear_half += delta[axis] * (at_start[axis] - nearest);
        }
        if quadratic > 0.0 {
            // Rebase the polynomial at lo; an absolute-t coefficient loses
            // precision when a small cell lies far along a long segment.
            let offset = (-linear_half / quadratic).clamp(0.0, hi - lo);
            if touches(lo + offset) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "coverage_tests.rs"]
mod tests;
