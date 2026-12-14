//! Distributed, causal procedural thunder for the CPU reference laboratory.
//!
//! Source patches are physical quadrature points, not visual vertices. This
//! module has no audio-device, geometry-query or production callback integration.
//! It uses finite procedural kernels and straight paths in a uniform atmosphere.
//! The source is an authored, spectrally shaped approximation, not a shock-wave
//! solution or a perceptually validated substitute for recorded thunder.

use std::mem::size_of;

use thiserror::Error;

pub mod mapping;
pub mod motion;
pub mod playback;
pub mod prepared;
mod source;

const HARD_PATCH_LIMIT: usize = 4096;
const HARD_PLAN_BYTES: usize = 16 * 1024 * 1024;
const MAX_EVENT_TIME_US: u64 = 128_000_000;

/// One physical channel patch and one energetic pulse's acoustic contribution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcousticPatch {
    /// Source position in metres relative to the event's external world anchor.
    pub position_m: [f64; 3],
    /// Emission time in integer microseconds relative to the plan's epoch.
    pub emission_time_us: u64,
    /// Linear pressure quadrature weight in [0, 1], not acoustic energy in joules.
    ///
    /// Split a coherent physical patch by dividing this weight and preserving
    /// its seed. Derive weights from physical arclength and a calibrated heating
    /// model independently of the visible channel's tessellation.
    pub pressure_weight: f64,
    /// Stable identity for procedural texture and its coherence group.
    pub seed: u64,
}

/// Validated source, straight-path propagation and allocation limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThunderConfig {
    /// Homogeneous propagation speed in metres per second.
    pub sound_speed_m_per_s: f64,
    /// Distance at which pressure gain is one; closer paths are regularized.
    pub near_distance_m: f64,
    /// Maximum admitted source-to-listener distance in metres.
    pub max_distance_m: f64,
    /// Finite source-kernel support in seconds, at most twenty seconds.
    pub source_duration_s: f64,
    /// Bipolar attack time constant in seconds.
    ///
    /// Kernels have a soft spectral rolloff, not an ideal frequency cutoff.
    /// Very short custom attacks need oversampling before device-rate playback.
    pub attack_s: f64,
    /// Reference pressure scale in [0, 1]; not physical pascals.
    pub source_gain: f64,
    /// Amplitude absorption in nepers per metre for low, mid and high bands.
    pub absorption_nepers_per_m: [f64; 3],
    /// Maximum retained physical patches; also limited to 4096 by this reference.
    pub max_patches: usize,
    /// Byte cap including the supplied Vec capacity and the plan itself.
    pub max_plan_bytes: usize,
}

impl Default for ThunderConfig {
    fn default() -> Self {
        Self {
            sound_speed_m_per_s: 343.0,
            near_distance_m: 20.0,
            max_distance_m: 30_000.0,
            source_duration_s: 1.8,
            attack_s: 0.003,
            source_gain: 0.25,
            absorption_nepers_per_m: [0.000_005, 0.000_08, 0.000_4],
            max_patches: 512,
            max_plan_bytes: 1024 * 1024,
        }
    }
}

/// A rejected plan or render request; invalid values are never mixed.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum ThunderError {
    /// A source or propagation parameter is invalid or outside the finite model.
    #[error("thunder configuration is outside the supported finite range")]
    InvalidConfiguration,
    /// A source has invalid position, weight or event-relative emission time.
    #[error("an acoustic patch has invalid position, weight or emission time")]
    InvalidPatch,
    /// Retained patches exceed the count budget.
    #[error("thunder patch count exceeds the configured budget")]
    PatchBudget,
    /// The Vec's retained capacity exceeds the full plan byte budget.
    #[error("thunder plan allocation exceeds the configured byte budget")]
    MemoryBudget,
    /// Output sampling, coordinates or timestamps are invalid.
    #[error("thunder output requires a finite start, listener and supported sample rate")]
    InvalidRender,
}

/// Immutable physical source descriptors prepared outside an audio callback.
#[derive(Clone, Debug)]
pub struct ThunderPlan {
    config: ThunderConfig,
    patches: Vec<AcousticPatch>,
    allocated_bytes: usize,
}

