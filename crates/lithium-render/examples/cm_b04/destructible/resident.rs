//! B06 stages each root as its own compact V1 buffer. Compare immutable
//! roots against the last published snapshot so edits that preserve the
//! number of occupied cells still invalidate stale geometry.

use super::super::{EXPORT, Result, gpu};
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_scale::{REGION_DEPTH, REGION_EDGE_CM};
use lithium_core::cm_tree::{ExportWindow, Query, TreeSnapshot};
use lithium_render::cm_gpu::{CmRay, CmStatus, PackedSnapshot, SnapshotGpu};
use std::sync::Arc;

/// CPU runs retain the same packed words that GPU runs upload.
#[derive(Clone)]
enum Buffer {
    Empty,
    Cpu(Arc<PackedSnapshot>),
    Gpu {
        upload: Arc<SnapshotGpu>,
        bytes: usize,
    },
}

impl Buffer {
    fn upload(&self) -> Option<&SnapshotGpu> {
        match self {
            Self::Gpu { upload, .. } => Some(upload),
            _ => None,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Cpu(packed) => std::mem::size_of_val(packed.words()),
            Self::Gpu { bytes, .. } => *bytes,
        }
    }
}

#[derive(Clone)]
struct Root {
    index: [i64; 3],
    key: RegionKey,
    window: ExportWindow,
    buffer: Buffer,
}

/// One script at one anchor, with the same optional device for every step.
pub(super) struct Resident {
    window: ExportWindow,
    roots: Vec<Root>,
    published: Option<TreeSnapshot>,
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
                        key,
                        window: ExportWindow::new(key, [1; 3])?,
                        buffer: Buffer::Empty,
                    });
                }
            }
        }
        Ok(Self {
            window,
            roots,
            published: None,
        })
    }

    /// Sum the V1 payloads retained after publication, including headers.
    pub(super) fn packed_bytes(&self) -> usize {
        self.roots.iter().map(|root| root.buffer.bytes()).sum()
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

        // Cloning the handles preserves the previous immutable buffers
        // if any export, upload or lookup fails.
        let mut staged = self.roots.clone();
        let mut pipeline = self.roots.first().and_then(|root| root.buffer.upload());
        let mut dirty = Vec::new();
        for (root, samples) in staged.iter_mut().zip(groups) {
            if samples.is_empty() {
                return Err(format!("B06 missing samples for root {:?}", root.index).into());
            }
            let shared = self.published.as_ref().is_some_and(|previous| {
                snapshot.shares_region(previous, root.key) == Query::Ready(true)
            });
            if !shared || root.buffer.upload().is_some() != device.is_some() {
                let export = snapshot.export_compact(root.window, EXPORT)?;
                let packed = PackedSnapshot::new(&export, gpu::MAX_WORDS)?;
                root.buffer = if let Some((device, _)) = device {
                    let upload = match pipeline {
                        Some(gpu) => gpu.with_snapshot(device, &packed)?,
                        None => SnapshotGpu::new(device, &packed)?,
                    };
                    Buffer::Gpu {
                        upload: Arc::new(upload),
                        bytes: std::mem::size_of_val(packed.words()),
                    }
                } else {
                    Buffer::Cpu(Arc::new(packed))
                };
                dirty.push((root.index, root.buffer.bytes()));
                pipeline = root.buffer.upload();
            }
            if let Some((device, queue)) = device {
                let upload = root.buffer.upload().ok_or("B06 missing root buffer")?;
                verify(upload, device, queue, &samples)?;
            }
        }
        self.roots = staged;
        self.published = Some(snapshot.clone());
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
fn same_count_edits_replace_the_buffer_and_skipped_revisions_reuse_it() -> Result<()> {
    use super::super::LIMITS;
    use lithium_core::cm_store::RegistryKey;
    use lithium_core::cm_tree::{TreeLimits, TreeWorld};

    let key = RegionKey::new([0; 3])?;
    let outside = RegionKey::new([0, 0, 1])?;
    let window = ExportWindow::new(key, [1; 3])?;
    let mut world = TreeWorld::new(RegistryKey([0; 32]), TreeLimits { edits: 2, ..LIMITS });
    let mut resident = Resident::new(window)?;
    assert_eq!(resident.packed_bytes(), 0);
    let samples = [[0; 3], [1, 0, 0]];
    let a = WorldVoxel::new(samples[0])?;
    let b = WorldVoxel::new(samples[1])?;
    let rev = world.fill_region(0, key, 0)?;
    let rev = world.edit(rev, &[(a, 1)])?;
    let original = world.snapshot();
    let first = |p| u8::from(p == samples[0]);
    let dirty = resident.update(&original, None, &samples, &first)?;
    assert_eq!(dirty, [([0; 3], resident.packed_bytes())]);
    assert!(resident.packed_bytes() > 0);

    let rev = world.edit(rev, &[(a, 2)])?;
    let second = |p| 2 * first(p);
    assert_eq!(
        resident
            .update(&world.snapshot(), None, &samples, &second)?
            .len(),
        1
    );
    let rev = world.edit(rev, &[(a, 0), (b, 2)])?;
    let moved = |p| 2 * u8::from(p == samples[1]);
    assert_eq!(
        resident
            .update(&world.snapshot(), None, &samples, &moved)?
            .len(),
        1
    );
    let rev = world.fill_region(rev, outside, 3)?;
    let rev = world.fill_region(rev, outside, 4)?;
    assert_eq!(world.edit(rev, &[(b, 2)])?, rev);
    assert!(
        resident
            .update(&world.snapshot(), None, &samples, &moved)?
            .is_empty()
    );
    assert_eq!(resident.update(&original, None, &samples, &first)?, dirty);
    Ok(())
}

#[test]
fn a_failed_update_keeps_the_previous_roots() -> Result<()> {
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
    let published = world.snapshot();
    let bytes = resident.packed_bytes();
    world.fill_region(rev, left, 0)?;
    let snapshot = world.snapshot();
    let expected = |[x, _, _]: [i64; 3]| u8::from(x >= 512);
    assert!(
        resident
            .update(&snapshot, None, &samples[..1], &expected)
            .is_err()
    );
    assert_eq!(resident.packed_bytes(), bytes);
    assert!(
        resident
            .update(&published, None, &samples, &|_| 1)?
            .is_empty()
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
