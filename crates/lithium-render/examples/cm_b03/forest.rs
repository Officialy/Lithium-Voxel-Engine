//! The B03 forest: the stage-1 tree repeated on a 4 m grid over a 64 m
//! footprint in a 13 × 4 × 13-root wide window. The trees stand on the
//! third root row; the rows below and above are air, so 10 m ground-walk
//! rays stay inside the window whether they fall or rise.
//!
//! Every tree base is a multiple of 8 cm, so each tree's leaves are the
//! same blocks. They are computed once from `tree::material_at` and reused.
//! Roots without trees are filled, not generated.

use super::Result;
use super::tree;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_leaf::DenseLeaf;
use lithium_core::cm_scale::{LEAF_CELL_COUNT, REGION_EDGE_CM};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{CellBox, ExportWindow, REGION_GENERATION_WORK, TreeLimits, TreeWorld};
use std::collections::BTreeMap;

pub(super) const REGIONS: [u32; 3] = [13, 4, 13];
pub(super) const TREES: i64 = 16;
pub(super) const SPACING: i64 = 400;
/// Local minimum of the footprint on X and Z; tree `i` stands at
/// `FOOTPRINT + SPACING / 2 + SPACING * i`.
pub(super) const FOOTPRINT: i64 = 128;
/// Local height of every tree base: the bottom of the third root row.
pub(super) const BASE_Y: i64 = 1024;
const TREE_ROW: i64 = BASE_Y / REGION_EDGE_CM;

/// The non-air 8³ blocks of one tree, keyed by their minimum relative to
/// the tree base. Every other block within a grid cell is air.
pub(super) struct TreeBlocks(BTreeMap<[i64; 3], DenseLeaf>);

impl TreeBlocks {
    pub fn new() -> Self {
        let [lo, hi] = tree::TREE_BOX;
        let first = lo.map(|v| v.div_euclid(8) * 8);
        let mut blocks = BTreeMap::new();
        for z in (first[2]..hi[2]).step_by(8) {
            for y in (first[1]..hi[1]).step_by(8) {
                for x in (first[0]..hi[0]).step_by(8) {
                    let block = tree::leaf_block([x, y, z]);
                    if block != [0; LEAF_CELL_COUNT] {
                        blocks.insert([x, y, z], block);
                    }
                }
            }
        }
        Self(blocks)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// The tree grid cell containing local `x` or `z`, and the offset of `v`
/// from that tree's base, if `v` lies in the footprint.
fn tree_axis(v: i64) -> Option<(i64, i64)> {
    let cell = (v - FOOTPRINT).div_euclid(SPACING);
    (0..TREES)
        .contains(&cell)
        .then(|| (cell, v - (FOOTPRINT + SPACING / 2 + SPACING * cell)))
}

/// Material of the window-local cell `p`: the ground slab everywhere, and
/// the tree of the grid cell containing it above the ground.
pub(super) fn material(p: [i64; 3]) -> u8 {
    let rel_y = p[1] - BASE_Y;
    match (tree_axis(p[0]), tree_axis(p[2])) {
        (Some((_, x)), Some((_, z))) => tree::material_at([x, rel_y, z]),
        // Outside the footprint only the ground slab.
        _ if (-tree::GROUND_DEPTH_CM..0).contains(&rel_y) => tree::SOIL,
        _ => 0,
    }
}

/// Generate the forest in `window`: air roots for every other row, one
/// ground slab fill, then the tree row from the cached tree blocks.
pub(super) fn build(
    window: ExportWindow,
    blocks: &TreeBlocks,
    limits: TreeLimits,
) -> Result<TreeWorld> {
    if window.regions() != REGIONS {
        return Err("the B03 forest requires its 13 × 4 × 13 window".into());
    }
    let mut world = TreeWorld::new(RegistryKey([0xb3; 32]), limits);
    let anchor = window.anchor_cm();
    let first = anchor.map(|cm| cm.div_euclid(REGION_EDGE_CM));
    let [nx, _, nz] = REGIONS.map(i64::from);
    let mut revision = 0;
    for row in [0, 1, 3] {
        for z in 0..nz {
            for x in 0..nx {
                let key = RegionKey::new([first[0] + x, first[1] + row, first[2] + z])?;
                revision = world.fill_region(revision, key, 0)?;
            }
        }
    }
    let extent = window.extent_cm().map(i64::from);
    let ground = CellBox::new(
        [
            anchor[0],
            anchor[1] + BASE_Y - tree::GROUND_DEPTH_CM,
            anchor[2],
        ],
        [
            anchor[0] + extent[0],
            anchor[1] + BASE_Y,
            anchor[2] + extent[2],
        ],
    )?;
    revision = world.fill_box(revision, ground, tree::SOIL, 1 << 20)?;
    for z in 0..nz {
        for x in 0..nx {
            let key = RegionKey::new([first[0] + x, first[1] + TREE_ROW, first[2] + z])?;
            let offset = [x * REGION_EDGE_CM, BASE_Y, z * REGION_EDGE_CM];
            revision = world.generate_region(revision, key, REGION_GENERATION_WORK, |p| {
                let local: [i64; 3] = std::array::from_fn(|i| offset[i] + i64::from(p[i]));
                match (tree_axis(local[0]), tree_axis(local[2])) {
                    (Some((_, x)), Some((_, z))) => blocks
                        .0
                        .get(&[x, local[1] - BASE_Y, z])
                        .copied()
                        .unwrap_or([0; LEAF_CELL_COUNT]),
                    _ => [0; LEAF_CELL_COUNT],
                }
            })?;
        }
    }
    Ok(world)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_cells_hold_one_tree_each_and_bases_align_to_leaves() {
        assert_eq!(tree_axis(FOOTPRINT - 1), None);
        assert_eq!(tree_axis(FOOTPRINT), Some((0, -SPACING / 2)));
        assert_eq!(tree_axis(FOOTPRINT + SPACING / 2), Some((0, 0)));
        assert_eq!(
            tree_axis(FOOTPRINT + TREES * SPACING - 1),
            Some((15, SPACING / 2 - 1))
        );
        assert_eq!(tree_axis(FOOTPRINT + TREES * SPACING), None);
        assert_eq!((FOOTPRINT + SPACING / 2) % 8, 0);
        assert_eq!(SPACING % 8, 0);
        // Canopies stay inside their own grid cell.
        let [lo, hi] = tree::TREE_BOX;
        assert!(lo[0] >= -SPACING / 2 && hi[0] <= SPACING / 2);
        // The footprint and canopies fit inside the window.
        let edge = i64::from(REGIONS[0]) * REGION_EDGE_CM;
        assert!(FOOTPRINT + TREES * SPACING <= edge);
        assert_eq!(material([0, BASE_Y - 1, 0]), tree::SOIL);
        assert_eq!(
            material([
                FOOTPRINT + SPACING / 2,
                BASE_Y + 10,
                FOOTPRINT + SPACING / 2
            ]),
            tree::BARK
        );
    }
}
