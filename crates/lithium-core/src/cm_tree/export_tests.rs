use super::*;
use crate::centimetres::WorldVoxel;
use crate::cm_leaf::{DenseLeaf, LeafCodec};
use crate::cm_tree::{CellBox, Query, TreeLimits, TreeWorld};

pub(super) fn limits() -> ExportLimits {
    ExportLimits {
        roots: 64,
        branches: 16_384,
        child_refs: 65_536,
        leaves: 8192,
        leaf_bytes: 8 << 20,
    }
}

pub(super) fn world() -> TreeWorld {
    TreeWorld::new(
        RegistryKey([19; 32]),
        TreeLimits {
            leaf_bytes: 8 << 20,
            leaf_entries: 8192,
            branches: 16_384,
            regions: 64,
            edits: 20_000,
        },
    )
}

pub(super) fn window(min: [i64; 3], regions: [u32; 3]) -> ExportWindow {
    ExportWindow::new(RegionKey::new(min).unwrap(), regions).unwrap()
}

pub(super) fn fill(world: &mut TreeWorld, key: [i64; 3], material: u8) {
    world
        .fill_region(
            world.snapshot().revision(),
            RegionKey::new(key).unwrap(),
            material,
        )
        .unwrap();
}

// Interpret only the public neutral records, independently of Node::get.
pub(super) fn reference_at(export: &SnapshotExport, point: [i64; 3]) -> ExportRef {
    let anchor = export.window().anchor_cm();
    let extent = export.window().extent_cm();
    let mut local = std::array::from_fn::<_, 3, _>(|axis| point[axis] - anchor[axis]);
    assert!((0..3).all(|axis| (0..i64::from(extent[axis])).contains(&local[axis])));
    let root = local.map(|value| (value / REGION_EDGE_CM) as usize);
    let [nx, ny, _] = export.window().regions().map(|value| value as usize);
    let mut reference = export.roots()[root[0] + nx * (root[1] + ny * root[2])];
    local = local.map(|value| value % REGION_EDGE_CM);
    let mut edge = REGION_EDGE_CM;
    while let ExportRef::Branch(index) = reference {
        let branch = export.branches()[index as usize];
        edge /= 4;
        let child = local.map(|value| (value / edge) as usize);
        let child = child[0] + 4 * child[1] + 16 * child[2];
        if branch.mask & (1_u64 << child) == 0 {
            return ExportRef::Uniform(branch.default_material);
        }
        let rank = (0..child)
            .filter(|&bit| branch.mask & (1_u64 << bit) != 0)
            .count();
        let start = branch.first_child as usize;
        assert!(start + branch.mask.count_ones() as usize <= export.children().len());
        reference = export.children()[start + rank];
        local = local.map(|value| value % edge);
    }
    reference
}

pub(super) fn material(export: &SnapshotExport, point: [i64; 3]) -> Option<u8> {
    match reference_at(export, point) {
        ExportRef::Unknown => None,
        ExportRef::Uniform(material) => Some(material),
        ExportRef::Leaf(index) => {
            let [x, y, z] = point.map(|value| value.rem_euclid(8) as usize);
            export.leaves()[index as usize].get(x + 8 * y + 64 * z)
        }
        ExportRef::Branch(_) => unreachable!("reference interpreter descends every branch"),
    }
}

#[test]
fn unknown_and_known_air_roots_are_distinct_and_x_fast() {
    let mut world = world();
    let mut expected = [ExportRef::Unknown; 8];
    for (index, key, material) in [
        (0, [-1, -1, -1], 0),
        (1, [0, -1, -1], 3),
        (2, [-1, 0, -1], 4),
        (4, [-1, -1, 0], 5),
        (7, [0, 0, 0], 6),
    ] {
        fill(&mut world, key, material);
        expected[index] = ExportRef::Uniform(material);
    }
    let snapshot = world.snapshot();
    let export = snapshot
        .export(
            window([-1; 3], [2; 3]),
            ExportLimits {
                roots: 8,
                branches: 0,
                child_refs: 0,
                leaves: 0,
                leaf_bytes: 0,
            },
        )
        .unwrap();
    assert_eq!(export.roots(), expected);
    assert!(export.branches().is_empty());
    assert!(export.children().is_empty());
    assert!(export.leaves().is_empty());
    assert_eq!(material(&export, [-1; 3]), Some(0));
    assert_eq!(material(&export, [1, 1, -1]), None);
    assert_eq!(export.revision(), snapshot.revision());
    assert_eq!(export.registry(), RegistryKey([19; 32]));
}

