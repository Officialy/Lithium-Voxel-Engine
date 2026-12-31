use super::*;
use crate::centimetres::RegionKey;
use crate::cm_store::RegistryKey;
use crate::cm_tree::{CellBox, TreeLimits, TreeWorld};

fn world() -> TreeWorld {
    TreeWorld::new(
        RegistryKey([0; 32]),
        TreeLimits {
            leaf_bytes: 1 << 20,
            leaf_entries: 4096,
            branches: 4096,
            regions: 64,
            edits: 4096,
        },
    )
}

fn voxel(cell: [i64; 3]) -> WorldVoxel {
    WorldVoxel::new(cell).unwrap()
}
fn region(world: &mut TreeWorld, key: [i64; 3], material: u8) {
    world
        .fill_region(
            world.snapshot().revision(),
            RegionKey::new(key).unwrap(),
            material,
        )
        .unwrap();
}
fn edit(world: &mut TreeWorld, cell: [i64; 3], material: u8) {
    world
        .edit(world.snapshot().revision(), &[(voxel(cell), material)])
        .unwrap();
}
fn ray(cell: [i64; 3], fraction: [f64; 3], displacement: [f64; 3]) -> ExactRay {
    ExactRay::segment(RayOrigin::new(voxel(cell), fraction).unwrap(), displacement).unwrap()
}
fn hit(snapshot: &TreeSnapshot, ray: &ExactRay) -> RayHit {
    match snapshot.raycast(ray, 10_000) {
        Query::Ready(Some(hit)) => hit,
        result => panic!("expected hit, got {result:?}"),
    }
}

#[test]
fn validates_segment_and_fraction_contracts() {
    for fraction in [f64::NAN, f64::INFINITY, -0.1, 1.0] {
        assert_eq!(
            RayOrigin::new(WorldVoxel::ZERO, [fraction, 0.0, 0.0]),
            Err(RayError::Fraction)
        );
    }
    let origin = RayOrigin::new(WorldVoxel::ZERO, [0.0; 3]).unwrap();
    assert_eq!(
        ExactRay::segment(origin, [0.0, -0.0, 0.0]).unwrap_err(),
        RayError::ZeroLength
    );
    assert_eq!(
        ExactRay::segment(origin, [f64::NAN, 1.0, 0.0]).unwrap_err(),
        RayError::NonFinite
    );
    assert_eq!(
        ExactRay::segment(origin, [f64::INFINITY, 1.0, 0.0]).unwrap_err(),
        RayError::NonFinite
    );
    assert_eq!(
        ExactRay::segment(origin, [(2 * WORLD_LIMIT_CM + 2) as f64, 0.0, 0.0]).unwrap_err(),
        RayError::TooLong
    );
    assert!(ExactRay::segment(origin, [f64::from_bits(1), 0.0, 0.0]).is_ok());
}

#[test]
fn axis_hit_distance_inside_and_exclusive_endpoint() {
    let mut world = world();
    region(&mut world, [0; 3], 0);
    edit(&mut world, [3, 0, 0], 7);
    let snapshot = world.snapshot();
    let result = hit(&snapshot, &ray([0; 3], [0.5; 3], [10.0, 0.0, 0.0]));
    assert_eq!(result.cell.cm(), [3, 0, 0]);
    assert_eq!(result.material, 7);
    assert!((result.t_m - 0.025).abs() < 1e-16);
    assert_eq!(result.faces.unwrap().normals(), [-1, 0, 0]);
    assert_eq!(result.revision, snapshot.revision());
    let inside = hit(&snapshot, &ray([3, 0, 0], [0.5; 3], [0.25, 0.0, 0.0]));
    assert_eq!(inside.t_m, 0.0);
    assert_eq!(inside.faces, None);
    let endpoint = ray([0; 3], [0.5; 3], [2.5, 0.0, 0.0]);
    assert_eq!(snapshot.raycast(&endpoint, 100), Query::Ready(None));
    let beyond = ray(
        [0; 3],
        [0.5; 3],
        [f64::from_bits(2.5_f64.to_bits() + 1), 0.0, 0.0],
    );
    assert_eq!(hit(&snapshot, &beyond).cell.cm(), [3, 0, 0]);
}

