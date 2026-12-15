//! Native-Int64 GPU parity for the B03 tree on a CPU Vulkan adapter: the
//! same packets through the V1 and wide V2 queries at both anchors.

use super::cm_compare::compare;
use super::cm_software::{self, Result};
use super::rays::Segment;
use lithium_core::cm_tree::{Query, SnapshotExport, TreeSnapshot};
use lithium_render::cm_gpu::{
    CmHit, CmRayQ12, CmStatus, PackedSnapshot, SnapshotGpu, WideRayQ12, WideSnapshotGpu,
};

/// Probe allowance per packet. Every B03 ray completes within it.
pub(super) const WORK: u32 = 4096;
const MAX_WORDS: usize = 1 << 26;

/// One anchor's immutable export and CPU snapshot.
pub(super) struct Anchor<'a> {
    pub export: &'a SnapshotExport,
    pub snapshot: &'a TreeSnapshot,
}

struct Uploads {
    v1: SnapshotGpu,
    wide: WideSnapshotGpu,
}

fn upload(device: &wgpu::Device, export: &SnapshotExport) -> Result<Uploads> {
    let packed = PackedSnapshot::new(export, MAX_WORDS)?;
    let words = packed.words().len();
    Ok(Uploads {
        v1: SnapshotGpu::new(device, &packed)?,
        wide: WideSnapshotGpu::new(device, export, words)?,
    })
}

// Trace with both formats at both anchors; all four record sets must be
// byte-identical.
fn trace(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    uploads: &[Uploads; 2],
    v1: &[CmRayQ12],
    wide: &[WideRayQ12],
) -> Result<Vec<CmHit>> {
    let hits = uploads[0].v1.trace_q12(device, queue, v1)?;
    for other in [
        uploads[1].v1.trace_q12(device, queue, v1)?,
        uploads[0].wide.trace(device, queue, wide)?,
        uploads[1].wide.trace(device, queue, wide)?,
    ] {
        if other != hits {
            return Err("B03 records differ between formats or anchors".into());
        }
    }
    Ok(hits)
}

/// Check every segment on the GPU and return the probe total.
pub(super) fn check(anchors: [Anchor; 2], segments: &[Segment]) -> Result<u64> {
    let (device, queue) = cm_software::software_device(wgpu::Features::SHADER_INT64)?;
    let uploads = [
        upload(&device, anchors[0].export)?,
        upload(&device, anchors[1].export)?,
    ];
    let window = anchors[0].export.window();
    let mut v1 = Vec::with_capacity(segments.len());
    let mut wide = Vec::with_capacity(segments.len());
    let mut exact = Vec::with_capacity(segments.len());
    for &segment in segments {
        let ray = segment.exact(window)?;
        let far = anchors[1].export.window();
        let packet = CmRayQ12::from_exact(window, &ray, WORK)?;
        if packet != CmRayQ12::from_exact(far, &segment.exact(far)?, WORK)? {
            return Err(format!("B03 translation changed a packet: {segment:?}").into());
        }
        v1.push(packet);
        wide.push(WideRayQ12::from_exact(window, &ray, WORK)?);
        exact.push(ray);
    }
    let hits = trace(&device, &queue, &uploads, &v1, &wide)?;
    let snapshot = anchors[0].snapshot;
    let mut probes = 0;
    for (i, hit) in hits.iter().enumerate() {
        compare(snapshot, window, v1[i], &exact[i], *hit)?;
        let used = hit.probes as usize;
        if !matches!(hit.kind(), Some(CmStatus::Hit | CmStatus::Miss))
            || snapshot.raycast(&exact[i], used - 1) != Query::BudgetExceeded
        {
            return Err(format!("B03 GPU probes are not minimal: {hit:?}").into());
        }
        probes += u64::from(hit.probes);
        v1[i].work = hit.probes - 1;
        wide[i] = wide[i].with_work(hit.probes - 1);
    }
    let short = trace(&device, &queue, &uploads, &v1, &wide)?;
    if short.iter().zip(&hits).any(|(short, full)| {
        short.kind() != Some(CmStatus::Budget) || short.probes != full.probes - 1
    }) {
        return Err("B03 one-probe-short replay did not exhaust its budget".into());
    }
    eprintln!(
        "B03 native parity: {} V1 and wide records identical at both anchors, {} one probe short, probes={probes}",
        hits.len(),
        short.len()
    );
    Ok(probes)
}