pub(super) fn carved_world() -> TreeWorld {
    let mut world = world();
    fill(&mut world, [0; 3], 7);
    for index in [0, 31, 32, 63] {
        let min = [index & 3, (index >> 2) & 3, index >> 4].map(|value| value * 128);
        world
            .fill_box(
                world.snapshot().revision(),
                CellBox::new(min, min.map(|value| value + 128)).unwrap(),
                0,
                100_000,
            )
            .unwrap();
    }
    world
        .edit(
            world.snapshot().revision(),
            &[
                (WorldVoxel::new([128, 0, 0]).unwrap(), 3),
                (WorldVoxel::new([136, 0, 0]).unwrap(), 0),
            ],
        )
        .unwrap();
    world
}

#[test]
fn nonzero_defaults_air_carves_and_nested_child_spans_survive() {
    let world = carved_world();
    let snapshot = world.snapshot();
    let export = snapshot.export(window([0; 3], [1; 3]), limits()).unwrap();
    let ExportRef::Branch(root) = export.roots()[0] else {
        panic!("mixed root must export a branch");
    };
    let branch = export.branches()[root as usize];
    assert_eq!(branch.default_material, 7);
    assert_eq!(
        branch.mask,
        [0, 1, 31, 32, 63].map(|i| 1_u64 << i).into_iter().sum()
    );
    for index in 0..64 {
        let p = [index & 3, (index >> 2) & 3, index >> 4].map(|value| value * 128 + 64);
        let expected = if [0, 31, 32, 63].contains(&index) {
            0
        } else {
            7
        };
        assert_eq!(material(&export, p), Some(expected));
    }
    for x in 127..145 {
        let p = [x, 0, 0];
        let Query::Ready(expected) = snapshot.voxel(WorldVoxel::new(p).unwrap()) else {
            panic!("fixture is fully materialized");
        };
        assert_eq!(material(&export, p), Some(expected));
    }
    // The root's complete child list is contiguous even though child one
    // exports additional branches before later root children are copied.
    for index in [0, 31, 32, 63] {
        let rank = (0..index)
            .filter(|&i| branch.mask & (1_u64 << i) != 0)
            .count();
        assert_eq!(
            export.children()[branch.first_child as usize + rank],
            ExportRef::Uniform(0),
        );
    }
}

