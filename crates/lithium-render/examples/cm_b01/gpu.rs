//! Explicit native-Int64 parity, including first failing probe allowances,
//! on a CPU Vulkan adapter or one exactly named discrete adapter.

use super::{Exports, Result, Scene, Segment, WORK, cm_clock, cm_discrete, cm_software};
use lithium_core::cm_tree::Query;
use lithium_render::cm_gpu::{CmHit, CmStatus, WideRayQ12, WideSnapshotGpu};

/// Where wide GPU work runs. Neither choice falls back to the other.
#[derive(Debug, PartialEq)]
pub(super) enum Target {
    /// An isolated CPU Vulkan adapter, enabling `SHADER_INT64` if offered.
    Software,
    /// The single discrete Vulkan adapter with exactly this name. The
    /// device must enable `SHADER_INT64`; encoder timestamps are enabled
    /// when offered.
    Hardware(String),
}

impl Target {
    pub fn device(&self) -> Result<(wgpu::Device, wgpu::Queue)> {
        let required = wgpu::Features::SHADER_INT64;
        match self {
            Self::Software => cm_software::software_device(required),
            Self::Hardware(name) => {
                let adapter = cm_discrete::adapter(name)?;
                let mut features = required;
                if adapter.features().contains(cm_clock::FEATURES) {
                    features |= cm_clock::FEATURES;
                }
                let (device, queue) =
                    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                        label: Some("B01/B09 native hardware parity"),
                        required_features: features,
                        ..Default::default()
                    }))?;
                if !device.features().contains(required) {
                    return Err("SHADER_INT64 was not enabled on the device".into());
                }
                let limits = device.limits();
                eprintln!(
                    "Device limits: storage binding {} bytes, buffer {} bytes, dispatch {} workgroups",
                    limits.max_storage_buffer_binding_size,
                    limits.max_buffer_size,
                    limits.max_compute_workgroups_per_dimension,
                );
                Ok((device, queue))
            }
        }
    }
}

pub(super) struct Pair {
    device: wgpu::Device,
    queue: wgpu::Queue,
    near: WideSnapshotGpu,
    far: WideSnapshotGpu,
    copied: Option<[WideSnapshotGpu; 2]>,
}

/// Full-budget inputs and the exact records checked at both anchors.
pub(super) struct Verified {
    pub packets: Vec<WideRayQ12>,
    pub hits: Vec<CmHit>,
}

fn upload(
    device: &wgpu::Device,
    exports: &Exports,
    shared: Option<&WideSnapshotGpu>,
) -> Result<[WideSnapshotGpu; 2]> {
    let Exports {
        layout,
        a,
        b,
        words,
    } = exports;
    let near = match shared {
        Some(gpu) => gpu.with_snapshot(device, a, *words)?,
        None => WideSnapshotGpu::new(device, a, *words)?,
    };
    let far = near.with_snapshot(device, b, *words)?;
    for (gpu, cpu) in [(&near, a), (&far, b)] {
        if gpu.window() != cpu.window()
            || gpu.registry() != cpu.registry()
            || gpu.revision() != cpu.revision()
            || gpu.size_bytes() != 4 * *words as u64
        {
            return Err("incorrect wide upload metadata or buffer size".into());
        }
    }
    eprintln!(
        "B01/B09 {} upload: {} bytes per anchor",
        layout.name(),
        near.size_bytes()
    );
    Ok([near, far])
}

impl Pair {
    pub fn new(target: &Target, compact: &Exports, copied: Option<&Exports>) -> Result<Self> {
        let (device, queue) = target.device()?;
        let [near, far] = upload(&device, compact, None)?;
        let copied = copied
            .map(|exports| upload(&device, exports, Some(&near)))
            .transpose()?;
        eprintln!(
            "B01/B09 SHADER_INT64 enabled: {}",
            device.features().contains(wgpu::Features::SHADER_INT64)
        );
        Ok(Self {
            device,
            queue,
            near,
            far,
            copied,
        })
    }

    /// Preview and timing share the compact uploads and pipeline.
    pub fn parts(
        &self,
    ) -> (
        &wgpu::Device,
        &wgpu::Queue,
        &WideSnapshotGpu,
        &WideSnapshotGpu,
    ) {
        (&self.device, &self.queue, &self.near, &self.far)
    }

    /// Full-budget packets of `segments`, required identical at both
    /// anchors.
    fn packets(&self, segments: &[Segment]) -> Result<Vec<WideRayQ12>> {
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
        Ok(packets)
    }

    /// Records of `packets`, required identical at both anchors.
    fn trace(&self, packets: &[WideRayQ12]) -> Result<Vec<CmHit>> {
        let hits = self.near.trace(&self.device, &self.queue, packets)?;
        if hits.len() != packets.len()
            || hits != self.far.trace(&self.device, &self.queue, packets)?
        {
            return Err("B09 changed wide Q12 records".into());
        }
        // Replay the very same packets, including the reduced budgets.
        if let Some(copied) = &self.copied {
            for gpu in copied {
                if hits != gpu.trace(&self.device, &self.queue, packets)? {
                    return Err("B01 compact and copied records differ".into());
                }
            }
        }
        Ok(hits)
    }

    /// Retain the checked records for timing only after the one-probe-short
    /// replay also agrees at both anchors.
    pub fn check(&self, scene: &Scene, segments: &[Segment]) -> Result<Verified> {
        let packets = self.packets(segments)?;
        let hits = self.trace(&packets)?;
        let mut reduced = Vec::with_capacity(packets.len());
        let mut max_probes = 0;
        let mut total = 0_u64;
        for ((packet, &segment), hit) in packets.iter().zip(segments).zip(&hits) {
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
            reduced.push(packet.with_work(hit.probes - 1));
        }
        let short = self.trace(&reduced)?;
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
        Ok(Verified { packets, hits })
    }
}
