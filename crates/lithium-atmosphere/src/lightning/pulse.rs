//! Bounded CPU reference current pulses and exposure integrals.
//!
//! These engineering envelopes are not an electrical circuit or a plasma model.
//! Integration belongs on a preparation/reference worker, not an audio callback.

use thiserror::Error;

const MIN_TIME_S: f64 = 1.0e-12;
const MAX_TIME_S: f64 = 1.0e3;
const MAX_PEAK_A: f64 = 1.0e9;
const MAX_EXPONENT: f64 = 64.0;
const MAX_LOG_PANELS: usize = 4096;
const LOG_PANEL_WIDTH: f64 = 0.25;

/// Input parameters for a peak-normalized Heidler-family current envelope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeidlerConfig {
    /// Nonnegative peak current, in amperes; the reference accepts up to 1e9 A.
    pub peak_current_a: f64,
    /// Positive rising-shape constant, in seconds, within 1e-12..=1e3.
    pub rise_time_s: f64,
    /// Positive exponential decay constant, in seconds, within 1e-12..=1e3.
    pub decay_time_s: f64,
    /// Rising exponent in 1..=64; values above one have zero initial slope.
    pub exponent: f64,
}

/// Invalid pulse configuration or query; no invalid quantity is published.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum PulseError {
    /// A peak, time constant or exponent is outside the documented finite range.
    #[error("pulse parameters are outside the supported finite range")]
    InvalidConfiguration,
    /// Integration requires finite ordered endpoints.
    #[error("integration endpoints must be finite and ordered")]
    InvalidInterval,
    /// A query exceeded the fixed reference quadrature budget.
    #[error("pulse integration exceeds the reference quadrature budget")]
    IntegrationBudget,
    /// MTLE length and velocity must be positive and finite.
    #[error("MTLE parameters must be positive and finite")]
    InvalidPropagation,
    /// Distance must be finite and nonnegative.
    #[error("channel arclength must be finite and nonnegative")]
    InvalidDistance,
    /// A branch share must be finite and between zero and one.
    #[error("branch allocation must be in the interval [0, 1]")]
    InvalidAllocation,
    /// Query time must be finite.
    #[error("pulse query time must be finite")]
    InvalidTime,
}

/// A normalized pulse with its exact numerical maximum cached at construction.
#[derive(Clone, Copy, Debug)]
pub struct HeidlerPulse {
    config: HeidlerConfig,
    peak_time_s: f64,
    log_peak_shape: f64,
}

impl HeidlerPulse {
    /// Validates the shape and finds its peak by bounded bisection in log time.
    pub fn new(config: HeidlerConfig) -> Result<Self, PulseError> {
        if !config.peak_current_a.is_finite()
            || !(0.0..=MAX_PEAK_A).contains(&config.peak_current_a)
            || !config.rise_time_s.is_finite()
            || !(MIN_TIME_S..=MAX_TIME_S).contains(&config.rise_time_s)
            || !config.decay_time_s.is_finite()
            || !(MIN_TIME_S..=MAX_TIME_S).contains(&config.decay_time_s)
            || !config.exponent.is_finite()
            || !(1.0..=MAX_EXPONENT).contains(&config.exponent)
        {
            return Err(PulseError::InvalidConfiguration);
        }

        // With x=t/tau1, the derivative is zero when x(1+x^n)=n*tau2/tau1.
        // Logarithms avoid overflow for very different positive time constants.
        let target = config.exponent.ln() + config.decay_time_s.ln() - config.rise_time_s.ln();
        let mut lower = -100.0;
        let mut upper = 100.0;
        for _ in 0..128 {
            let middle = 0.5 * (lower + upper);
            let value = middle + softplus(config.exponent * middle);
            if value < target {
                lower = middle;
            } else {
                upper = middle;
            }
        }
        let peak_time_s = config.rise_time_s * (0.5 * (lower + upper)).exp();
        let log_peak_shape = log_shape(config, peak_time_s);
        Ok(Self {
            config,
            peak_time_s,
            log_peak_shape,
        })
    }

