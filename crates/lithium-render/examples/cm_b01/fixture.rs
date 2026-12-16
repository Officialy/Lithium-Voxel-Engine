//! Full B01 geometry. Translating the integer window also translates every layer.

use super::{CENTER, HALF_EDGE, REGIONS, Result};
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WorldVoxel};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{
    CellBox, ExportError, ExportLimits, ExportRef, ExportWindow, Query, SnapshotExport, TreeLimits,
    TreeSnapshot, TreeWorld,
};

const THICKNESS: i64 = 32;
// Top and bottom 12000² each, plus 4 directions × 3 layers × 12000 × 32.
const EXTERIOR_FACES: i64 = 2 * 144_000_000 + 12 * 384_000;
const ROOTS: usize = (REGIONS[0] * REGIONS[1] * REGIONS[2]) as usize;
// The local [160, 12160) footprint intersects 24 roots and 94 cubes of
// width 128 cm on each horizontal axis. Each layer fills 375² whole cubes.
const SUBTREES: usize = 94 * 94;
const BRANCHES: usize = 24 * 24 + SUBTREES;
const TILES: usize = 375 * 375;
const LAYER_WORK: usize = BRANCHES + TILES;
const COPIED: ExportLimits = ExportLimits {
    roots: ROOTS,
    branches: BRANCHES,
    // The 128 cm cubes contain at least as much air as any one material.
    // Air wins ties, so all three layers are explicit uniform children.
    child_refs: SUBTREES + 3 * TILES,
    leaves: 0,
    leaf_bytes: 0,
};
// On each horizontal axis a root has leading, interior and trailing
// forms. Its 128 cm children have only leading and full forms.
const COMPACT: ExportLimits = ExportLimits {
    branches: 3 * 3 + 2 * 2,
    child_refs: (3 + 4 + 3) * (3 + 4 + 3) + 3 * (3 + 4) * (3 + 4),
    ..COPIED
};

fn layer_min(window: ExportWindow, material: u8) -> [i64; 3] {
    let [x, y, z] = window.anchor_cm();
    [
        x + CENTER[0] - HALF_EDGE,
        y + CENTER[1] - (4 - i64::from(material)) * THICKNESS,
        z + CENTER[2] - HALF_EDGE,
    ]
}

fn layer(window: ExportWindow, material: u8) -> Result<CellBox> {
    let [x, y, z] = layer_min(window, material);
    Ok(CellBox::new(
        [x, y, z],
        [x + 2 * HALF_EDGE, y + THICKNESS, z + 2 * HALF_EDGE],
    )?)
}

/// Materialize the complete air margin before filling the three solid layers.
pub(super) fn build(window: ExportWindow) -> Result<TreeSnapshot> {
    if window.regions() != REGIONS {
        return Err("B01 requires the complete root window".into());
    }
    let mut world = TreeWorld::new(
        RegistryKey([0xb1; 32]),
        TreeLimits {
            regions: ROOTS,
            // A fill holds both the old and staged branches until publication.
            branches: 2 * BRANCHES,
            leaf_entries: 0,
            leaf_bytes: 0,
            edits: 0,
        },
    );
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
    Ok(world.snapshot())
}

// Every occupied tile is a complete 32 cm cube. Count one face per
// adjacent air tile, including neighbors across root and layer boundaries.
fn check_faces(snapshot: &TreeSnapshot, window: ExportWindow, id: u8) -> Result<[i64; 6]> {
    let [x, y, z] = layer_min(window, id);
    let offsets = (0..2 * HALF_EDGE).step_by(THICKNESS as usize);
    let mut faces = [0_i64; 6];
    for dz in offsets.clone() {
        for dx in offsets.clone() {
            let tile = [x + dx, y, z + dz];
            if snapshot.voxel(WorldVoxel::new(tile)?) != Query::Ready(id) {
                return Err(format!("B01 expected material {id} at {tile:?}").into());
            }
            for (face, count) in faces.iter_mut().enumerate() {
                let mut adjacent = tile;
                adjacent[face / 2] += if face % 2 == 0 { -THICKNESS } else { THICKNESS };
                match snapshot.voxel(WorldVoxel::new(adjacent)?) {
                    Query::Ready(0) => *count += THICKNESS * THICKNESS,
                    Query::Ready(_) => {}
                    _ => return Err("unresolved B01 tile neighbor".into()),
                }
            }
        }
    }
    let side = 384_000;
    let bottom = if id == 1 { 144_000_000 } else { 0 };
    let top = if id == 3 { 144_000_000 } else { 0 };
    if faces != [side, side, bottom, top, side, side] {
        return Err(format!("unexpected B01 exposed faces for material {id}: {faces:?}").into());
    }
    Ok(faces)
}

