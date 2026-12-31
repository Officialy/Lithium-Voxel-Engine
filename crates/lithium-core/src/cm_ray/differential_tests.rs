//! An independent dense oracle for integer-displacement, quarter-cell rays.
//!
//! Its event ordering uses small integer fractions and i128 cross-products;
//! it does not call the production traversal or its dyadic arithmetic.

use super::{ExactRay, RayOrigin};
use crate::centimetres::{RegionKey, WorldVoxel};
use crate::cm_store::RegistryKey;
use crate::cm_tree::{Query, TreeLimits, TreeSnapshot, TreeWorld};
use std::cmp::Ordering;

const EDGE: usize = 64;
const MIN: i64 = -32;
const MAX: i64 = MIN + EDGE as i64;

#[derive(Clone, Copy, Debug)]
struct Rational {
    numerator: i64,
    denominator: i64,
}

impl Rational {
    fn compare(self, other: Self) -> Ordering {
        (i128::from(self.numerator) * i128::from(other.denominator))
            .cmp(&(i128::from(other.numerator) * i128::from(self.denominator)))
    }

    fn before_endpoint(self) -> bool {
        self.numerator < self.denominator
    }
}

#[derive(Clone, Copy, Debug)]
struct IntegerRay {
    cell: [i64; 3],
    quarter: [i64; 3],
    displacement: [i64; 3],
}

impl IntegerRay {
    fn production(self) -> ExactRay {
        let origin = RayOrigin::new(
            WorldVoxel::new(self.cell).unwrap(),
            self.quarter.map(|quarter| quarter as f64 / 4.0),
        )
        .unwrap();
        ExactRay::segment(origin, self.displacement.map(|value| value as f64)).unwrap()
    }
}

#[derive(Debug)]
struct OracleHit {
    cell: [i64; 3],
    material: u8,
    parameter: Rational,
    faces: Option<[i8; 3]>,
}

struct DenseScene {
    cells: Vec<u8>,
    snapshot: TreeSnapshot,
}

impl DenseScene {
    fn seeded() -> Self {
        let mut cells = vec![0; EDGE * EDGE * EDGE];
        let mut random = 0x7ef4_139a_21c8_b560_u64;
        let mut edits = Vec::new();
        for z in MIN..MAX {
            for y in MIN..MAX {
                for x in MIN..MAX {
                    let sample = next_random(&mut random);
                    let material = if x == -17 && (-14..14).contains(&y) && (-12..12).contains(&z) {
                        37
                    } else if y == 9 && (-7..19).contains(&x) && (-24..24).contains(&z) {
                        61
                    } else if z == 23 && x > 4 && y > -18 {
                        83
                    } else if sample & 63 == 0 {
                        1 + ((sample >> 8) % 251) as u8
                    } else {
                        0
                    };
                    let cell = [x, y, z];
                    cells[dense_index(cell).unwrap()] = material;
                    if material != 0 {
                        edits.push((WorldVoxel::new(cell).unwrap(), material));
                    }
                }
            }
        }
        let mut world = TreeWorld::new(
            RegistryKey([0x74; 32]),
            TreeLimits {
                leaf_bytes: 8 << 20,
                leaf_entries: 8192,
                branches: 8192,
                regions: 8,
                edits: EDGE * EDGE * EDGE,
            },
        );
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    world
                        .fill_region(
                            world.snapshot().revision(),
                            RegionKey::new([x, y, z]).unwrap(),
                            0,
                        )
                        .unwrap();
                }
            }
        }
        world.edit(world.snapshot().revision(), &edits).unwrap();
        Self {
            cells,
            snapshot: world.snapshot(),
        }
    }

    fn material(&self, cell: [i64; 3]) -> u8 {
        dense_index(cell).map_or(0, |index| self.cells[index])
    }

    fn trace(&self, ray: IntegerRay) -> Option<OracleHit> {
        let mut cell = ray.cell;
        for (axis, coordinate) in cell.iter_mut().enumerate() {
            if ray.quarter[axis] == 0 && ray.displacement[axis] < 0 {
                *coordinate -= 1;
            }
        }
        let mut parameter = Rational {
            numerator: 0,
            denominator: 1,
        };
        let mut faces = None;
        // Each axis can cross at most abs(displacement) + one grid plane.
        // This oracle limit is derived from its integer segment, not a
        // production work allowance or a guessed maximum traversal depth.
        let visits = ray.displacement.map(i64::abs).iter().sum::<i64>() + 4;
        for _ in 0..visits {
            let material = self.material(cell);
            if material != 0 {
                return Some(OracleHit {
                    cell,
                    material,
                    parameter,
                    faces,
                });
            }
            let events: [Option<Rational>; 3] = std::array::from_fn(|axis| {
                let delta = ray.displacement[axis];
                if delta == 0 {
                    None
                } else if delta > 0 {
                    Some(Rational {
                        numerator: 4 * (cell[axis] + 1 - ray.cell[axis]) - ray.quarter[axis],
                        denominator: 4 * delta,
                    })
                } else {
                    Some(Rational {
                        numerator: 4 * (ray.cell[axis] - cell[axis]) + ray.quarter[axis],
                        denominator: -4 * delta,
                    })
                }
            });
            let next = events
                .iter()
                .flatten()
                .copied()
                .min_by(|left, right| left.compare(*right))
                .unwrap();
            if !next.before_endpoint() {
                return None;
            }
            assert_eq!(parameter.compare(next), Ordering::Less);
            let mut normal = [0; 3];
            for axis in 0..3 {
                if events[axis].is_some_and(|event| event.compare(next) == Ordering::Equal) {
                    let step = ray.displacement[axis].signum();
                    cell[axis] += step;
                    normal[axis] = -step as i8;
                }
            }
            parameter = next;
            faces = Some(normal);
        }
        panic!("integer oracle exceeded its derived cell bound: {ray:?}");
    }

    fn compare(&self, ray: IntegerRay) -> bool {
        // Every segment used here stays in the eight known-air regions.
        // No absent tree region is silently converted to air by the oracle.
        for axis in 0..3 {
            let start_quarters = 4 * ray.cell[axis] + ray.quarter[axis];
            let end_quarters = start_quarters + 4 * ray.displacement[axis];
            assert!((-2048..2048).contains(&start_quarters));
            assert!((-2048..2048).contains(&end_quarters));
        }
        let expected = self.trace(ray);
        let observed = self.snapshot.raycast(&ray.production(), 16_384);
        match (expected, observed) {
            (None, Query::Ready(None)) => false,
            (Some(expected), Query::Ready(Some(observed))) => {
                assert_eq!(observed.cell.cm(), expected.cell, "{ray:?}");
                assert_eq!(observed.material, expected.material, "{ray:?}");
                assert_eq!(
                    observed.faces.map(|faces| faces.normals()),
                    expected.faces,
                    "{ray:?}"
                );
                assert_eq!(observed.revision, self.snapshot.revision(), "{ray:?}");
                let squared_length = ray
                    .displacement
                    .map(|value| value * value)
                    .iter()
                    .sum::<i64>();
                let expected_distance = expected.parameter.numerator as f64
                    / expected.parameter.denominator as f64
                    * (squared_length as f64).sqrt()
                    / 100.0;
                let tolerance = 64.0 * f64::EPSILON * (1.0 + expected_distance);
                assert!(
                    (observed.t_m - expected_distance).abs() <= tolerance,
                    "distance mismatch for {ray:?}: {} versus {expected_distance}",
                    observed.t_m
                );
                true
            }
            (None, Query::Ready(Some(hit))) => panic!(
                "unexpected tree hit for {ray:?}: cell {:?}, material {}",
                hit.cell.cm(),
                hit.material
            ),
            (Some(hit), Query::Ready(None)) => {
                panic!("tree missed {hit:?} for {ray:?}");
            }
            (_, Query::Pending(region)) => {
                panic!("known fixture returned pending {region:?} for {ray:?}");
            }
            (_, Query::BudgetExceeded) => {
                panic!("fixture exceeded generous work budget for {ray:?}")
            }
        }
    }
}

