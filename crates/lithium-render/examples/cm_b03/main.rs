//! B03: one thin-leaved tree, then the 64 m forest of identical trees, at
//! two anchors. Every ray is checked against an independent brute-force
//! walk over the integer membership function. Build and export times are
//! printed for information; no rendering is timed.

#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[path = "../support/cm_clock.rs"]
mod cm_clock;
#[path = "../support/cm_compare.rs"]
mod cm_compare;
#[path = "../support/cm_discrete.rs"]
mod cm_discrete;
#[path = "../support/cm_segment.rs"]
mod cm_segment;
#[path = "../support/cm_software.rs"]
mod cm_software;
#[path = "../support/cm_timing.rs"]
mod cm_timing;
#[path = "../support/cm_walk.rs"]
mod cm_walk;
mod forest;
#[path = "../support/cm_scene_gpu.rs"]
mod gpu;
#[path = "../support/cm_scene_oracle.rs"]
mod oracle;
mod rays;
#[path = "../support/cm_scene_time.rs"]
mod time;
mod tree;

use cm_software::Result;
use gpu::Target;
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WORLD_LIMIT_CM};
use lithium_core::cm_tree::{
    CellBox, ExportLimits, ExportWindow, Query, SnapshotExport, TreeLimits, TreeSnapshot,
};
use std::time::Instant;

/// Prefix of every summary and error line from the shared scene modules.
const SCENE: &str = "B03";
/// Material groups in the hit summaries.
const GROUPS: [(&str, &[u8]); 3] = [
    ("soil", &[tree::SOIL]),
    ("bark", &[tree::BARK]),
    ("leaf", &[tree::LEAF]),
];

const REGIONS: [u32; 3] = [2, 2, 2];
/// The tree base in window-local centimetres: the centre of the window.
const BASE: [i64; 3] = [512, 512, 512];
const LIMITS: TreeLimits = TreeLimits {
    leaf_bytes: 1 << 28,
    leaf_entries: 1 << 20,
    branches: 1 << 22,
    regions: 13 * 4 * 13,
    edits: 0,
};
const EXPORT: ExportLimits = ExportLimits {
    roots: 13 * 4 * 13,
    branches: 1 << 22,
    child_refs: 1 << 25,
    leaves: 1 << 23,
    leaf_bytes: 1 << 30,
};

/// Windows near the origin and against the world edge.
fn windows(regions: [u32; 3], near: [i64; 3]) -> Result<[ExportWindow; 2]> {
    let edge = WORLD_LIMIT_CM / REGION_EDGE_CM;
    let [nx, ny, _] = regions.map(i64::from);
    Ok([
        ExportWindow::new(RegionKey::new(near)?, regions)?,
        ExportWindow::new(RegionKey::new([edge - nx, edge - ny, -edge])?, regions)?,
    ])
}

fn whole(window: ExportWindow) -> Result<CellBox> {
    let anchor = window.anchor_cm();
    let extent = window.extent_cm().map(i64::from);
    Ok(CellBox::new(
        anchor,
        std::array::from_fn(|i| anchor[i] + extent[i]),
    )?)
}

fn ground_cells(window: ExportWindow) -> u128 {
    let [x, _, z] = window.extent_cm().map(i64::from);
    (x * z * tree::GROUND_DEPTH_CM) as u128
}

// Generation must reproduce `material_at` everywhere: the brute-force
// count inside the tree box, and only the ground slab outside it.
fn check_volume(window: ExportWindow, snapshot: &TreeSnapshot, tree_cells: u128) -> Result<()> {
    let anchor = window.anchor_cm();
    let [lo, hi] = tree::TREE_BOX;
    let boxed = CellBox::new(
        std::array::from_fn(|i| anchor[i] + BASE[i] + lo[i]),
        std::array::from_fn(|i| anchor[i] + BASE[i] + hi[i]),
    )?;
    if snapshot.present_count(boxed, oracle::WORK) != Query::Ready(tree_cells)
        || snapshot.present_count(whole(window)?, oracle::WORK)
            != Query::Ready(ground_cells(window) + tree_cells)
    {
        return Err(format!("B03 generated volume differs from {tree_cells} tree cells").into());
    }
    Ok(())
}

fn export_shape(export: &SnapshotExport) -> [usize; 4] {
    [
        export.branches().len(),
        export.children().len(),
        export.leaves().len(),
        export.leaves().iter().map(|leaf| leaf.encoded_len()).sum(),
    ]
}

fn same_export(a: &SnapshotExport, b: &SnapshotExport) -> bool {
    a.roots() == b.roots()
        && a.branches() == b.branches()
        && a.children() == b.children()
        && a.leaves() == b.leaves()
}