    /// Returns the validated input parameters.
    pub fn config(&self) -> HeidlerConfig {
        self.config
    }

    /// Physical time of the envelope maximum, in seconds after pulse onset.
    pub fn peak_time_s(&self) -> f64 {
        self.peak_time_s
    }

    /// Samples current in amperes; nonpositive and nonfinite times return zero.
    ///
    /// This convention prevents invalid presentation times from poisoning a
    /// buffer. Authoritative callers should validate their own clock conversion.
    pub fn current_a(&self, time_s: f64) -> f64 {
        if time_s <= 0.0 || !time_s.is_finite() || self.config.peak_current_a == 0.0 {
            return 0.0;
        }
        let log_normalized = (log_shape(self.config, time_s) - self.log_peak_shape).min(0.0);
        self.config.peak_current_a * log_normalized.exp()
    }

    /// Integrates current over a finite interval, returning ampere-seconds.
    ///
    /// Composite Gauss quadrature in log time resolves short pulses within long
    /// frame intervals. There are at most 4096 panels of sixteen evaluations.
    pub fn integral_current(&self, start_s: f64, end_s: f64) -> Result<f64, PulseError> {
        self.integrate(start_s, end_s, false)
    }

    /// Integrates squared current, in A² s, for an exposure or heating proxy.
    ///
    /// Multiplication by a resistance per metre gives energy per metre. It does
    /// not supply a physical channel resistance or luminous/acoustic efficiency.
    pub fn integral_current_squared(&self, start_s: f64, end_s: f64) -> Result<f64, PulseError> {
        self.integrate(start_s, end_s, true)
    }

    fn integrate(&self, start_s: f64, end_s: f64, square: bool) -> Result<f64, PulseError> {
        if !start_s.is_finite() || !end_s.is_finite() || start_s > end_s {
            return Err(PulseError::InvalidInterval);
        }
        let start_s = start_s.max(0.0);
        if end_s <= start_s || self.config.peak_current_a == 0.0 {
            return Ok(0.0);
        }
        let scale = self.config.rise_time_s.min(self.config.decay_time_s);
        let lower = log_one_plus_ratio(start_s, scale);
        let upper = log_one_plus_ratio(end_s, scale);
        let panels = ((upper - lower) / LOG_PANEL_WIDTH).ceil().max(1.0) as usize;
        if panels > MAX_LOG_PANELS {
            return Err(PulseError::IntegrationBudget);
        }
        let panel_width = (upper - lower) / panels as f64;
        let mut sum = 0.0;
        for panel in 0..panels {
            let center = lower + (panel as f64 + 0.5) * panel_width;
            let half_width = 0.5 * panel_width;
            for (abscissa, weight) in GAUSS_POSITIVE {
                for sign in [-1.0, 1.0] {
                    let u = center + sign * half_width * abscissa;
                    let time = if u < 1.0 {
                        scale * u.exp_m1()
                    } else {
                        (scale.ln() + u).exp() - scale
                    };
                    let current = self.current_a(time);
                    if current != 0.0 {
                        let value = if square { current * current } else { current };
                        sum += weight * half_width * value * (time + scale);
                    }
                }
            }
        }
        Ok(sum)
    }
}

// Positive half of the sixteen-point Gauss-Legendre quadrature rule.
const GAUSS_POSITIVE: [(f64, f64); 8] = [
    (0.095_012_509_837_637_44, 0.189_450_610_455_068_5),
    (0.281_603_550_779_258_9, 0.182_603_415_044_923_6),
    (0.458_016_777_657_227_4, 0.169_156_519_395_002_54),
    (0.617_876_244_402_643_8, 0.149_595_988_816_576_74),
    (0.755_404_408_355_003, 0.124_628_971_255_533_88),
    (0.865_631_202_387_831_8, 0.095_158_511_682_492_79),
    (0.944_575_023_073_232_6, 0.062_253_523_938_647_89),
    (0.989_400_934_991_649_9, 0.027_152_459_411_754_095),
];

fn softplus(value: f64) -> f64 {
    if value > 0.0 {
        value + (-value).exp().ln_1p()
    } else {
        value.exp().ln_1p()
    }
}

