//! Device timing of a scene's verified packets on one named discrete
//! adapter, for each export form's upload and each packet set, through
//! the shared round-robin timer. The timed records must equal the
//! verified parity records. The including crate supplies `Result`,
//! `SCENE`, `cm_timing` and the scene parity module as `gpu`.

use super::cm_timing::{self, Batch, SAMPLES, WARMUP};
use super::gpu::{Parity, Probes};
use super::{Result, SCENE};

/// A named subset of the parity packets, by index.
pub(super) struct Set {
    pub name: &'static str,
    pub indices: Vec<usize>,
}

/// Time every set on the first anchor's upload of each form in `forms`,
/// named in the order the parity check uploaded them, and print device
/// and wall statistics per form and set.
pub(super) fn run(parity: &Parity, forms: &[&str], sets: &[Set]) -> Result<()> {
    let Parity {
        device,
        queue,
        wide,
        packets,
        hits,
        probes,
    } = parity;
    if forms.is_empty() || wide.len() < forms.len() {
        return Err(format!("{SCENE} timing needs one upload per form").into());
    }
    let mut labels = Vec::with_capacity(forms.len() * sets.len());
    let mut batches = Vec::with_capacity(forms.len() * sets.len());
    for (&form, upload) in forms.iter().zip(wide) {
        for set in sets {
            labels.push((form, upload.size_bytes(), set));
            batches.push(Batch {
                upload,
                packets: set.indices.iter().map(|&i| packets[i]).collect(),
            });
        }
    }
    let timings = cm_timing::time(device, queue, &batches)?;
    for ((form, bytes, set), timing) in labels.into_iter().zip(timings) {
        if set
            .indices
            .iter()
            .zip(&timing.hits)
            .any(|(&i, hit)| hits[i] != *hit)
        {
            return Err(format!(
                "{SCENE} timed {form} {} records differ from parity",
                set.name
            )
            .into());
        }
        let subset = Probes(set.indices.iter().map(|&i| probes.0[i]).collect());
        let (gpu, wall) = (timing.device, timing.wall);
        eprintln!(
            "{SCENE} time {form} {} upload_bytes={bytes} rays={} probes={} max_probes={} lane_utilization_proxy={:.3} device_ms mean={:.4} median={:.4} p99={:.4} wall_ms mean={:.4} p99={:.4} probes_per_ns={:.3}",
            set.name,
            set.indices.len(),
            subset.total(),
            subset.0.iter().max().copied().unwrap_or(0),
            subset.lane_utilization(),
            gpu.mean,
            gpu.median,
            gpu.p99,
            wall.mean,
            wall.p99,
            subset.total() as f64 / (gpu.median * 1e6),
        );
    }
    eprintln!("{SCENE} time rounds: {WARMUP} warmup, {SAMPLES} measured per form and set");
    Ok(())
}
