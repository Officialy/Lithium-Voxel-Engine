//! Device timing of the verified B01 orbit packets on one named discrete
//! adapter. Each orbit radius first passes the exact native parity check
//! (CPU entries, minimal probes and one-probe-short budgets at both
//! anchors); its full-budget packets are then timed on the near upload,
//! alone and together, through the shared round-robin timer. The timed
//! records must equal the verified records.

use super::cm_timing::{self, Batch, SAMPLES, WARMUP};
use super::gpu::{Pair, Target, Verified};
use super::{Prepared, Result, checked_orbits, rays};
use lithium_render::cm_gpu::CmHit;

/// Lanes per group in the divergence proxy, as on 32-wide subgroups.
const LANES: usize = 32;

/// Total probes over 32 × each group's maximum, if each group of 32
/// consecutive records ran in lockstep. A CPU model, not a measurement.
fn lane_utilization(hits: &[CmHit]) -> f64 {
    let total: u64 = hits.iter().map(|hit| u64::from(hit.probes)).sum();
    let lockstep: u64 = hits
        .chunks(LANES)
        .map(|group| LANES as u64 * u64::from(group.iter().map(|h| h.probes).max().unwrap_or(0)))
        .sum();
    total as f64 / lockstep as f64
}

pub(super) fn run(target: &Target, prepared: &Prepared) -> Result<()> {
    let pair = Pair::new(target, &prepared.a, &prepared.b, prepared.words)?;
    let (device, queue, near) = pair.parts();
    let orbits = checked_orbits()?;
    let count = orbits.len() * rays::COUNT;
    let mut all_packets = Vec::with_capacity(count);
    let mut all_hits = Vec::with_capacity(count);
    let mut batches = Vec::new();
    let mut references = Vec::new();
    for (radius, segments) in orbits {
        let Verified { packets, hits } = pair.check(&prepared.near, &segments)?;
        all_packets.extend_from_slice(&packets);
        all_hits.extend_from_slice(&hits);
        batches.push(Batch {
            upload: near,
            packets,
        });
        references.push((format!("r{radius}"), hits));
    }
    batches.push(Batch {
        upload: near,
        packets: all_packets,
    });
    references.push(("all".into(), all_hits));
    let timings = cm_timing::time(device, queue, &batches)?;
    for ((name, hits), timing) in references.iter().zip(timings) {
        if timing.hits != *hits {
            return Err(format!("B01 timed {name} records differ from parity").into());
        }
        let probes: u64 = hits.iter().map(|hit| u64::from(hit.probes)).sum();
        let max = hits.iter().map(|hit| hit.probes).max().unwrap_or(0);
        let (gpu, wall) = (timing.device, timing.wall);
        eprintln!(
            "B01 time {name} upload_bytes={} rays={} probes={probes} max_probes={max} lane_utilization_proxy={:.3} device_ms mean={:.4} median={:.4} p99={:.4} wall_ms mean={:.4} p99={:.4} probes_per_ns={:.3}",
            near.size_bytes(),
            hits.len(),
            lane_utilization(hits),
            gpu.mean,
            gpu.median,
            gpu.p99,
            wall.mean,
            wall.p99,
            probes as f64 / (gpu.median * 1e6),
        );
    }
    eprintln!("B01 time rounds: {WARMUP} warmup, {SAMPLES} measured per set");
    Ok(())
}