fn dense_index(cell: [i64; 3]) -> Option<usize> {
    cell.iter()
        .all(|coordinate| (MIN..MAX).contains(coordinate))
        .then(|| {
            let [x, y, z] = cell.map(|coordinate| (coordinate - MIN) as usize);
            x + EDGE * y + EDGE * EDGE * z
        })
}

fn next_random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn seeded_64_cubed_scene_matches_integer_rational_oracle() {
    let scene = DenseScene::seeded();
    let mut random = 0xa18f_0502_6bbd_973c_u64;
    let mut hits = 0;
    let mut misses = 0;
    for case in 0..4096 {
        let cell = std::array::from_fn(|_| (next_random(&mut random) % 96) as i64 - 48);
        let quarter = std::array::from_fn(|_| (next_random(&mut random) % 4) as i64);
        let mut displacement =
            std::array::from_fn(|_| (next_random(&mut random) % 897) as i64 - 448);
        // Include many exact parallel-axis and axis-aligned cases.
        if case % 5 == 0 {
            displacement[case % 3] = 0;
        }
        if case % 11 == 0 {
            displacement[(case + 1) % 3] = 0;
        }
        if displacement == [0; 3] {
            displacement[0] = 1;
        }
        if scene.compare(IntegerRay {
            cell,
            quarter,
            displacement,
        }) {
            hits += 1;
        } else {
            misses += 1;
        }
    }
    assert!(
        hits > 100,
        "fixture must exercise successful traversal: {hits}"
    );
    assert!(misses > 100, "fixture must exercise exact misses: {misses}");
}

#[test]
fn integer_plane_origins_and_tied_directions_match_oracle() {
    let scene = DenseScene::seeded();
    let origins = [
        [-32, -32, -32],
        [32, 32, 32],
        [-8, 0, 8],
        [8, 0, -8],
        [0, 0, 0],
        [-1, -1, -1],
        [-17, 9, 23],
        [17, -9, -23],
    ];
    for x in -3..=3 {
        for y in -3..=3 {
            for z in -3..=3 {
                let displacement = [x, y, z].map(|value| value * 32);
                if displacement == [0; 3] {
                    continue;
                }
                for cell in origins {
                    scene.compare(IntegerRay {
                        cell,
                        quarter: [0; 3],
                        displacement,
                    });
                }
            }
        }
    }
}
