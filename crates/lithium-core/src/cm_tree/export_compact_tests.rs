use super::tests::{
    carved_world, fill, limits, material, reference_at, shared_leaf_world, window, world,
};
use super::*;
use crate::centimetres::WorldVoxel;
use crate::cm_tree::TreeWorld;
use std::collections::BTreeMap;

/// Two mixed cells in two different 32 cm nodes of one 128 cm subtree.
const PATTERN: [([i64; 3], u8); 2] = [([1, 2, 3], 5), ([40, 1, 1], 6)];
/// Pattern origins: three subtrees of root (0,0,0), one of root (1,0,0).
const ORIGINS: [[i64; 3]; 4] = [[0, 0, 0], [128, 0, 0], [0, 256, 384], [512, 0, 0]];

fn repeated_world(origins: &[[i64; 3]]) -> TreeWorld {
    let mut world = world();
    fill(&mut world, [0; 3], 0);
    fill(&mut world, [1, 0, 0], 0);
    for origin in origins {
        let edits: Vec<_> = PATTERN
            .iter()
            .map(|&(cell, id)| {
                let point = std::array::from_fn(|i| origin[i] + cell[i]);
                (WorldVoxel::new(point).unwrap(), id)
            })
            .collect();
        world.edit(world.snapshot().revision(), &edits).unwrap();
    }
    world
}

/// Distinct branch subtrees, their child-reference total and distinct leaf
/// byte strings, counted from a per-occurrence export by canonical strings
/// rather than by the compact interner.
fn distinct(export: &SnapshotExport) -> [usize; 3] {
    fn canon(
        export: &SnapshotExport,
        reference: ExportRef,
        spans: &mut BTreeMap<String, usize>,
    ) -> String {
        match reference {
            ExportRef::Unknown => "?".into(),
            ExportRef::Uniform(material) => format!("u{material}"),
            ExportRef::Leaf(index) => format!("l{:?}", export.leaves()[index as usize].as_bytes()),
            ExportRef::Branch(index) => {
                let branch = export.branches()[index as usize];
                let count = branch.mask.count_ones() as usize;
                let start = branch.first_child as usize;
                let children: Vec<_> = export.children()[start..start + count]
                    .iter()
                    .map(|&child| canon(export, child, spans))
                    .collect();
                let key = format!(
                    "b{},{},[{}]",
                    branch.default_material,
                    branch.mask,
                    children.join(";")
                );
                spans.insert(key.clone(), count);
                key
            }
        }
    }
    let mut spans = BTreeMap::new();
    for &root in export.roots() {
        canon(export, root, &mut spans);
    }
    let leaves: std::collections::BTreeSet<_> = export
        .leaves()
        .iter()
        .map(CompressedLeaf::as_bytes)
        .collect();
    [spans.len(), spans.values().sum(), leaves.len()]
}

fn shape(export: &SnapshotExport) -> [usize; 3] {
    [
        export.branches().len(),
        export.children().len(),
        export.leaves().len(),
    ]
}

// Every branch's children are interned first, so indices only point back.
fn assert_post_order(export: &SnapshotExport) {
    for (index, branch) in export.branches().iter().enumerate() {
        let start = branch.first_child as usize;
        let span = &export.children()[start..start + branch.mask.count_ones() as usize];
        for child in span {
            if let ExportRef::Branch(child) = child {
                assert!(
                    (*child as usize) < index,
                    "branch {index} points forward to {child}"
                );
            }
        }
    }
}

fn assert_same_cells(a: &SnapshotExport, b: &SnapshotExport, points: &[[i64; 3]]) {
    for &point in points {
        assert_eq!(material(a, point), material(b, point), "{point:?}");
    }
}

fn pattern_points() -> Vec<[i64; 3]> {
    let mut points = Vec::new();
    for origin in ORIGINS {
        for (cell, _) in PATTERN {
            for d in [-1, 0, 1] {
                points.push(std::array::from_fn(|i| (origin[i] + cell[i] + d).max(0)));
            }
        }
        points.push(origin);
        points.push(origin.map(|v| v + 127));
    }
    points.extend([[511, 511, 511], [1023, 0, 0], [600, 300, 200]]);
    points
}

#[test]
fn repeated_subtrees_share_one_record_in_post_order() {
    let snapshot = repeated_world(&ORIGINS).snapshot();
    let window = window([0; 3], [2, 1, 1]);
    let copied = snapshot.export(window, limits()).unwrap();
    let compact = snapshot.export_compact(window, limits()).unwrap();
    // Two roots, four copies of one 128 cm subtree with two 32 cm
    // branches, each over one mixed leaf.
    assert_eq!(shape(&copied), [2 + 4 * 3, 4 + 4 * 4, 8]);
    // Leaves 0 and 1 then their 32 cm branches 0 and 1, the shared 128 cm
    // branch 2, root (0,0,0) as branch 3 and root (1,0,0) as branch 4.
    assert_eq!(shape(&compact), [5, 3 + 1 + 2 + 1 + 1, 2]);
    assert_eq!(
        compact.roots(),
        [ExportRef::Branch(3), ExportRef::Branch(4)]
    );
    assert_eq!(reference_at(&compact, [1, 2, 3]), ExportRef::Leaf(0));
    assert_eq!(reference_at(&compact, [513, 2, 3]), ExportRef::Leaf(0));
    assert_eq!(reference_at(&compact, [40, 1, 1]), ExportRef::Leaf(1));
    assert_post_order(&compact);
    assert_eq!(distinct(&copied), [5, 8, 2]);
    assert_same_cells(&copied, &compact, &pattern_points());
    assert_eq!(compact.revision(), copied.revision());
    assert_eq!(compact.registry(), copied.registry());
    assert_eq!(compact.window(), copied.window());
}

