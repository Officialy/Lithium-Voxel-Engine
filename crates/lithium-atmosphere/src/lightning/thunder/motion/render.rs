//! Continuous audio-side source cursors and bounded parameter ramps.

use super::{
    EMPTY_TARGET, FILTER_TAIL_SECONDS, MAX_BLOCK_FRAMES, MAX_COMPONENTS, MotionError, MotionUpdate,
    Target, validate_event,
};
use crate::lightning::thunder::prepared::OwnedThunderEvent;

#[derive(Clone, Copy, Debug)]
struct Component {
    target: Target,
    start_gain: [f32; 2],
    start_pole: f64,
    ramp_start: u64,
    ramp_end: u64,
    source_frames: u64,
    begun: bool,
    filter_state: f64,
}

const EMPTY_COMPONENT: Component = Component {
    target: EMPTY_TARGET,
    start_gain: [0.0; 2],
    start_pole: 0.0,
    ramp_start: 0,
    ramp_end: 0,
    source_frames: 0,
    begun: false,
    filter_state: 0.0,
};

impl Component {
    fn parameters(&self, frame: u64) -> ([f32; 2], f64) {
        if frame >= self.ramp_end {
            return (self.target.stereo_gain, self.target.pole);
        }
        if frame <= self.ramp_start {
            return (self.start_gain, self.start_pole);
        }
        let phase = (frame - self.ramp_start) as f64 / (self.ramp_end - self.ramp_start) as f64;
        let gains = std::array::from_fn(|channel| {
            (f64::from(self.start_gain[channel])
                + phase * f64::from(self.target.stereo_gain[channel] - self.start_gain[channel]))
                as f32
        });
        (
            gains,
            self.start_pole + phase * (self.target.pole - self.start_pole),
        )
    }
}

/// Fixed-capacity state over an externally owned immutable dry source event.
///
/// The state holds no PCM owners, heap allocations, locks or callbacks. A host
/// may allocate this struct on its worker and transfer that owner with the event.
/// At most 64 sources are mixed in stable input order. Resource retirement remains
/// the host's responsibility. The finite filter tail is 50 ms, at least 25 time
/// constants at the 80 Hz minimum cutoff; it ends at exact silence.
#[derive(Clone, Debug)]
pub struct MovingThunderState {
    components: [Component; MAX_COMPONENTS],
    count: usize,
    sample_rate_hz: u32,
    next_frame: Option<u64>,
    tail_frames: u64,
    end_frame: u64,
}

impl MovingThunderState {
    /// Initialize from the event's unchanged fixed-listener arrival and gains.
    /// Filtered events are rejected: motion always reads the original B textures.
    pub fn new(event: &OwnedThunderEvent) -> Result<Self, MotionError> {
        validate_event(event)?;
        let mut state = Self {
            components: [EMPTY_COMPONENT; MAX_COMPONENTS],
            count: event.emission_count(),
            sample_rate_hz: event.sample_rate_hz(),
            next_frame: None,
            tail_frames: (FILTER_TAIL_SECONDS * f64::from(event.sample_rate_hz())).ceil() as u64,
            end_frame: 0,
        };
        for index in 0..state.count {
            let info = event
                .emission_info(index)
                .ok_or(MotionError::EventMismatch)?;
            let source_frames = u64::try_from(
                event
                    .component_samples(index)
                    .ok_or(MotionError::EventMismatch)?
                    .len(),
            )
            .map_err(|_| MotionError::TimeOverflow)?;
            let end = info
                .arrival_frame
                .checked_add(source_frames)
                .and_then(|end| end.checked_add(state.tail_frames))
                .ok_or(MotionError::TimeOverflow)?;
            let target = Target {
                source: info.source,
                arrival_frame: info.arrival_frame,
                stereo_gain: info.stereo_gain,
                pole: 0.0,
            };
            state.components[index] = Component {
                target,
                start_gain: info.stereo_gain,
                source_frames,
                ..EMPTY_COMPONENT
            };
            state.end_frame = state.end_frame.max(end);
        }
        Ok(state)
    }

