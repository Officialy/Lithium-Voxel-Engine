//! Street-walk views of the B04 buildings from exact lenses, and corner
//! seams, as window-local Q12 segments.

use super::Result;
use super::city::Building;
use super::cm_segment::{self, Segment, Views};
use super::cm_walk::Q;
use glam::UVec2;

pub(super) const SIZE: UVec2 = UVec2::new(33, 19);
/// A 90° horizontal field of view.
const TAN_HALF_FOV: [u32; 2] = [1, 1];
/// A rapid turn: yaw triples `[sin, cos, hyp]` in visiting order.
const YAWS: [[i32; 3]; 6] = [
    [3, 4, 5],
    [12, -5, 13],
    [-8, -15, 17],
    [-24, 7, 25],
    [21, 20, 29],
    [-4, -3, 5],
];
/// Lowered, level and raised pitches.
pub(super) const PITCHES: [[i32; 3]; 3] = [[-3, 4, 5], [0, 1, 1], [8, 15, 17]];

/// Four eyes around the single building and one inside its ground
/// storey, 124–164 cm above the ground and off the lattice, placed so
/// that every 300 cm ray stays inside the window. Floors are visible only
/// from inside: from outside, a ray steep enough to reach one through a
/// window meets the wall below the sill first.
pub(super) const ONE_EYES: [[i64; 3]; 5] = [
    [300 * Q + 517, 416 * Q, 760 * Q + 2900],
    [1220 * Q - 41, 400 * Q + 1999, 600 * Q + 3],
    [760 * Q + 3, 420 * Q + 4000, 300 * Q],
    [650 * Q - 1500, 380 * Q, 1220 * Q + 1],
    [768 * Q + 1111, 416 * Q + 333, 764 * Q + 2222],
];
pub(super) const ONE_RANGE_CM: i64 = 300;

/// Eyes in the city's streets, 120–170 cm above the ground: two in the
/// street between the second and third columns of blocks and two in the
/// street between the rows.
pub(super) const CITY_EYES: [[i64; 3]; 4] = [
    [3204 * Q + 517, 672 * Q, 1600 * Q + 2900],
    [3204 * Q - 41, 632 * Q + 1999, 4800 * Q + 3],
    [1600 * Q + 3, 682 * Q + 4000, 3252 * Q],
    [4800 * Q - 1500, 662 * Q, 3252 * Q + 1],
];
/// Long enough to cross a street and see into the blocks either side,
/// short enough that lowered rays stay above the window floor.
pub(super) const CITY_RANGE_CM: i64 = 600;

/// All yaw × pitch views at each eye, `range_cm` long.
pub(super) fn grid(eyes: &[[i64; 3]], range_cm: i64) -> Result<Vec<Segment>> {
    let views = Views {
        yaws: &YAWS,
        pitches: &PITCHES,
        size: SIZE,
        tan_half_fov: TAN_HALF_FOV,
    };
    cm_segment::grid(eyes, &views, range_cm)
}

/// Lattice-aligned diagonals that enter `building` exactly through its
/// minimum vertical corner edge (two tied faces) and its maximum top
/// corner (three tied faces), each also moved one tick to either side of
/// the tie. Both corners are brick or mortar.
pub(super) fn seams(building: &Building) -> [Segment; 6] {
    let q = Q as i32;
    let [lo, hi] = building.bounds();
    let edge = [lo[0] - 100, lo[1] + 400, lo[2] - 100].map(|v| v * Q);
    let corner = [hi[0] + 100, hi[1] + 100, hi[2] + 100].map(|v| v * Q);
    let nudge = |mut s: [i64; 3], dx: i64| {
        s[0] += dx;
        s
    };
    let along = |start, delta| Segment { start, delta };
    let flat = [200 * q, 0, 200 * q];
    let down = [-200 * q; 3];
    [
        along(edge, flat),
        along(nudge(edge, 1), flat),
        along(nudge(edge, -1), flat),
        along(corner, down),
        along(nudge(corner, 1), down),
        along(nudge(corner, -1), down),
    ]
}

#[test]
fn corner_seams_preserve_the_entry_cell_but_change_the_tied_faces() {
    for scene in [super::city::one(), super::city::city()] {
        let building = &scene.buildings[0];
        let [lo, hi] = building.bounds();
        let edge = [lo[0], lo[1] + 400, lo[2]];
        let corner = hi.map(|v| v - 1);
        let expected = [
            (edge, [-1, 0, -1]),
            (edge, [0, 0, -1]),
            (edge, [-1, 0, 0]),
            (corner, [1, 1, 1]),
            (corner, [1, 0, 0]),
            (corner, [0, 1, 1]),
        ];
        for (segment, entry) in seams(building).into_iter().zip(expected) {
            let hit = super::oracle::reference(segment, &|p| scene.material(p)).unwrap();
            assert_eq!((hit.cell, hit.normals), entry, "{segment:?}");
        }
    }
}
