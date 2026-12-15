//! CPU-only B01 work counts: minimal tree probes against flat walks, the
//! export payload by tree level, and the exposed surface against the cells
//! the orbit rays actually reach. These are counts, not timings.

use super::rays::{self, Entry, Segment};
use super::{Prepared, Result, Scene, WORK};
use lithium_core::cm_tree::{ExportRef, Query, SnapshotExport};
use lithium_render::cm_gpu::Q12_TICKS_PER_CM;
use std::cmp::Ordering;
use std::collections::BTreeSet;

const Q: i64 = Q12_TICKS_PER_CM as i64;
/// Flat-walk cube edges in centimetres: unit cells, uniform tiles, roots.
const EDGES: [i64; 3] = [1, 32, 512];
/// GPU probe totals for the 2, 10 and 50 m orbits and the seams, as
/// reported by the lavapipe and RTX 3070 Ti parity runs.
const GPU_PROBES: [u64; 4] = [18_870, 30_150, 91_276, 17];
/// Exterior unit faces counted by the fixture, and its top-layer tiles.
const EXPOSED_FACES: u64 = 292_608_000;
const TOP_TILES: u64 = 375 * 375;
const TILE_CM: i64 = 32;

// Exact plane-crossing time `num / den` along the segment, `den > 0`.
#[derive(Clone, Copy)]
struct Time {
    num: i128,
    den: i128,
}

impl Time {
    fn cmp(self, other: Self) -> Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }
}

// The next crossed plane of one axis on a grid of `grid` ticks.
struct Planes {
    plane: i64,
    step: i64,
    start: i64,
    den: i128,
}

impl Planes {
    // The start cell follows `TreeSnapshot::raycast`: a start exactly on a
    // plane belongs to the negative-side cell when travelling negatively.
    fn new(start: i64, delta: i32, grid: i64) -> Option<Self> {
        let (plane, step) = match delta.cmp(&0) {
            Ordering::Equal => return None,
            Ordering::Greater => ((start.div_euclid(grid) + 1) * grid, grid),
            Ordering::Less => (((start + grid - 1).div_euclid(grid) - 1) * grid, -grid),
        };
        Some(Self {
            plane,
            step,
            start,
            den: i128::from(delta.unsigned_abs()),
        })
    }

    fn time(&self) -> Time {
        Time {
            num: i128::from((self.plane - self.start).abs()),
            den: self.den,
        }
    }
}

/// Distinct cubes of `edge_cm` that a flat walk visits along the segment,
/// with the tree traversal's conventions: tied crossings advance together,
/// so tangent-only cubes are never visited. A hit walk ends in the entry
/// cell, at its rational parameter inclusive; a miss walk stops before the
/// excluded endpoint.
pub(super) fn flat_cells(segment: Segment, entry: Option<&Entry>, edge_cm: i64) -> u64 {
    let (limit, inclusive) = match entry {
        Some(entry) => (
            Time {
                num: i128::from(entry.num),
                den: i128::from(entry.den),
            },
            true,
        ),
        None => (Time { num: 1, den: 1 }, false),
    };
    let within = |time: Time| match time.cmp(limit) {
        Ordering::Less => true,
        Ordering::Equal => inclusive,
        Ordering::Greater => false,
    };
    let mut axes: Vec<Planes> = (0..3)
        .filter_map(|axis| Planes::new(segment.start[axis], segment.delta[axis], edge_cm * Q))
        .collect();
    let mut cells = 1;
    loop {
        let Some(first) = axes
            .iter()
            .map(Planes::time)
            .filter(|&time| within(time))
            .min_by(|a, b| a.cmp(*b))
        else {
            return cells;
        };
        cells += 1;
        for planes in &mut axes {
            if planes.time().cmp(first) == Ordering::Equal {
                planes.plane += planes.step;
            }
        }
    }
}

// The smallest probe allowance with which the CPU tree completes the ray.
fn min_probes(scene: &Scene, segment: Segment) -> Result<u32> {
    let ray = segment.exact(scene.window)?;
    if !matches!(scene.tree.raycast(&ray, WORK as usize), Query::Ready(_)) {
        return Err(format!("B01 ray needs more than {WORK} probes: {segment:?}").into());
    }
    let (mut low, mut high) = (1, WORK);
    while low < high {
        let middle = (low + high) / 2;
        match scene.tree.raycast(&ray, middle as usize) {
            Query::Ready(_) => high = middle,
            Query::BudgetExceeded => low = middle + 1,
            Query::Pending(key) => return Err(format!("B01 pending root {key:?}").into()),
        }
    }
    Ok(low)
}

/// Probe and flat-walk counts for one ray set, identical at both anchors.
#[derive(Debug, PartialEq, Eq)]
struct Walks {
    rays: usize,
    hits: usize,
    probes: u64,
    /// `histogram[n]` rays needed exactly `n` probes.
    histogram: Vec<u64>,
    /// Flat-walk totals and per-ray maxima, in [`EDGES`] order.
    flat: [u64; 3],
    flat_max: [u64; 3],
    hit_cells: BTreeSet<[i64; 3]>,
}