fn log_shape(config: HeidlerConfig, time_s: f64) -> f64 {
    let log_ratio = time_s.ln() - config.rise_time_s.ln();
    -softplus(-config.exponent * log_ratio) - time_s / config.decay_time_s
}

fn log_one_plus_ratio(time_s: f64, scale_s: f64) -> f64 {
    let ratio = time_s / scale_s;
    if ratio.is_finite() {
        ratio.ln_1p()
    } else {
        time_s.ln() - scale_s.ln()
    }
}

/// Propagation parameters for an MTLE-inspired graph-arclength extension.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MtleConfig {
    /// Pulse-front speed in metres per second, positive and finite.
    pub speed_m_per_s: f64,
    /// Exponential current attenuation length in metres, positive and finite.
    pub attenuation_length_m: f64,
}

/// Delayed and attenuated current envelope along a persistent channel.
///
/// Distance is measured from this pulse's origin. A ground return stroke must
/// be rooted at its attachment, rather than at the graph's growth seed.
#[derive(Clone, Copy, Debug)]
pub struct MtlePulse {
    base: HeidlerPulse,
    config: MtleConfig,
}

impl MtlePulse {
    /// Validates the finite positive propagation parameters.
    pub fn new(base: HeidlerPulse, config: MtleConfig) -> Result<Self, PulseError> {
        if !config.speed_m_per_s.is_finite()
            || config.speed_m_per_s <= 0.0
            || !config.attenuation_length_m.is_finite()
            || config.attenuation_length_m <= 0.0
        {
            return Err(PulseError::InvalidPropagation);
        }
        Ok(Self { base, config })
    }

    /// Current at an arclength and time, with a branch share in [0, 1].
    pub fn current_a(
        &self,
        distance_m: f64,
        time_from_origin_s: f64,
        allocation: f64,
    ) -> Result<f64, PulseError> {
        if !time_from_origin_s.is_finite() {
            return Err(PulseError::InvalidTime);
        }
        let (delay, gain) = self.delay_gain(distance_m, allocation)?;
        Ok(gain * self.base.current_a(time_from_origin_s - delay))
    }

    /// Integrates squared propagated current over a physical time interval.
    pub fn integral_current_squared(
        &self,
        distance_m: f64,
        start_s: f64,
        end_s: f64,
        allocation: f64,
    ) -> Result<f64, PulseError> {
        if !start_s.is_finite() || !end_s.is_finite() || start_s > end_s {
            return Err(PulseError::InvalidInterval);
        }
        let (delay, gain) = self.delay_gain(distance_m, allocation)?;
        if !delay.is_finite() || gain == 0.0 || end_s <= delay {
            return Ok(0.0);
        }
        let source_start = (start_s - delay).max(0.0);
        Ok(gain
            * gain
            * self
                .base
                .integral_current_squared(source_start, end_s - delay)?)
    }