    /// Apply a checked target at the next event-relative frame boundary.
    ///
    /// An already-started source keeps its original arrival/cursor. A pending
    /// source can move earlier or later; if its new arrival is already past, the
    /// elapsed source prefix is skipped and a bounded fade avoids a sudden onset.
    /// No source is replayed. All identity/overflow checks precede mutation.
    pub fn apply_update(
        &mut self,
        update: &MotionUpdate,
        first_event_frame: u64,
    ) -> Result<(), MotionError> {
        self.validate_cursor(first_event_frame)?;
        if update.count != self.count || update.sample_rate_hz != self.sample_rate_hz {
            return Err(MotionError::EventMismatch);
        }
        let ramp_end = first_event_frame
            .checked_add(u64::from(update.transition_frames))
            .ok_or(MotionError::TimeOverflow)?;
        let mut end_frame = 0;
        for (component, target) in self.components[..self.count].iter().zip(&update.targets) {
            if component.target.source != target.source {
                return Err(MotionError::EventMismatch);
            }
            let arrival = if component.begun {
                component.target.arrival_frame
            } else {
                target.arrival_frame
            };
            let end = arrival
                .checked_add(component.source_frames)
                .and_then(|end| end.checked_add(self.tail_frames))
                .ok_or(MotionError::TimeOverflow)?;
            end_frame = end_frame.max(end);
        }
        for (component, &target) in self.components[..self.count]
            .iter_mut()
            .zip(&update.targets)
        {
            let (mut gain, pole) = component.parameters(first_event_frame);
            let arrival = if component.begun {
                component.target.arrival_frame
            } else {
                target.arrival_frame
            };
            if !component.begun && arrival < first_event_frame {
                gain = [0.0; 2];
            }
            component.start_gain = gain;
            component.start_pole = pole;
            component.ramp_start = first_event_frame;
            component.ramp_end = ramp_end;
            component.target = Target {
                arrival_frame: arrival,
                ..target
            };
        }
        self.end_frame = end_frame;
        Ok(())
    }

    /// Mix a contiguous block without allocating, releasing owners or locking.
    /// A dry, unchanged plan is sample-identical to fixed-listener playback.
    pub fn render_add(
        &mut self,
        event: &OwnedThunderEvent,
        first_event_frame: u64,
        out: &mut [[f32; 2]],
    ) -> Result<(), MotionError> {
        self.validate_cursor(first_event_frame)?;
        if out.len() > MAX_BLOCK_FRAMES {
            return Err(MotionError::BlockLimit);
        }
        let output_end = first_event_frame
            .checked_add(out.len() as u64)
            .ok_or(MotionError::TimeOverflow)?;
        if event.sample_rate_hz() != self.sample_rate_hz || event.emission_count() != self.count {
            return Err(MotionError::EventMismatch);
        }
        for (index, component) in self.components[..self.count].iter().enumerate() {
            let info = event
                .emission_info(index)
                .ok_or(MotionError::EventMismatch)?;
            let samples = event
                .component_samples(index)
                .ok_or(MotionError::EventMismatch)?;
            if info.source != component.target.source
                || samples.len() as u64 != component.source_frames
                || info.filtered
            {
                return Err(MotionError::EventMismatch);
            }
        }
        for (index, component) in self.components[..self.count].iter_mut().enumerate() {
            let samples = event
                .component_samples(index)
                .ok_or(MotionError::EventMismatch)?;
            let first = first_event_frame.max(component.target.arrival_frame);
            let end = output_end
                .min(component.target.arrival_frame + component.source_frames + self.tail_frames);
            if first >= end {
                continue;
            }
            component.begun = true;
            for frame in first..end {
                let source_index = (frame - component.target.arrival_frame) as usize;
                let input = samples.get(source_index).copied().map_or(0.0, f64::from);
                let (gain, pole) = component.parameters(frame);
                component.filter_state = input + pole * (component.filter_state - input);
                let sample = if frame + 1
                    == component.target.arrival_frame + component.source_frames + self.tail_frames
                {
                    0.0
                } else {
                    component.filter_state as f32
                };
                let destination = &mut out[(frame - first_event_frame) as usize];
                destination[0] += sample * gain[0];
                destination[1] += sample * gain[1];
            }
        }
        self.next_frame = Some(output_end);
        Ok(())
    }

    /// Exclusive end of all retained source/filter support after the last update.
    pub fn end_frame(&self) -> u64 {
        self.end_frame
    }

    /// Earliest retained arrival that can contribute nonzero pressure.
    pub fn earliest_arrival_frame(&self) -> Option<u64> {
        self.components[..self.count]
            .iter()
            .filter(|component| {
                component.start_gain != [0.0; 2] || component.target.stereo_gain != [0.0; 2]
            })
            .map(|component| component.target.arrival_frame)
            .min()
    }

    /// Exact inline retained size, excluding the separately owned event and bank.
    pub fn allocated_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
    }

    fn validate_cursor(&self, frame: u64) -> Result<(), MotionError> {
        if self.next_frame.is_some_and(|next| next != frame) {
            Err(MotionError::DiscontinuousCursor)
        } else {
            Ok(())
        }
    }
}