#[test]
fn negative_boundary_and_parallel_half_open_ownership() {
    let mut world = world();
    region(&mut world, [-1, 0, 0], 8);
    region(&mut world, [0; 3], 0);
    edit(&mut world, [0, 2, 0], 4);
    let negative = hit(
        &world.snapshot(),
        &ray([0; 3], [0.0, 0.5, 0.5], [-4.0, 0.0, 0.0]),
    );
    assert_eq!(negative.cell.cm(), [-1, 0, 0]);
    assert_eq!(negative.faces, None);
    let parallel = hit(
        &world.snapshot(),
        &ray([0; 3], [0.0, 0.5, 0.5], [-0.0, 4.0, 0.0]),
    );
    assert_eq!(parallel.cell.cm(), [0, 2, 0]);
    assert_eq!(parallel.faces.unwrap().normals(), [0, -1, 0]);
}

#[test]
fn exact_ties_skip_tangent_cells_and_report_all_faces() {
    let mut world = world();
    region(&mut world, [0; 3], 0);
    edit(&mut world, [1, 0, 0], 1);
    edit(&mut world, [0, 1, 0], 2);
    edit(&mut world, [2, 2, 0], 3);
    let diagonal = hit(&world.snapshot(), &ray([0; 3], [0.5; 3], [4.0, 4.0, 0.0]));
    assert_eq!(diagonal.cell.cm(), [2, 2, 0]);
    assert_eq!(diagonal.faces.unwrap().normals(), [-1, -1, 0]);
    edit(&mut world, [2, 2, 2], 4);
    let corner = hit(&world.snapshot(), &ray([0; 3], [0.5; 3], [4.0; 3]));
    assert_eq!(corner.cell.cm(), [2; 3]);
    assert_eq!(corner.faces.unwrap().normals(), [-1; 3]);
}

#[test]
fn near_ties_and_subnormal_offsets_are_not_merged() {
    let mut world = world();
    region(&mut world, [0; 3], 0);
    edit(&mut world, [0, 1, 0], 6);
    let slightly_faster = f64::from_bits(2.0_f64.to_bits() + 1);
    let result = hit(
        &world.snapshot(),
        &ray([0; 3], [0.5; 3], [2.0, slightly_faster, 0.0]),
    );
    assert_eq!(result.cell.cm(), [0, 1, 0]);
    assert_eq!(result.faces.unwrap().normals(), [0, -1, 0]);
    // 1-tiny rounds to 1 in binary64. Exact plane ordering must still
    // visit the extremely short [0,1,0] interval before the X crossing.
    let tiny = f64::from_bits(1);
    let result = hit(
        &world.snapshot(),
        &ray([0; 3], [0.0, tiny, 0.5], [2.0, 2.0, 0.0]),
    );
    assert_eq!(result.cell.cm(), [0, 1, 0]);
    assert_eq!(result.faces.unwrap().normals(), [0, -1, 0]);
    region(&mut world, [-1, 0, 0], 5);
    let tiny_segment = hit(
        &world.snapshot(),
        &ray([0; 3], [tiny, 0.5, 0.5], [-tiny * 2.0, 0.0, 0.0]),
    );
    assert_eq!(tiny_segment.cell.cm(), [-1, 0, 0]);
    assert_eq!(tiny_segment.faces.unwrap().normals(), [1, 0, 0]);
}

#[test]
fn unknown_blocks_farther_hits_but_tangent_regions_are_skipped() {
    let mut world = world();
    region(&mut world, [0; 3], 0);
    region(&mut world, [2, 0, 0], 7);
    let segment = ray([0; 3], [0.5; 3], [1400.0, 0.0, 0.0]);
    assert_eq!(
        world.snapshot().raycast(&segment, 100),
        Query::Pending(RegionKey::new([1, 0, 0]).unwrap())
    );
    region(&mut world, [1, 1, 0], 9);
    let diagonal = hit(
        &world.snapshot(),
        &ray([510, 510, 0], [0.5; 3], [10.0, 10.0, 0.0]),
    );
    assert_eq!(diagonal.cell.cm(), [512, 512, 0]);
    assert_eq!(diagonal.faces.unwrap().normals(), [-1, -1, 0]);
}

