//! Deterministic B05 segments shared by the checkerboard and random materials.

use lithium_render::cm_gpu::{CmRayQ12, Q12_TICKS_PER_CM};

const Q: i32 = Q12_TICKS_PER_CM as i32;
const HALF: u32 = Q12_TICKS_PER_CM / 2;

/// Sixteen blocks with 4³ interior samples apiece, plus a 16×16 exterior grid.
pub(super) const COUNT: usize = 16 * 64 + 16 * 16;

/// Trace one 128 cm Z slab in a window anchored at (-512, 0, 0) cm. No
/// segment can sample an omitted neighbor when the slab is uploaded alone.
pub(super) fn packets(z_start: i32) -> Vec<CmRayQ12> {
    assert!(matches!(z_start, 0 | 128 | 256 | 384));
    let mut rays = Vec::with_capacity(COUNT);
    let mut push = |cell, fraction_q12, displacement_q12| {
        rays.push(CmRayQ12 {
            cell,
            work: 8192,
            fraction_q12,
            pad0: 0,
            displacement_q12,
            pad1: 0,
        });
    };

    // Vary the interior leaf offsets between blocks. Moving toward the
    // opposite half keeps even the 64 cm diagonals inside their block.
    let offsets = |block| [0, 32 + block, 95 - block, 127];
    for by in 0..4 {
        for bx in 0..4 {
            for z in offsets(z_start / 128) {
                for y in offsets(by) {
                    let cell = |x| [512 + 128 * bx + x, 128 * by + y, z_start + z];
                    let d = 64 * Q;
                    let dy = if y < 64 { d } else { -d };
                    let dz = if z < 64 { d } else { -d };
                    // Exact corner and edge ties. On the checkerboard an
                    // edge traversal through air stays in air at every tie.
                    push(cell(0), [HALF; 3], [d, dy, dz]);
                    push(cell(32 + bx), [HALF; 3], [d, dy, 0]);
                    // Negative-side ownership at a plane and a one-tick
                    // perturbation of an otherwise exact corner crossing.
                    push(cell(95 - bx), [0; 3], [-d, 0, 0]);
                    push(cell(127), [HALF; 3], [-d - 1, dy, dz]);
                }
            }
        }
    }

    // Start at world x = -512 cm, in known air. Either stop precisely at
    // the excluded seam or cross it halfway along a full-width segment.
    // Odd transverse distances from half cells give tied planes at u=1/2.
    for j in 0..16 {
        for i in 0..16 {
            let y = i * 511 / 15;
            let z = j * 127 / 15;
            let dy = if y < 256 { 127 * Q } else { -127 * Q };
            let dz = if z < 64 { 63 * Q } else { -63 * Q };
            let displacement = match (i + j) % 4 {
                0 => [512 * Q, 0, 0],
                1 => [1024 * Q, 0, 0],
                2 => [1024 * Q, dy, 0],
                _ => [1024 * Q, dy, dz],
            };
            push([0, y, z_start + z], [0, HALF, HALF], displacement);
        }
    }
    rays
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::centimetres::RegionKey;
    use lithium_core::cm_store::RegistryKey;
    use lithium_core::cm_tree::{ExportWindow, Query, TreeLimits, TreeWorld};
    use std::collections::BTreeSet;

    fn window() -> ExportWindow {
        ExportWindow::new(RegionKey::new([-1, 0, 0]).unwrap(), [2, 1, 1]).unwrap()
    }

    #[test]
    fn distinct_contained_segments_cover_every_block() {
        let mut origins = BTreeSet::new();
        for z_start in [0, 128, 256, 384] {
            let rays = packets(z_start);
            assert_eq!(rays.len(), COUNT);
            assert_eq!(rays, packets(z_start));
            let mut corners = [0u8; 16];
            let mut interior = [0; 16];
            let mut exterior = 0;
            for ray in rays {
                let exact = ray.to_exact(window()).unwrap();
                let [x, y, z] = exact.origin().cell().cm().map(|c| c as i32);
                assert!(origins.insert([x, y, z]));
                assert!((z_start..z_start + 128).contains(&z));
                let end = z * Q + ray.fraction_q12[2] as i32 + ray.displacement_q12[2];
                assert!((z_start * Q..=(z_start + 128) * Q).contains(&end));
                if x < 0 {
                    exterior += 1;
                    continue;
                }
                let block = (x / 128 + 4 * (y / 128)) as usize;
                let local = [x % 128, y % 128, z - z_start];
                if local.iter().all(|&c| c == 0 || c == 127) {
                    let [i, j, k] = local.map(|c| c / 127);
                    corners[block] |= 1 << (i + 2 * j + 4 * k);
                }
                if local.iter().all(|c| (1..127).contains(c)) {
                    interior[block] += 1;
                }
            }
            assert_eq!(corners, [u8::MAX; 16]);
            assert_eq!(interior, [8; 16]);
            assert_eq!(exterior, 256);
        }
    }

    fn uniform_scene() -> lithium_core::cm_tree::TreeSnapshot {
        // Isolate the seam itself from the material choice at x = 0.
        let mut world = TreeWorld::new(
            RegistryKey([0; 32]),
            TreeLimits {
                regions: 2,
                branches: 0,
                leaf_bytes: 0,
                leaf_entries: 0,
                edits: 0,
            },
        );
        let rev = world
            .fill_region(0, RegionKey::new([-1, 0, 0]).unwrap(), 0)
            .unwrap();
        world
            .fill_region(rev, RegionKey::new([0; 3]).unwrap(), 7)
            .unwrap();
        world.snapshot()
    }

    #[test]
    fn equivalent_fraction_must_fit_the_consumer_and_report_work() {
        use crate::cm_compare::compare;
        use lithium_render::cm_gpu::{CmHit, CmStatus};

        let snapshot = uniform_scene();
        let ray = packets(0)
            .into_iter()
            .find(|p| p.displacement_q12 == [1024 * Q, 0, 0])
            .unwrap();
        let exact = ray.to_exact(window()).unwrap();
        let hit = CmHit {
            status: CmStatus::Hit as u32,
            material: 7,
            t_num: 1,
            t_den: 2,
            cell: [512, ray.cell[1], ray.cell[2]],
            probes: 2,
            normal: [-1, 0, 0],
            pad: 0,
        };
        let valid = |gpu| compare(&snapshot, window(), ray, &exact, gpu).is_ok();
        assert!(valid(hit));
        assert!(!valid(CmHit { probes: 0, ..hit }));
        assert!(!valid(CmHit {
            t_num: 1024 * Q12_TICKS_PER_CM,
            t_den: 2048 * Q12_TICKS_PER_CM,
            ..hit
        }));
    }

    #[test]
    fn exterior_rays_miss_at_the_excluded_endpoint_or_enter_on_one_to_three_faces() {
        let snapshot = uniform_scene();
        let mut counts = [0; 4];
        for ray in packets(384).into_iter().filter(|ray| ray.cell[0] < 512) {
            let exact = ray.to_exact(window()).unwrap();
            let Query::Ready(result) = snapshot.raycast(&exact, ray.work as usize) else {
                panic!("expected a complete seam query for {ray:?}");
            };
            if let Some(hit) = result {
                assert_eq!(hit.cell.cm()[0], 0);
                let signs = hit.faces.unwrap().normals();
                assert_eq!(signs[0], -1);
                counts[signs.into_iter().filter(|&n| n != 0).count()] += 1;
            } else {
                assert_eq!(ray.displacement_q12[0], 512 * Q);
                counts[0] += 1;
            }
        }
        assert_eq!(counts, [64; 4]);
    }
}
