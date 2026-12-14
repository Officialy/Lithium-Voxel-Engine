//! Worker-side geometric arrival, panning and filter target calculation.

use super::{EMPTY_TARGET, MAX_COMPONENTS, MotionError, PathTransfer, Target, validate_event};
use crate::lightning::thunder::prepared::{
    ListenerPose, OwnedThunderEvent, PropagationConfig, SourceKey, TextureEmission,
};

/// Small immutable worker metadata retained after PCM ownership is published.
/// No source owner, sample copy or shared reference count is retained here.
#[derive(Clone, Copy, Debug)]
pub struct MotionDescription {
    sources: [SourceKey; MAX_COMPONENTS],
    count: usize,
    sample_rate_hz: u32,
    config: PropagationConfig,
}

impl MotionDescription {
    /// Copy only identity/rate/configuration from an admitted dry event.
    pub fn from_event(event: &OwnedThunderEvent) -> Result<Self, MotionError> {
        validate_event(event)?;
        let mut description = Self {
            sources: [EMPTY_TARGET.source; MAX_COMPONENTS],
            count: event.emission_count(),
            sample_rate_hz: event.sample_rate_hz(),
            config: event.config(),
        };
        for (index, source) in description.sources[..description.count]
            .iter_mut()
            .enumerate()
        {
            *source = event
                .emission_info(index)
                .ok_or(MotionError::EventMismatch)?
                .source;
        }
        Ok(description)
    }

    /// Stable number of admitted source components.
    pub fn emission_count(&self) -> usize {
        self.count
    }

    /// Device rate to which this description is bound.
    pub fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    /// Initial dry event propagation configuration.
    pub fn config(&self) -> PropagationConfig {
        self.config
    }

    /// Exact fixed size of this owner-free description.
    pub fn allocated_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Fixed-size, allocation-free command prepared away from the audio thread.
///
/// Targets retain source ordering and rate; the receiver checks those against
/// its admitted moving state before changing anything. The host additionally
/// routes commands by its event ID and device epoch. At most 64 components are
/// represented; unused entries do not carry resources or PCM owners.
#[derive(Clone, Copy, Debug)]
pub struct MotionUpdate {
    pub(super) targets: [Target; MAX_COMPONENTS],
    pub(super) count: usize,
    pub(super) sample_rate_hz: u32,
    pub(super) transition_frames: u32,
}

impl MotionUpdate {
    /// Calculate one listener snapshot without allocating or changing the event.
    ///
    /// `emissions` must retain the event's original source order; positions use
    /// the same local frame as `listener`. Each transfer must come from a complete
    /// known path or an explicitly selected host policy. Travel timing is rounded
    /// upward to whole device frames. Gains and one-pole coefficients are ramped
    /// by the receiver over `transition_frames`, in `[1, sample_rate_hz]`.
    /// The moving renderer uses its fixed 50 ms filter tail; changing the
    /// fixed-event `config.filter_tail_s` does not extend that moving tail.
    pub fn prepare(
        event: &OwnedThunderEvent,
        emissions: &[TextureEmission],
        listener: ListenerPose,
        config: PropagationConfig,
        transfers: &[PathTransfer],
        transition_frames: u32,
    ) -> Result<Self, MotionError> {
        Self::prepare_description(
            &MotionDescription::from_event(event)?,
            emissions,
            listener,
            config,
            transfers,
            transition_frames,
        )
    }

