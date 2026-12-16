//! Round-robin device timing of wide packet batches on one device. Each
//! batch's packets are uploaded once; every round then retraces every
//! batch in turn, one submission in flight, with encoder timestamps around
//! each trace, so all batches share one clock and thermal history. The
//! final records are read back for the caller to compare with verified
//! parity records. The including crate supplies `Result`, `cm_capture`
//! and `cm_clock` at its root.

use super::Result;
use super::cm_capture;
use super::cm_clock::Clock;
use lithium_render::cm_gpu::{CmHit, WideQ12Batch, WideRayQ12, WideSnapshotGpu};
use std::time::Instant;

/// Rounds traced before measurement starts.
pub(super) const WARMUP: u32 = 100;
/// Measured rounds; each batch contributes one sample per round.
pub(super) const SAMPLES: u32 = 300;

/// Packets to trace against one upload.
pub(super) struct Batch<'a> {
    pub upload: &'a WideSnapshotGpu,
    pub packets: Vec<WideRayQ12>,
}

/// Mean, median and 99th percentile, in milliseconds.
#[derive(Clone, Copy, Debug)]
pub(super) struct Summary {
    pub mean: f64,
    pub median: f64,
    pub p99: f64,
}

/// One batch's device and wall statistics and its final records.
pub(super) struct Timing {
    pub device: Summary,
    pub wall: Summary,
    pub hits: Vec<CmHit>,
}

pub(super) fn summary(mut samples: Vec<f64>) -> Result<Summary> {
    if samples.is_empty() {
        return Err("no timing samples".into());
    }
    samples.sort_by(f64::total_cmp);
    // Match the nearest-rank convention in scripts/cm_b05_bench.py.
    let at = |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1];
    Ok(Summary {
        mean: samples.iter().sum::<f64>() / samples.len() as f64,
        median: at(50),
        p99: at(99),
    })
}

#[test]
fn timing_percentiles_use_nearest_rank() -> Result<()> {
    let stats = summary((1..=300).rev().map(f64::from).collect())?;
    assert_eq!((stats.mean, stats.median, stats.p99), (150.5, 150.0, 297.0));
    Ok(())
}

/// Time every batch for `WARMUP + SAMPLES` rounds. The device must have
/// the encoder timestamp features of `cm_clock::FEATURES`.
pub(super) fn time(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    batches: &[Batch],
) -> Result<Vec<Timing>> {
    let mut state = Vec::with_capacity(batches.len());
    for batch in batches {
        let count = batch.packets.len();
        let mut gpu = WideQ12Batch::new(device, batch.upload, count, count)?;
        let mut encoder = device.create_command_encoder(&Default::default());
        gpu.write_and_record(queue, &mut encoder, &batch.packets)?;
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely())?;
        let clock = Clock::new(device, queue, SAMPLES)?
            .ok_or("timing needs encoder timestamps on this device")?;
        state.push((gpu, clock, Vec::with_capacity(SAMPLES as usize)));
    }
    for round in 0..WARMUP + SAMPLES {
        let measured = round.checked_sub(WARMUP);
        for (gpu, clock, wall) in &mut state {
            let start = Instant::now();
            let mut encoder = device.create_command_encoder(&Default::default());
            if let Some(frame) = measured {
                clock.begin(&mut encoder, frame);
            }
            gpu.record_uploaded(&mut encoder)?;
            if let Some(frame) = measured {
                clock.end(&mut encoder, frame);
            }
            queue.submit([encoder.finish()]);
            device.poll(wgpu::PollType::wait_indefinitely())?;
            if measured.is_some() {
                wall.push(start.elapsed().as_secs_f64() * 1e3);
            }
        }
    }
    let mut timings = Vec::with_capacity(state.len());
    for ((gpu, clock, wall), batch) in state.into_iter().zip(batches) {
        let hits = cm_capture::hits(device, queue, gpu.hits_buffer(), batch.packets.len())?;
        timings.push(Timing {
            device: summary(clock.finish(device, queue)?)?,
            wall: summary(wall)?,
            hits,
        });
    }
    Ok(timings)
}
