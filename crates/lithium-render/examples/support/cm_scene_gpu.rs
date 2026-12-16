//! Native-Int64 GPU parity for a scene on a CPU Vulkan adapter or one
//! exactly named discrete adapter: the same packets through every
//! supplied export, wide V2 and optionally V1, at both anchors. The
//! including crate supplies `SCENE`, `cm_clock`, `cm_compare`,
//! `cm_discrete`, `cm_segment`, `cm_software` and `cm_walk` at its root.

use super::SCENE;
use super::cm_clock;
use super::cm_compare::compare;
use super::cm_discrete;
use super::cm_segment::Segment;
use super::cm_software::{self, Result};
use super::cm_walk::Q;
use lithium_core::cm_tree::{Query, SnapshotExport, TreeSnapshot};
use lithium_render::cm_gpu::{
    CmHit, CmRayQ12, CmStatus, PackedSnapshot, SnapshotGpu, WideRayQ12, WideSnapshotGpu,
};

/// Probe allowance per packet. Every scene ray completes within it.
pub(super) const WORK: u32 = 1 << 16;
/// Lanes per group in the divergence proxy, as on 32-wide subgroups.
const LANES: usize = 32;
/// Word cap for every upload: the 128 MiB storage binding.
pub(super) const MAX_WORDS: usize = 1 << 25;

/// Where GPU work runs. Neither choice falls back to the other.
#[derive(Debug, PartialEq)]
pub(super) enum Target {
    /// An isolated CPU Vulkan adapter with `SHADER_INT64`.
    Software,
    /// The single discrete Vulkan adapter with exactly this name, with
    /// `SHADER_INT64` and, if offered, encoder timestamps.
    Hardware(String),
}

impl Target {
    pub(super) fn device(&self) -> Result<(wgpu::Device, wgpu::Queue)> {
        let required = wgpu::Features::SHADER_INT64;
        let (device, queue) = if let Self::Hardware(name) = self {
            let adapter = cm_discrete::adapter(name)?;
            let mut features = required;
            if adapter.features().contains(cm_clock::FEATURES) {
                features |= cm_clock::FEATURES;
            }
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("cm scene native hardware parity"),
                required_features: features,
                ..Default::default()
            }))?
        } else {
            cm_software::software_device(required)?
        };
        if !device.features().contains(required) {
            return Err("SHADER_INT64 was not enabled on the device".into());
        }
        Ok((device, queue))
    }
}

/// A completed parity check: verified probes, and the device, uploads and
/// full-budget packets for optional timing.
pub(super) struct Parity {
    pub probes: Probes,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub wide: Vec<WideSnapshotGpu>,
    pub packets: Vec<WideRayQ12>,
    pub hits: Vec<CmHit>,
}

/// One anchor's CPU snapshot and the exports of it to upload. Every
/// export must give identical records.
pub(super) struct Anchor<'a> {
    pub snapshot: &'a TreeSnapshot,
    pub exports: Vec<&'a SnapshotExport>,
}

/// Probe counts of every record, verified minimal.
pub(super) struct Probes(pub Vec<u32>);

impl Probes {
    pub fn total(&self) -> u64 {
        self.0.iter().map(|&p| u64::from(p)).sum()
    }

    /// Lane utilization if each group of 32 consecutive records ran in
    /// lockstep until its slowest lane: total probes over 32 × each
    /// group's maximum. A CPU proxy for SIMT divergence, not a measurement.
    pub fn lane_utilization(&self) -> f64 {
        let lockstep: u64 = self
            .0
            .chunks(LANES)
            .map(|group| LANES as u64 * u64::from(group.iter().copied().max().unwrap_or(0)))
            .sum();
        self.total() as f64 / lockstep as f64
    }
}