    fn delay_gain(&self, distance_m: f64, allocation: f64) -> Result<(f64, f64), PulseError> {
        if !distance_m.is_finite() || distance_m < 0.0 {
            return Err(PulseError::InvalidDistance);
        }
        if !allocation.is_finite() || !(0.0..=1.0).contains(&allocation) {
            return Err(PulseError::InvalidAllocation);
        }
        Ok((
            distance_m / self.config.speed_m_per_s,
            allocation * (-distance_m / self.config.attenuation_length_m).exp(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pulse() -> HeidlerPulse {
        HeidlerPulse::new(HeidlerConfig {
            peak_current_a: 30_000.0,
            rise_time_s: 2.0e-6,
            decay_time_s: 50.0e-6,
            exponent: 4.0,
        })
        .expect("fixture has supported pulse parameters")
    }

    #[test]
    fn peak_matches_configured_current_and_is_causal() {
        let p = pulse();
        assert_eq!(p.current_a(-1.0), 0.0);
        assert_eq!(p.current_a(0.0), 0.0);
        assert_eq!(p.current_a(f64::NAN), 0.0);
        assert!((p.current_a(p.peak_time_s()) - 30_000.0).abs() < 1.0e-8);
        assert!(p.current_a(p.peak_time_s() * 0.99) < 30_000.0);
        assert!(p.current_a(p.peak_time_s() * 1.01) < 30_000.0);
    }

    #[test]
    fn extreme_supported_shapes_remain_finite_and_normalized() {
        for (rise, decay) in [(MIN_TIME_S, MAX_TIME_S), (MAX_TIME_S, MIN_TIME_S)] {
            let p = HeidlerPulse::new(HeidlerConfig {
                peak_current_a: MAX_PEAK_A,
                rise_time_s: rise,
                decay_time_s: decay,
                exponent: MAX_EXPONENT,
            })
            .expect("extreme fixture is within supported bounds");
            assert!(p.peak_time_s().is_finite());
            assert!((p.current_a(p.peak_time_s()) / MAX_PEAK_A - 1.0).abs() < 1.0e-12);
            assert!(p.current_a(f64::MAX).is_finite());
        }
    }

    #[test]
    fn exposure_integral_finds_a_pulse_between_video_samples() {
        let p = pulse();
        let energy = p.integral_current_squared(0.0, 1.0 / 60.0).unwrap();
        let fine = p.integral_current_squared(0.0, 0.001).unwrap();
        assert!(energy > 1_000.0);
        assert!((energy / fine - 1.0).abs() < 1.0e-8);
        assert!(p.current_a(1.0 / 60.0) < 1.0e-100);
    }

    #[test]
    fn integration_is_additive_and_matches_dense_quadrature() {
        let p = pulse();
        let duration = 0.001;
        let whole = p.integral_current_squared(0.0, duration).unwrap();
        let split = p.integral_current_squared(-1.0, 3.0e-6).unwrap()
            + p.integral_current_squared(3.0e-6, duration).unwrap();
        assert!((split / whole - 1.0).abs() < 1.0e-9);
        let steps = 100_000;
        let dt = duration / steps as f64;
        let dense: f64 = (0..steps)
            .map(|i| p.current_a((i as f64 + 0.5) * dt).powi(2) * dt)
            .sum();
        assert!((whole / dense - 1.0).abs() < 1.0e-7);
        assert_eq!(p.integral_current(-2.0, -1.0).unwrap(), 0.0);
    }

    #[test]
    fn bad_parameters_and_intervals_are_rejected() {
        let mut c = pulse().config();
        c.rise_time_s = 0.0;
        assert_eq!(
            HeidlerPulse::new(c).unwrap_err(),
            PulseError::InvalidConfiguration
        );
        assert_eq!(
            pulse().integral_current(1.0, 0.0),
            Err(PulseError::InvalidInterval)
        );
        assert_eq!(
            pulse().integral_current(0.0, f64::INFINITY),
            Err(PulseError::InvalidInterval)
        );
    }

    #[test]
    fn propagation_uses_delay_and_squared_amplitude_in_heating() {
        let base = pulse();
        let p = MtlePulse::new(
            base,
            MtleConfig {
                speed_m_per_s: 1.0e8,
                attenuation_length_m: 2_000.0,
            },
        )
        .unwrap();
        let distance = 1_000.0;
        let delay = distance / 1.0e8;
        let gain = 0.25 * (-0.5_f64).exp();
        assert_eq!(p.current_a(distance, delay * 0.5, 0.25).unwrap(), 0.0);
        assert!(
            (p.current_a(distance, delay + base.peak_time_s(), 0.25)
                .unwrap()
                / (gain * 30_000.0)
                - 1.0)
                .abs()
                < 1.0e-12
        );
        let expected = gain * gain * base.integral_current_squared(0.0, 0.001).unwrap();
        let actual = p
            .integral_current_squared(distance, delay, delay + 0.001, 0.25)
            .unwrap();
        assert!((actual / expected - 1.0).abs() < 1.0e-9);
        assert_eq!(
            p.current_a(-1.0, 0.0, 1.0),
            Err(PulseError::InvalidDistance)
        );
        assert_eq!(
            p.current_a(0.0, 0.0, 2.0),
            Err(PulseError::InvalidAllocation)
        );
    }
}
