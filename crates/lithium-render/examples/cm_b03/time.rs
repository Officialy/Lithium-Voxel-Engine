//! Device timing of the verified B03 forest packets on one named discrete
//! adapter. Each set's full-budget packets are uploaded once; rounds then
//! retrace every set in turn, one submission in flight, with encoder
//! timestamps around each trace. Records are read back afterwards and
//! must equal the verified parity records.

use super::Result;
use super::cm_capture;
use super::cm_clock::Clock;
use super::gpu::{Parity, Probes};
use lithium_render::cm_gpu::{WideQ12Batch, WideRayQ12};
use std::time::Instant;

const WARMUP: u32 = 100;
const SAMPLES: u32 = 300;

/// A named subset of the parity packets, by index.
pub(super) struct Set {
    pub name: &'static str,
    pub indices: Vec<usize>,
}

fn stats(mut samples: Vec<f64>) -> [f64; 3] {
    samples.sort_by(f64::total_cmp);
    let mean = samples.iter().sum::<f64>() / samples.len() as f64;
    let at = |q: f64| samples[((samples.len() - 1) as f64 * q).round() as usize];
    [mean, at(0.5), at(0.99)]
}

/// Time every set and print device and wall statistics per set.
pub(super) fn run(parity: &Parity, sets: &[Set]) -> Result<()> {
    let Parity {
        device,
        queue,
        wide,
        packets,
        hits,
        probes,
    } = parity;
    let snapshot = wide.first().ok_or("B03 timing needs an upload")?;
    let mut batches = Vec::with_capacity(sets.len());
    for set in sets {
        let input: Vec<WideRayQ12> = set.indices.iter().map(|&i| packets[i]).collect();
        let mut batch = WideQ12Batch::new(device, snapshot, input.len(), input.len())?;
        let mut encoder = device.create_command_encoder(&Default::default());
        batch.write_and_record(queue, &mut encoder, &input)?;
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely())?;
        batches.push(batch);
    }
    let mut clocks = Vec::with_capacity(sets.len());
    for _ in sets {
        clocks.push(Clock::new(device, queue, SAMPLES)?.ok_or("B03 timing needs timestamps")?);
    }
    let mut walls = vec![Vec::with_capacity(SAMPLES as usize); sets.len()];
    for round in 0..WARMUP + SAMPLES {
        for (i, batch) in batches.iter().enumerate() {
            let measured = round.checked_sub(WARMUP);
            let start = Instant::now();
            let mut encoder = device.create_command_encoder(&Default::default());
            if let Some(frame) = measured {
                clocks[i].begin(&mut encoder, frame);
            }
            batch.record_uploaded(&mut encoder)?;
            if let Some(frame) = measured {
                clocks[i].end(&mut encoder, frame);
            }
            queue.submit([encoder.finish()]);
            device.poll(wgpu::PollType::wait_indefinitely())?;
            if measured.is_some() {
                walls[i].push(start.elapsed().as_secs_f64() * 1e3);
            }
        }
    }
    for (((set, batch), clock), wall) in sets.iter().zip(&batches).zip(clocks).zip(walls) {
        let traced = cm_capture::hits(device, queue, batch.hits_buffer(), set.indices.len())?;
        if set
            .indices
            .iter()
            .zip(&traced)
            .any(|(&i, hit)| hits[i] != *hit)
        {
            return Err(format!("B03 timed {} records differ from parity", set.name).into());
        }
        let subset = Probes(set.indices.iter().map(|&i| probes.0[i]).collect());
        let [mean, median, p99] = stats(clock.finish(device, queue)?);
        let [wall_mean, _, wall_p99] = stats(wall);
        eprintln!(
            "B03 time {} rays={} probes={} max_probes={} lane_utilization_proxy={:.3} device_ms mean={mean:.4} median={median:.4} p99={p99:.4} wall_ms mean={wall_mean:.4} p99={wall_p99:.4} probes_per_ns={:.3}",
            set.name,
            set.indices.len(),
            subset.total(),
            subset.0.iter().max().copied().unwrap_or(0),
            subset.lane_utilization(),
            subset.total() as f64 / (median * 1e6),
        );
    }
    eprintln!("B03 time rounds: {WARMUP} warmup, {SAMPLES} measured per set");
    Ok(())
}
