//! One B03 tree defined by an integer membership function, and its
//! generation into a complete eight-root window.
//!
//! Coordinates are centimetres relative to the tree base, the first cell
//! above the ground at the trunk centre. Translating the base by whole
//! leaves (8 cm) translates every mixed leaf unchanged, so repeated trees
//! intern to shared leaf content.

use super::Result;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_leaf::DenseLeaf;
use lithium_core::cm_scale::{LEAF_CELL_COUNT, REGION_EDGE_CM};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{ExportWindow, REGION_GENERATION_WORK, TreeLimits, TreeWorld};

pub(super) const SOIL: u8 = 1;
pub(super) const BARK: u8 = 2;
pub(super) const LEAF: u8 = 3;

const GROUND_DEPTH: i64 = 8;
const TRUNK_HALF: i64 = 6;
const TRUNK_TOP: i64 = 300;
const BRANCH_Y: i64 = 240;
const BRANCH_REACH: i64 = 120;
const CANOPY_Y: i64 = 330;
const CANOPY_XZ: i64 = 150;
const CANOPY_HALF_HEIGHT: i64 = 100;

/// Canopy leaf sheets are the 1 cm planes `x + 2y + 3z ≡ 0 (mod 17)`,
/// perforated where `2x + 11y + 7z ≡ 0 (mod 5)`.
fn leaf_sheet([x, y, z]: [i64; 3]) -> bool {
    (x + 2 * y + 3 * z).rem_euclid(17) == 0 && (2 * x + 11 * y + 7 * z).rem_euclid(5) != 0
}

fn in_canopy([x, y, z]: [i64; 3]) -> bool {
    let (a, b) = (
        CANOPY_XZ * CANOPY_XZ,
        CANOPY_HALF_HEIGHT * CANOPY_HALF_HEIGHT,
    );
    let dy = y - CANOPY_Y;
    (x * x + z * z) * b + dy * dy * a <= a * b
}

/// Material of the cell whose minimum corner is `p`, relative to the base.
/// Wood takes precedence over leaves; everything else is air.
pub(super) fn material_at(p: [i64; 3]) -> u8 {
    let [x, y, z] = p;
    if (-GROUND_DEPTH..0).contains(&y) {
        return SOIL;
    }
    let trunk = |v: i64| (-TRUNK_HALF..TRUNK_HALF).contains(&v);
    if trunk(x) && trunk(z) && (0..TRUNK_TOP).contains(&y) {
        return BARK;
    }
    let rod = |v: i64| (-1..1).contains(&v);
    let reach = |v: i64| v.abs() < BRANCH_REACH;
    if (BRANCH_Y..BRANCH_Y + 2).contains(&y) && ((rod(z) && reach(x)) || (rod(x) && reach(z))) {
        return BARK;
    }
    if in_canopy(p) && leaf_sheet(p) {
        return LEAF;
    }
    0
}

/// Half-open bounds of the trunk, branches and canopy relative to the
/// base. Outside them only the ground slab is solid.
pub(super) const TREE_BOX: [[i64; 3]; 2] = [
    [-CANOPY_XZ, 0, -CANOPY_XZ],
    [
        CANOPY_XZ + 1,
        CANOPY_Y + CANOPY_HALF_HEIGHT + 1,
        CANOPY_XZ + 1,
    ],
];
/// Ground cells per square centimetre of footprint.
pub(super) const GROUND_DEPTH_CM: i64 = GROUND_DEPTH;

/// Non-air cells of `material_at` inside [`TREE_BOX`], counted cell by cell.
pub(super) fn tree_cells() -> u128 {
    let [min, max] = TREE_BOX;
    let mut count = 0;
    for z in min[2]..max[2] {
        for y in min[1]..max[1] {
            for x in min[0]..max[0] {
                count += u128::from(material_at([x, y, z]) != 0);
            }
        }
    }
    count
}

// Whether a leaf with minimum `p` can contain anything but air: the
// ground slab, or the box around the trunk, branches and canopy.
fn may_be_solid([x, y, z]: [i64; 3]) -> bool {
    let overlaps = |min: i64, lo: i64, hi: i64| min < hi && min + 8 > lo;
    let reach = CANOPY_XZ.max(BRANCH_REACH);
    overlaps(y, -GROUND_DEPTH, 0)
        || (overlaps(x, -reach, reach + 1)
            && overlaps(z, -reach, reach + 1)
            && overlaps(y, 0, CANOPY_Y + CANOPY_HALF_HEIGHT + 1))
}

/// The 8³ block at `min` relative to the base, in `x + 8y + 64z` order.
pub(super) fn leaf_block(min: [i64; 3]) -> DenseLeaf {
    if !may_be_solid(min) {
        return [0; LEAF_CELL_COUNT];
    }
    std::array::from_fn(|i| {
        let i = i as i64;
        material_at([min[0] + (i & 7), min[1] + ((i >> 3) & 7), min[2] + (i >> 6)])
    })
}

/// Generate every root of `window` from `material_at` with the tree base
/// at `base`, in window-local centimetres.
pub(super) fn build(window: ExportWindow, base: [i64; 3], limits: TreeLimits) -> Result<TreeWorld> {
    let mut world = TreeWorld::new(RegistryKey([0xb3; 32]), limits);
    let anchor = window.anchor_cm();
    let first = anchor.map(|cm| cm.div_euclid(REGION_EDGE_CM));
    let [nx, ny, nz] = window.regions().map(i64::from);
    let mut revision = 0;
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let offset = [x, y, z].map(|r| r * REGION_EDGE_CM);
                let key = RegionKey::new([first[0] + x, first[1] + y, first[2] + z])?;
                revision = world.generate_region(revision, key, REGION_GENERATION_WORK, |p| {
                    leaf_block(std::array::from_fn(|i| {
                        offset[i] + i64::from(p[i]) - base[i]
                    }))
                })?;
            }
        }
    }
    Ok(world)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wood_takes_precedence_and_sheets_are_thin() {
        assert_eq!(material_at([0, -1, 0]), SOIL);
        assert_eq!(material_at([0, -9, 0]), 0);
        assert_eq!(material_at([5, 299, -6]), BARK);
        assert_eq!(material_at([6, 100, 0]), 0);
        assert_eq!(material_at([119, 240, 0]), BARK);
        assert_eq!(material_at([120, 240, 0]), 0);
        // A sheet cell inside the canopy, its +x neighbour off the sheet
        // and a perforated sheet cell.
        let p = [17, 330, 1];
        assert!(leaf_sheet(p) && in_canopy(p));
        assert_eq!(material_at(p), LEAF);
        assert_eq!(material_at([18, 330, 1]), 0);
        assert_eq!((20 + 2 * 330) % 17, 0);
        assert_eq!(material_at([20, 330, 0]), 0);
        assert_eq!(material_at([0, 431, 0]), 0);
    }

    #[test]
    fn the_solid_bound_covers_every_solid_cell() {
        for y in (-16..448).step_by(8) {
            for x in (-160..160).step_by(8) {
                for z in [-160, -8, 0, 152] {
                    if !may_be_solid([x, y, z]) {
                        let any = (0..512).any(|i: i64| {
                            material_at([x + (i & 7), y + ((i >> 3) & 7), z + (i >> 6)]) != 0
                        });
                        assert!(!any, "{x} {y} {z}");
                    }
                }
            }
        }
    }
}