#[test]
fn canonical_codec_bytes_survive_and_shared_occurrences_are_copied() {
    let mut world = world();
    fill(&mut world, [0; 3], 0);
    let binary: DenseLeaf = std::array::from_fn(|index| if index % 2 == 0 { 3 } else { 7 });
    let palette2: DenseLeaf = std::array::from_fn(|index| (index % 4 + 1) as u8);
    let palette4: DenseLeaf = std::array::from_fn(|index| (index % 16 + 8) as u8);
    let raw: DenseLeaf = std::array::from_fn(|index| (index % 17) as u8);
    let mut sparse: DenseLeaf = [9; 512];
    sparse[1] = 0;
    sparse[511] = 18;
    let fixtures = [binary, palette2, palette4, raw, sparse, [23; 512], binary];
    let codecs = [
        LeafCodec::Binary,
        LeafCodec::Palette2,
        LeafCodec::Palette4,
        LeafCodec::Raw8,
        LeafCodec::Sparse,
        LeafCodec::Uniform,
        LeafCodec::Binary,
    ];
    for (slot, dense) in fixtures.iter().enumerate() {
        let edits: Vec<_> = dense
            .iter()
            .enumerate()
            .map(|(index, &material)| {
                let point = [
                    (slot * 8 + index % 8) as i64,
                    ((index / 8) % 8) as i64,
                    (index / 64) as i64,
                ];
                (WorldVoxel::new(point).unwrap(), material)
            })
            .collect();
        world.edit(world.snapshot().revision(), &edits).unwrap();
    }
    assert_eq!(world.leaf_stats().live_entries, 5);
    let export = world
        .snapshot()
        .export(window([0; 3], [1; 3]), limits())
        .unwrap();
    assert_eq!(export.leaves().len(), 6);
    for (slot, dense) in fixtures.iter().enumerate() {
        let expected = CompressedLeaf::encode(dense);
        assert_eq!(expected.codec(), codecs[slot]);
        match reference_at(&export, [(slot * 8) as i64, 0, 0]) {
            ExportRef::Leaf(index) => {
                assert_eq!(
                    export.leaves()[index as usize].as_bytes(),
                    expected.as_bytes()
                );
            }
            ExportRef::Uniform(material) => assert_eq!(expected.uniform_material(), Some(material)),
            other => panic!("unexpected fixture reference {other:?}"),
        }
        for (index, &expected) in dense.iter().enumerate() {
            assert_eq!(
                material(
                    &export,
                    [
                        (slot * 8 + index % 8) as i64,
                        ((index / 8) % 8) as i64,
                        (index / 64) as i64,
                    ],
                ),
                Some(expected),
            );
        }
    }
    assert_ne!(
        reference_at(&export, [0; 3]),
        reference_at(&export, [48, 0, 0])
    );
}

// Six leaf slots hold five distinct contents: the two binary slots share.
pub(super) fn shared_leaf_world() -> TreeWorld {
    let mut world = world();
    fill(&mut world, [0; 3], 0);
    let binary: DenseLeaf = std::array::from_fn(|index| if index % 2 == 0 { 3 } else { 7 });
    let raw: DenseLeaf = std::array::from_fn(|index| (index % 17) as u8);
    let mut sparse: DenseLeaf = [0; 512];
    sparse[5] = 4;
    let fixtures = [binary, raw, sparse, binary, raw, binary];
    for (slot, dense) in fixtures.iter().enumerate() {
        let slot = slot as i64;
        let edits: Vec<_> = dense
            .iter()
            .enumerate()
            .map(|(index, &material)| {
                let i = index as i64;
                // Two leaves along X, then up the Z axis by whole subtrees.
                let point = [slot % 2 * 8 + i % 8, i / 8 % 8, slot / 2 * 128 + i / 64];
                (WorldVoxel::new(point).unwrap(), material)
            })
            .collect();
        world.edit(world.snapshot().revision(), &edits).unwrap();
    }
    world
}

#[test]
fn shared_export_gives_identical_leaves_one_index_and_keeps_every_cell() {
    let world = shared_leaf_world();
    let snapshot = world.snapshot();
    let window = window([0; 3], [1; 3]);
    let copied = snapshot.export(window, limits()).unwrap();
    let shared = snapshot.export_shared(window, limits()).unwrap();
    assert_eq!(copied.leaves().len(), 6);
    assert_eq!(shared.leaves().len(), 3);
    assert_eq!(shared.roots(), copied.roots());
    assert_eq!(shared.branches(), copied.branches());
    assert_eq!(shared.children().len(), copied.children().len());
    // First-occurrence order: binary, raw, sparse.
    let leaf_index = |export: &SnapshotExport, slot: i64| match reference_at(
        export,
        [slot % 2 * 8, 0, slot / 2 * 128],
    ) {
        ExportRef::Leaf(index) => index,
        other => panic!("expected a leaf, found {other:?}"),
    };
    assert_eq!(
        (0..6).map(|s| leaf_index(&shared, s)).collect::<Vec<_>>(),
        [0, 1, 2, 0, 1, 0]
    );
    for (a, b) in copied.children().iter().zip(shared.children()) {
        match (a, b) {
            (ExportRef::Leaf(a), ExportRef::Leaf(b)) => assert_eq!(
                copied.leaves()[*a as usize].as_bytes(),
                shared.leaves()[*b as usize].as_bytes()
            ),
            (a, b) => assert_eq!(a, b),
        }
    }
    for z in [0, 1, 128, 255, 256, 300] {
        for x in 0..16 {
            for y in [0, 3, 7] {
                let point = [x, y, z];
                assert_eq!(
                    material(&shared, point),
                    material(&copied, point),
                    "{point:?}"
                );
            }
        }
    }
}

