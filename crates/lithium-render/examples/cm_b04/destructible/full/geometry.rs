//! The two-storey B06 building. Both consumers build the same 16 roots
//! before adding any air margin for an exterior camera.

use super::{BRICK, FLOOR, FRAME, Result};
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{CellBox, ExportWindow, TreeLimits, TreeWorld};

pub(crate) const REGIONS: [u32; 3] = [4, 2, 2];
pub(crate) const NEAR: [i64; 3] = [-2, -1, -1];
pub(crate) const MIN: [i64; 3] = [24, 112, 8];
pub(crate) const MAX: [i64; 3] = [2024, 912, 1008];
pub(crate) const DRILL: [i64; 3] = [321, 257, 8];
pub(crate) const CUT_MIN: [i64; 3] = [1016, 112, 8];
pub(crate) const CUT_MAX: [i64; 3] = [1032, 912, 1008];
pub(crate) const BAYS: [i64; 6] = [152, 456, 760, 1144, 1448, 1752];
pub(crate) const SLABS: [i64; 3] = [112, 504, 896];
pub(crate) const THICKNESS: i64 = 16;
pub(crate) const OPENING: i64 = 144;

// Subtract two clear storeys in each wing, then the 24 openings
// including the extra 96 cm below each of the two front doors.
pub(crate) const ORIGINAL: u128 =
    2000 * 1000 * 800 - 2 * 976 * 968 * (800 - 3 * 16) - (24 * 144 * 144 + 2 * 96 * 144) * 16;

pub(super) fn build(window: ExportWindow, limits: TreeLimits) -> Result<TreeWorld> {
    if window.regions() != REGIONS {
        return Err("B06 requires all 16 regions".into());
    }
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
    let [left, bottom, front] = MIN;
    let [right, top, back] = MAX;
    for x in [left, right - THICKNESS] {
        fill([x, bottom, front], [x + THICKNESS, top, back], BRICK)?;
    }
    for z in [front, back - THICKNESS] {
        fill(
            [left + THICKNESS, bottom, z],
            [right - THICKNESS, top, z + THICKNESS],
            BRICK,
        )?;
        for x in BAYS {
            let sill = if z == front && matches!(x, 456 | 1448) {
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
        fill([left, y, front], [right, y + THICKNESS, back], FLOOR)?;
    }
    fill(CUT_MIN, CUT_MAX, FRAME)?;
    Ok(world)
}

/// Each interval is homogeneous in occupancy, including the one-cell
/// bore. The snapshot must independently confirm every interval box.
pub(super) fn planes() -> [Vec<i64>; 3] {
    let mut x = vec![24, 40, 321, 322, 1016, 1032, 2008, 2024];
    for bay in BAYS {
        x.extend([bay, bay + OPENING]);
    }
    x.sort_unstable();
    let y = vec![112, 128, 224, 257, 258, 368, 504, 520, 608, 752, 896, 912];
    let z = vec![8, 24, 992, 1008];
    [x, y, z]
}
