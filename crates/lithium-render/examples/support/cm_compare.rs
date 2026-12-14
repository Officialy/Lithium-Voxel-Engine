//! Exact CPU reference checks shared by Q12 fixture and camera rays.

use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::ExactRay;
use lithium_core::cm_tree::{ExportWindow, Query, TreeSnapshot};
use lithium_render::cm_gpu::{CmHit, CmRayQ12, CmStatus, Q12_TICKS_PER_CM};

/// Check the GPU result against the CPU segment represented by the same ticks.
pub(super) fn compare(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    input: CmRayQ12,
    exact: &ExactRay,
    gpu: CmHit,
) -> Result<(), String> {
    let failure = |reason: &str| format!("{reason}; input={input:?}; GPU={gpu:?}");
    // Even an equivalent fraction must fit the surface and material passes.
    if gpu.pad != 0
        || gpu.probes > input.work
        || (gpu.probes == 0 && input.work != 0)
        || !(1..=1024 * Q12_TICKS_PER_CM).contains(&gpu.t_den)
        || (gpu.kind() != Some(CmStatus::Hit) && gpu.material != 0)
    {
        return Err(failure("invalid result metadata"));
    }
    let global = std::array::from_fn(|axis| window.anchor_cm()[axis] + i64::from(gpu.cell[axis]));
    match snapshot.raycast(exact, input.work as usize) {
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