impl ThunderPlan {
    /// Validates and takes ownership of an already bounded source Vec.
    ///
    /// Count and byte checks include dormant sources. The caller remains
    /// responsible for budgeting multiple live/retired plans together.
    pub fn new(config: ThunderConfig, patches: Vec<AcousticPatch>) -> Result<Self, ThunderError> {
        validate_config(config)?;
        if patches.len() > config.max_patches {
            return Err(ThunderError::PatchBudget);
        }
        let allocated_bytes = patches
            .capacity()
            .checked_mul(size_of::<AcousticPatch>())
            .and_then(|bytes| bytes.checked_add(size_of::<Self>()))
            .filter(|bytes| *bytes <= config.max_plan_bytes)
            .ok_or(ThunderError::MemoryBudget)?;
        for patch in &patches {
            if !finite_point(patch.position_m)
                || !patch.pressure_weight.is_finite()
                || !(0.0..=1.0).contains(&patch.pressure_weight)
                || patch.emission_time_us > MAX_EVENT_TIME_US
            {
                return Err(ThunderError::InvalidPatch);
            }
        }
        Ok(Self {
            config,
            patches,
            allocated_bytes,
        })
    }

    /// Returns the validated parameters, including explicit reference budgets.
    pub fn config(&self) -> ThunderConfig {
        self.config
    }

    /// Physical sources in stable input order.
    pub fn patches(&self) -> &[AcousticPatch] {
        &self.patches
    }

    /// Accounted retained bytes, including Vec capacity and the plan struct.
    pub fn allocated_bytes(&self) -> usize {
        self.allocated_bytes
    }

    /// First direct arrival from an admitted nonzero patch at a fixed listener.
    ///
    /// Re-evaluate when the listener moves. This is geometric onset; the causal
    /// source envelope is zero at that precise boundary and rises afterwards.
    pub fn earliest_arrival_s(&self, listener_m: [f64; 3]) -> Option<f64> {
        if !finite_point(listener_m) || self.config.source_gain == 0.0 {
            return None;
        }
        self.patches
            .iter()
            .filter(|patch| patch.pressure_weight > 0.0)
            .filter_map(|patch| {
                let range = distance(patch.position_m, listener_m);
                (range <= self.config.max_distance_m).then_some(
                    patch.emission_time_us as f64 * 1.0e-6
                        + range / self.config.sound_speed_m_per_s,
                )
            })
            .min_by(f64::total_cmp)
    }

    /// Samples unclipped reference pressure at the listener's reception position.
    ///
    /// Pure random-access evaluation permits seeks and moving listeners without
    /// a streaming PRNG or long silence buffers. Invalid query coordinates/time
    /// produce silence. No allocation, locking or external work occurs here.
    pub fn sample_mono(&self, time_s: f64, listener_m: [f64; 3]) -> f64 {
        if !time_s.is_finite() || time_s < 0.0 || !finite_point(listener_m) {
            return 0.0;
        }
        self.patches
            .iter()
            .map(|patch| self.patch_sample(patch, time_s, distance(patch.position_m, listener_m)))
            .sum()
    }

    /// Samples equal-power stereo using a finite nonzero listener-right vector.
    ///
    /// This is ordinary panning, not HRTF rendering. Invalid poses return silence.
    pub fn sample_stereo(
        &self,
        time_s: f64,
        listener_m: [f64; 3],
        listener_right: [f64; 3],
    ) -> [f64; 2] {
        let right_length = norm(listener_right);
        if !time_s.is_finite()
            || time_s < 0.0
            || !finite_point(listener_m)
            || !finite_point(listener_right)
            || !right_length.is_finite()
            || right_length == 0.0
        {
            return [0.0; 2];
        }
        let right = listener_right.map(|value| value / right_length);
        let mut output = [0.0; 2];
        for patch in &self.patches {
            let delta = std::array::from_fn(|axis| patch.position_m[axis] - listener_m[axis]);
            let range = norm(delta);
            let sample = self.patch_sample(patch, time_s, range);
            if sample == 0.0 {
                continue;
            }
            let pan = if range > 0.0 {
                delta
                    .iter()
                    .zip(right)
                    .map(|(x, y)| (x / range) * y)
                    .sum::<f64>()
                    .clamp(-1.0, 1.0)
            } else {
                0.0
            };
            output[0] += sample * (0.5 * (1.0 - pan)).sqrt();
            output[1] += sample * (0.5 * (1.0 + pan)).sqrt();
        }
        output
    }