/// One tree: CPU checks, then GPU parity of the copied, shared-leaf and
/// compact exports through V1 and wide V2 if a target is given.
fn run_tree(target: Option<Target>) -> Result<()> {
    let mut segments = rays::views(BASE)?;
    segments.extend(rays::seams(BASE));
    let material = |c: [i64; 3]| tree::material_at(std::array::from_fn(|i| c[i] - BASE[i]));
    let tree_cells = tree::tree_cells();
    let mut tallies = Vec::new();
    let mut exports = Vec::new();
    let mut snapshots = Vec::new();
    for window in windows(REGIONS, [-1, -1, -1])? {
        let world = tree::build(window, BASE, LIMITS)?;
        let stats = world.leaf_stats();
        let snapshot = world.snapshot();
        check_volume(window, &snapshot, tree_cells)?;
        let copied = snapshot.export(window, EXPORT)?;
        let shared = snapshot.export_shared(window, EXPORT)?;
        let compact = snapshot.export_compact(window, EXPORT)?;
        let [branches, children, leaves, bytes] = export_shape(&copied);
        let [_, _, shared_leaves, shared_bytes] = export_shape(&shared);
        let [
            compact_branches,
            compact_children,
            compact_leaves,
            compact_bytes,
        ] = export_shape(&compact);
        if shared_leaves != stats.live_entries
            || shared_bytes != stats.serialized_payload
            || compact_leaves != stats.live_entries
            || compact_bytes != stats.serialized_payload
            || compact_branches > branches
        {
            return Err("B03 shared or compact export differs from the interner".into());
        }
        eprintln!(
            "B03 anchor={:?} unique_leaves={shared_leaves} serialized={shared_bytes} branches={branches} child_refs={children} leaf_refs={leaves} leaf_bytes={bytes} compact_branches={compact_branches} compact_child_refs={compact_children}",
            window.anchor_cm(),
        );
        tallies.push(oracle::check(window, &snapshot, &segments, &material)?);
        exports.push([copied, shared, compact]);
        snapshots.push(snapshot);
    }
    for (left, right) in exports[0].iter().zip(&exports[1]) {
        if !same_export(left, right) {
            return Err("B03 translation changed the export".into());
        }
    }
    if tallies[0] != tallies[1] {
        return Err("B03 translation changed the hits".into());
    }
    let t = &tallies[0];
    if t.faces[3] == 0 || t.faces[4] == 0 {
        return Err("B03 seams must enter through two and three tied faces".into());
    }
    eprintln!(
        "B03 tree_cells={tree_cells} rays={} {}",
        segments.len(),
        t.summary(&GROUPS)
    );
    if let Some(target) = target {
        let anchor = |i: usize| gpu::Anchor {
            snapshot: &snapshots[i],
            exports: exports[i].iter().collect(),
        };
        gpu::check(&target, [anchor(0), anchor(1)], &segments, true)?;
    }
    Ok(())
}

