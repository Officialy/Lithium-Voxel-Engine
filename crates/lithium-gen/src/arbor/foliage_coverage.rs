//! Leaf masks and conservative coverage of a redwood spray's connected axes.

use std::f32::consts::PI;

use glam::Vec3;

use super::coverage::{Cell, segment_touches};
use super::{Foliage, FoliageKind, HALF_CELL_M};

const FEATHER_SLOPE: f32 = 0.35;

pub(super) fn sample(leaf: &Foliage, axis: Vec3, side: Vec3, normal: Vec3, cell: Cell) -> u8 {
    let offset = cell.centre - leaf.centre;
    if offset.dot(normal).abs() <= HALF_CELL_M {
        let class = mask(leaf, offset.dot(axis), offset.dot(side));
        if class != 0 {
            return class;
        }
    }
    if leaf.kind == FoliageKind::RedwoodSpray && spray_axes_touch(leaf, axis, side, cell) {
        4
    } else {
        0
    }
}

fn mask(leaf: &Foliage, along: f32, across: f32) -> u8 {
    let half_length = (0.5 * leaf.length_m).max(HALF_CELL_M);
    let half_width = (0.5 * leaf.width_m).max(HALF_CELL_M);
    if along.abs() > half_length || across.abs() > half_width {
        return 0;
    }
    match leaf.kind {
        FoliageKind::OakLeaf => {
            let u = along / half_length;
            let ellipse = libm::sqrtf((1.0 - u * u).max(0.0));
            let lobes = 0.78 + 0.22 * crate::math::cos(5.0 * PI * u);
            if across.abs() <= half_width * ellipse * lobes {
                3
            } else {
                0
            }
        }
        FoliageKind::RedwoodSpray => {
            if across.abs() <= HALF_CELL_M {
                return 4;
            }
            let reach = leaf.leaf_length_m.min(half_width).max(HALF_CELL_M);
            if across.abs() > reach {
                return 0;
            }
            let spacing = (leaf.leaf_width_m * 3.0).max(0.018);
            let phase = if across < 0.0 { 0.0 } else { 0.5 };
            let row = (along + half_length - FEATHER_SLOPE * across.abs()) / spacing - phase;
            let anchor = (row.round() + phase) * spacing - half_length;
            // Every retained feather starts on the rib. A band from a row
            // rooted outside the envelope would leave a disconnected fragment.
            if anchor < -half_length || anchor > half_length {
                return 0;
            }
            let clipped_reach = reach.min((half_length - anchor) / FEATHER_SLOPE);
            let distance = (row - row.round()).abs() * spacing;
            let half_needle = (0.5 * leaf.leaf_width_m).max(HALF_CELL_M);
            if across.abs() <= clipped_reach && distance <= half_needle {
                4
            } else {
                0
            }
        }
    }
}

fn spray_axes_touch(leaf: &Foliage, axis: Vec3, side: Vec3, cell: Cell) -> bool {
    let half_length = (0.5 * leaf.length_m).max(HALF_CELL_M);
    let half_width = (0.5 * leaf.width_m).max(HALF_CELL_M);
    let reach = leaf.leaf_length_m.min(half_width).max(HALF_CELL_M);
    let spacing = (leaf.leaf_width_m * 3.0).max(0.018);
    let base = leaf.centre - axis * half_length;
    let tip = leaf.centre + axis * half_length;
    if segment_touches(cell, base, tip) {
        return true;
    }
    let last = (2.0 * half_length / spacing).ceil() as i32;
    let centre = (cell.lo + cell.hi) * 0.5 - leaf.centre.as_dvec3();
    let half_cell = (cell.hi - cell.lo) * 0.5;
    for (sign, phase) in [(-1.0, 0.0), (1.0, 0.5)] {
        // A feather's rib anchor is along - slope*abs(across). Project the
        // cell onto that direction to consider only nearby row indices. One
        // extra row on either side covers frame and endpoint f32 rounding.
        let projection = axis.as_dvec3() - side.as_dvec3() * f64::from(FEATHER_SLOPE * sign);
        let middle = centre.dot(projection);
        let extent = half_cell.dot(projection.abs());
        let lower = (((middle - extent + f64::from(half_length)) / f64::from(spacing)
            - f64::from(phase))
        .floor()
            - 1.0)
            .clamp(0.0, f64::from(last + 1)) as i32;
        let upper = (((middle + extent + f64::from(half_length)) / f64::from(spacing)
            - f64::from(phase))
        .ceil()
            + 1.0)
            .clamp(-1.0, f64::from(last)) as i32;
        for row in lower..=upper {
            let anchor = (row as f32 + phase) * spacing - half_length;
            if anchor < -half_length || anchor > half_length {
                continue;
            }
            let across = reach.min((half_length - anchor) / FEATHER_SLOPE);
            let a = leaf.centre + axis * anchor;
            let b = leaf.centre + axis * (anchor + FEATHER_SLOPE * across) + side * (sign * across);
            if segment_touches(cell, a, b) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "foliage_coverage_tests.rs"]
mod tests;
