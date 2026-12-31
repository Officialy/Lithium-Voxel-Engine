//! Immutable fixture and CPU Vulkan adapter shared by the offscreen previews.

#[path = "cm_fixture.rs"]
mod cm_fixture;
#[path = "cm_software.rs"]
mod cm_software;

pub(super) use cm_fixture::Result;
pub(super) use cm_software::software_device;
use lithium_core::cm_tree::TreeSnapshot;

/// Keep only the verified, fully materialized view for static captures.
pub(super) fn fixture() -> Result<TreeSnapshot> {
    let (world, _) = cm_fixture::checked_world()?;
    Ok(world.snapshot())
}