    /// Fills caller-owned mono PCM for an offline reference capture.
    ///
    /// The output is not peak normalized or limited, preserving relative source
    /// weights and distance loss. Device/mixer integration owns final limiting.
    pub fn render_mono_into(
        &self,
        output: &mut [f32],
        start_time_s: f64,
        sample_rate_hz: u32,
        listener_m: [f64; 3],
    ) -> Result<(), ThunderError> {
        validate_render(start_time_s, sample_rate_hz, listener_m, output.len())?;
        let sample_period = 1.0 / f64::from(sample_rate_hz);
        for (index, sample) in output.iter_mut().enumerate() {
            *sample =
                self.sample_mono(start_time_s + index as f64 * sample_period, listener_m) as f32;
        }
        Ok(())
    }

    /// Fills caller-owned stereo PCM with the same random-access source timeline.
    pub fn render_stereo_into(
        &self,
        output: &mut [[f32; 2]],
        start_time_s: f64,
        sample_rate_hz: u32,
        listener_m: [f64; 3],
        listener_right: [f64; 3],
    ) -> Result<(), ThunderError> {
        validate_render(start_time_s, sample_rate_hz, listener_m, output.len())?;
        if !finite_point(listener_right)
            || norm(listener_right) == 0.0
            || !norm(listener_right).is_finite()
        {
            return Err(ThunderError::InvalidRender);
        }
        let sample_period = 1.0 / f64::from(sample_rate_hz);
        for (index, frame) in output.iter_mut().enumerate() {
            let sample = self.sample_stereo(
                start_time_s + index as f64 * sample_period,
                listener_m,
                listener_right,
            );
            *frame = sample.map(|value| value as f32);
        }
        Ok(())
    }

    fn patch_sample(&self, patch: &AcousticPatch, time_s: f64, range: f64) -> f64 {
        if !range.is_finite() || range > self.config.max_distance_m || patch.pressure_weight == 0.0
        {
            return 0.0;
        }
        let arrival =
            patch.emission_time_us as f64 * 1.0e-6 + range / self.config.sound_speed_m_per_s;
        // Compare absolute support boundaries before subtracting travel time.
        // Otherwise cancellation can make the exact end time appear inside
        // the kernel and leave a small nonzero tail past its finite support.
        if time_s <= arrival || time_s >= arrival + self.config.source_duration_s {
            return 0.0;
        }
        let elapsed = time_s - arrival;
        let bands = source_bands(
            patch.seed,
            elapsed,
            self.config.attack_s,
            self.config.source_duration_s,
        );
        let filtered: f64 = bands
            .into_iter()
            .zip(self.config.absorption_nepers_per_m)
            .map(|(amplitude, absorption)| amplitude * (-absorption * range).exp())
            .sum();
        let spreading = self.config.near_distance_m / range.max(self.config.near_distance_m);
        self.config.source_gain * patch.pressure_weight * spreading * filtered
    }
}

fn validate_config(config: ThunderConfig) -> Result<(), ThunderError> {
    if !config.sound_speed_m_per_s.is_finite()
        || !(1.0..=10_000.0).contains(&config.sound_speed_m_per_s)
        || !config.near_distance_m.is_finite()
        || config.near_distance_m <= 0.0
        || !config.max_distance_m.is_finite()
        || config.max_distance_m < config.near_distance_m
        || !config.source_duration_s.is_finite()
        || !(0.001..=20.0).contains(&config.source_duration_s)
        || !config.attack_s.is_finite()
        || config.attack_s < 1.0e-6
        || config.attack_s >= config.source_duration_s
        || !config.source_gain.is_finite()
        || !(0.0..=1.0).contains(&config.source_gain)
        || config
            .absorption_nepers_per_m
            .iter()
            .any(|x| !x.is_finite() || *x < 0.0)
        || config.max_patches == 0
        || config.max_patches > HARD_PATCH_LIMIT
        || config.max_plan_bytes < size_of::<ThunderPlan>()
        || config.max_plan_bytes > HARD_PLAN_BYTES
    {
        return Err(ThunderError::InvalidConfiguration);
    }
    Ok(())
}