#[test]
fn shared_leaf_budgets_count_distinct_leaves_only() {
    let snapshot = shared_leaf_world().snapshot();
    let window = window([0; 3], [1; 3]);
    let exact = snapshot.export_shared(window, limits()).unwrap();
    let bytes: usize = exact.leaves().iter().map(CompressedLeaf::encoded_len).sum();
    let tight = ExportLimits {
        leaves: 3,
        leaf_bytes: bytes,
        ..limits()
    };
    assert_eq!(snapshot.export_shared(window, tight).unwrap(), exact);
    assert_eq!(
        snapshot.export_shared(window, ExportLimits { leaves: 2, ..tight }),
        Err(ExportError::LeafBudget)
    );
    assert_eq!(
        snapshot.export_shared(
            window,
            ExportLimits {
                leaf_bytes: bytes - 1,
                ..tight
            }
        ),
        Err(ExportError::LeafByteBudget)
    );
    // The per-occurrence export needs all six.
    assert_eq!(snapshot.export(window, tight), Err(ExportError::LeafBudget));
}

#[test]
fn export_is_deterministic_across_edit_order_and_interner_instances() {
    let mut first = world();
    let mut second = world();
    let keys: Vec<_> = (0..8)
        .map(|index| [index & 1, (index >> 1) & 1, index >> 2].map(|axis| axis - 1))
        .collect();
    for &key in &keys {
        fill(&mut first, key, 0);
    }
    for &key in keys.iter().rev() {
        fill(&mut second, key, 0);
    }
    let mut edits: Vec<_> = [
        [-511, -511, -511],
        [-1, 0, 0],
        [0, -1, 0],
        [0, 0, -1],
        [3, 5, 7],
        [255, 128, 63],
        [511, 511, 511],
        [-256, -128, -64],
    ]
    .into_iter()
    .enumerate()
    .map(|(index, point)| (WorldVoxel::new(point).unwrap(), (index + 1) as u8))
    .collect();
    first.edit(first.snapshot().revision(), &edits).unwrap();
    edits.reverse();
    second.edit(second.snapshot().revision(), &edits).unwrap();
    let window = window([-1; 3], [2; 3]);
    let first = first.snapshot().export(window, limits()).unwrap();
    let snapshot = second.snapshot();
    assert_eq!(first, snapshot.export(window, limits()).unwrap());
    assert_eq!(
        snapshot.export(window, limits()).unwrap(),
        snapshot.export(window, limits()).unwrap(),
    );
}

#[test]
fn snapshots_pin_registry_revision_and_geometry_after_world_drop() {
    let mut world = carved_world();
    let old = world.snapshot();
    let window = window([0; 3], [1; 3]);
    let before = old.export(window, limits()).unwrap();
    fill(&mut world, [0; 3], 21);
    let current = world.snapshot();
    drop(world);
    assert_eq!(old.registry(), RegistryKey([19; 32]));
    assert_eq!(old.export(window, limits()).unwrap(), before);
    let after = current.export(window, limits()).unwrap();
    assert_eq!(after.registry(), before.registry());
    assert_eq!(after.revision(), before.revision() + 1);
    assert_eq!(after.roots(), [ExportRef::Uniform(21)]);
    assert_eq!(material(&before, [128, 0, 0]), Some(3));
}

