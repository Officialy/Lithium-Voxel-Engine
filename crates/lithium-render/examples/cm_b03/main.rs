//! B03 stage 1: one thin-leaved tree at two anchors, every ground-walk ray
//! checked against an independent brute-force walk over the tree's
//! integer membership function. No performance measurements.

#[path = "../support/cm_compare.rs"]
mod cm_compare;
#[path = "../support/cm_software.rs"]
mod cm_software;
#[path = "../support/cm_walk.rs"]
mod cm_walk;
mod gpu;
mod rays;
mod tree;

use cm_software::Result;
use cm_walk::{Limit, Q, Walk};
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WORLD_LIMIT_CM};
use lithium_core::cm_tree::{ExportLimits, ExportWindow, Query, SnapshotExport, TreeLimits};
use rays::Segment;

const REGIONS: [u32; 3] = [2, 2, 2];
/// The tree base in window-local centimetres: the centre of the window.
const BASE: [i64; 3] = [512, 512, 512];
const WORK: usize = 1 << 16;
const LIMITS: TreeLimits = TreeLimits {
    leaf_bytes: 1 << 28,
    leaf_entries: 1 << 20,
    branches: 1 << 20,
    regions: 8,
    edits: 0,
};
const EXPORT: ExportLimits = ExportLimits {
    roots: 8,
    branches: 1 << 20,
    child_refs: 1 << 22,
    leaves: 1 << 21,
    leaf_bytes: 1 << 28,
};

fn windows() -> Result<[ExportWindow; 2]> {
    let edge = WORLD_LIMIT_CM / REGION_EDGE_CM;
    Ok([
        ExportWindow::new(RegionKey::new([-1, -1, -1])?, REGIONS)?,
        ExportWindow::new(RegionKey::new([edge - 2, edge - 2, -edge])?, REGIONS)?,
    ])
}

/// The brute-force reference for one segment: the first non-air cell of
/// the exact 1 cm walk, with its entry parameter and normals.
fn reference(segment: Segment) -> Option<cm_walk::Step> {
    Walk::new(segment.start, segment.delta, Q, Limit::SEGMENT)
        .find(|step| tree::material_at(std::array::from_fn(|i| step.cell[i] - BASE[i])) != 0)
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-12 * expected.abs()
}

/// Per-material and per-entry-face hit counts for one anchor.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    misses: usize,
    materials: [usize; 4],
    /// Hits entering through one face on X, Y or Z, then two and three
    /// tied faces.
    faces: [usize; 5],
}

fn check(
    window: ExportWindow,
    snapshot: &lithium_core::cm_tree::TreeSnapshot,
    segments: &[Segment],
) -> Result<Tally> {
    let mut tally = Tally::default();
    for &segment in segments {
        let ray = segment.exact(window)?;
        let expected = reference(segment);
        let hit = match snapshot.raycast(&ray, WORK) {
            Query::Ready(hit) => hit,
            other => return Err(format!("B03 trace incomplete {segment:?}: {other:?}").into()),
        };
        match (expected, hit) {
            (None, None) => tally.misses += 1,
            (Some(step), Some(hit)) => {
                let material = tree::material_at(std::array::from_fn(|i| step.cell[i] - BASE[i]));
                let cell: [i64; 3] = std::array::from_fn(|i| window.anchor_cm()[i] + step.cell[i]);
                let time = step.time.num as f64 / step.time.den as f64;
                if step.time.num == 0 {
                    return Err(format!("B03 eye inside geometry {segment:?}").into());
                }
                if hit.cell.cm() != cell
                    || hit.material != material
                    || hit.revision != snapshot.revision()
                    || hit.faces.map(|f| f.normals()) != Some(step.normals)
                    || !close(hit.t_m, segment.length_m() * time)
                {
                    return Err(format!("B03 mismatch {segment:?}: {step:?} vs {hit:?}").into());
                }
                tally.materials[material as usize] += 1;
                let tied = step.normals.iter().filter(|n| **n != 0).count();
                let class = match tied {
                    1 => step.normals.iter().position(|n| *n != 0).unwrap_or(0),
                    n => n + 1,
                };
                tally.faces[class] += 1;
            }
            mismatch => {
                return Err(format!("B03 hit/miss mismatch {segment:?}: {mismatch:?}").into());
            }
        }
    }
    Ok(tally)
}

fn export_shape(export: &SnapshotExport) -> [usize; 4] {
    [
        export.branches().len(),
        export.children().len(),
        export.leaves().len(),
        export.leaves().iter().map(|leaf| leaf.encoded_len()).sum(),
    ]
}

/// Run the CPU checks, then GPU parity on a CPU Vulkan adapter if asked.
fn run(software: bool) -> Result<()> {
    let mut segments = rays::views(BASE)?;
    let seams = rays::seams(BASE);
    segments.extend(seams);
    let mut tallies = Vec::new();
    let mut exports = Vec::new();
    let mut snapshots = Vec::new();
    for window in windows()? {
        let world = tree::build(window, BASE, LIMITS)?;
        let stats = world.leaf_stats();
        let snapshot = world.snapshot();
        let export = snapshot.export(window, EXPORT)?;
        eprintln!(
            "B03 anchor={:?} unique_leaves={} serialized={} branches={} child_refs={} leaf_refs={} leaf_bytes={}",
            window.anchor_cm(),
            stats.live_entries,
            stats.serialized_payload,
            export.branches().len(),
            export.children().len(),
            export.leaves().len(),
            export_shape(&export)[3],
        );
        tallies.push(check(window, &snapshot, &segments)?);
        exports.push(export);
        snapshots.push(snapshot);
    }
    let [near, far] = [&exports[0], &exports[1]];
    if near.roots() != far.roots()
        || near.branches() != far.branches()
        || near.children() != far.children()
        || near.leaves() != far.leaves()
    {
        return Err("B03 translation changed the export".into());
    }
    if tallies[0] != tallies[1] {
        return Err("B03 translation changed the hits".into());
    }
    let t = &tallies[0];
    if t.faces[3] == 0 || t.faces[4] == 0 {
        return Err("B03 seams must enter through two and three tied faces".into());
    }
    eprintln!(
        "B03 rays={} misses={} soil={} bark={} leaf={} faces x={} y={} z={} two={} three={}",
        segments.len(),
        t.misses,
        t.materials[1],
        t.materials[2],
        t.materials[3],
        t.faces[0],
        t.faces[1],
        t.faces[2],
        t.faces[3],
        t.faces[4],
    );
    if software {
        let anchor = |i: usize| gpu::Anchor {
            export: &exports[i],
            snapshot: &snapshots[i],
        };
        gpu::check([anchor(0), anchor(1)], &segments)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => run(false),
        ["--software"] => run(true),
        _ => Err("usage: cm_b03 [--software]".into()),
    }
}

#[test]
fn one_tree_matches_the_brute_force_walk_at_both_anchors() -> Result<()> {
    run(false)
}
