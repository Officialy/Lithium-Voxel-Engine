//! B05 random rays whose first occupied cell is across a Z layer boundary.

use super::Result;
use super::fixture::{SLAB_DEPTH, SLABS, random_material};
use lithium_core::cm_scale::{REGION_DEPTH, REGION_EDGE_CM};
use lithium_render::cm_gpu::{CmHit, CmRayQ12, CmStatus, Q12_TICKS_PER_CM};

const EDGE: i32 = REGION_EDGE_CM as i32;
const BLOCK: i32 = SLAB_DEPTH as i32;
const Q: i32 = Q12_TICKS_PER_CM as i32;
// Two mixed cells each cost one root and three child probes.
const PROBES: u32 = 2 * (1 + REGION_DEPTH as u32);

// Four axial, four edge and four corner entries per 128×128 patch.
const XY_STEPS: [[i32; 2]; 12] = [
    [0, 0],
    [0, 0],
    [0, 0],
    [0, 0],
    [1, 0],
    [-1, 0],
    [0, 1],
    [0, -1],
    [1, 1],
    [1, -1],
    [-1, 1],
    [-1, -1],
];

/// Each internal boundary is sampled in both directions over all 16 patches.
pub(super) const COUNT: usize = (SLABS as usize - 1) * 2 * 16 * XY_STEPS.len();

// Window-local x includes the known-air root west of the random region.
fn material([x, y, z]: [i32; 3]) -> u8 {
    random_material((x - EDGE + EDGE * (y + EDGE * z)) as u32)
}

fn neighbor(cell: [i32; 3], step: [i32; 3]) -> [i32; 3] {
    std::array::from_fn(|i| cell[i] + step[i])
}

/// Select distinct air origins in deterministic row order. Leave a cell
/// around each patch so all transverse steps stay in the random region.
pub(super) fn packets() -> Result<Vec<CmRayQ12>> {
    let mut rays = Vec::with_capacity(COUNT);
    for plane in (BLOCK..EDGE).step_by(BLOCK as usize) {
        for dz in [-1, 1] {
            let z = plane - i32::from(dz > 0);
            for by in 0..EDGE / BLOCK {
                for bx in 0..EDGE / BLOCK {
                    let mut air = (1..BLOCK - 1)
                        .flat_map(|y| {
                            (1..BLOCK - 1).map(move |x| [EDGE + BLOCK * bx + x, BLOCK * by + y, z])
                        })
                        .filter(|&cell| material(cell) == 0);
                    for [dx, dy] in XY_STEPS {
                        let step = [dx, dy, dz];
                        let cell = air
                            .find(|&cell| material(neighbor(cell, step)) != 0)
                            .ok_or_else(|| {
                                format!(
                                    "no B05 crossing in patch ({bx},{by}) at z={z} for {step:?}"
                                )
                            })?;
                        rays.push(CmRayQ12 {
                            cell,
                            work: PROBES,
                            fraction_q12: [Q12_TICKS_PER_CM / 2; 3],
                            displacement_q12: step.map(|d| d * Q),
                            pad0: 0,
                            pad1: 0,
                        });
                    }
                }
            }
        }
    }
    Ok(rays)
}

/// A center-to-center segment has exactly two positive-length intervals.
/// Every moving axis enters the occupied cell simultaneously at u = 1/2.
pub(super) fn validate(input: CmRayQ12, hit: CmHit) -> Result<()> {
    let step = input.displacement_q12.map(i32::signum);
    let target = neighbor(input.cell, step);
    let id = material(target);
    if input.fraction_q12 != [Q12_TICKS_PER_CM / 2; 3]
        || input.displacement_q12 != step.map(|d| d * Q)
        || input.cell[2] / BLOCK == target[2] / BLOCK
        || material(input.cell) != 0
        || id == 0
        || hit.kind() != Some(CmStatus::Hit)
        || hit.cell != target
        || hit.material != u32::from(id)
        || hit.normal != step.map(|d| -d)
        || hit.t_den == 0
        || 2 * u64::from(hit.t_num) != u64::from(hit.t_den)
        || hit.probes != PROBES
    {
        return Err(format!("invalid B05 layer crossing for {input:?}: {hit:?}").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::window;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn balanced_distinct_air_origins_cross_every_patch_in_both_directions() -> Result<()> {
        let rays = packets()?;
        assert_eq!(rays.len(), COUNT);
        assert_eq!(rays, packets()?);
        let mut origins = BTreeSet::new();
        let mut counts = BTreeMap::new();
        let window = window()?;
        for input in rays {
            let exact = input.to_exact(window)?;
            let [x, y, z] = exact.origin().cell().cm();
            assert!(origins.insert([x, y, z]));
            assert_eq!(random_material((x + 512 * y + 512 * 512 * z) as u32), 0);
            let [dx, dy, dz] = exact.displacement_cm().map(|d| d as i64);
            let plane = z.max(z + dz);
            assert!(matches!(plane, 128 | 256 | 384));
            assert_eq!(dz.abs(), 1);
            let faces = dx.abs() + dy.abs() + 1;
            assert!((1..=3).contains(&faces));
            let key = (plane, dz, x / 128, y / 128, faces);
            *counts.entry(key).or_insert(0) += 1;
            let id = random_material((x + dx + 512 * (y + dy) + 512 * 512 * (z + dz)) as u32);
            assert_ne!(id, 0);
            let hit = CmHit {
                status: CmStatus::Hit as u32,
                material: u32::from(id),
                t_num: 1,
                t_den: 2,
                cell: [(x + dx + 512) as i32, (y + dy) as i32, (z + dz) as i32],
                probes: 8,
                normal: [-dx as i32, -dy as i32, -dz as i32],
                pad: 0,
            };
            validate(input, hit)?;
        }
        assert_eq!(counts.len(), 3 * 2 * 16 * 3);
        assert!(counts.values().all(|&count| count == 4));
        Ok(())
    }
}
