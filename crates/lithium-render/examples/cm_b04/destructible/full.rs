//! Full B06. Horizontal dimensions are X and Z, height is Y.
//! The wall between two mirrored wings spans all three floor slabs.

pub(super) mod churn;
mod geometry;
pub(super) mod probes;
mod structure;

use super::{Result, Stage, script::Pattern};
use crate::city::{BRICK, FLOOR, FRAME};
use geometry::{CUT_MAX, CUT_MIN, DRILL, MAX, MIN, ORIGINAL, SLABS, THICKNESS, planes};
pub(super) use geometry::{NEAR, REGIONS};
use lithium_core::cm_tree::{ExportWindow, TreeLimits, TreeSnapshot, TreeWorld};

pub(super) const PATTERN: Pattern = Pattern {
    drill: DRILL,
    depth: THICKNESS,
    lo: CUT_MIN,
    hi: CUT_MAX,
    restore: FRAME,
    original: ORIGINAL,
    drill_root: [0, 0, 0],
    cut_roots: &[
        [1, 0, 0],
        [2, 0, 0],
        [1, 1, 0],
        [2, 1, 0],
        [1, 0, 1],
        [2, 0, 1],
        [1, 1, 1],
        [2, 1, 1],
    ],
};

/// Independent local membership function for the ray and lookup oracles.
pub(super) fn material(p: [i64; 3]) -> u8 {
    if (0..3).any(|i| !(MIN[i]..MAX[i]).contains(&p[i])) {
        return 0;
    }
    let [x, y, z] = p;
    if (1016..1032).contains(&x) {
        return FRAME;
    }
    if SLABS
        .iter()
        .any(|&start| (start..start + THICKNESS).contains(&y))
    {
        return FLOOR;
    }
    if !(40..2008).contains(&x) {
        return BRICK;
    }
    if (24..992).contains(&z) {
        return 0;
    }
    // Mirror the right wing through the plane x=1024, on cell centres.
    let u = x.min(2047 - x);
    let bay = (152..296).contains(&u) || (456..600).contains(&u) || (760..904).contains(&u);
    let door = z < 24 && (456..600).contains(&u) && (128..224).contains(&y);
    if door || (bay && ((224..368).contains(&y) || (608..752).contains(&y))) {
        0
    } else {
        BRICK
    }
}

pub(super) fn build(window: ExportWindow) -> Result<TreeWorld> {
    let limits = TreeLimits {
        branches: 1 << 16,
        regions: 16,
        edits: THICKNESS as usize,
        leaf_entries: 64,
        leaf_bytes: 1 << 16,
    };
    geometry::build(window, limits)
}

pub(super) fn components(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    stage: Stage,
) -> Result<Vec<u128>> {
    let sizes = structure::components(snapshot, window, &planes())?;
    let wing = (ORIGINAL - 16 * 800 * 1000) / 2;
    let expected = if stage == Stage::Cut {
        vec![wing - THICKNESS as u128, wing]
    } else {
        vec![stage.cells(&PATTERN)]
    };
    if sizes != expected {
        return Err(format!("B06 {stage:?} components {sizes:?}, expected {expected:?}").into());
    }
    Ok(sizes)
}