fn walks(scene: &Scene, segments: &[Segment]) -> Result<Walks> {
    let mut walks = Walks {
        rays: segments.len(),
        hits: 0,
        probes: 0,
        histogram: vec![0; WORK as usize + 1],
        flat: [0; 3],
        flat_max: [0; 3],
        hit_cells: BTreeSet::new(),
    };
    for &segment in segments {
        let entry = segment.entry()?;
        let probes = min_probes(scene, segment)?;
        walks.probes += u64::from(probes);
        walks.histogram[probes as usize] += 1;
        for (i, edge) in EDGES.into_iter().enumerate() {
            let cells = flat_cells(segment, entry.as_ref(), edge);
            walks.flat[i] += cells;
            walks.flat_max[i] = walks.flat_max[i].max(cells);
        }
        if let Some(entry) = entry {
            walks.hits += 1;
            walks.hit_cells.insert(entry.cell);
        }
    }
    let last = walks.histogram.iter().rposition(|&n| n != 0).unwrap_or(0);
    walks.histogram.truncate(last + 1);
    Ok(walks)
}

// Probe count reached by at least `fraction` of the rays.
fn percentile(histogram: &[u64], rays: usize, fraction: f64) -> usize {
    let target = (fraction * rays as f64).ceil() as u64;
    let mut seen = 0;
    for (probes, &count) in histogram.iter().enumerate() {
        seen += count;
        if seen >= target {
            return probes;
        }
    }
    histogram.len().saturating_sub(1)
}

fn report(label: &str, walks: &Walks) {
    let rays = walks.rays as f64;
    let histogram: Vec<String> = walks
        .histogram
        .iter()
        .enumerate()
        .filter(|(_, n)| **n != 0)
        .map(|(probes, n)| format!("{probes}:{n}"))
        .collect();
    eprintln!(
        "measure {label} rays={} hits={} probes={} mean={:.3} p50={} p95={} max={} histogram=[{}]",
        walks.rays,
        walks.hits,
        walks.probes,
        walks.probes as f64 / rays,
        percentile(&walks.histogram, walks.rays, 0.5),
        percentile(&walks.histogram, walks.rays, 0.95),
        walks.histogram.len() - 1,
        histogram.join(" ")
    );
    for (i, edge) in EDGES.into_iter().enumerate() {
        eprintln!(
            "measure {label} flat_{edge}cm cells={} mean={:.3} max={} cells_per_probe={:.3}",
            walks.flat[i],
            walks.flat[i] as f64 / rays,
            walks.flat_max[i],
            walks.flat[i] as f64 / walks.probes as f64
        );
    }
}

/// Explicit and implicit children of every branch at one tree depth.
#[derive(Default, Debug)]
struct Level {
    branches: u64,
    air: u64,
    solid: u64,
    branch_refs: u64,
    leaf_refs: u64,
    unknown: u64,
    implicit_air: u64,
    implicit_solid: u64,
}

impl Level {
    fn count(&mut self, reference: ExportRef) {
        match reference {
            ExportRef::Uniform(0) => self.air += 1,
            ExportRef::Uniform(_) => self.solid += 1,
            ExportRef::Branch(_) => self.branch_refs += 1,
            ExportRef::Leaf(_) => self.leaf_refs += 1,
            ExportRef::Unknown => self.unknown += 1,
        }
    }

    fn explicit(&self) -> u64 {
        self.air + self.solid + self.branch_refs + self.leaf_refs + self.unknown
    }
}

// Level 0 holds the root references; level n + 1 the children of branches
// referenced at level n. Each child cube edge is 512 / 4^level cm.
fn payload(export: &SnapshotExport) -> Result<Vec<Level>> {
    let mut levels = vec![Level::default()];
    let mut frontier = Vec::new();
    for &root in export.roots() {
        levels[0].count(root);
        if let ExportRef::Branch(index) = root {
            frontier.push(index);
        }
    }
    let mut visited = 0;
    while !frontier.is_empty() {
        let mut level = Level::default();
        let mut next = Vec::new();
        for index in frontier {
            let branch = export
                .branches()
                .get(index as usize)
                .ok_or("B01 export branch index out of range")?;
            visited += 1;
            level.branches += 1;
            let explicit = u64::from(branch.mask.count_ones());
            let first = branch.first_child as usize;
            let children = export
                .children()
                .get(first..first + explicit as usize)
                .ok_or("B01 export child span out of range")?;
            for &child in children {
                level.count(child);
                if let ExportRef::Branch(index) = child {
                    next.push(index);
                }
            }
            if branch.default_material == 0 {
                level.implicit_air += 64 - explicit;
            } else {
                level.implicit_solid += 64 - explicit;
            }
        }
        levels.push(level);
        frontier = next;
    }
    let explicit: u64 = levels[1..].iter().map(Level::explicit).sum();
    if visited != export.branches().len() || explicit != export.children().len() as u64 {
        return Err("B01 payload walk did not visit every branch and child once".into());
    }
    Ok(levels)
}

