//! Worker-prepared fixed-listener propagation for immutable thunder textures.
//!
//! Travel time is stored as an offset, never as leading PCM silence. Rendering
//! only borrows admitted sources and writes the caller's buffer. Preparation and
//! destruction belong outside the audio callback.

use std::borrow::Cow;
use std::mem::size_of;

use thiserror::Error;

use super::bank::{PreparedThunderBank, SourceKey};

mod owned;
pub use owned::OwnedThunderEvent;

const HARD_EMISSIONS: usize = 64;
const HARD_EVENT_BYTES: usize = 128 * 1024 * 1024;
const MAX_EMISSION_TIME_US: u64 = 128_000_000;
const MAX_TRAVEL_FRAMES: f64 = (1u64 << 40) as f64;

/// One source texture emitted at a stable physical position and event time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureEmission {
    /// Source model identity in the immutable bank.
    pub source: SourceKey,
    /// Metres relative to the same external anchor as the listener.
    pub position_m: [f64; 3],
    /// Microseconds after the event epoch; at most 128 seconds.
    pub emission_time_us: u64,
    /// Fixed linear pressure gain in `[0, 16]`, before distance and panning.
    pub gain: f32,
}

/// A listener snapshot; source positions and this position use one local frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListenerPose {
    /// Listener reception position in local metres.
    pub position_m: [f64; 3],
    /// Listener-right direction. Preparation normalizes this nonzero vector.
    pub right: [f64; 3],
}

impl Default for ListenerPose {
    fn default() -> Self {
        Self {
            position_m: [0.0; 3],
            right: [1.0, 0.0, 0.0],
        }
    }
}

/// Authored straight-path propagation, separate from the source's timbre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropagationConfig {
    /// Homogeneous speed in metres per second, in `[1, 10_000]`.
    pub sound_speed_m_per_s: f64,
    /// Unit-gain distance. Pressure gain is `near / max(range, near)`.
    /// Sources within this distance also bypass the optional filter exactly.
    pub near_distance_m: f64,
    /// Largest admitted source-to-listener distance; farther sources are errors.
    pub max_distance_m: f64,
    /// Optional authored low-pass base cutoff, in `[80, 96_000]` Hz.
    ///
    /// Beyond `near_distance_m`, the cutoff is `base * near / range`, clamped
    /// to `[80, 0.45 * sample_rate]`. This first-order color is not a calibrated
    /// atmospheric absorption model. `None` preserves the prepared source.
    pub distance_lowpass_hz: Option<f64>,
    /// Finite zero-input filter tail. With filtering enabled this must be
    /// between 0.05 and 2 seconds; otherwise any value in `[0, 2]` is accepted.
    /// At the minimum 80 Hz cutoff, 0.05 seconds is over 25 decay constants.
    pub filter_tail_s: f64,
}

impl Default for PropagationConfig {
    fn default() -> Self {
        Self {
            sound_speed_m_per_s: 343.0,
            near_distance_m: 20.0,
            max_distance_m: 30_000.0,
            distance_lowpass_hz: Some(12_000.0),
            filter_tail_s: 0.35,
        }
    }
}

/// Admission for the event's own retained allocation, excluding its shared bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventLimits {
    /// Maximum descriptors, including zero-gain entries; at most 64.
    pub max_emissions: usize,
    /// Owner, descriptor capacity and filtered PCM capacity; at most 128 MiB.
    pub max_bytes: usize,
}

impl Default for EventLimits {
    fn default() -> Self {
        Self {
            max_emissions: 16,
            max_bytes: 16 * 1024 * 1024,
        }
    }
}

/// A rejected preparation or render; render errors leave the output untouched.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum EventError {
    /// Propagation, sample rate or admission limits are unsupported.
    #[error("prepared thunder configuration is outside its finite supported range")]
    InvalidConfiguration,
    /// The listener has nonfinite coordinates or no usable right direction.
    #[error("prepared thunder listener must be finite with a nonzero right direction")]
    InvalidListener,
    /// An emission has invalid position, gain or event time.
    #[error("prepared thunder emission has invalid position, gain or event time")]
    InvalidEmission,
    /// A requested source is absent from the immutable bank or has no samples.
    #[error("prepared thunder source is absent or empty")]
    MissingSource,
    /// An emission exceeds the explicit propagation range.
    #[error("prepared thunder source exceeds the admitted listener distance")]
    DistanceLimit,
    /// Input descriptors exceed the configured count.
    #[error("prepared thunder emission count exceeds its budget")]
    EmissionBudget,
    /// Complete retained allocation exceeds the configured byte budget.
    #[error("prepared thunder event allocation exceeds its byte budget")]
    MemoryBudget,
    /// A fallible worker-side allocation failed.
    #[error("prepared thunder event allocation failed")]
    AllocationFailed,
    /// The finite event/render frame interval cannot be represented safely.
    #[error("prepared thunder event or output frame interval is too large")]
    TimeOverflow,
}