#[test]
fn every_logical_budget_accepts_exact_size_and_rejects_one_less() {
    let world = carved_world();
    let snapshot = world.snapshot();
    let window = window([0; 3], [1; 3]);
    let complete = snapshot.export(window, limits()).unwrap();
    let exact = ExportLimits {
        roots: complete.roots().len(),
        branches: complete.branches().len(),
        child_refs: complete.children().len(),
        leaves: complete.leaves().len(),
        leaf_bytes: complete
            .leaves()
            .iter()
            .map(CompressedLeaf::encoded_len)
            .sum(),
    };
    assert_eq!(snapshot.export(window, exact).unwrap(), complete);
    let mut insufficient = [exact; 5];
    insufficient[0].roots -= 1;
    insufficient[1].branches -= 1;
    insufficient[2].child_refs -= 1;
    insufficient[3].leaves -= 1;
    insufficient[4].leaf_bytes -= 1;
    let errors = [
        ExportError::RootBudget,
        ExportError::BranchBudget,
        ExportError::ChildRefBudget,
        ExportError::LeafBudget,
        ExportError::LeafByteBudget,
    ];
    let before = world.leaf_stats();
    let branches = world.live_branches();
    for (limits, error) in insufficient.into_iter().zip(errors) {
        assert_eq!(snapshot.export(window, limits), Err(error));
        assert_eq!(world.leaf_stats(), before);
        assert_eq!(world.live_branches(), branches);
        assert_eq!(snapshot.export(window, exact).unwrap(), complete);
    }
}

#[test]
fn windows_check_negative_far_partial_edge_and_overflow_without_allocation() {
    let negative = window([-1, 0, 0], [2, 1, 1]);
    assert_eq!(negative.anchor_cm(), [-512, 0, 0]);
    assert_eq!(negative.regions(), [2, 1, 1]);
    assert_eq!(negative.extent_cm(), [1024, 512, 512]);
    let first_full = -WORLD_LIMIT_CM.div_euclid(REGION_EDGE_CM);
    let last_full = (WORLD_LIMIT_CM + 1).div_euclid(REGION_EDGE_CM) - 1;
    for key in [first_full, last_full] {
        let window = window([key; 3], [1; 3]);
        let mut world = world();
        fill(&mut world, [key; 3], 41);
        let export = world.snapshot().export(window, limits()).unwrap();
        assert_eq!(export.window().anchor_cm(), [key * REGION_EDGE_CM; 3]);
        assert_eq!(export.roots(), [ExportRef::Uniform(41)]);
        assert_eq!(material(&export, window.anchor_cm()), Some(41));
    }
    let zero = RegionKey::new([0; 3]).unwrap();
    assert_eq!(ExportWindow::new(zero, [1, 0, 1]), Err(ExportError::Bounds));
    assert_eq!(
        ExportWindow::new(zero, [u32::MAX, 1, 1]),
        Err(ExportError::Overflow)
    );
    let partial = WorldVoxel::new([WORLD_LIMIT_CM; 3]).unwrap().split().0;
    assert_eq!(ExportWindow::new(partial, [1; 3]), Err(ExportError::Bounds));
    let crossing = RegionKey::new([last_full, 0, 0]).unwrap();
    assert_eq!(
        ExportWindow::new(crossing, [2, 1, 1]),
        Err(ExportError::Bounds)
    );

    // Individually valid u32 extents can still overflow the root-array
    // product. Reject that before attempting a window scan or allocation.
    let enormous = ExportWindow::new(zero, [u32::MAX / REGION_EDGE_CM as u32; 3]).unwrap();
    assert_eq!(
        world().snapshot().export(enormous, limits()),
        Err(ExportError::Overflow)
    );
    assert_eq!(
        admit_indexed(
            u32::MAX as usize,
            1,
            usize::MAX,
            ExportError::ChildRefBudget
        ),
        Err(ExportError::Overflow),
    );
}
