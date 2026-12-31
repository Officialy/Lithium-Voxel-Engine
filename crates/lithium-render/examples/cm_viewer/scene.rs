//! Viewer-only edits of the shared, CPU-checked frame and bars.

#[path = "../support/cm_pack.rs"]
mod cm_pack;

use super::cm_preview::{self, Result};
pub(super) use cm_pack::pack;
use lithium_core::cm_tree::{TreeSnapshot, TreeWorld};

/// The writer stages proposals. The frame owner holds the last accepted snapshot.
pub(super) struct Scene {
    world: TreeWorld,
    bar_present: bool,
    unknown: TreeSnapshot,
}

impl Scene {
    /// Build the same verified geometry as the offscreen captures.
    pub(super) fn new() -> Result<Self> {
        let (world, unknown) = cm_preview::checked_world()?;
        Ok(Self {
            world,
            bar_present: true,
            unknown,
        })
    }

    /// Set an absolute state so a rejected export or upload can be retried safely.
    /// The all-unknown view leaves the editable world intact.
    pub(super) fn stage(&mut self, bar_present: bool, missing: bool) -> Result<TreeSnapshot> {
        if missing {
            return Ok(self.unknown.clone());
        }
        if bar_present != self.bar_present {
            // The third spindle is the four-centimetre bar.
            cm_preview::set_spindle(&mut self.world, 2, bar_present)?;
            self.bar_present = bar_present;
        }
        Ok(self.world.snapshot())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::centimetres::{RegionKey, WorldVoxel};
    use lithium_core::cm_tree::{CellBox, ExportWindow, Query};

    #[test]
    fn bar_edit_is_exact_across_the_region_seam_and_restores_the_export() -> Result<()> {
        let mut scene = Scene::new()?;
        let window = ExportWindow::new(RegionKey::new([0; 3])?, [2; 3])?;
        let bar = CellBox::new([578, 492, 480], [582, 628, 484])?;
        let original = scene.stage(true, false)?;
        let removed = scene.stage(false, false)?;
        let restored = scene.stage(true, false)?;

        assert_eq!(removed.revision(), original.revision() + 1);
        assert_eq!(restored.revision(), removed.revision() + 1);
        assert_eq!(original.present_count(bar, 8192), Query::Ready(4 * 136 * 4));
        assert_eq!(removed.present_count(bar, 8192), Query::Ready(0));
        let original = pack(&original, window)?;
        assert_ne!(pack(&removed, window)?.words(), original.words());
        assert_eq!(pack(&restored, window)?.words(), original.words());
        Ok(())
    }

    #[test]
    fn rejected_export_and_unknown_view_preserve_the_last_published_snapshot() -> Result<()> {
        let mut scene = Scene::new()?;
        let published = scene.stage(true, false)?;
        let candidate = scene.stage(false, false)?;
        let oversized = ExportWindow::new(RegionKey::new([0; 3])?, [3, 2, 2])?;
        assert!(pack(&candidate, oversized).is_err());

        let point = WorldVoxel::new([578, 550, 482])?;
        assert_eq!(published.voxel(point), Query::Ready(4));
        let missing = scene.stage(false, true)?;
        assert_eq!(missing.voxel(point), Query::Pending(point.split().0));
        let retry = scene.stage(false, false)?;
        assert_eq!(retry.revision(), candidate.revision());
        assert_eq!(retry.voxel(point), Query::Ready(0));
        assert_eq!(scene.stage(true, false)?.voxel(point), Query::Ready(4));
        Ok(())
    }
}
