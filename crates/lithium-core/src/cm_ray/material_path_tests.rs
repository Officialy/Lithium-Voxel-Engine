use super::*;
use crate::cm_ray::RayOrigin;
use crate::cm_scale::WORLD_LIMIT_CM;
use crate::cm_tree::{CellBox, TreeLimits, TreeWorld};

fn world() -> TreeWorld {
    TreeWorld::new(
        RegistryKey([7; 32]),
        TreeLimits {
            leaf_bytes: 1 << 20,
            leaf_entries: 4096,
            branches: 4096,
            regions: 64,
            edits: 4096,
        },
    )
}

fn fill(world: &mut TreeWorld, key: [i64; 3], material: u8) {
    world
        .fill_region(
            world.snapshot().revision(),
            RegionKey::new(key).unwrap(),
            material,
        )
        .unwrap();
}

fn ray(cell: [i64; 3], fraction: [f64; 3], displacement: [f64; 3]) -> ExactRay {
    ExactRay::segment(
        RayOrigin::new(WorldVoxel::new(cell).unwrap(), fraction).unwrap(),
        displacement,
    )
    .unwrap()
}

fn complete(snapshot: &TreeSnapshot, ray: &ExactRay) -> MaterialPath {
    match snapshot.material_path(ray, 10_000) {
        Ok(path) => path,
        result => panic!("expected complete path, got {result:?}"),
    }
}

#[test]
fn uniform_regions_skip_centimetres_and_pin_metadata() {
    let mut world = world();
    fill(&mut world, [0; 3], 4);
    fill(&mut world, [1, 0, 0], 0);
    let snapshot = world.snapshot();
    let path = complete(&snapshot, &ray([0; 3], [0.0, 0.5, 0.5], [1024.0, 0.0, 0.0]));
    assert_eq!(path.lengths_m()[4], 5.12);
    assert_eq!(path.lengths_m()[0], 5.12);
    assert_eq!(path.distance_m, 10.24);
    assert_eq!((path.tree_probes, path.intervals), (2, 2));
    assert_eq!(path.revision, snapshot.revision());
    assert_eq!(path.registry, snapshot.registry());
}

#[test]
fn thickness_and_negative_boundary_are_half_open() {
    let mut world = world();
    fill(&mut world, [-1, 0, 0], 0);
    fill(&mut world, [0; 3], 0);
    world
        .fill_box(
            world.snapshot().revision(),
            CellBox::new([-5, 0, 0], [5, 1, 1]).unwrap(),
            9,
            10_000,
        )
        .unwrap();
    let snapshot = world.snapshot();
    let path = complete(
        &snapshot,
        &ray([6, 0, 0], [0.0, 0.5, 0.5], [-12.0, 0.0, 0.0]),
    );
    assert!((path.lengths_m()[9] - 0.1).abs() < 1e-15);
    assert!((path.lengths_m()[0] - 0.02).abs() < 1e-15);
    let endpoint = complete(&snapshot, &ray([5, 0, 0], [0.0, 0.5, 0.5], [1.0, 0.0, 0.0]));
    assert_eq!(endpoint.lengths_m()[9], 0.0);
    assert_eq!(endpoint.lengths_m()[0], 0.01);
}

#[test]
fn unknown_after_a_known_barrier_is_not_a_complete_transmission() {
    let mut world = world();
    fill(&mut world, [0; 3], 5);
    let snapshot = world.snapshot();
    let query = ray([0; 3], [0.5; 3], [600.0, 0.0, 0.0]);
    assert_eq!(
        snapshot.material_path(&query, 10),
        Err(MaterialPathUnavailable::Pending(
            RegionKey::new([1, 0, 0]).unwrap()
        ))
    );
    assert_eq!(
        snapshot.material_path(&query, 1),
        Err(MaterialPathUnavailable::BudgetExceeded)
    );
    assert_eq!(
        snapshot.material_path(&query, 0),
        Err(MaterialPathUnavailable::BudgetExceeded)
    );
}

#[test]
fn outside_domain_is_explicit_even_after_known_material() {
    let mut world = world();
    let point = WorldVoxel::new([WORLD_LIMIT_CM, 0, 0]).unwrap();
    fill(&mut world, point.split().0.components(), 2);
    assert_eq!(
        world
            .snapshot()
            .material_path(&ray(point.cm(), [0.5; 3], [2.0, 0.0, 0.0]), 10),
        Err(MaterialPathUnavailable::OutsideWorld)
    );
}

#[test]
fn diagonal_and_random_paths_match_independent_cell_slab_integrals() {
    let mut world = world();
    fill(&mut world, [0; 3], 0);
    let edits: Vec<_> = (0..512)
        .map(|index| {
            let point = [index % 8, (index / 8) % 8, index / 64];
            (
                WorldVoxel::new(point).unwrap(),
                ((index * 17 + index / 7) % 4) as u8,
            )
        })
        .collect();
    world.edit(world.snapshot().revision(), &edits).unwrap();
    let snapshot = world.snapshot();
    let mut state = 0x718e_a3d9_u32;
    for number in 0..100 {
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            0.25 + f64::from((state >> 20) % 30) * 0.25
        };
        let origin = if number == 0 {
            [0.5; 3]
        } else {
            [next(), next(), next()]
        };
        let end = if number == 0 {
            [7.5; 3]
        } else {
            [next(), next(), next()]
        };
        let delta: [f64; 3] = std::array::from_fn(|axis| end[axis] - origin[axis]);
        if delta == [0.0; 3] {
            continue;
        }
        let query = ray(
            origin.map(|v| v.floor() as i64),
            origin.map(|v| v.fract()),
            delta,
        );
        let actual = complete(&snapshot, &query);
        let mut expected = [0.0; 256];
        let length_m = delta[0].hypot(delta[1]).hypot(delta[2]) / 100.0;
        for &(cell, material) in &edits {
            let mut low: f64 = 0.0;
            let mut high: f64 = 1.0;
            for axis in 0..3 {
                let min = cell.cm()[axis] as f64;
                if delta[axis] == 0.0 {
                    if origin[axis] < min || origin[axis] >= min + 1.0 {
                        high = -1.0;
                    }
                } else {
                    let first = (min - origin[axis]) / delta[axis];
                    let last = (min + 1.0 - origin[axis]) / delta[axis];
                    low = low.max(first.min(last));
                    high = high.min(first.max(last));
                }
            }
            expected[usize::from(material)] += (high - low).max(0.0) * length_m;
        }
        for (actual, expected) in actual.lengths_m().iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 2e-15,
                "ray {number}: {actual} != {expected}"
            );
        }
    }
}
