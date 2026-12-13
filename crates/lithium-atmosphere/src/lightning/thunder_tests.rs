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

#[test]
fn default_source_keeps_subsonic_energy_bounded() {
    // Measure the complete output waveform, including its onset and envelopes.
    // A generous bound across unrelated seeds catches low-frequency drift
    // without prescribing exact samples or a single desired spectral shape.
    const SAMPLE_RATE: f64 = 16_000.0;
    const FRAMES: usize = 28_800;
    for seed in [0, 7, 42, u64::MAX] {
        let plan =
            ThunderPlan::new(no_absorption(), vec![AcousticPatch { seed, ..patch(0.0) }]).unwrap();
        let samples: Vec<f64> = (0..FRAMES)
            .map(|index| {
                let phase = std::f64::consts::TAU * index as f64 / (FRAMES - 1) as f64;
                let window = 0.5 - 0.5 * phase.cos();
                plan.sample_mono(index as f64 / SAMPLE_RATE, [0.0; 3]) * window
            })
            .collect();
        let fraction = energy_fraction_below(&samples, SAMPLE_RATE, 20.0);
        assert!(fraction < 0.08, "seed {seed}: subsonic energy {fraction}");
    }
}

// Parseval gives total DFT energy from the time-domain samples. Only the few
// bins below the cutoff need a Goertzel evaluation; no FFT dependency is needed.
fn energy_fraction_below(samples: &[f64], sample_rate: f64, cutoff_hz: f64) -> f64 {
    let total = samples.len() as f64 * samples.iter().map(|sample| sample * sample).sum::<f64>();
    assert!(total > 1.0e-6);
    let dc = samples.iter().sum::<f64>();
    let mut energy = dc * dc;
    let bins = (cutoff_hz * samples.len() as f64 / sample_rate).ceil() as usize;
    for bin in 1..bins {
        let coefficient = 2.0 * (std::f64::consts::TAU * bin as f64 / samples.len() as f64).cos();
        let mut previous = 0.0;
        let mut before_previous = 0.0;
        for sample in samples {
            let next = sample + coefficient * previous - before_previous;
            before_previous = previous;
            previous = next;
        }
        let bin_energy = previous * previous + before_previous * before_previous
            - coefficient * previous * before_previous;
        energy += 2.0 * bin_energy.max(0.0);
    }
    energy / total
}

#[test]
fn procedural_texture_has_no_lattice_value_or_slope_steps() {
    // Check both one-sided slopes at lattice boundaries. Sample values alone
    // can miss slope discontinuities that produce unwanted high-frequency tails.
    let epsilon = 1.0e-6;
    for seed in [0, 42, u64::MAX] {
        for knot in 1..64 {
            let position = f64::from(knot);
            let left = band_noise(seed, position - epsilon);
            let center = band_noise(seed, position);
            let right = band_noise(seed, position + epsilon);
            assert!((right - left).abs() < 1.0e-5);
            let left_slope = (center - left) / epsilon;
            let right_slope = (right - center) / epsilon;
            assert!((right_slope - left_slope).abs() < 2.0e-5);
        }
    }
}

#[test]
fn source_joins_silence_with_zero_slope_at_both_support_boundaries() {
    let plan = ThunderPlan::new(no_absorption(), vec![patch(343.0)]).unwrap();
    let start = plan.earliest_arrival_s([0.0; 3]).unwrap();
    let end = start + plan.config().source_duration_s;
    let epsilon = 1.0e-9;
    for boundary in [start, end] {
        let left = plan.sample_mono(boundary - epsilon, [0.0; 3]);
        let center = plan.sample_mono(boundary, [0.0; 3]);
        let right = plan.sample_mono(boundary + epsilon, [0.0; 3]);
        assert_eq!(center, 0.0);
        assert!(((center - left) / epsilon).abs() < 1.0e-4);
        assert!(((right - center) / epsilon).abs() < 1.0e-4);
    }
}
