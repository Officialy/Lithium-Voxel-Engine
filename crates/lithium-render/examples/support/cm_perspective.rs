//! Shared camera producer and exact per-pixel oracle for Q12 captures.

use super::cm_preview::Result;
use glam::{DVec3, UVec2};
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::RayOrigin;
use lithium_core::cm_tree::{ExportWindow, Query, TreeSnapshot};
use lithium_render::Camera;
use lithium_render::cm_camera::{PerspectiveQ12, PerspectiveSample};
use lithium_render::cm_gpu::{CmHit, CmStatus, Q12_TICKS_PER_CM};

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
    let input = sample.input;
    let failure = |reason: &str| format!("{reason}; input={input:?}; GPU={gpu:?}");
    if gpu.pad != 0 || gpu.probes > input.work || gpu.t_den == 0 {
        return Err(failure("invalid result metadata"));
    }
    let global = std::array::from_fn(|axis| window.anchor_cm()[axis] + i64::from(gpu.cell[axis]));
    match snapshot.raycast(&sample.exact, input.work as usize) {
        Query::Ready(None) => {
            if gpu.kind() != Some(CmStatus::Miss) || gpu.material != 0 {
                return Err(failure("CPU miss disagrees"));
            }
        }
        Query::Ready(Some(cpu)) => {
            let normals = cpu
                .faces
                .map_or([0; 3], |faces| faces.normals().map(i32::from));
            if gpu.kind() != Some(CmStatus::Hit)
                || global != cpu.cell.cm()
                || gpu.material != u32::from(cpu.material)
                || gpu.normal != normals
                || cpu.revision != snapshot.revision()
                || gpu.t_num >= gpu.t_den
            {
                return Err(failure(&format!("CPU hit disagrees: {cpu:?}")));
            }
            if normals == [0; 3] {
                if (gpu.t_num, gpu.t_den) != (0, 1) {
                    return Err(failure("initial solid hit must have parameter zero"));
                }
            } else {
                // Independent host-u64 equality, derived from the CPU hit
                // cell's entry planes. It does not use shader arithmetic
                // or a tolerance on a grazing or nearly tied event.
                for (axis, normal) in normals.into_iter().enumerate() {
                    if normal == 0 {
                        continue;
                    }
                    let delta = input.displacement_q12[axis];
                    let plane =
                        cpu.cell.cm()[axis] - window.anchor_cm()[axis] + i64::from(delta < 0);
                    let start = i64::from(input.cell[axis]);
                    let fraction = i64::from(input.fraction_q12[axis]);
                    let scale = i64::from(Q12_TICKS_PER_CM);
                    let numerator = if delta > 0 {
                        scale * (plane - start) - fraction
                    } else {
                        scale * (start - plane) + fraction
                    };
                    let denominator = u64::from(delta.unsigned_abs());
                    if !(0..=1024 * scale).contains(&numerator)
                        || denominator == 0
                        || u64::from(gpu.t_num) * denominator
                            != numerator as u64 * u64::from(gpu.t_den)
                    {
                        return Err(failure("exact entry parameter disagrees"));
                    }
                }
            }
        }
        Query::Pending(expected) => {
            let region = WorldVoxel::new(global)
                .map_err(|_| failure("invalid pending cell"))?
                .split()
                .0;
            if gpu.kind() != Some(CmStatus::Pending) || region != expected {
                return Err(failure("CPU pending region disagrees"));
            }
        }
        Query::BudgetExceeded => {
            if gpu.kind() != Some(CmStatus::Budget) || gpu.probes != input.work {
                return Err(failure("CPU probe budget disagrees"));
            }
        }
    }
    Ok(())
}