// Trace with every upload; all record sets must be byte-identical.
fn trace(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    v1: &[SnapshotGpu],
    wide: &[WideSnapshotGpu],
    v1_packets: &[CmRayQ12],
    wide_packets: &[WideRayQ12],
) -> Result<Vec<CmHit>> {
    let (first, rest) = wide
        .split_first()
        .ok_or_else(|| format!("{SCENE} parity needs at least one upload"))?;
    let hits = first.trace(device, queue, wide_packets)?;
    if hits.len() != wide_packets.len() {
        return Err(format!("{SCENE} incomplete wide readback").into());
    }
    for gpu in rest {
        if gpu.trace(device, queue, wide_packets)? != hits {
            return Err(format!("{SCENE} wide records differ between exports or anchors").into());
        }
    }
    for gpu in v1 {
        if gpu.trace_q12(device, queue, v1_packets)? != hits {
            return Err(format!("{SCENE} V1 records differ from the wide records").into());
        }
    }
    Ok(hits)
}

/// Check every segment on the GPU and return its verified probe counts.
pub(super) fn check(
    target: &Target,
    anchors: [Anchor; 2],
    segments: &[Segment],
    with_v1: bool,
) -> Result<Parity> {
    let (device, queue) = target.device()?;
    check_on_device(device, queue, anchors, segments, with_v1, SCENE)
}

/// Reuse the selected device across successive immutable scene revisions.
pub(super) fn check_on_device(
    device: wgpu::Device,
    queue: wgpu::Queue,
    anchors: [Anchor; 2],
    segments: &[Segment],
    with_v1: bool,
    label: &str,
) -> Result<Parity> {
    let mut v1 = Vec::new();
    let mut wide = Vec::new();
    for anchor in &anchors {
        for export in &anchor.exports {
            wide.push(WideSnapshotGpu::new(&device, export, MAX_WORDS)?);
            if with_v1 {
                v1.push(SnapshotGpu::new(
                    &device,
                    &PackedSnapshot::new(export, MAX_WORDS)?,
                )?);
            }
        }
    }
    let window = anchors[0].exports[0].window();
    let far = anchors[1].exports[0].window();
    let mut v1_packets = Vec::new();
    let mut wide_packets = Vec::with_capacity(segments.len());
    let mut exact = Vec::with_capacity(segments.len());
    for &segment in segments {
        let ray = segment.exact(window)?;
        let packet = WideRayQ12::from_exact(window, &ray, WORK)?;
        if packet != WideRayQ12::from_exact(far, &segment.exact(far)?, WORK)? {
            return Err(format!("{label} translation changed a packet: {segment:?}").into());
        }
        if with_v1 {
            v1_packets.push(CmRayQ12::from_exact(window, &ray, WORK)?);
        }
        wide_packets.push(packet);
        exact.push(ray);
    }
    let full = wide_packets.clone();
    let hits = trace(&device, &queue, &v1, &wide, &v1_packets, &wide_packets)?;
    let snapshot = anchors[0].snapshot;
    let mut probes = Vec::with_capacity(hits.len());
    for (i, hit) in hits.iter().enumerate() {
        compare_exact(snapshot, window, wide_packets[i], &exact[i], *hit)?;
        if with_v1 {
            compare(snapshot, window, v1_packets[i], &exact[i], *hit)?;
        }
        probes.push(hit.probes);
        if with_v1 {
            v1_packets[i].work = hit.probes - 1;
        }
        wide_packets[i] = wide_packets[i].with_work(hit.probes - 1);
    }
    let short = trace(&device, &queue, &v1, &wide, &v1_packets, &wide_packets)?;
    if short.iter().zip(&hits).any(|(short, full)| {
        !empty_result(*short, CmStatus::Budget) || short.probes != full.probes - 1
    }) {
        return Err(format!("{label} one-probe-short replay did not exhaust its budget").into());
    }
    let probes = Probes(probes);
    eprintln!(
        "{label} native parity: {} records identical across {} uploads, {} one probe short, probes={}",
        hits.len(),
        v1.len() + wide.len(),
        short.len(),
        probes.total()
    );
    let sizes: Vec<_> = wide.iter().map(WideSnapshotGpu::size_bytes).collect();
    eprintln!("{label} wide upload bytes {sizes:?}");
    Ok(Parity {
        probes,
        device,
        queue,
        wide,
        packets: full,
        hits,
    })
}

// A miss or budget result still carries the last cell and consumed work.
fn empty_result(hit: CmHit, status: CmStatus) -> bool {
    hit.kind() == Some(status)
        && (hit.material, hit.t_num, hit.t_den, hit.normal, hit.pad) == (0, 0, 1, [0; 3], 0)
}