/// Fixed propagation metadata for one admitted emission, including silent ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmissionInfo {
    /// Source identity, independent of its position in the bank.
    pub source: SourceKey,
    /// Straight-line source-to-listener distance in metres.
    pub distance_m: f64,
    /// Computed arrival rounded upward to an integer output frame.
    pub arrival_frame: u64,
    /// Exclusive end of the source and any finite filter tail.
    pub end_frame: u64,
    /// Fixed left/right pressure gains, including distance attenuation.
    pub stereo_gain: [f32; 2],
    /// Whether this event owns a filtered copy of the source.
    pub filtered: bool,
}

#[derive(Debug)]
struct Component<'bank> {
    samples: Cow<'bank, [f32]>,
    info: EmissionInfo,
}

#[derive(Clone, Copy)]
struct Admitted<'bank> {
    source: &'bank [f32],
    info: EmissionInfo,
    cutoff_hz: Option<f64>,
    sample_frames: usize,
}

/// Immutable event prepared for one listener and the bank's output sample rate.
///
/// Source PCM is borrowed when unfiltered. Only filtered copies allocate PCM;
/// travel delays never allocate silence. `allocated_bytes` counts this owner's
/// retained capacities, while the caller must separately account the live bank
/// and other prepared events. Rendering neither allocates nor retires resources.
#[derive(Debug)]
pub struct PreparedThunderEvent<'bank> {
    components: Vec<Component<'bank>>,
    config: PropagationConfig,
    listener: ListenerPose,
    sample_rate_hz: u32,
    allocated_bytes: usize,
    earliest_arrival: Option<u64>,
    end_frame: u64,
}

impl<'bank> PreparedThunderEvent<'bank> {
    /// Validate every input and complete count/PCM requirements before allocating.
    ///
    /// Call this on a worker or control thread. Arrival is rounded upward from
    /// the computed geometric delay, introducing less than one output-frame
    /// timing quantization. The listener and panning remain fixed for this plan.
    pub fn prepare(
        bank: &'bank PreparedThunderBank,
        emissions: &[TextureEmission],
        listener: ListenerPose,
        config: PropagationConfig,
        limits: EventLimits,
    ) -> Result<Self, EventError> {
        let rate = bank.sample_rate_hz();
        validate_config(config, limits, rate)?;
        let listener = validate_listener(listener)?;
        if emissions.len() > limits.max_emissions {
            return Err(EventError::EmissionBudget);
        }
        let mut admitted = [None; HARD_EMISSIONS];
        let mut minimum_bytes = owner_bytes(emissions.len())?;
        let mut remaining_pcm_bytes = 0usize;
        for (slot, emission) in admitted.iter_mut().zip(emissions) {
            let entry = admit(bank, *emission, listener, config)?;
            if entry.info.filtered {
                let bytes = pcm_bytes(entry.sample_frames)?;
                minimum_bytes = add_bytes(minimum_bytes, bytes)?;
                remaining_pcm_bytes = add_bytes(remaining_pcm_bytes, bytes)?;
            }
            *slot = Some(entry);
        }
        if minimum_bytes > limits.max_bytes {
            return Err(EventError::MemoryBudget);
        }

        let mut components = Vec::new();
        components
            .try_reserve_exact(emissions.len())
            .map_err(|_| EventError::AllocationFailed)?;
        let mut allocated_bytes = owner_bytes(components.capacity())?;
        if add_bytes(allocated_bytes, remaining_pcm_bytes)? > limits.max_bytes {
            return Err(EventError::MemoryBudget);
        }
        let mut earliest_arrival = None;
        let mut end_frame = 0;
        for entry in admitted.into_iter().flatten() {
            let samples = if let Some(cutoff) = entry.cutoff_hz {
                let mut owned = Vec::new();
                owned
                    .try_reserve_exact(entry.sample_frames)
                    .map_err(|_| EventError::AllocationFailed)?;
                remaining_pcm_bytes -= pcm_bytes(entry.sample_frames)?;
                allocated_bytes = add_bytes(allocated_bytes, pcm_bytes(owned.capacity())?)?;
                if add_bytes(allocated_bytes, remaining_pcm_bytes)? > limits.max_bytes {
                    return Err(EventError::MemoryBudget);
                }
                lowpass_into(&mut owned, entry.source, entry.sample_frames, cutoff, rate);
                Cow::Owned(owned)
            } else {
                Cow::Borrowed(entry.source)
            };
            if entry.info.stereo_gain.iter().any(|gain| *gain > 0.0) {
                earliest_arrival = Some(
                    earliest_arrival.map_or(entry.info.arrival_frame, |first: u64| {
                        first.min(entry.info.arrival_frame)
                    }),
                );
                end_frame = end_frame.max(entry.info.end_frame);
            }
            components.push(Component {
                samples,
                info: entry.info,
            });
        }
        Ok(Self {
            components,
            config,
            listener,
            sample_rate_hz: rate,
            allocated_bytes,
            earliest_arrival,
            end_frame,
        })
    }

