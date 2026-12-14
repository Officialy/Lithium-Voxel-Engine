//! Worker-prepared current integrals and transactional sample-clock exposure.
//!
//! Each 100 microsecond bin keeps its full numerical integral. Linear
//! interpolation redistributes that energy inside the bin, so frame preparation
//! is bounded table lookup instead of pulse quadrature. It can move light within
//! a bin by at most 100 microseconds; it is not exact sub-bin pulse sampling.

use super::{
    audio::StrikeSchedule,
    clock::{ClockError, elapsed_us},
};
use bytemuck::Zeroable;
use lithium_audio::thunder::ThunderStatus;
use lithium_render::cm_lightning::{LightningEnergy, LightningError, PreparedLightning};
use std::ops::Range;

/// Maximum time redistribution inside one prepared cumulative-energy bin.
pub(super) const BIN_US: u64 = 100;
const MAX_BYTES: usize = 8 << 20;
const MAX_EDGES: usize = 512;
const MAX_GAP_US: u128 = 250_000;
const RESUME_HZ: u32 = 60;

/// Admission, clock and transaction failures leave the accepted cursor intact.
#[derive(Debug, thiserror::Error)]
pub(super) enum ExposureError {
    #[error("exposure support must be a positive ordered interval")]
    Support,
    #[error("exposure table exceeds its 8 MiB simultaneous preparation budget")]
    Budget,
    #[error("exposure table allocation failed")]
    Allocation,
    #[error("exposure output must have one slot per physical edge")]
    OutputCount,
    #[error("exposure endpoints must be ordered")]
    Interval,
    #[error("prepared cumulative exposure is nonfinite or exceeds the GPU bound")]
    Energy,
    #[error("device frame clock moved backward within one strike epoch")]
    FrameRewind,
    #[error("exposure token is stale or was prepared for a hidden frame")]
    Stale,
    #[error("exposure transaction counter overflow")]
    CounterOverflow,
    #[error(transparent)]
    Clock(#[from] ClockError),
    #[error(transparent)]
    Lightning(#[from] LightningError),
}

type Result<T> = std::result::Result<T, ExposureError>;

/// Immutable cumulative edge energy with a fixed 8 MiB preparation allowance.
pub(super) struct ExposureBank {
    support: Range<u64>,
    edges: usize,
    bins: usize,
    cumulative: Vec<f64>,
}

impl ExposureBank {
    /// Integrate on a preparation worker before entering the frame loop.
    ///
    /// The caller supplies support from the earliest pulse onset through the
    /// latest pulse's finite integration end. Light outside that interval is
    /// zero. Starting the grid at the earliest onset avoids interpolation before
    /// the first flash. Each cumulative knot stores physical edge order.
    pub(super) fn prepare(prepared: &PreparedLightning, support: Range<u64>) -> Result<Self> {
        let duration = support
            .end
            .checked_sub(support.start)
            .filter(|&duration| duration != 0)
            .ok_or(ExposureError::Support)?;
        let edges = prepared.edge_count();
        if !(1..=MAX_EDGES).contains(&edges) {
            return Err(ExposureError::Budget);
        }
        let bins = usize::try_from(duration.div_ceil(BIN_US)).map_err(|_| ExposureError::Budget)?;
        let cells = bins
            .checked_add(1)
            .and_then(|knots| knots.checked_mul(edges))
            .ok_or(ExposureError::Budget)?;
        let scratch_bytes = edges * size_of::<LightningEnergy>();
        let planned = cells
            .checked_mul(size_of::<f64>())
            .and_then(|bytes| bytes.checked_add(scratch_bytes + size_of::<Self>()))
            .ok_or(ExposureError::Budget)?;
        if planned > MAX_BYTES {
            return Err(ExposureError::Budget);
        }
        let mut cumulative = Vec::new();
        cumulative
            .try_reserve_exact(cells)
            .map_err(|_| ExposureError::Allocation)?;
        cumulative.resize(cells, 0.0);
        let mut scratch = Vec::new();
        scratch
            .try_reserve_exact(edges)
            .map_err(|_| ExposureError::Allocation)?;
        scratch.resize(edges, LightningEnergy::zeroed());
        let mut result = Self {
            support,
            edges,
            bins,
            cumulative,
        };
        if result.allocated_bytes() + scratch.capacity() * size_of::<LightningEnergy>() > MAX_BYTES
        {
            return Err(ExposureError::Budget);
        }
        for bin in 0..bins {
            let start = result.support.start + bin as u64 * BIN_US;
            let end = start + (result.support.end - start).min(BIN_US);
            prepared.write_exposure(start, end, &mut scratch)?;
            for (edge, exposure) in scratch.iter().enumerate() {
                let previous = result.cumulative[bin * edges + edge];
                let next = previous + f64::from(exposure.value);
                // CmLightningPass admits at most 1e6 per edge, including the
                // complete support if the host combines several frame bins.
                if !next.is_finite() || !(previous..=1e6).contains(&next) {
                    return Err(ExposureError::Energy);
                }
                result.cumulative[(bin + 1) * edges + edge] = next;
            }
        }
        Ok(result)
    }

    /// Fill caller storage with an interval's energy, without allocation or
    /// numerical quadrature. Empty and out-of-support intervals are exact zero.
    /// An invalid count or reversed interval leaves the output untouched.
    pub(super) fn write(
        &self,
        start_us: u64,
        end_us: u64,
        output: &mut [LightningEnergy],
    ) -> Result<()> {
        if output.len() != self.edges {
            return Err(ExposureError::OutputCount);
        }
        if start_us > end_us {
            return Err(ExposureError::Interval);
        }
        let start = self.location(start_us);
        let end = self.location(end_us);
        for (edge, value) in output.iter_mut().enumerate() {
            let integrated = self.at(end, edge) - self.at(start, edge);
            *value = LightningEnergy {
                value: integrated.max(0.0) as f32,
                reserved: [0; 3],
            };
        }
        Ok(())
    }

    /// Retained table and owner bytes; temporary worker scratch is already gone.
    pub(super) fn allocated_bytes(&self) -> usize {
        size_of::<Self>() + self.cumulative.capacity() * size_of::<f64>()
    }

    /// Event-relative integer interval covered by this table.
    pub(super) fn support(&self) -> Range<u64> {
        self.support.clone()
    }

    /// Required output length, independent of visual refinement.
    pub(super) fn edge_count(&self) -> usize {
        self.edges
    }

    fn location(&self, time_us: u64) -> (usize, usize, f64) {
        if time_us <= self.support.start {
            return (0, 0, 0.0);
        }
        if time_us >= self.support.end {
            return (self.bins, self.bins, 0.0);
        }
        let offset = time_us - self.support.start;
        let lower = (offset / BIN_US) as usize;
        let begin = lower as u64 * BIN_US;
        let width = (self.support.end - self.support.start - begin).min(BIN_US);
        (lower, lower + 1, (offset - begin) as f64 / width as f64)
    }

    fn at(&self, (lower, upper, fraction): (usize, usize, f64), edge: usize) -> f64 {
        let a = self.cumulative[lower * self.edges + edge];
        let b = self.cumulative[upper * self.edges + edge];
        a + (b - a) * fraction
    }
}

/// Why a staged image has its current energy or retains the prior interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExposureKind {
    Unscheduled,
    EpochInvalid,
    Prestart,
    Hidden,
    Interval,
    AfterSupport,
    Reused,
    Skipped,
}

impl ExposureKind {
    /// Stable capture/report name without formatting or allocation.
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Unscheduled => "unscheduled",
            Self::EpochInvalid => "epoch-invalid",
            Self::Prestart => "prestart",
            Self::Hidden => "hidden",
            Self::Interval => "interval",
            Self::AfterSupport => "after-support",
            Self::Reused => "reused",
            Self::Skipped => "skipped",
        }
    }
}