/// Compare one record at exactly the reported probe count and require
/// exhaustion with one fewer probe. A hit's rational parameter must
/// equal the entry time of every crossed plane, derived in
/// host integers from the packet's own ticks and the CPU hit cell.
fn compare_exact(
    snapshot: &TreeSnapshot,
    window: lithium_core::cm_tree::ExportWindow,
    packet: WideRayQ12,
    exact: &lithium_core::cm_ray::ExactRay,
    gpu: CmHit,
) -> Result<()> {
    let fail = |reason: &str| format!("{SCENE} {reason}: packet={packet:?} GPU={gpu:?}");
    if gpu.pad != 0 || gpu.t_den == 0 || !(1..=packet.work()).contains(&gpu.probes) {
        return Err(fail("invalid record metadata").into());
    }
    let used = gpu.probes as usize;
    if snapshot.raycast(exact, used - 1) != Query::BudgetExceeded {
        return Err(fail("CPU resolves with fewer probes").into());
    }
    match snapshot.raycast(exact, used) {
        Query::Ready(None) if empty_result(gpu, CmStatus::Miss) => Ok(()),
        Query::Ready(Some(cpu)) => {
            let normals = cpu.faces.map_or([0; 3], |f| f.normals().map(i32::from));
            let anchor = window.anchor_cm();
            let global: [i64; 3] = std::array::from_fn(|i| anchor[i] + i64::from(gpu.cell[i]));
            if gpu.kind() != Some(CmStatus::Hit)
                || global != cpu.cell.cm()
                || gpu.material != u32::from(cpu.material)
                || gpu.normal != normals
                || normals == [0; 3]
                || gpu.t_num >= gpu.t_den
                || packet
                    .displacement_q12()
                    .iter()
                    .all(|d| d.unsigned_abs() < gpu.t_den)
            {
                return Err(fail(&format!("CPU hit disagrees: {cpu:?}")).into());
            }
            let q = i128::from(Q);
            for axis in 0..3 {
                if normals[axis] == 0 {
                    continue;
                }
                let delta = i128::from(packet.displacement_q12()[axis]);
                let start =
                    i128::from(packet.cell()[axis]) * q + i128::from(packet.fraction_q12()[axis]);
                let plane = (i128::from(gpu.cell[axis]) + i128::from(delta < 0)) * q;
                let numerator = (plane - start).abs();
                if i128::from(gpu.t_num) * delta.abs() != numerator * i128::from(gpu.t_den) {
                    return Err(fail("exact entry parameter disagrees").into());
                }
            }
            Ok(())
        }
        other => Err(fail(&format!("CPU result disagrees: {other:?}")).into()),
    }
}

#[test]
fn a_two_root_miss_cannot_report_one_probe() -> Result<()> {
    use bytemuck::Zeroable;
    use lithium_core::centimetres::RegionKey;
    use lithium_core::cm_store::RegistryKey;
    use lithium_core::cm_tree::{ExportWindow, TreeLimits, TreeWorld};

    let first = RegionKey::new([0; 3])?;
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
    let revision = world.fill_region(0, first, 0)?;
    world.fill_region(revision, RegionKey::new([1, 0, 0])?, 0)?;
    let snapshot = world.snapshot();
    let exact = Segment {
        start: [0; 3],
        delta: [513 * Q as i32, 0, 0],
    }
    .exact(window)?;
    let packet = WideRayQ12::from_exact(window, &exact, WORK)?;
    let miss = CmHit {
        status: CmStatus::Miss as u32,
        t_den: 1,
        cell: [512, 0, 0],
        probes: 2,
        ..CmHit::zeroed()
    };
    compare_exact(&snapshot, window, packet, &exact, miss)?;
    for probes in [0, 1, 3] {
        let wrong = CmHit { probes, ..miss };
        assert!(compare_exact(&snapshot, window, packet, &exact, wrong).is_err());
    }
    let malformed = CmHit { t_num: 1, ..miss };
    assert!(compare_exact(&snapshot, window, packet, &exact, malformed).is_err());
    Ok(())
}
