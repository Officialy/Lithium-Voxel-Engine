//! B06 stages each root as its own compact V1 buffer. A step only erases
//! occupied cells or only restores air cells, so a root changes exactly
//! when its non-air count changes. This would miss material substitutions
//! and balanced edits and must not be used as a general cache key.

use super::super::{EXPORT, Result, gpu, whole};
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_scale::{REGION_DEPTH, REGION_EDGE_CM};
use lithium_core::cm_tree::{ExportWindow, Query, TreeSnapshot};
use lithium_render::cm_gpu::{CmRay, CmStatus, PackedSnapshot, SnapshotGpu};

#[derive(Clone)]
struct Root {
    index: [i64; 3],
    window: ExportWindow,
    count: Option<u128>,
    upload: Option<SnapshotGpu>,
}

/// One script at one anchor, with the same optional device for every step.
pub(super) struct Resident {
    window: ExportWindow,
    roots: Vec<Root>,
}

impl Resident {
    /// Prepare single-root windows in the export's x-fast order.
    pub(super) fn new(window: ExportWindow) -> Result<Self> {
        let [nx, ny, nz] = window.regions().map(i64::from);
        let first = window.anchor_cm().map(|v| v.div_euclid(REGION_EDGE_CM));
        let mut roots = Vec::new();
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let index = [x, y, z];
                    let key = RegionKey::new(std::array::from_fn(|i| first[i] + index[i]))?;
                    roots.push(Root {
                        index,
                        window: ExportWindow::new(key, [1; 3])?,
                        count: None,
                        upload: None,
                    });
                }
            }
        }
        Ok(Self { window, roots })
    }

    /// Return local indices and packed bytes for new or changed roots.
    /// Verify every root, including retained buffers, before publishing.
    pub(super) fn update(
        &mut self,
        snapshot: &TreeSnapshot,
        device: Option<(&wgpu::Device, &wgpu::Queue)>,
        samples: &[[i64; 3]],
        material: &impl Fn([i64; 3]) -> u8,
    ) -> Result<Vec<([i64; 3], usize)>> {
        let anchor = WorldVoxel::new(self.window.anchor_cm())?;
        let extent = self.window.extent_cm().map(i64::from);
        let [nx, ny, _] = self.window.regions().map(i64::from);
        let mut groups = vec![Vec::new(); self.roots.len()];
        for &local in samples {
            if (0..3).any(|i| !(0..extent[i]).contains(&local[i])) {
                return Err(format!("B06 sample outside window {local:?}").into());
            }
            let point = anchor.checked_offset(local)?;
            let expected = material(local);
            if snapshot.voxel(point) != Query::Ready(expected) {
                return Err(format!("B06 CPU lookup disagrees at {local:?}").into());
            }
            let [x, y, z] = local.map(|v| v / REGION_EDGE_CM);
            groups[(x + nx * (y + ny * z)) as usize].push((point, expected));
        }

        // Cloning the GPU handles preserves the previous immutable buffers
        // if any export, upload or lookup fails.
        let mut staged = self.roots.clone();
        let mut pipeline = self.roots.first().and_then(|root| root.upload.as_ref());
        let mut dirty = Vec::new();
        for (root, samples) in staged.iter_mut().zip(groups) {
            if samples.is_empty() {
                return Err(format!("B06 missing samples for root {:?}", root.index).into());
            }
            let Query::Ready(count) = snapshot.present_count(whole(root.window)?, 1) else {
                return Err(format!("B06 root count unavailable for {:?}", root.index).into());
            };
            if root.count != Some(count) {
                let export = snapshot.export_compact(root.window, EXPORT)?;
                let packed = PackedSnapshot::new(&export, gpu::MAX_WORDS)?;
                dirty.push((root.index, std::mem::size_of_val(packed.words())));
                root.count = Some(count);
                if let Some((device, _)) = device {
                    root.upload = Some(match pipeline {
                        Some(gpu) => gpu.with_snapshot(device, &packed)?,
                        None => SnapshotGpu::new(device, &packed)?,
                    });
                    pipeline = root.upload.as_ref();
                }
            }
            if let Some((device, queue)) = device {
                let upload = root.upload.as_ref().ok_or("B06 missing root buffer")?;
                verify(upload, device, queue, &samples)?;
            }
        }
        self.roots = staged;
        Ok(dirty)
    }
}

fn verify(
    upload: &SnapshotGpu,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    samples: &[(WorldVoxel, u8)],
) -> Result<()> {
    let work = 1 + u32::from(REGION_DEPTH);
    let rays = samples
        .iter()
        .map(|&(point, _)| CmRay::lookup(upload.window(), point, work))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let hits = upload.lookup(device, queue, &rays)?;
    if hits.len() != samples.len() {
        return Err("B06 incomplete root lookup readback".into());
    }
    for ((hit, ray), &(point, expected)) in hits.into_iter().zip(rays).zip(samples) {
        // Known air also returns Hit, with material zero.
        if hit.kind() != Some(CmStatus::Hit)
            || hit.cell != ray.cell
            || hit.material != u32::from(expected)
            || !(1..=work).contains(&hit.probes)
            || (hit.t_num, hit.t_den, hit.normal, hit.pad) != (0, 1, [0; 3], 0)
        {
            return Err(format!("B06 expected {expected} at {point:?}, got {hit:?}").into());
        }
    }
    Ok(())
}

#[test]
fn a_failed_update_keeps_the_previous_root_counts() -> Result<()> {
    use super::super::LIMITS;
    use lithium_core::cm_store::RegistryKey;
    use lithium_core::cm_tree::TreeWorld;

    let left = RegionKey::new([-1, 0, 0])?;
    let right = RegionKey::new([0; 3])?;
    let mut world = TreeWorld::new(RegistryKey([0; 32]), LIMITS);
    let rev = world.fill_region(0, left, 1)?;
    let rev = world.fill_region(rev, right, 1)?;
    let mut resident = Resident::new(ExportWindow::new(left, [2, 1, 1])?)?;
    let samples = [[511, 0, 0], [512, 0, 0]];
    let initial = resident.update(&world.snapshot(), None, &samples, &|_| 1)?;
    assert_eq!(initial.len(), 2);
    world.fill_region(rev, left, 0)?;
    let snapshot = world.snapshot();
    let expected = |[x, _, _]: [i64; 3]| u8::from(x >= 512);
    assert!(
        resident
            .update(&snapshot, None, &samples[..1], &expected)
            .is_err()
    );
    let changed = resident.update(&snapshot, None, &samples, &expected)?;
    assert_eq!(changed, [initial[0]]);
    assert!(
        resident
            .update(&snapshot, None, &samples, &expected)?
            .is_empty()
    );
    Ok(())
}
