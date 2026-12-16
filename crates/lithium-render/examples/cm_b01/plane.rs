//! Layered plane geometry for the B01/B09 benchmark and interactive scenes.

use super::Result;
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WORLD_LIMIT_CM};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{CellBox, ExportWindow, TreeLimits, TreeWorld};

pub(super) const REGIONS: [u32; 3] = [24, 11, 24];
pub(super) const CENTER: [i64; 3] = [6160, 2560, 6160];
pub(super) const HALF_EDGE: i64 = 6000;
pub(super) const THICKNESS: i64 = 32;
// The local [160, 12160) footprint intersects 24 roots and 94 cubes of
// width 128 cm on each horizontal axis. Each layer fills 375² whole cubes.
pub(super) const SUBTREES: usize = 94 * 94;
pub(super) const BRANCHES: usize = 24 * 24 + SUBTREES;
pub(super) const TILES: usize = 375 * 375;
pub(super) const LAYER_WORK: usize = BRANCHES + TILES;

/// Benchmark windows near the origin and against the world limits.
pub(super) fn windows() -> Result<[ExportWindow; 2]> {
    let edge = WORLD_LIMIT_CM / REGION_EDGE_CM;
    let near = RegionKey::new([-12, -5, -12])?;
    let far = RegionKey::new([edge - 24, edge - 11, -edge])?;
    Ok([
        ExportWindow::new(near, REGIONS)?,
        ExportWindow::new(far, REGIONS)?,
    ])
}

pub(super) fn layer_min(window: ExportWindow, material: u8) -> [i64; 3] {
    let [x, y, z] = window.anchor_cm();
    [
        x + CENTER[0] - HALF_EDGE,
        y + CENTER[1] - (4 - i64::from(material)) * THICKNESS,
        z + CENTER[2] - HALF_EDGE,
    ]
}

pub(super) fn layer(window: ExportWindow, material: u8) -> Result<CellBox> {
    let [x, y, z] = layer_min(window, material);
    Ok(CellBox::new(
        [x, y, z],
        [x + 2 * HALF_EDGE, y + THICKNESS, z + 2 * HALF_EDGE],
    )?)
}

/// Materialize the complete air margin before filling the three solid layers.
pub(super) fn build(window: ExportWindow, limits: TreeLimits) -> Result<TreeWorld> {
    if window.regions() != REGIONS {
        return Err("B01 requires the complete root window".into());
    }
    let mut world = TreeWorld::new(RegistryKey([0xb1; 32]), limits);
    let [rx, ry, rz] = window.anchor_cm().map(|cm| cm.div_euclid(REGION_EDGE_CM));
    let [nx, ny, nz] = REGIONS.map(i64::from);
    let mut revision = 0;
    for z in rz..rz + nz {
        for y in ry..ry + ny {
            for x in rx..rx + nx {
                revision = world.fill_region(revision, RegionKey::new([x, y, z])?, 0)?;
            }
        }
    }
    for id in 1..=3 {
        revision = world.fill_box(revision, layer(window, id)?, id, LAYER_WORK)?;
    }
    Ok(world)
}
