//! Explicit CPU-Vulkan parity, including first failing probe allowances.

use super::{Result, Scene, Segment, WORK, cm_software};
use lithium_core::cm_tree::{Query, SnapshotExport};
use lithium_render::cm_gpu::{CmHit, CmStatus, WideRayQ12, WideSnapshotGpu};

pub(super) struct Pair {
    device: wgpu::Device,
    queue: wgpu::Queue,
    near: WideSnapshotGpu,
    far: WideSnapshotGpu,
}

impl Pair {
    pub fn new(a: &SnapshotExport, b: &SnapshotExport, words: usize) -> Result<Self> {
        let (device, queue) = cm_software::software_device(wgpu::Features::SHADER_INT64)?;
        let near = WideSnapshotGpu::new(&device, a, words)?;
        let far = WideSnapshotGpu::new(&device, b, words)?;
        for (gpu, cpu) in [(&near, a), (&far, b)] {
            if gpu.window() != cpu.window()
                || gpu.registry() != cpu.registry()
                || gpu.revision() != cpu.revision()
            {
                return Err("incorrect wide upload metadata".into());
            }
        }
        eprintln!(
            "B01/B09 SHADER_INT64 enabled: {}",
            device.features().contains(wgpu::Features::SHADER_INT64)
        );
        Ok(Self {
            device,
            queue,
            near,
            far,
        })
    }

    fn trace(&self, packets: &[WideRayQ12]) -> Result<Vec<CmHit>> {
        let hits = self.near.trace(&self.device, &self.queue, packets)?;
        if hits.len() != packets.len()
            || hits != self.far.trace(&self.device, &self.queue, packets)?
        {
            return Err("B09 changed wide Q12 records".into());
        }
        Ok(hits)
    }

    /// Return the number of segments whose full and one-probe-short
    /// records both matched at the two anchors.
    pub fn check(&self, scene: &Scene, segments: &[Segment]) -> Result<usize> {
        let mut packets = Vec::with_capacity(segments.len());
        for &segment in segments {
            let encode = |gpu: &WideSnapshotGpu| -> Result<WideRayQ12> {
                let window = gpu.window();
                Ok(WideRayQ12::from_exact(
                    window,
                    &segment.exact(window)?,
                    WORK,
                )?)
            };
            let packet = encode(&self.near)?;
            if packet != encode(&self.far)? {
                return Err(format!("B09 changed local packet: {segment:?}").into());
            }
            packets.push(packet);
        }

        let hits = self.trace(&packets)?;
        let mut max_probes = 0;
        let mut total = 0_u64;
        for ((packet, &segment), hit) in packets.iter_mut().zip(segments).zip(&hits) {
            let probes = hit.probes as usize;
            let exact = segment.exact(scene.window)?;
            if !(1..=WORK).contains(&hit.probes)
                || hit.pad != 0
                || !matches!(scene.tree.raycast(&exact, probes), Query::Ready(_))
                || scene.tree.raycast(&exact, probes - 1) != Query::BudgetExceeded
            {
                return Err(format!("invalid wide probe count for {segment:?}: {hit:?}").into());
            }
            let matches = match segment.entry()? {
                None => {
                    hit.kind() == Some(CmStatus::Miss)
                        && (hit.t_num, hit.t_den, hit.material, hit.normal) == (0, 1, 0, [0; 3])
                }
                Some(entry) => {
                    hit.kind() == Some(CmStatus::Hit)
                        && hit.cell.map(i64::from) == entry.cell
                        && hit.normal == entry.normal.map(i32::from)
                        && hit.material == 3
                        && hit.t_num < hit.t_den
                        && hit.t_den
                            <= segment
                                .delta
                                .map(i32::unsigned_abs)
                                .into_iter()
                                .max()
                                .unwrap_or(0)
                        && u64::from(hit.t_num) * u64::from(entry.den)
                            == u64::from(hit.t_den) * u64::from(entry.num)
                }
            };
            if !matches {
                return Err(format!("wide entry mismatch for {segment:?}: {hit:?}").into());
            }
            max_probes = max_probes.max(hit.probes);
            total += u64::from(hit.probes);
            *packet = packet.with_work(hit.probes - 1);
        }
        let short = self.trace(&packets)?;
        if short.iter().zip(&hits).any(|(short, full)| {
            short.kind() != Some(CmStatus::Budget)
                || short.probes != full.probes - 1
                || (
                    short.material,
                    short.t_num,
                    short.t_den,
                    short.normal,
                    short.pad,
                ) != (0, 0, 1, [0; 3], 0)
        }) {
            return Err("wide query changed the first failing budget".into());
        }
        eprintln!(
            "wide pairs={} probes={total} max_probes={max_probes} short_pairs={}",
            hits.len(),
            short.len()
        );
        Ok(hits.len())
    }
}