    /// Prepare an update while the voice owns the event's PCM and state.
    /// The retained description contains no audio resource owners; all geometry,
    /// listener and material work stays on the worker/control side.
    pub fn prepare_description(
        description: &MotionDescription,
        emissions: &[TextureEmission],
        listener: ListenerPose,
        config: PropagationConfig,
        transfers: &[PathTransfer],
        transition_frames: u32,
    ) -> Result<Self, MotionError> {
        let rate = description.sample_rate_hz;
        if transition_frames == 0 || transition_frames > rate {
            return Err(MotionError::TransitionLimit);
        }
        if emissions.len() != description.count || transfers.len() != emissions.len() {
            return Err(MotionError::EventMismatch);
        }
        let right_norm = length(listener.right);
        if !finite(listener.position_m)
            || !right_norm.is_finite()
            || right_norm < 1e-12
            || !config.sound_speed_m_per_s.is_finite()
            || !(1.0..=10_000.0).contains(&config.sound_speed_m_per_s)
            || !config.near_distance_m.is_finite()
            || config.near_distance_m <= 0.0
            || !config.max_distance_m.is_finite()
            || config.max_distance_m < config.near_distance_m
            || !config.filter_tail_s.is_finite()
            || !(0.0..=2.0).contains(&config.filter_tail_s)
            || config
                .distance_lowpass_hz
                .is_some_and(|value| !valid_cutoff(value))
        {
            return Err(MotionError::InvalidParameters);
        }
        let right = listener.right.map(|value| value / right_norm);
        let mut update = Self {
            targets: [EMPTY_TARGET; MAX_COMPONENTS],
            count: emissions.len(),
            sample_rate_hz: rate,
            transition_frames,
        };
        for (index, (&emission, &transfer)) in emissions.iter().zip(transfers).enumerate() {
            if emission.source != description.sources[index] {
                return Err(MotionError::EventMismatch);
            }
            if !finite(emission.position_m)
                || !emission.gain.is_finite()
                || !(0.0..=16.0).contains(&emission.gain)
                || emission.emission_time_us > 128_000_000
                || !transfer.pressure_gain.is_finite()
                || !(0.0..=1.0).contains(&transfer.pressure_gain)
                || transfer
                    .lowpass_hz
                    .is_some_and(|value| !valid_cutoff(value))
            {
                return Err(MotionError::InvalidParameters);
            }
            let vector =
                std::array::from_fn(|axis| emission.position_m[axis] - listener.position_m[axis]);
            let distance = length(vector);
            if !distance.is_finite() || distance > config.max_distance_m {
                return Err(MotionError::InvalidParameters);
            }
            let pan = if distance == 0.0 {
                0.0
            } else {
                vector
                    .iter()
                    .zip(right)
                    .map(|(value, right)| value / distance * right)
                    .sum::<f64>()
                    .clamp(-1.0, 1.0)
            };
            let spreading = config.near_distance_m / distance.max(config.near_distance_m);
            let pressure = f64::from(emission.gain) * spreading * f64::from(transfer.pressure_gain);
            let stereo_gain = [
                (pressure * (0.5 * (1.0 - pan)).sqrt()) as f32,
                (pressure * (0.5 * (1.0 + pan)).sqrt()) as f32,
            ];
            let distance_cutoff = config
                .distance_lowpass_hz
                .and_then(|base| (distance > config.near_distance_m).then_some(base * spreading));
            let cutoff = match (distance_cutoff, transfer.lowpass_hz) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
            .map(|cutoff| cutoff.clamp(80.0, f64::from(rate) * 0.45));
            let pole = cutoff.map_or(0.0, |cutoff| {
                (-std::f64::consts::TAU * cutoff / f64::from(rate)).exp()
            });
            let numerator = emission
                .emission_time_us
                .checked_mul(u64::from(rate))
                .ok_or(MotionError::TimeOverflow)?;
            let travel = distance / config.sound_speed_m_per_s * f64::from(rate)
                + (numerator % 1_000_000) as f64 / 1_000_000.0;
            if !travel.is_finite() || travel > (1u64 << 40) as f64 {
                return Err(MotionError::TimeOverflow);
            }
            let arrival_frame = (numerator / 1_000_000)
                .checked_add(travel.ceil() as u64)
                .ok_or(MotionError::TimeOverflow)?;
            update.targets[index] = Target {
                source: emission.source,
                arrival_frame,
                stereo_gain,
                pole,
            };
        }
        Ok(update)
    }

    /// Number of ordered source targets in this command.
    pub fn emission_count(&self) -> usize {
        self.count
    }

    /// Exact retained size of this fixed command, including unused target slots.
    pub fn allocated_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
    }
}

fn valid_cutoff(value: f64) -> bool {
    value.is_finite() && (80.0..=96_000.0).contains(&value)
}
fn finite(point: [f64; 3]) -> bool {
    point.into_iter().all(f64::is_finite)
}
fn length(vector: [f64; 3]) -> f64 {
    vector[0].hypot(vector[1]).hypot(vector[2])
}