/// Check layer coverage and the surrounding air once per source tree.
pub(super) fn check(snapshot: &TreeSnapshot, window: ExportWindow) -> Result<()> {
    let min = window.anchor_cm();
    let max = std::array::from_fn(|i| min[i] + i64::from(window.extent_cm()[i]));
    let whole = CellBox::new(min, max)?;
    if snapshot.present_count(whole, ROOTS) != Query::Ready(13_824_000_000) {
        return Err("B01 expected 12000 × 12000 × 96 occupied cells".into());
    }
    // Faces in -X, +X, -Y, +Y, -Z, +Z order, summed over the three layers.
    let mut faces = [0; 6];
    for id in 1..=3 {
        let slab = layer(window, id)?;
        if snapshot.present_count(slab, LAYER_WORK) != Query::Ready(slab.volume()) {
            return Err(format!("B01 incomplete layer {id}").into());
        }
        let layer_faces = check_faces(snapshot, window, id)?;
        faces = std::array::from_fn(|i| faces[i] + layer_faces[i]);
    }
    if faces.iter().sum::<i64>() != EXTERIOR_FACES {
        return Err(format!("B01 exterior faces {faces:?} do not total {EXTERIOR_FACES}").into());
    }
    eprintln!("B01 exposed unit faces {faces:?} total {EXTERIOR_FACES}");
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Layout {
    Compact,
    Copied,
}

impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Copied => "copied",
        }
    }

    pub fn export(self, snapshot: &TreeSnapshot, window: ExportWindow) -> Result<SnapshotExport> {
        let (limits, export) = match self {
            Self::Compact => (COMPACT, snapshot.export_compact(window, COMPACT)?),
            Self::Copied => {
                let short = ExportLimits {
                    child_refs: COPIED.child_refs - 1,
                    ..COPIED
                };
                if !matches!(
                    snapshot.export(window, short),
                    Err(ExportError::ChildRefBudget)
                ) {
                    return Err("B01 expected a copied child-reference budget refusal".into());
                }
                (COPIED, snapshot.export(window, COPIED)?)
            }
        };
        if export.roots().len() != ROOTS
            || export.roots().contains(&ExportRef::Unknown)
            || export.branches().len() != limits.branches
            || export.children().len() != limits.child_refs
            || !export.leaves().is_empty()
        {
            return Err(format!(
                "B01 unexpected {} export shape or missing data",
                self.name()
            )
            .into());
        }
        Ok(export)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_budgets_count_distinct_subtrees() -> Result<()> {
        let window = crate::windows()?[0];
        let tree = build(window)?;
        let short = ExportLimits {
            branches: 12,
            ..COMPACT
        };
        assert!(matches!(
            tree.export_compact(window, short),
            Err(ExportError::BranchBudget)
        ));
        let short = ExportLimits {
            child_refs: 246,
            ..COMPACT
        };
        assert!(matches!(
            tree.export_compact(window, short),
            Err(ExportError::ChildRefBudget)
        ));
        let export = Layout::Compact.export(&tree, window)?;
        assert_eq!(
            (export.branches().len(), export.children().len()),
            (13, 247)
        );
        Ok(())
    }

    #[test]
    fn full_footprint_and_material_order_at_origin() -> Result<()> {
        let window = ExportWindow::new(RegionKey::new([-12, -5, -12])?, REGIONS)?;
        for (id, y) in [(1, -96), (2, -64), (3, -32)] {
            assert_eq!(
                layer(window, id)?,
                CellBox::new([-5984, y, -5984], [6016, y + 32, 6016])?
            );
        }
        Ok(())
    }
}