/// A staged exposure token. Only successful image submission may commit it.
#[derive(Clone, Copy, Debug)]
pub(super) struct ExposureStep {
    /// First device frame included in this exposure, or the cursor for zero.
    pub(super) start_device_frame: u64,
    /// Exclusive ending device frame, read from the thunder voice's cursor.
    pub(super) end_device_frame: u64,
    /// Event-relative microseconds after checked integer frame conversion.
    pub(super) interval_us: Option<[u64; 2]>,
    /// Old event frames intentionally discarded by the hidden/stall policy.
    pub(super) skipped_frames: u64,
    /// Explicit preparation state, including an invalid audio epoch.
    pub(super) kind: ExposureKind,
    schedule: Option<StrikeSchedule>,
    generation: u64,
}

/// Accepted exposure cursor, separate from rejected camera or image proposals.
#[derive(Default)]
pub(super) struct ExposureCursor {
    accepted: Option<ExposureStep>,
    suspended: bool,
    generation: u64,
    skipped_frames: u64,
}

impl ExposureCursor {
    /// Stage an interval from the rendered audio sample cursor. Neither pulse
    /// integration nor heap activity occurs here. A rejected image leaves the
    /// accepted interval untouched; retrying reconstructs caller scratch even
    /// when it contains a previously rejected proposal.
    ///
    /// Hidden calls only mark suspension and write zero; do not commit their
    /// tokens. On resume or a gap over 250 ms, retain at most the latest 1/60 s
    /// instead of replaying a stale flash. Readiness/rate/revision mismatches
    /// produce zero and invalidate the retained schedule on successful commit.
    pub(super) fn stage(
        &mut self,
        bank: &ExposureBank,
        schedule: Option<StrikeSchedule>,
        clock: ThunderStatus,
        visible: bool,
        output: &mut [LightningEnergy],
    ) -> Result<ExposureStep> {
        if output.len() != bank.edge_count() {
            return Err(ExposureError::OutputCount);
        }
        let mut step = ExposureStep {
            start_device_frame: clock.next_device_frame,
            end_device_frame: clock.next_device_frame,
            interval_us: None,
            skipped_frames: 0,
            kind: ExposureKind::Unscheduled,
            schedule: None,
            generation: self.generation,
        };
        if !visible {
            if !self.suspended {
                // A token prepared before suspension must not later consume a
                // hidden interval or clear the fresh-interval resume policy.
                self.generation = self
                    .generation
                    .checked_add(1)
                    .ok_or(ExposureError::CounterOverflow)?;
            }
            self.suspended = true;
            step.generation = self.generation;
            step.kind = ExposureKind::Hidden;
            output.fill(LightningEnergy::zeroed());
            return Ok(step);
        }
        let Some(schedule) = schedule else {
            output.fill(LightningEnergy::zeroed());
            return Ok(step);
        };
        if !clock.ready
            || !clock.reset_acknowledged
            || clock.sample_rate_hz != Some(schedule.sample_rate_hz)
            || clock.rate_revision != schedule.rate_revision
        {
            step.kind = ExposureKind::EpochInvalid;
            output.fill(LightningEnergy::zeroed());
            return Ok(step);
        }
        step.schedule = Some(schedule);
        let previous = self
            .accepted
            .filter(|previous| previous.schedule == step.schedule);
        if previous.is_some_and(|previous| clock.next_device_frame < previous.end_device_frame) {
            return Err(ExposureError::FrameRewind);
        }
        if let Some(previous) = previous.filter(|previous| {
            previous.end_device_frame == clock.next_device_frame && !self.suspended
        }) {
            step.start_device_frame = previous.start_device_frame;
            step.interval_us = previous.interval_us;
            step.kind = ExposureKind::Reused;
            Self::write(bank, &step, output)?;
            return Ok(step);
        }
        if clock.next_device_frame <= schedule.start_device_frame {
            step.kind = ExposureKind::Prestart;
            output.fill(LightningEnergy::zeroed());
            return Ok(step);
        }
        let mut start = previous
            .map_or(schedule.start_device_frame, |previous| {
                previous.end_device_frame
            })
            .max(schedule.start_device_frame);
        let end = clock.next_device_frame;
        let large_gap =
            u128::from(end - start) * 1_000_000 > u128::from(schedule.sample_rate_hz) * MAX_GAP_US;
        if self.suspended || large_gap {
            let recent_frames = u64::from(schedule.sample_rate_hz / RESUME_HZ);
            let recent = end.saturating_sub(recent_frames).max(start);
            step.skipped_frames = recent - start;
            start = recent;
            step.kind = ExposureKind::Skipped;
        } else {
            step.kind = ExposureKind::Interval;
        }
        let start_us = elapsed_us(schedule.start_device_frame, start, schedule.sample_rate_hz)?
            .ok_or(ExposureError::FrameRewind)?;
        let end_us = elapsed_us(schedule.start_device_frame, end, schedule.sample_rate_hz)?
            .ok_or(ExposureError::FrameRewind)?;
        step.start_device_frame = start;
        step.interval_us = Some([start_us, end_us]);
        if start_us >= bank.support.end && step.kind != ExposureKind::Skipped {
            step.kind = ExposureKind::AfterSupport;
        }
        Self::write(bank, &step, output)?;
        Ok(step)
    }

    /// Commit only after this staged exposure reached the accepted GPU owner.
    /// Duplicate/stale tokens cannot consume time or double-count skipped work.
    pub(super) fn commit(&mut self, step: ExposureStep) -> Result<()> {
        if step.generation != self.generation || step.kind == ExposureKind::Hidden {
            return Err(ExposureError::Stale);
        }
        let next = self
            .generation
            .checked_add(1)
            .ok_or(ExposureError::CounterOverflow)?;
        self.accepted = Some(step);
        self.suspended = false;
        self.generation = next;
        self.skipped_frames = self.skipped_frames.saturating_add(step.skipped_frames);
        Ok(())
    }

    /// Intentionally discarded event frames across successful image submissions.
    pub(super) fn skipped_frames(&self) -> u64 {
        self.skipped_frames
    }

    fn write(
        bank: &ExposureBank,
        step: &ExposureStep,
        output: &mut [LightningEnergy],
    ) -> Result<()> {
        if let Some([start, end]) = step.interval_us {
            bank.write(start, end, output)
        } else {
            output.fill(LightningEnergy::zeroed());
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "exposure_tests.rs"]
mod tests;