#[test]
fn compact_counts_match_an_independent_canonical_count() {
    let worlds = [
        carved_world(),
        shared_leaf_world(),
        repeated_world(&ORIGINS),
    ];
    for (index, world) in worlds.iter().enumerate() {
        let snapshot = world.snapshot();
        let window = window([0; 3], [2, 1, 1]);
        let copied = snapshot.export(window, limits()).unwrap();
        let compact = snapshot.export_compact(window, limits()).unwrap();
        assert_eq!(shape(&compact), distinct(&copied), "world {index}");
        assert_eq!(distinct(&compact), distinct(&copied), "world {index}");
        assert_post_order(&compact);
        let mut points = pattern_points();
        for x in (0..1024).step_by(37) {
            for z in [0, 1, 128, 255, 256, 300, 511] {
                points.extend([[x, 0, z], [x, 3, z], [x, 7, z], [x, 130, z]]);
            }
        }
        assert_same_cells(&copied, &compact, &points);
    }
}

#[test]
fn compact_budgets_count_distinct_records_only() {
    let snapshot = repeated_world(&ORIGINS).snapshot();
    let window = window([0; 3], [2, 1, 1]);
    let exact = snapshot.export_compact(window, limits()).unwrap();
    let tight = ExportLimits {
        roots: 2,
        branches: exact.branches().len(),
        child_refs: exact.children().len(),
        leaves: exact.leaves().len(),
        leaf_bytes: exact.leaves().iter().map(CompressedLeaf::encoded_len).sum(),
    };
    assert_eq!(snapshot.export_compact(window, tight).unwrap(), exact);
    let mut short = [tight; 5];
    short[0].roots -= 1;
    short[1].branches -= 1;
    short[2].child_refs -= 1;
    short[3].leaves -= 1;
    short[4].leaf_bytes -= 1;
    let errors = [
        ExportError::RootBudget,
        ExportError::BranchBudget,
        ExportError::ChildRefBudget,
        ExportError::LeafBudget,
        ExportError::LeafByteBudget,
    ];
    for (limits, error) in short.into_iter().zip(errors) {
        assert_eq!(snapshot.export_compact(window, limits), Err(error));
    }
    // The other forms copy branches per occurrence and need more. A loose
    // child allowance isolates the branch budget in their preflight.
    let branches_only = ExportLimits {
        child_refs: limits().child_refs,
        ..tight
    };
    assert_eq!(
        snapshot.export_shared(window, branches_only),
        Err(ExportError::BranchBudget)
    );
    assert_eq!(
        snapshot.export(window, branches_only),
        Err(ExportError::BranchBudget)
    );
}

#[test]
fn compact_export_is_deterministic_across_edit_order_and_keeps_unknown_roots() {
    let mut reversed = ORIGINS;
    reversed.reverse();
    let window = window([0; 3], [3, 1, 1]);
    let first = repeated_world(&ORIGINS)
        .snapshot()
        .export_compact(window, limits())
        .unwrap();
    let snapshot = repeated_world(&reversed).snapshot();
    let second = snapshot.export_compact(window, limits()).unwrap();
    assert_eq!(first, second);
    assert_eq!(second, snapshot.export_compact(window, limits()).unwrap());
    // Root (2,0,0) was never materialized and stays distinct from air.
    assert_eq!(second.roots()[2], ExportRef::Unknown);
    assert_eq!(material(&second, [1024, 0, 0]), None);
    let air = {
        let mut world = world();
        fill(&mut world, [0; 3], 0);
        world.snapshot().export_compact(window, limits()).unwrap()
    };
    assert_eq!(
        air.roots(),
        [
            ExportRef::Uniform(0),
            ExportRef::Unknown,
            ExportRef::Unknown
        ]
    );
    assert!(air.branches().is_empty() && air.children().is_empty() && air.leaves().is_empty());
}

#[test]
fn nonzero_defaults_survive_compaction() {
    let snapshot = carved_world().snapshot();
    let window = window([0; 3], [1; 3]);
    let copied = snapshot.export(window, limits()).unwrap();
    let compact = snapshot.export_compact(window, limits()).unwrap();
    let ExportRef::Branch(root) = compact.roots()[0] else {
        panic!("mixed root must export a branch");
    };
    assert_eq!(compact.branches()[root as usize].default_material, 7);
    // The root is the last branch interned.
    assert_eq!(root as usize, compact.branches().len() - 1);
    for x in 120..150 {
        assert_eq!(material(&compact, [x, 0, 0]), material(&copied, [x, 0, 0]));
    }
    for index in 0..64 {
        let p = [index & 3, (index >> 2) & 3, index >> 4].map(|v| v * 128 + 64);
        assert_eq!(material(&compact, p), material(&copied, p));
    }
}
