//! Ground-walk views of the B03 tree from exact lenses: several eye
//! positions, a rapid turn through Pythagorean yaws at each, and level
//! and raised pitches, as window-local Q12 segments.

use super::Result;
use super::cm_segment::{self, Segment, Views};
use super::cm_walk::Q;
use glam::UVec2;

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
    let views = Views {
        yaws: &YAWS,
        pitches,
        size: SIZE,
        tan_half_fov: TAN_HALF_FOV,
    };
    cm_segment::grid(eyes, &views, range_cm)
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
