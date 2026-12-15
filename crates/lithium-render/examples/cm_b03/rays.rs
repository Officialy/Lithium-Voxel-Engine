//! Ground-walk views of the B03 tree from exact lenses: several eye
//! positions, a rapid turn through Pythagorean yaws at each, and level
//! and raised pitches, as window-local Q12 segments.

use super::Result;
use super::cm_walk::Q;
use glam::UVec2;
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_tree::ExportWindow;
use lithium_render::cm_camera::RationalLens;

pub(super) const SIZE: UVec2 = UVec2::new(33, 19);
/// A 90° horizontal field of view.
const TAN_HALF_FOV: [u32; 2] = [1, 1];
pub(super) const RANGE_CM: i64 = 300;

/// Eye positions relative to the tree base in Q12 ticks. Fractional
/// offsets keep starts off the cell lattice.
pub(super) const EYES: [[i64; 3]; 4] = [
    [200 * Q + 1234, 160 * Q, 50 * Q + 77],
    [-150 * Q - 2048, 160 * Q + 4095, 180 * Q],
    [60 * Q, 160 * Q + 1, -210 * Q + 3000],
    [-205 * Q, 100 * Q + 2222, -40 * Q - 911],
];
/// A rapid turn: yaw triples `[sin, cos, hyp]` in visiting order.
pub(super) const YAWS: [[i32; 3]; 6] = [
    [3, 4, 5],
    [12, -5, 13],
    [-8, -15, 17],
    [-24, 7, 25],
    [21, 20, 29],
    [-4, -3, 5],
];
/// Lowered, level, raised and steep pitches.
pub(super) const PITCHES: [[i32; 3]; 4] = [[-3, 4, 5], [0, 1, 1], [8, 15, 17], [3, 4, 5]];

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

/// Every view's pixel-centre segments, eye by eye, yaw by yaw, pitch by
/// pitch, with the tree base at window-local `base` centimetres.
pub(super) fn views(base: [i64; 3]) -> Result<Vec<Segment>> {
    let eyes = EYES.map(|eye| std::array::from_fn(|i| base[i] * Q + eye[i]));
    grid(&eyes, &PITCHES, RANGE_CM)
}

/// Forest eyes in window-local ticks, on tree-grid boundaries near the
/// footprint centre and 100–160 cm above the ground, off the lattice.
pub(super) const FOREST_EYES: [[i64; 3]; 4] = [
    [3328 * Q + 517, 1184 * Q, 3328 * Q + 2900],
    [2928 * Q, 1184 * Q + 1999, 3528 * Q - 41],
    [3528 * Q + 3, 1124 * Q + 4000, 3328 * Q],
    [3728 * Q - 1500, 1162 * Q, 3128 * Q + 1],
];
/// Lowered, level and raised forest pitches.
pub(super) const FOREST_PITCHES: [[i32; 3]; 3] = [[-3, 4, 5], [0, 1, 1], [8, 15, 17]];
pub(super) const FOREST_RANGE_CM: i64 = 1000;

/// All `YAWS` × `pitches` views at each eye, `range_cm` long.
pub(super) fn grid(eyes: &[[i64; 3]], pitches: &[[i32; 3]], range_cm: i64) -> Result<Vec<Segment>> {
    let count = eyes.len() * YAWS.len() * pitches.len() * (SIZE.x * SIZE.y) as usize;
    let mut segments = Vec::with_capacity(count);
    for &start in eyes {
        for yaw in YAWS {
            for &pitch in pitches {
                let lens = RationalLens::from_triples(yaw, pitch, TAN_HALF_FOV)?;
                for y in 0..SIZE.y {
                    for x in 0..SIZE.x {
                        let dir = lens.pixel_dir(UVec2::new(x, y), SIZE);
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

/// Lattice-aligned diagonals that enter the trunk exactly through an edge
/// (two tied faces) and a top corner (three tied faces), each also moved
/// one tick to either side of the tie, relative to the tree base.
pub(super) fn seams(base: [i64; 3]) -> [Segment; 6] {
    let q = Q as i32;
    let at = |p: [i64; 3]| std::array::from_fn(|i| (base[i] + p[i]) * Q);
    let edge = at([106, 150, 106]);
    let corner = at([106, 400, 106]);
    let nudge = |mut s: [i64; 3], dx: i64| {
        s[0] += dx;
        s
    };
    [
        Segment {
            start: edge,
            delta: [-200 * q, 0, -200 * q],
        },
        Segment {
            start: nudge(edge, 1),
            delta: [-200 * q, 0, -200 * q],
        },
        Segment {
            start: nudge(edge, -1),
            delta: [-200 * q, 0, -200 * q],
        },
        Segment {
            start: corner,
            delta: [-200 * q, -200 * q, -200 * q],
        },
        Segment {
            start: nudge(corner, 1),
            delta: [-200 * q, -200 * q, -200 * q],
        },
        Segment {
            start: nudge(corner, -1),
            delta: [-200 * q, -200 * q, -200 * q],
        },
    ]
}
