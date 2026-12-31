//! Shared camera producer and exact per-pixel oracle for Q12 captures.

use super::cm_preview::Result;
use glam::{DVec3, UVec2};
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::RayOrigin;
use lithium_core::cm_tree::{ExportWindow, TreeSnapshot};
use lithium_render::Camera;
use lithium_render::cm_camera::{PerspectiveQ12, PerspectiveSample};
use lithium_render::cm_gpu::CmHit;

#[path = "cm_compare.rs"]
mod cm_compare;

pub(super) fn camera(
    window: ExportWindow,
    cell: [i64; 3],
    fraction: [f64; 3],
    size: UVec2,
    range_cm: f64,
) -> Result<PerspectiveQ12> {
    let origin = RayOrigin::new(WorldVoxel::new(cell)?, fraction)?;
    // These fixture-local values determine the view orientation only.
    // The split RayOrigin remains the authority for the ray positions.
    let local = DVec3::from_array(cell.map(|value| value as f64)) + DVec3::from_array(fraction);
    let toward = (DVec3::new(560.0, 555.0, 560.0) - local).normalize();
    let mut view = Camera::new(
        DVec3::ZERO,
        (-toward.x).atan2(-toward.z) as f32,
        toward.y.asin() as f32,
    );
    view.fov_x = 60_f32.to_radians();
    Ok(PerspectiveQ12::new(window, origin, view, size, range_cm)?)
}

pub(super) fn compare_pixel(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    sample: &PerspectiveSample,
    gpu: CmHit,
) -> std::result::Result<(), String> {
    cm_compare::compare(snapshot, window, sample.input, &sample.exact, gpu)
}
