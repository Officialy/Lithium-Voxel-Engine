//! Known finite centimetre laboratory geometry and an exact camera.

use super::Result;
use glam::{DVec3, UVec2};
use lithium_core::{
    centimetres::{RegionKey, WorldVoxel},
    cm_ray::RayOrigin,
    cm_store::RegistryKey,
    cm_tree::{CellBox, ExportLimits, ExportWindow, TreeLimits, TreeSnapshot, TreeWorld},
};
use lithium_render::{Camera, cm_camera::PerspectiveQ12, cm_gpu::PackedSnapshot};

pub(super) fn window() -> Result<ExportWindow> {
    Ok(ExportWindow::new(RegionKey::new([-1, 0, -1])?, [2; 3])?)
}

pub(super) fn snapshot() -> Result<TreeSnapshot> {
    let mut world = TreeWorld::new(
        RegistryKey([0x74; 32]),
        TreeLimits {
            leaf_bytes: 32 << 20,
            leaf_entries: 65_536,
            branches: 65_536,
            regions: 8,
            edits: 65_536,
        },
    );
    for z in -1..1 {
        for y in 0..2 {
            for x in -1..1 {
                world.fill_region(world.snapshot().revision(), RegionKey::new([x, y, z])?, 0)?;
            }
        }
    }
    for (min, max, id) in [
        ([-500, 0, -500], [500, 12, 500], 1),
        ([-100, 12, -100], [-88, 220, 100], 2),
        ([88, 12, -100], [100, 220, 100], 2),
        ([-100, 208, -100], [100, 220, 100], 2),
        ([-50, 12, -100], [-48, 208, -96], 3),
        ([0, 12, -100], [1, 208, -96], 3),
        ([48, 12, -100], [52, 208, -96], 3),
    ] {
        world.fill_box(
            world.snapshot().revision(),
            CellBox::new(min, max)?,
            id,
            1_000_000,
        )?;
    }
    Ok(world.snapshot())
}

pub(super) fn camera(window: ExportWindow, size: UVec2) -> Result<PerspectiveQ12> {
    let position = DVec3::new(-380.0, 280.0, -380.0);
    let direction = (DVec3::new(0.0, 360.0, 0.0) - position).normalize();
    let mut camera = Camera::new(
        DVec3::ZERO,
        (-direction.x).atan2(-direction.z) as f32,
        direction.y.asin() as f32,
    );
    camera.fov_x = 60_f32.to_radians();
    Ok(PerspectiveQ12::new(
        window,
        RayOrigin::new(WorldVoxel::new([-380, 280, -380])?, [0.0; 3])?,
        camera,
        size,
        900.0,
    )?)
}

pub(super) fn pack(snapshot: &TreeSnapshot, window: ExportWindow) -> Result<PackedSnapshot> {
    let export = snapshot.export(
        window,
        ExportLimits {
            roots: 8,
            branches: 65_536,
            child_refs: 1 << 20,
            leaves: 65_536,
            leaf_bytes: 32 << 20,
        },
    )?;
    Ok(PackedSnapshot::new(&export, 16 << 20)?)
}
