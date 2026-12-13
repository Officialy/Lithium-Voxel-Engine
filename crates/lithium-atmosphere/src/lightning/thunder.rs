//! Distributed, causal procedural thunder for the CPU reference laboratory.
//!
//! Source patches are physical quadrature points, not visual vertices. This
//! module has no audio-device, geometry-query or production callback integration.
//! It uses finite procedural kernels and straight paths in a uniform atmosphere.

use std::mem::size_of;

use thiserror::Error;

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
    pub attack_s: f64,
    /// Calibrated reference pressure scale in [0, 1]; not physical pascals.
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
// Smooth interpolated noise has controlled bandwidth, not an ideal brick-wall
// spectrum. The laboratory renders at >=16 kHz; no shock-CFD claim is made.
fn source_bands(seed: u64, time: f64, attack: f64, duration: f64) -> [f64; 3] {
    let attack_phase = time / attack;
    let fade_in = -(-attack_phase).exp_m1();
    let remaining = (1.0 - time / duration).max(0.0);
    let fade_out = remaining * remaining;
    let roll = fade_in * fade_out * (-3.0 * time / duration).exp();
    let crack = fade_in * fade_out * (-time / (12.0 * attack)).exp();
    let shock = attack_phase * (1.0 - 0.5 * attack_phase) * (-attack_phase).exp() * fade_out;
    [
        0.85 * roll * smooth_noise(seed ^ 0x006c_6f77, time * 32.0),
        0.40 * roll * smooth_noise(seed ^ 0x006d_6964, time * 220.0),
        0.80 * shock + 0.60 * crack * smooth_noise(seed ^ 0x6869_6768, time * 2_200.0),
    ]
}

fn smooth_noise(seed: u64, coordinate: f64) -> f64 {
    let index = coordinate.floor() as u64;
    let phase = coordinate - index as f64;
    let blend = phase * phase * (3.0 - 2.0 * phase);
    let first = hash_noise(seed, index);
    first + (hash_noise(seed, index.wrapping_add(1)) - first) * blend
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
mod tests {
    use super::*;

    fn patch(range: f64) -> AcousticPatch {
        AcousticPatch {
            position_m: [range, 0.0, 0.0],
            emission_time_us: 0,
            pressure_weight: 1.0,
            seed: 42,
        }
    }

    fn no_absorption() -> ThunderConfig {
        ThunderConfig {
            absorption_nepers_per_m: [0.0; 3],
            ..ThunderConfig::default()
        }
    }

    #[test]
    fn direct_sound_is_causal_at_configured_speed() {
        let plan = ThunderPlan::new(no_absorption(), vec![patch(343.0)]).unwrap();
        assert_eq!(plan.earliest_arrival_s([0.0; 3]), Some(1.0));
        assert_eq!(plan.sample_mono(0.99, [0.0; 3]), 0.0);
        assert_eq!(plan.sample_mono(1.0, [0.0; 3]), 0.0);
        assert!(plan.sample_mono(1.002, [0.0; 3]).abs() > 1.0e-6);
        assert_eq!(
            plan.sample_mono(1.0 + plan.config().source_duration_s, [0.0; 3]),
            0.0
        );
    }

    #[test]
    fn reception_position_controls_delay_and_pressure_spreading() {
        let plan = ThunderPlan::new(no_absorption(), vec![patch(686.0)]).unwrap();
        let source_age = 0.01;
        let far = plan.sample_mono(2.0 + source_age, [0.0; 3]);
        let near = plan.sample_mono(1.0 + source_age, [343.0, 0.0, 0.0]);
        assert!(far.abs() > 1.0e-7);
        assert!((near / far - 2.0).abs() < 1.0e-10);
        assert_eq!(plan.sample_mono(1.01, [0.0; 3]), 0.0);
        assert!(plan.sample_mono(1.01, [343.0, 0.0, 0.0]).abs() > 1.0e-7);
    }

    #[test]
    fn coherent_subdivision_preserves_pressure_exactly() {
        let one = ThunderPlan::new(no_absorption(), vec![patch(343.0)]).unwrap();
        let half = AcousticPatch {
            pressure_weight: 0.5,
            ..patch(343.0)
        };
        let two = ThunderPlan::new(no_absorption(), vec![half, half]).unwrap();
        for sample in 0..1000 {
            let time = 1.0 + sample as f64 / 1000.0;
            assert_eq!(
                one.sample_mono(time, [0.0; 3]),
                two.sample_mono(time, [0.0; 3])
            );
        }
    }

    #[test]
    fn seeked_capture_matches_the_same_timeline_slice() {
        let plan = ThunderPlan::new(no_absorption(), vec![patch(343.0)]).unwrap();
        let mut full = vec![0.0_f32; 2048];
        let mut slice = vec![0.0_f32; 1024];
        plan.render_mono_into(&mut full, 1.0, 48_000, [0.0; 3])
            .unwrap();
        plan.render_mono_into(&mut slice, 1.0 + 1024.0 / 48_000.0, 48_000, [0.0; 3])
            .unwrap();
        for (a, b) in full[1024..].iter().zip(slice) {
            assert!((a - b).abs() < 1.0e-7);
        }
        let time = 1.1;
        let expected = plan.sample_mono(time, [0.0; 3]);
        let _ = plan.sample_mono(1.9, [0.0; 3]);
        assert_eq!(expected, plan.sample_mono(time, [0.0; 3]));
    }

    #[test]
    fn sources_and_capacity_are_bounded_and_invalid_input_is_silent() {
        let tiny = ThunderConfig {
            max_patches: 1,
            ..no_absorption()
        };
        assert!(matches!(
            ThunderPlan::new(tiny, vec![patch(1.0); 2]),
            Err(ThunderError::PatchBudget)
        ));
        let mut oversized = Vec::with_capacity(128);
        oversized.push(patch(1.0));
        let cap = ThunderConfig {
            max_plan_bytes: size_of::<ThunderPlan>() + size_of::<AcousticPatch>(),
            ..tiny
        };
        assert!(matches!(
            ThunderPlan::new(cap, oversized),
            Err(ThunderError::MemoryBudget)
        ));
        assert!(matches!(
            ThunderPlan::new(tiny, vec![patch(f64::NAN)]),
            Err(ThunderError::InvalidPatch)
        ));
        let plan = ThunderPlan::new(no_absorption(), vec![patch(0.0)]).unwrap();
        assert!(plan.sample_mono(0.01, [0.0; 3]).is_finite());
        assert_eq!(plan.sample_mono(f64::NAN, [0.0; 3]), 0.0);
        assert_eq!(plan.sample_mono(1.0, [f64::NAN, 0.0, 0.0]), 0.0);
    }

    #[test]
    fn emission_timestamp_and_stereo_direction_are_preserved() {
        let source = AcousticPatch {
            emission_time_us: 250_000,
            ..patch(343.0)
        };
        let plan = ThunderPlan::new(no_absorption(), vec![source]).unwrap();
        assert_eq!(plan.earliest_arrival_s([0.0; 3]), Some(1.25));
        let stereo = plan.sample_stereo(1.26, [0.0; 3], [1.0, 0.0, 0.0]);
        assert_eq!(stereo[0], 0.0);
        assert!((stereo[1] - plan.sample_mono(1.26, [0.0; 3])).abs() < 1.0e-12);
    }
}