    /// Add a frame interval in stable emission order without allocation or state.
    ///
    /// `first_frame` is relative to the event epoch at `sample_rate_hz`. No
    /// normalization, panning modulation or limiting is performed. The caller
    /// owns mix headroom and final limiting. Overflow is checked before writing.
    pub fn render_add(&self, first_frame: u64, out: &mut [[f32; 2]]) -> Result<(), EventError> {
        let count = u64::try_from(out.len()).map_err(|_| EventError::TimeOverflow)?;
        let output_end = first_frame
            .checked_add(count)
            .ok_or(EventError::TimeOverflow)?;
        for component in &self.components {
            let first = first_frame.max(component.info.arrival_frame);
            let end = output_end.min(component.info.end_frame);
            if first >= end {
                continue;
            }
            // The intersections are bounded by the corresponding slice lengths.
            let output_start = (first - first_frame) as usize;
            let source_start = (first - component.info.arrival_frame) as usize;
            let length = (end - first) as usize;
            let destination = &mut out[output_start..output_start + length];
            let source = &component.samples[source_start..source_start + length];
            for (frame, sample) in destination.iter_mut().zip(source) {
                frame[0] += sample * component.info.stereo_gain[0];
                frame[1] += sample * component.info.stereo_gain[1];
            }
        }
        Ok(())
    }

    /// Output rate of every source and frame address in this plan.
    pub fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    /// Validated propagation parameters.
    pub fn config(&self) -> PropagationConfig {
        self.config
    }

    /// Fixed listener snapshot, with its right vector normalized.
    pub fn listener(&self) -> ListenerPose {
        self.listener
    }

    /// Count of admitted descriptors, including zero-gain sources.
    pub fn emission_count(&self) -> usize {
        self.components.len()
    }

    /// Propagation metadata in the original stable emission order.
    pub fn emission_info(&self, index: usize) -> Option<EmissionInfo> {
        self.components.get(index).map(|component| component.info)
    }

    /// First geometric arrival among nonzero-gain emissions; `None` if silent.
    pub fn earliest_arrival_frame(&self) -> Option<u64> {
        self.earliest_arrival
    }

    /// Exclusive end among nonzero-gain emissions, or zero for a silent event.
    pub fn end_frame(&self) -> u64 {
        self.end_frame
    }

    /// Accounted retained owner/descriptor/filtered-PCM capacities in bytes.
    pub fn allocated_bytes(&self) -> usize {
        self.allocated_bytes
    }
}

fn validate_config(
    config: PropagationConfig,
    limits: EventLimits,
    rate: u32,
) -> Result<(), EventError> {
    if ![22_050, 44_100, 48_000, 96_000].contains(&rate)
        || !config.sound_speed_m_per_s.is_finite()
        || !(1.0..=10_000.0).contains(&config.sound_speed_m_per_s)
        || !config.near_distance_m.is_finite()
        || config.near_distance_m <= 0.0
        || !config.max_distance_m.is_finite()
        || config.max_distance_m < config.near_distance_m
        || !config.filter_tail_s.is_finite()
        || !(0.0..=2.0).contains(&config.filter_tail_s)
        || limits.max_emissions == 0
        || limits.max_emissions > HARD_EMISSIONS
        || limits.max_bytes > HARD_EVENT_BYTES
    {
        return Err(EventError::InvalidConfiguration);
    }
    if let Some(cutoff) = config.distance_lowpass_hz
        && (!cutoff.is_finite()
            || !(80.0..=96_000.0).contains(&cutoff)
            || config.filter_tail_s < 0.05)
    {
        return Err(EventError::InvalidConfiguration);
    }
    Ok(())
}

fn validate_listener(mut listener: ListenerPose) -> Result<ListenerPose, EventError> {
    let norm = length(listener.right);
    if !finite(listener.position_m) || !norm.is_finite() || norm < 1.0e-12 {
        return Err(EventError::InvalidListener);
    }
    listener.right = listener.right.map(|value| value / norm);
    Ok(listener)
}

