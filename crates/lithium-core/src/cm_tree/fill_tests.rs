//! Differential checks for mixed edits and hierarchical fills. The oracle
//! stores individual cells and has no knowledge of tree levels or codecs.

use super::*;

struct DenseWorld {
    origin: [i64; 3],
    extent: [usize; 3],
    cells: Vec<u8>,
}

impl DenseWorld {
    fn new(origin: [i64; 3], extent: [usize; 3]) -> Self {
        Self {
            origin,
            extent,
            cells: vec![0; extent.into_iter().product()],
        }
    }

    fn point(&self, index: usize) -> WorldVoxel {
        let [nx, ny, _] = self.extent;
        WorldVoxel::new([
            self.origin[0] + (index % nx) as i64,
            self.origin[1] + ((index / nx) % ny) as i64,
            self.origin[2] + (index / (nx * ny)) as i64,
        ])
        .unwrap()
    }

    fn bounds(&self) -> CellBox {
        CellBox::new(
            self.origin,
            std::array::from_fn(|axis| self.origin[axis] + self.extent[axis] as i64),
        )
        .unwrap()
    }

    fn fill(&mut self, bounds: CellBox, material: u8) {
        for index in 0..self.cells.len() {
            let p = self.point(index).cm();
            if (0..3).all(|axis| bounds.min[axis] <= p[axis] && p[axis] < bounds.max[axis]) {
                self.cells[index] = material;
            }
        }
    }

    fn count(&self, bounds: CellBox) -> u128 {
        self.cells
            .iter()
            .enumerate()
            .filter(|&(index, &material)| {
                let p = self.point(index).cm();
                material != 0
                    && (0..3).all(|axis| bounds.min[axis] <= p[axis] && p[axis] < bounds.max[axis])
            })
            .count() as u128
    }

    fn verify(&self, snapshot: &TreeSnapshot) {
        for (index, &material) in self.cells.iter().enumerate() {
            assert_eq!(
                snapshot.voxel(self.point(index)),
                Query::Ready(material),
                "cell {:?}, revision {}",
                self.point(index).cm(),
                snapshot.revision(),
            );
        }
        assert_eq!(
            snapshot.present_count(self.bounds(), 100_000),
            Query::Ready(self.count(self.bounds())),
        );
    }
}

fn materialized(reference: &DenseWorld) -> TreeWorld {
    let mut world = TreeWorld::new(
        RegistryKey([19; 32]),
        TreeLimits {
            leaf_bytes: 8 << 20,
            leaf_entries: 65_536,
            branches: 65_536,
            regions: 32,
            edits: 256,
        },
    );
    let first = reference.point(0).split().0.components();
    let last = reference
        .point(reference.cells.len() - 1)
        .split()
        .0
        .components();
    for z in first[2]..=last[2] {
        for y in first[1]..=last[1] {
            for x in first[0]..=last[0] {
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
    world
}

fn random(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

fn random_box(reference: &DenseWorld, state: &mut u32) -> CellBox {
    let mut min = reference.origin;
    let mut max = reference.origin;
    for axis in 0..3 {
        let start = random(state) as usize % reference.extent[axis];
        let length = 1 + random(state) as usize % (reference.extent[axis] - start);
        min[axis] += start as i64;
        max[axis] += (start + length) as i64;
    }
    CellBox::new(min, max).unwrap()
}

#[test]
fn mixed_fills_edits_and_snapshots_match_dense_across_seams() {
    // Separate fixtures cross the signed region seam, a 128 cm internal
    // plane, and the positive 512 cm region seam with unaligned leaf edges.
    for origin in [[-9, -10, -11], [119, 121, 123], [503, 505, 507]] {
        let mut reference = DenseWorld::new(origin, [24, 20, 18]);
        let mut world = materialized(&reference);
        let mut state = 0x54d3_8a71;
        let mut historical = Vec::new();
        for round in 0..72 {
            let before = reference.cells.clone();
            let revision = world.snapshot().revision();
            let result = if round % 12 == 0 {
                // Re-applying a cell's material is a logical no-op even
                // when surrounding cells have mixed representations.
                let index = random(&mut state) as usize % reference.cells.len();
                let p = reference.point(index).cm();
                let bounds = CellBox::new(p, p.map(|value| value + 1)).unwrap();
                world.fill_box(revision, bounds, reference.cells[index], 100_000)
            } else if round % 3 == 0 {
                let mut edits = Vec::new();
                for _ in 0..24 {
                    let index = random(&mut state) as usize % reference.cells.len();
                    let material = random(&mut state) as u8;
                    let point = reference.point(index);
                    // The last value, including air, determines the edit.
                    edits.push((point, material.wrapping_add(1)));
                    edits.push((point, material));
                    reference.cells[index] = material;
                }
                world.edit(revision, &edits)
            } else {
                let bounds = if round % 17 == 0 {
                    reference.bounds()
                } else {
                    random_box(&reference, &mut state)
                };
                let material = if round % 5 == 0 {
                    0
                } else {
                    random(&mut state) as u8
                };
                reference.fill(bounds, material);
                world.fill_box(revision, bounds, material, 100_000)
            };
            assert_eq!(result, Ok(revision + u64::from(before != reference.cells)));
            let snapshot = world.snapshot();
            reference.verify(&snapshot);
            for _ in 0..3 {
                let bounds = random_box(&reference, &mut state);
                assert_eq!(
                    snapshot.present_count(bounds, 100_000),
                    Query::Ready(reference.count(bounds)),
                );
            }
            if round % 12 == 0 {
                historical.push((snapshot, reference.cells.clone()));
            }
        }
        for (snapshot, cells) in historical {
            DenseWorld {
                origin,
                extent: reference.extent,
                cells,
            }
            .verify(&snapshot);
        }
    }
}

#[test]
fn every_incomplete_fill_budget_preserves_geometry_and_live_charges() {
    let mut reference = DenseWorld::new([-5, -5, -3], [12, 10, 8]);
    let mut world = materialized(&reference);
    let edits: Vec<_> = [0, 19, 63, 511, 617, 959]
        .into_iter()
        .enumerate()
        .map(|(number, index)| {
            let material = (number + 1) as u8;
            reference.cells[index] = material;
            (reference.point(index), material)
        })
        .collect();
    world.edit(world.snapshot().revision(), &edits).unwrap();
    let original = world.snapshot();
    let revision = original.revision();
    let branches = world.live_branches();
    let stats = world.leaf_stats();
    let bounds = CellBox::new([-4, -4, -2], [6, 5, 4]).unwrap();
    let mut failures = 0;
    let mut completed = false;
    for work in 0..512 {
        match world.fill_box(revision, bounds, 211, work) {
            Err(TreeError::WorkBudget) => {
                failures += 1;
                assert_eq!(world.snapshot().revision(), revision);
                reference.verify(&world.snapshot());
                assert_eq!(world.live_branches(), branches);
                let after = world.leaf_stats();
                assert_eq!(after.charged_payload, stats.charged_payload);
                assert_eq!(after.live_entries, stats.live_entries);
                assert_eq!(after.serialized_payload, stats.serialized_payload);
            }
            Ok(next) => {
                assert_eq!(next, revision + 1);
                // Retained readers still see the complete pre-fill world.
                reference.verify(&original);
                reference.fill(bounds, 211);
                reference.verify(&world.snapshot());
                completed = true;
                break;
            }
            other => panic!("unexpected fill result with work {work}: {other:?}"),
        }
    }
    assert!(completed, "the fixture must fit within 512 node visits");
    assert!(
        failures > 8,
        "exercise failures after partial path construction"
    );
}
