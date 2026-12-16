//! Full B06. Horizontal dimensions are X and Z, height is Y.
//! The wall between two mirrored wings spans all three floor slabs.

pub(super) mod churn;
pub(super) mod probes;
mod structure;

use super::{Result, Stage, script::Pattern};
use crate::city::{BRICK, FLOOR, FRAME};
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{CellBox, ExportWindow, TreeLimits, TreeSnapshot, TreeWorld};

pub(super) const REGIONS: [u32; 3] = [4, 2, 2];
pub(super) const NEAR: [i64; 3] = [-2, -1, -1];
const MIN: [i64; 3] = [24, 112, 8];
const MAX: [i64; 3] = [2024, 912, 1008];
const DRILL: [i64; 3] = [321, 257, 8];
const CUT_MIN: [i64; 3] = [1016, 112, 8];
const CUT_MAX: [i64; 3] = [1032, 912, 1008];
const BAYS: [i64; 6] = [152, 456, 760, 1144, 1448, 1752];
const SLABS: [i64; 3] = [112, 504, 896];
const THICKNESS: i64 = 16;
const OPENING: i64 = 144;

// Subtract two clear storeys in each wing, then the 24 openings
// including the extra 96 cm below each of the two front doors.
const ORIGINAL: u128 =
    2000 * 1000 * 800 - 2 * 976 * 968 * (800 - 3 * 16) - (24 * 144 * 144 + 2 * 96 * 144) * 16;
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
    if window.regions() != REGIONS {
        return Err("B06 requires all 16 regions".into());
    }
    let limits = TreeLimits {
        branches: 1 << 16,
        regions: 16,
        edits: THICKNESS as usize,
        leaf_entries: 64,
        leaf_bytes: 1 << 16,
    };
    let mut world = TreeWorld::new(RegistryKey([0xb6; 32]), limits);
    let origin = window.anchor_cm();
    let [rx, ry, rz] = origin.map(|v| v.div_euclid(REGION_EDGE_CM));
    let mut revision = 0;
    for z in rz..rz + 2 {
        for y in ry..ry + 2 {
            for x in rx..rx + 4 {
                revision = world.fill_region(revision, RegionKey::new([x, y, z])?, 0)?;
            }
        }
    }
    let global = |p: [i64; 3]| std::array::from_fn(|i| origin[i] + p[i]);
    let mut fill = |min, max, id| -> Result<()> {
        let bounds = CellBox::new(global(min), global(max))?;
        revision = world.fill_box(revision, bounds, id, 1 << 20)?;
        Ok(())
    };
    for x in [24, 2008] {
        fill([x, 112, 8], [x + THICKNESS, 912, 1008], BRICK)?;
    }
    for z in [8, 992] {
        fill([40, 112, z], [2008, 912, z + THICKNESS], BRICK)?;
        for x in BAYS {
            let sill = if z == 8 && matches!(x, 456 | 1448) {
                128
            } else {
                224
            };
            for (bottom, top) in [(sill, 368), (608, 752)] {
                fill([x, bottom, z], [x + OPENING, top, z + THICKNESS], 0)?;
            }
        }
    }
    for y in SLABS {
        fill([24, y, 8], [2024, y + THICKNESS, 1008], FLOOR)?;
    }
    fill(CUT_MIN, CUT_MAX, FRAME)?;
    Ok(world)
}

/// Each interval is homogeneous in occupancy, including the one-cell
/// bore. The snapshot must independently confirm every interval box.
fn planes() -> [Vec<i64>; 3] {
    let mut x = vec![24, 40, 321, 322, 1016, 1032, 2008, 2024];
    for bay in BAYS {
        x.extend([bay, bay + OPENING]);
    }
    x.sort_unstable();
    let y = vec![112, 128, 224, 257, 258, 368, 504, 520, 608, 752, 896, 912];
    let z = vec![8, 24, 992, 1008];
    [x, y, z]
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