fn validate_render(
    start: f64,
    rate: u32,
    listener: [f64; 3],
    frames: usize,
) -> Result<(), ThunderError> {
    if !start.is_finite()
        || start < 0.0
        || !(16_000..=384_000).contains(&rate)
        || !finite_point(listener)
        || !(start + frames as f64 / f64::from(rate)).is_finite()
    {
        return Err(ThunderError::InvalidRender);
    }
    Ok(())
}

fn finite_point(point: [f64; 3]) -> bool {
    point.into_iter().all(f64::is_finite)
}

fn norm(point: [f64; 3]) -> f64 {
    point[0].hypot(point[1]).hypot(point[2])
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    norm(std::array::from_fn(|axis| a[axis] - b[axis]))
}

// Finite source with independently attenuated low, mid and high components.
// Squared end envelopes and a quadratic bipolar onset join silence with zero
// slope. Seeded onset widths avoid identical pressure impulses across unrelated
// patches while coherent subdivisions still share exactly the same waveform.
fn source_bands(seed: u64, time: f64, attack: f64, duration: f64) -> [f64; 3] {
    let attack_phase = time / attack;
    let rise = -(-attack_phase).exp_m1();
    let fade_in = rise * rise;
    let remaining = (1.0 - time / duration).max(0.0);
    let fade_out = remaining * remaining;
    let roll = fade_in * fade_out * (-3.0 * time / duration).exp();
    let crack = fade_in * fade_out * (-time / (12.0 * attack)).exp();
    let shock_scale = 1.0 + 0.2 * hash_noise(seed ^ 0x006f_6e73_6574, 0);
    let shock_phase = attack_phase / shock_scale;
    let shock =
        shock_phase * shock_phase * (1.0 - shock_phase / 3.0) * (-shock_phase).exp() * fade_out;
    [
        0.85 * roll * band_noise(seed ^ 0x006c_6f77, time * 240.0),
        0.60 * roll * band_noise(seed ^ 0x006d_6964, time * 960.0),
        0.55 * shock
            + (0.22 * roll + 0.55 * crack) * band_noise(seed ^ 0x6869_6768, time * 3_840.0),
    ]
}

// Derivative of a cubic B-spline random lattice, using four hash values at any
// queried time. Zero-sum derivative weights suppress slow drift, and their
// variance normalization removes regular gain changes between lattice knots.
// Value and first derivative are continuous; the band-pass spectrum has a soft
// rolloff rather than an ideal cutoff. No streaming filter or noise buffer is
// needed, so seeking and source splitting do not alter the texture.
fn band_noise(seed: u64, coordinate: f64) -> f64 {
    let index = coordinate.floor() as u64;
    let phase = coordinate - index as f64;
    let squared = phase * phase;
    let weights = [
        -0.5 * (1.0 - phase) * (1.0 - phase),
        1.5 * squared - 2.0 * phase,
        -1.5 * squared + phase + 0.5,
        0.5 * squared,
    ];
    let mut value = 0.0;
    let mut variance = 0.0;
    for (offset, weight) in weights.into_iter().enumerate() {
        let knot = index.wrapping_sub(1).wrapping_add(offset as u64);
        value += weight * hash_noise(seed, knot);
        variance += weight * weight;
    }
    0.5 * value / variance.sqrt()
}

fn hash_noise(seed: u64, index: u64) -> f64 {
    let mut bits = seed ^ index.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    bits ^= bits >> 30;
    bits = bits.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits ^= bits >> 27;
    bits = bits.wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^= bits >> 31;
    (bits >> 11) as f64 * (2.0 / 9_007_199_254_740_992.0) - 1.0
}

#[cfg(test)]
#[path = "thunder_tests.rs"]
mod tests;