/// The forest: build both anchors, check volume and exports, check every
/// ray against the brute-force walk, then wide GPU parity of the
/// shared-leaf and compact exports if a target is given, and timing of
/// both on a named discrete adapter.
fn run_forest(target: Option<Target>) -> Result<()> {
    let blocks = forest::TreeBlocks::new();
    let tree_cells = tree::tree_cells();
    let trees = (forest::TREES * forest::TREES) as u128;
    let segments = rays::grid(
        &rays::FOREST_EYES,
        &rays::FOREST_PITCHES,
        rays::FOREST_RANGE_CM,
    )?;
    let mut tallies = Vec::new();
    let mut exports = Vec::new();
    let mut snapshots = Vec::new();
    for (i, window) in windows(forest::REGIONS, [-6, -2, -6])?
        .into_iter()
        .enumerate()
    {
        let clock = Instant::now();
        let world = forest::build(window, &blocks, LIMITS)?;
        let built = clock.elapsed().as_secs_f64();
        let stats = world.leaf_stats();
        let snapshot = world.snapshot();
        if snapshot.present_count(whole(window)?, oracle::WORK)
            != Query::Ready(ground_cells(window) + trees * tree_cells)
        {
            return Err("B03 forest volume differs from its trees and ground".into());
        }
        let clock = Instant::now();
        let shared = snapshot.export_shared(window, EXPORT)?;
        let exported = clock.elapsed().as_secs_f64();
        let clock = Instant::now();
        let compact = snapshot.export_compact(window, EXPORT)?;
        let compacted = clock.elapsed().as_secs_f64();
        let [branches, children, leaves, bytes] = export_shape(&shared);
        let [
            compact_branches,
            compact_children,
            compact_leaves,
            compact_bytes,
        ] = export_shape(&compact);
        if leaves != stats.live_entries
            || bytes != stats.serialized_payload
            || compact_leaves != leaves
            || compact_bytes != bytes
            || compact_branches > branches
        {
            return Err("B03 forest shared or compact export differs from the interner".into());
        }
        eprintln!(
            "B03 forest anchor={:?} trees={trees} tree_blocks={} unique_leaves={leaves} serialized={bytes} branches={branches} child_refs={children} (build {built:.1} s, shared export {exported:.1} s)",
            window.anchor_cm(),
            blocks.len(),
        );
        eprintln!(
            "B03 forest compact branches={compact_branches} child_refs={compact_children} (compact export {compacted:.1} s)"
        );
        if i == 0 {
            // The per-occurrence copy is large; measure it once and drop it.
            let copied = snapshot.export(window, EXPORT)?;
            let [_, _, leaves, bytes] = export_shape(&copied);
            eprintln!("B03 forest per-occurrence leaf_refs={leaves} leaf_bytes={bytes}");
        }
        tallies.push(oracle::check(
            window,
            &snapshot,
            &segments,
            &forest::material,
        )?);
        exports.push([shared, compact]);
        snapshots.push(snapshot);
    }
    if !(0..2).all(|form| same_export(&exports[0][form], &exports[1][form]))
        || tallies[0] != tallies[1]
    {
        return Err("B03 forest translation changed the export or hits".into());
    }
    let flat = oracle::flat_walks(&segments, &forest::material);
    eprintln!(
        "B03 forest rays={} {}",
        segments.len(),
        tallies[0].summary(&GROUPS)
    );
    eprintln!(
        "B03 forest flat walks 1cm={} 32cm={} 512cm={}",
        flat[0], flat[1], flat[2]
    );
    if let Some(target) = target {
        let anchor = |i: usize| gpu::Anchor {
            snapshot: &snapshots[i],
            exports: exports[i].iter().collect(),
        };
        let parity = gpu::check(&target, [anchor(0), anchor(1)], &segments, false)?;
        let probes = &parity.probes;
        let total = probes.total() as f64;
        eprintln!(
            "B03 forest cells_per_probe 1cm={:.2} 32cm={:.2} 512cm={:.3} lane_utilization_proxy={:.3}",
            flat[0] as f64 / total,
            flat[1] as f64 / total,
            flat[2] as f64 / total,
            probes.lane_utilization()
        );
        if matches!(target, Target::Hardware(_)) {
            time::run(
                &parity,
                &["shared", "compact"],
                &forest_sets(segments.len()),
            )?;
        }
    }
    Ok(())
}

/// All forest packets, then each pitch's packets. Views are ordered eye,
/// yaw, pitch, so a packet's pitch is its view index modulo the pitch
/// count.
fn forest_sets(count: usize) -> Vec<time::Set> {
    let pixels = (rays::SIZE.x * rays::SIZE.y) as usize;
    let pitches = rays::FOREST_PITCHES.len();
    let pitch = |p: usize| (0..count).filter(|i| (i / pixels) % pitches == p).collect();
    vec![
        time::Set {
            name: "all",
            indices: (0..count).collect(),
        },
        time::Set {
            name: "lowered",
            indices: pitch(0),
        },
        time::Set {
            name: "level",
            indices: pitch(1),
        },
        time::Set {
            name: "raised",
            indices: pitch(2),
        },
    ]
}

const USAGE: &str = "usage: cm_b03 [--forest] [--software | --hardware NAME]";

/// Parsed command line: whether to build the forest, and where GPU parity
/// runs, if anywhere.
fn parse(args: &[&str]) -> Result<(bool, Option<Target>)> {
    let (forest, rest) = match args {
        ["--forest", rest @ ..] => (true, rest),
        rest => (false, rest),
    };
    let target = match rest {
        [] => None,
        ["--software"] => Some(Target::Software),
        ["--hardware", name] if !name.is_empty() && !name.starts_with("--") => {
            Some(Target::Hardware((*name).into()))
        }
        _ => return Err(USAGE.into()),
    };
    Ok((forest, target))
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match parse(&args)? {
        (false, target) => run_tree(target),
        (true, target) => run_forest(target),
    }
}

#[test]
fn arguments_select_scene_and_target_without_fallback() {
    let hardware = Some(Target::Hardware("NVIDIA GeForce RTX 3070 Ti".into()));
    assert!(matches!(parse(&[]), Ok((false, None))));
    assert!(matches!(
        parse(&["--software"]),
        Ok((false, Some(Target::Software)))
    ));
    assert!(matches!(parse(&["--forest"]), Ok((true, None))));
    assert_eq!(
        parse(&["--forest", "--hardware", "NVIDIA GeForce RTX 3070 Ti"]).ok(),
        Some((true, hardware))
    );
    for bad in [
        &["--hardware"][..],
        &["--hardware", ""],
        &["--hardware", "--software"],
        &["--software", "--forest"],
        &["--software", "--hardware", "x"],
        &["--forest", "--forest"],
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn one_tree_matches_the_brute_force_walk_at_both_anchors() -> Result<()> {
    run_tree(None)
}