fn report_payload(levels: &[Level], export: &SnapshotExport) {
    for (depth, level) in levels.iter().enumerate() {
        let edge = 512 >> (2 * depth);
        eprintln!(
            "payload level={depth} child_edge_cm={edge} branches={} explicit={} air={} solid={} \
             branch_refs={} leaf_refs={} unknown={} implicit_air={} implicit_solid={}",
            level.branches,
            level.explicit(),
            level.air,
            level.solid,
            level.branch_refs,
            level.leaf_refs,
            level.unknown,
            level.implicit_air,
            level.implicit_solid
        );
    }
    eprintln!(
        "payload bytes roots={} branches={} children={} leaves={}",
        4 * export.roots().len(),
        16 * export.branches().len(),
        4 * export.children().len(),
        export.leaves().len()
    );
}

/// Measure every orbit and the seams at both anchors, requiring identical
/// counts and the recorded GPU probe totals.
pub(super) fn run(prepared: &Prepared) -> Result<()> {
    for export in [&prepared.a, &prepared.b] {
        report_payload(&payload(export)?, export);
    }
    let mut sets = Vec::new();
    for radius in [200, 1000, 5000] {
        sets.push((format!("radius_cm={radius}"), rays::orbit(radius)?));
    }
    sets.push(("seams".into(), rays::seams().to_vec()));
    for ((label, segments), gpu) in sets.iter().zip(GPU_PROBES) {
        let near = walks(&prepared.near, segments)?;
        if near != walks(&prepared.far, segments)? {
            return Err(format!("B09 translation changed the {label} counts").into());
        }
        if near.probes != gpu {
            return Err(
                format!("{label}: CPU probes {} differ from GPU {gpu}", near.probes).into(),
            );
        }
        report(label, &near);
        if label != "seams" {
            let tiles: BTreeSet<_> = near
                .hit_cells
                .iter()
                .map(|cell| cell.map(|c| c.div_euclid(TILE_CM)))
                .collect();
            eprintln!(
                "surface {label} hit_cells={} hit_tiles={} exposed_unit_faces={EXPOSED_FACES} \
                 top_tiles={TOP_TILES} tiles_reached={:.3}%",
                near.hit_cells.len(),
                tiles.len(),
                100.0 * tiles.len() as f64 / TOP_TILES as f64
            );
        }
    }
    eprintln!("B01/B09 CPU measurements: probe totals match the GPU at both anchors");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(start: [i64; 3], delta: [i32; 3]) -> Segment {
        Segment { start, delta }
    }

    #[test]
    fn a_straight_walk_stops_before_the_excluded_endpoint() {
        let q = Q as i32;
        let ray = segment([0, Q / 2, Q / 2], [3 * q, 0, 0]);
        assert_eq!(flat_cells(ray, None, 1), 3);
        assert_eq!(flat_cells(ray, None, 32), 1);
        let reverse = segment([3 * Q, Q / 2, Q / 2], [-3 * q, 0, 0]);
        assert_eq!(flat_cells(reverse, None, 1), 3);
    }

    #[test]
    fn tied_crossings_advance_together() {
        let q = Q as i32;
        let diagonal = segment([Q / 2, Q / 2, Q / 2], [2 * q, 2 * q, 0]);
        assert_eq!(flat_cells(diagonal, None, 1), 3);
        let skew = segment([Q / 2, Q / 4, Q / 2], [2 * q, 2 * q, 0]);
        assert_eq!(flat_cells(skew, None, 1), 5);
    }

    #[test]
    fn a_negative_start_on_a_plane_begins_in_the_lower_cell() {
        let ray = segment([Q, Q / 2, Q / 2], [-(Q as i32) / 2, 0, 0]);
        assert_eq!(flat_cells(ray, None, 1), 1);
        let across = segment([Q, Q / 2, Q / 2], [-(Q as i32) - 1, 0, 0]);
        assert_eq!(flat_cells(across, None, 1), 2);
    }

    // The tied seam reaches the top face exactly when it crosses X.
    #[test]
    fn a_hit_walk_includes_its_entry_crossing() -> Result<()> {
        let tied = rays::seams()[1];
        let entry = tied.entry()?.ok_or("seam must hit")?;
        assert_eq!(flat_cells(tied, Some(&entry), 1), 513);
        assert_eq!(flat_cells(tied, Some(&entry), 32), 17);
        assert_eq!(flat_cells(tied, Some(&entry), 512), 2);
        Ok(())
    }

    #[test]
    fn percentiles_read_the_cumulative_histogram() {
        let histogram = [0, 2, 5, 3];
        assert_eq!(percentile(&histogram, 10, 0.5), 2);
        assert_eq!(percentile(&histogram, 10, 0.95), 3);
        assert_eq!(percentile(&histogram, 10, 0.2), 1);
    }
}
