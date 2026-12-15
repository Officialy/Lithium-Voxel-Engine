//! Verify the result and minimal traversal cost of each camera or sunlight ray.
use super::{CmHit, ExportWindow, Result, TreeSnapshot, WideRayQ12};
use lithium_core::cm_tree::Query;
use lithium_render::cm_gpu::{CmStatus, Q12_TICKS_PER_CM};

fn empty(hit: CmHit, status: CmStatus) -> bool {
    hit.kind() == Some(status)
        && (hit.material, hit.t_num, hit.t_den, hit.normal, hit.pad) == (0, 0, 1, [0; 3], 0)
}

/// The CPU must need exactly the number of probes reported by the GPU.
pub(super) fn exact(
    cpu: &TreeSnapshot,
    window: ExportWindow,
    q: WideRayQ12,
    h: CmHit,
) -> Result<()> {
    let fail = |reason: &str| format!("arbor {reason}: packet={q:?}, GPU={h:?}");
    if !(1..=q.work()).contains(&h.probes) || h.pad != 0 || h.t_den == 0 {
        return Err(fail("invalid record metadata").into());
    }
    let ray = q.to_exact(window)?;
    let used = h.probes as usize;
    if cpu.raycast(&ray, used - 1) != Query::BudgetExceeded {
        return Err(fail("CPU resolved with fewer probes").into());
    }
    match cpu.raycast(&ray, used) {
        Query::Ready(None) if empty(h, CmStatus::Miss) => Ok(()),
        Query::Ready(Some(hit)) => {
            let normal = hit.faces.map_or([0; 3], |f| f.normals().map(i32::from));
            let anchor = window.anchor_cm();
            let global: [i64; 3] = std::array::from_fn(|i| anchor[i] + i64::from(h.cell[i]));
            if h.kind() != Some(CmStatus::Hit)
                || h.material != u32::from(hit.material)
                || h.normal != normal
                || global != hit.cell.cm()
                || h.t_num >= h.t_den
                || q.displacement_q12()
                    .iter()
                    .all(|v| v.unsigned_abs() < h.t_den)
            {
                return Err(fail("CPU hit disagrees").into());
            }
            // A shadow ray can begin inside foliage. There is then no crossed
            // plane, and only the canonical starting parameter is valid.
            if normal == [0; 3] && (h.t_num, h.t_den) != (0, 1) {
                return Err(fail("invalid inside hit").into());
            }
            let ticks = i64::from(Q12_TICKS_PER_CM);
            for (i, &n) in normal.iter().enumerate() {
                if n == 0 {
                    continue;
                }
                let delta = i64::from(q.displacement_q12()[i]);
                let plane = (i64::from(h.cell[i]) + i64::from(delta < 0)) * ticks;
                let start = i64::from(q.cell()[i]) * ticks + i64::from(q.fraction_q12()[i]);
                // Both factors are at most 24 roots in Q12 ticks after the
                // hit cell and denominator checks above.
                if (plane - start).abs() * i64::from(h.t_den) != delta.abs() * i64::from(h.t_num) {
                    return Err(fail("entry parameter disagrees").into());
                }
            }
            Ok(())
        }
        _ => Err(fail("CPU result disagrees at reported cost").into()),
    }
}

/// For a one-probe-short replay even a zero-work packet must exhaust.
pub(super) fn exhausted(packets: &[WideRayQ12], short: &[CmHit]) -> Result<()> {
    if packets.len() != short.len() {
        return Err("incomplete arbor budget readback".into());
    }
    for (q, &h) in packets.iter().zip(short) {
        if !empty(h, CmStatus::Budget) || h.probes != q.work() {
            return Err(format!("arbor budget mismatch: packet={q:?}, GPU={h:?}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;
    use lithium_core::{
        centimetres::{RegionKey, WorldVoxel},
        cm_ray::{ExactRay, RayOrigin},
        cm_store::RegistryKey,
        cm_tree::{TreeLimits, TreeWorld},
    };

    fn fixture(material: u8) -> Result<(TreeSnapshot, ExportWindow, WideRayQ12)> {
        let first = RegionKey::new([-1, 0, 0])?;
        let window = ExportWindow::new(first, [2, 1, 1])?;
        let mut world = TreeWorld::new(
            RegistryKey([0; 32]),
            TreeLimits {
                regions: 2,
                branches: 0,
                leaf_entries: 0,
                leaf_bytes: 0,
                edits: 0,
            },
        );
        let rev = world.fill_region(0, first, 0)?;
        world.fill_region(rev, RegionKey::new([0; 3])?, material)?;
        let start = RayOrigin::new(WorldVoxel::new(window.anchor_cm())?, [0.; 3])?;
        let ray = ExactRay::segment(start, [513., 0., 0.])?;
        Ok((
            world.snapshot(),
            window,
            WideRayQ12::from_exact(window, &ray, 3)?,
        ))
    }

    #[test]
    fn two_root_cost_is_exact_for_misses_and_hits() -> Result<()> {
        let miss = CmHit {
            status: CmStatus::Miss as u32,
            probes: 2,
            t_den: 1,
            cell: [512, 0, 0],
            ..CmHit::zeroed()
        };
        let hit = CmHit {
            status: CmStatus::Hit as u32,
            material: 3,
            normal: [-1, 0, 0],
            t_num: 512,
            t_den: 513,
            ..miss
        };
        for h in [miss, hit] {
            let (cpu, window, q) = fixture(h.material as u8)?;
            exact(&cpu, window, q, h)?;
            for probes in [0, 1, 3] {
                assert!(exact(&cpu, window, q, CmHit { probes, ..h }).is_err());
            }
            assert!(exact(&cpu, window, q.with_work(1), h).is_err());
            assert!(exact(&cpu, window, q, CmHit { t_num: 1, ..h }).is_err());
        }
        Ok(())
    }

    #[test]
    fn a_shadow_starting_inside_foliage_hits_at_zero() -> Result<()> {
        let (cpu, window, _) = fixture(3)?;
        let origin = RayOrigin::new(WorldVoxel::new([0; 3])?, [0.5; 3])?;
        let ray = ExactRay::segment(origin, [1., 0., 0.])?;
        let q = WideRayQ12::from_exact(window, &ray, 1)?;
        let hit = CmHit {
            status: CmStatus::Hit as u32,
            material: 3,
            cell: [512, 0, 0],
            probes: 1,
            t_den: 1,
            ..CmHit::zeroed()
        };
        exact(&cpu, window, q, hit)?;
        assert!(
            exact(
                &cpu,
                window,
                q,
                CmHit {
                    t_num: 1,
                    t_den: 2,
                    ..hit
                }
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn short_replays_require_canonical_budget_records_even_at_zero_work() -> Result<()> {
        let (_, _, q) = fixture(0)?;
        let packets = [q.with_work(0), q.with_work(1)];
        let zero = CmHit {
            status: CmStatus::Budget as u32,
            t_den: 1,
            ..CmHit::zeroed()
        };
        let one = CmHit { probes: 1, ..zero };
        exhausted(&packets, &[zero, one])?;
        assert!(exhausted(&packets, &[zero]).is_err());
        for bad in [
            zero,
            CmHit {
                normal: [1, 0, 0],
                ..one
            },
            CmHit {
                status: CmStatus::Miss as u32,
                ..one
            },
        ] {
            assert!(exhausted(&packets, &[zero, bad]).is_err());
        }
        Ok(())
    }
}
