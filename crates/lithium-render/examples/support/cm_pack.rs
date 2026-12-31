//! Shared export budget for the checked frame-and-bars scene.

use crate::cm_preview::Result;
use lithium_core::cm_tree::{ExportLimits, ExportWindow, TreeSnapshot};
use lithium_render::cm_gpu::PackedSnapshot;

/// Bound the intermediate export and the final upload independently.
pub(crate) fn pack(snapshot: &TreeSnapshot, window: ExportWindow) -> Result<PackedSnapshot> {
    let export = snapshot.export(
        window,
        ExportLimits {
            roots: 8,
            branches: 256,
            child_refs: 4096,
            leaves: 1024,
            leaf_bytes: 128 << 10,
        },
    )?;
    Ok(PackedSnapshot::new(&export, 65_536)?)
}