#[test]
fn long_air_skips_hit_one_centimetre_wall_with_bounded_work() {
    let mut world = world();
    for x in 0..6 {
        region(&mut world, [x, 0, 0], 0);
    }
    let bounds = CellBox::new([2563, 0, 0], [2564, 512, 512]).unwrap();
    world
        .fill_box(world.snapshot().revision(), bounds, 11, 100_000)
        .unwrap();
    let segment = ray([0; 3], [0.5; 3], [3000.0, 0.0, 0.0]);
    assert_eq!(world.snapshot().raycast(&segment, 0), Query::BudgetExceeded);
    assert_eq!(world.snapshot().raycast(&segment, 5), Query::BudgetExceeded);
    let Query::Ready(Some(result)) = world.snapshot().raycast(&segment, 32) else {
        panic!("hierarchical work bound");
    };
    assert_eq!(result.cell.cm(), [2563, 0, 0]);
    assert!((result.t_m - 25.625).abs() < 1e-13);
}

#[test]
fn translated_far_origins_preserve_fractional_hits() {
    for offset in [
        -WORLD_LIMIT_CM + 1024,
        -513,
        -512,
        -1,
        0,
        511,
        512,
        WORLD_LIMIT_CM - 1024,
    ] {
        let mut world = world();
        for x in [offset, offset + 10] {
            let (key, _) = voxel([x, 0, 0]).split();
            world
                .fill_region(world.snapshot().revision(), key, 0)
                .unwrap();
        }
        edit(&mut world, [offset + 3, 0, 0], 7);
        let result = hit(
            &world.snapshot(),
            &ray([offset, 0, 0], [0.25, 0.5, 0.5], [10.0, 0.0, 0.0]),
        );
        assert_eq!(result.cell.cm(), [offset + 3, 0, 0]);
        assert!((result.t_m - 0.0275).abs() < 1e-16);
    }
}

#[test]
fn domain_edges_clip_inaccessible_parts_of_regions() {
    for edge in [-WORLD_LIMIT_CM, WORLD_LIMIT_CM] {
        let mut world = world();
        let (key, _) = voxel([edge, 0, 0]).split();
        world.fill_region(0, key, 0).unwrap();
        let direction = if edge < 0 { -10.0 } else { 10.0 };
        assert_eq!(
            world
                .snapshot()
                .raycast(&ray([edge, 0, 0], [0.5; 3], [direction, 0.0, 0.0]), 100),
            Query::Ready(None)
        );
        edit(&mut world, [edge, 0, 0], 3);
        assert_eq!(
            hit(
                &world.snapshot(),
                &ray([edge, 0, 0], [0.5; 3], [direction, 0.0, 0.0])
            )
            .cell
            .cm(),
            [edge, 0, 0]
        );
    }
    let empty = world().snapshot();
    assert_eq!(
        empty.raycast(
            &ray([-WORLD_LIMIT_CM, 0, 0], [0.0, 0.5, 0.5], [-1.0, 0.0, 0.0]),
            0
        ),
        Query::Ready(None)
    );
}

#[test]
fn snapshots_keep_their_geometry_and_hit_revision() {
    let mut world = world();
    region(&mut world, [0; 3], 0);
    edit(&mut world, [3, 0, 0], 7);
    let before = world.snapshot();
    edit(&mut world, [3, 0, 0], 0);
    edit(&mut world, [5, 0, 0], 9);
    let after = world.snapshot();
    let segment = ray([0; 3], [0.5; 3], [8.0, 0.0, 0.0]);
    assert_eq!(hit(&before, &segment).cell.cm(), [3, 0, 0]);
    assert_eq!(hit(&before, &segment).revision, before.revision());
    assert_eq!(hit(&after, &segment).cell.cm(), [5, 0, 0]);
    assert_eq!(hit(&after, &segment).revision, after.revision());
}