fn admit<'bank>(
    bank: &'bank PreparedThunderBank,
    emission: TextureEmission,
    listener: ListenerPose,
    config: PropagationConfig,
) -> Result<Admitted<'bank>, EventError> {
    if !finite(emission.position_m)
        || !emission.gain.is_finite()
        || !(0.0..=16.0).contains(&emission.gain)
        || emission.emission_time_us > MAX_EMISSION_TIME_US
    {
        return Err(EventError::InvalidEmission);
    }
    let source = bank
        .source(emission.source)
        .filter(|source| !source.is_empty())
        .ok_or(EventError::MissingSource)?;
    let vector = std::array::from_fn(|axis| emission.position_m[axis] - listener.position_m[axis]);
    let range = length(vector);
    if !range.is_finite() {
        return Err(EventError::InvalidEmission);
    }
    if range > config.max_distance_m {
        return Err(EventError::DistanceLimit);
    }
    let pan = if range == 0.0 {
        0.0
    } else {
        vector
            .iter()
            .zip(listener.right)
            .map(|(value, right)| (value / range) * right)
            .sum::<f64>()
            .clamp(-1.0, 1.0)
    };
    let pressure =
        f64::from(emission.gain) * (config.near_distance_m / range.max(config.near_distance_m));
    let stereo_gain = [
        (pressure * (0.5 * (1.0 - pan)).sqrt()) as f32,
        (pressure * (0.5 * (1.0 + pan)).sqrt()) as f32,
    ];
    let cutoff_hz = config.distance_lowpass_hz.and_then(|base| {
        (range > config.near_distance_m).then(|| {
            (base * (config.near_distance_m / range))
                .clamp(80.0, f64::from(bank.sample_rate_hz()) * 0.45)
        })
    });
    let tail_frames = if cutoff_hz.is_some() {
        (config.filter_tail_s * f64::from(bank.sample_rate_hz())).ceil() as usize
    } else {
        0
    };
    let sample_frames = source
        .len()
        .checked_add(tail_frames)
        .ok_or(EventError::MemoryBudget)?;
    let arrival_frame = arrival_frame(
        emission.emission_time_us,
        range,
        config,
        bank.sample_rate_hz(),
    )?;
    let end_frame = arrival_frame
        .checked_add(u64::try_from(sample_frames).map_err(|_| EventError::TimeOverflow)?)
        .ok_or(EventError::TimeOverflow)?;
    Ok(Admitted {
        source,
        info: EmissionInfo {
            source: emission.source,
            distance_m: range,
            arrival_frame,
            end_frame,
            stereo_gain,
            filtered: cutoff_hz.is_some(),
        },
        cutoff_hz,
        sample_frames,
    })
}

fn arrival_frame(
    emission_time_us: u64,
    range: f64,
    config: PropagationConfig,
    rate: u32,
) -> Result<u64, EventError> {
    let emission_numerator = emission_time_us
        .checked_mul(u64::from(rate))
        .ok_or(EventError::TimeOverflow)?;
    let whole = emission_numerator / 1_000_000;
    let fractional = (emission_numerator % 1_000_000) as f64 / 1_000_000.0;
    let travel = range / config.sound_speed_m_per_s * f64::from(rate) + fractional;
    if !travel.is_finite() || travel > MAX_TRAVEL_FRAMES {
        return Err(EventError::TimeOverflow);
    }
    whole
        .checked_add(travel.ceil() as u64)
        .ok_or(EventError::TimeOverflow)
}

fn lowpass_into(out: &mut Vec<f32>, source: &[f32], frames: usize, cutoff: f64, rate: u32) {
    let pole = (-std::f64::consts::TAU * cutoff / f64::from(rate)).exp();
    let mut state = 0.0;
    for index in 0..frames {
        let input = source.get(index).copied().map_or(0.0, f64::from);
        state = input + pole * (state - input);
        out.push(state as f32);
    }
    // The admitted tail exceeds 25 decay constants even at the 80 Hz floor.
    // End at exact silence after the bounded zero-input continuation.
    if let Some(last) = out.last_mut() {
        *last = 0.0;
    }
}

fn finite(point: [f64; 3]) -> bool {
    point.into_iter().all(f64::is_finite)
}

fn length(vector: [f64; 3]) -> f64 {
    vector[0].hypot(vector[1]).hypot(vector[2])
}

fn pcm_bytes(capacity: usize) -> Result<usize, EventError> {
    capacity
        .checked_mul(size_of::<f32>())
        .ok_or(EventError::MemoryBudget)
}

fn owner_bytes(component_capacity: usize) -> Result<usize, EventError> {
    component_capacity
        .checked_mul(size_of::<Component<'_>>())
        .and_then(|bytes| bytes.checked_add(size_of::<PreparedThunderEvent<'_>>()))
        .ok_or(EventError::MemoryBudget)
}

fn add_bytes(first: usize, second: usize) -> Result<usize, EventError> {
    first.checked_add(second).ok_or(EventError::MemoryBudget)
}

#[cfg(test)]
#[path = "event_tests.rs"]
mod tests;
