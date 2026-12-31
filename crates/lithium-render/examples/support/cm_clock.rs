//! Encoder timestamps for one timed run (B05, B03). Each measured
//! submission owns two distinct slots so resolution and readback stay
//! outside the timed loop. The including crate supplies `Result` and
//! `cm_capture` at its root.

use crate::Result;

/// Both features must be enabled to bracket commands outside a pass.
pub(super) const FEATURES: wgpu::Features =
    wgpu::Features::TIMESTAMP_QUERY.union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

fn query_count(frames: u32) -> Result<u32> {
    if frames == 0 || frames > wgpu::QUERY_SET_MAX_QUERIES / 2 {
        return Err(format!("cannot fit {frames} timestamp pairs in one query set").into());
    }
    Ok(frames * 2)
}

fn elapsed_ms(pairs: &[[u64; 2]], period_ns: f32) -> Result<Vec<f64>> {
    if !period_ns.is_finite() || period_ns <= 0.0 {
        return Err("invalid device timestamp period".into());
    }
    let mut samples = Vec::with_capacity(pairs.len());
    for (frame, &[start, end]) in pairs.iter().enumerate() {
        if start == 0 || end <= start {
            return Err(
                format!("invalid trace timestamps at frame {frame}: {start}..{end}").into(),
            );
        }
        // Subtract on the integer clock before converting large absolute ticks.
        samples.push((end - start) as f64 * f64::from(period_ns) / 1_000_000.0);
    }
    Ok(samples)
}

/// A single run's timestamp pairs, indexed by zero-based measured frame.
pub(super) struct Clock {
    queries: wgpu::QuerySet,
    period_ns: f32,
}

impl Clock {
    /// Reserve slots for measured submissions only. Unsupported devices
    /// still collect CPU timings and report unavailable GPU durations.
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        count: u32,
    ) -> Result<Option<Self>> {
        let count = query_count(count)?;
        if !device.features().contains(FEATURES) {
            return Ok(None);
        }
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("cm trace timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count,
        });
        Ok(Some(Self {
            queries,
            period_ns: queue.get_timestamp_period(),
        }))
    }

    /// Write the first tick immediately before trace recording.
    pub(super) fn begin(&self, encoder: &mut wgpu::CommandEncoder, frame: u32) {
        encoder.write_timestamp(&self.queries, frame * 2);
    }

    /// Write the second tick immediately after trace recording.
    pub(super) fn end(&self, encoder: &mut wgpu::CommandEncoder, frame: u32) {
        encoder.write_timestamp(&self.queries, frame * 2 + 1);
    }

    /// Resolve every pair once after the final measured submission.
    pub(super) fn finish(self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Vec<f64>> {
        let count = self.queries.count();
        let resolved = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cm resolved trace timestamps"),
            size: u64::from(count) * u64::from(wgpu::QUERY_SIZE),
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&self.queries, 0..count, &resolved, 0);
        queue.submit([encoder.finish()]);
        let pairs = crate::cm_capture::records(device, queue, &resolved, (count / 2) as usize)?;
        elapsed_ms(&pairs, self.period_ns)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_sample_fits_two_distinct_slots_or_fails_before_allocation() {
        let limit = wgpu::QUERY_SET_MAX_QUERIES;
        assert_eq!(query_count(8).unwrap(), 16);
        assert_eq!(query_count(1800).unwrap(), 3600);
        assert_eq!(query_count(limit / 2).unwrap(), limit);
        for frames in [0, limit / 2 + 1, u32::MAX] {
            assert!(query_count(frames).is_err());
        }
    }

    #[test]
    fn subtracts_before_scaling_and_preserves_frame_order() {
        let pairs = [[10, 400_010], [u64::MAX - 1, u64::MAX]];
        assert_eq!(elapsed_ms(&pairs, 2.5).unwrap(), [1.0, 0.0000025]);
    }

    #[test]
    fn unusable_period_or_pair_rejects_the_run() {
        for period in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(elapsed_ms(&[[1, 2]], period).is_err());
        }
        for pair in [[0, 1], [2, 2], [5, 4], [u64::MAX, 1]] {
            assert!(elapsed_ms(&[[1, 2], pair], 1.0).is_err());
        }
    }
}
