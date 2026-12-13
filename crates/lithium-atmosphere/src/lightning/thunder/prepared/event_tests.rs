use super::super::SourceKind;
use super::super::bank::testing_bank;
use super::*;

fn key(seed: u64) -> SourceKey {
    SourceKey {
        kind: SourceKind::Clap,
        seed,
    }
}

fn emission(position_m: [f64; 3]) -> TextureEmission {
    TextureEmission {
        source: key(7),
        position_m,
        emission_time_us: 0,
        gain: 1.0,
    }
}

fn unfiltered() -> PropagationConfig {
    PropagationConfig {
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    }
}

fn prepare<'bank>(
    bank: &'bank PreparedThunderBank,
    emissions: &[TextureEmission],
    config: PropagationConfig,
) -> PreparedThunderEvent<'bank> {
    PreparedThunderEvent::prepare(
        bank,
        emissions,
        ListenerPose::default(),
        config,
        EventLimits::default(),
    )
    .expect("bounded numerical fixture")
}

#[test]
fn rendering_is_independent_of_block_partition_and_repeatable() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0, -0.3, 0.25, 0.1, 0.0])]);
    let first = emission([0.0, 0.0, 0.1]);
    let second = TextureEmission {
        emission_time_us: 41,
        gain: 0.7,
        ..first
    };
    let event = prepare(&bank, &[first, second], unfiltered());
    let mut whole = [[0.125, -0.25]; 37];
    let mut partitioned = whole;
    let mut repeated = whole;
    event.render_add(0, &mut whole).expect("render");
    let mut offset = 0;
    for count in [1, 11, 3, 2, 7, 13] {
        event
            .render_add(offset as u64, &mut partitioned[offset..offset + count])
            .expect("partition");
        offset += count;
    }
    event.render_add(0, &mut repeated).expect("repeat");
    assert_eq!(partitioned, whole);
    assert_eq!(repeated, whole);
}

#[test]
fn arrival_is_causal_ceil_and_completion_is_silent() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0, 0.5, 0.0])]);
    let source = TextureEmission {
        emission_time_us: 1,
        ..emission([0.0, 0.0, 0.1])
    };
    let event = prepare(&bank, &[source], unfiltered());
    let exact = (0.1 / 343.0 + 0.000_001) * 48_000.0;
    let arrival = event.earliest_arrival_frame().expect("nonzero source");
    assert!(arrival as f64 >= exact);
    assert!((arrival as f64) < exact + 1.0);
    assert_eq!(event.end_frame(), arrival + 3);
    let mut boundary = [[0.0; 2]; 5];
    event
        .render_add(arrival - 1, &mut boundary)
        .expect("boundary");
    assert_eq!(boundary[0], [0.0; 2]);
    assert!(boundary[1][0] > 0.0);
    assert_eq!(boundary[4], [0.0; 2]);
    assert!(boundary.iter().all(|frame| frame[0] == frame[1]));
}

#[test]
fn stationary_panning_has_no_motion_or_modulation() {
    let samples = [1.0, 0.5, -0.25, 0.0];
    let bank = testing_bank(48_000, &[(key(7), &samples)]);
    let right = prepare(&bank, &[emission([1.0, 0.0, 0.0])], unfiltered());
    let left = prepare(&bank, &[emission([-1.0, 0.0, 0.0])], unfiltered());
    let mut right_out = [[0.0; 2]; 4];
    let mut left_out = [[0.0; 2]; 4];
    let arrival = right.earliest_arrival_frame().expect("arrival");
    right.render_add(arrival, &mut right_out).expect("right");
    left.render_add(arrival, &mut left_out).expect("left");
    for (index, expected) in samples.iter().enumerate() {
        assert_eq!(right_out[index], [0.0, *expected]);
        assert_eq!(left_out[index], [*expected, 0.0]);
    }
    assert_eq!(
        right.emission_info(0).expect("info").stereo_gain,
        [0.0, 1.0]
    );
}

#[test]
fn normalized_listener_right_rotates_the_fixed_pan() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0, 0.0])]);
    let event = PreparedThunderEvent::prepare(
        &bank,
        &[emission([0.0, 0.0, 1.0])],
        ListenerPose {
            right: [0.0, 0.0, 9.0],
            ..ListenerPose::default()
        },
        unfiltered(),
        EventLimits::default(),
    )
    .expect("listener");
    assert_eq!(event.listener().right, [0.0, 0.0, 1.0]);
    assert_eq!(
        event.emission_info(0).expect("info").stereo_gain,
        [0.0, 1.0]
    );
}

#[test]
fn coherent_gain_splits_and_superposition_preserve_samples() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0, 0.5, -0.25, 0.0])]);
    let source = emission([1.0, 0.0, 0.0]);
    let single = prepare(&bank, &[source], unfiltered());
    let split = prepare(
        &bank,
        &[
            TextureEmission {
                gain: 0.25,
                ..source
            },
            TextureEmission {
                gain: 0.75,
                ..source
            },
        ],
        unfiltered(),
    );
    let mut expected = [[0.0; 2]; 4];
    let mut actual = expected;
    let arrival = single.earliest_arrival_frame().expect("arrival");
    single.render_add(arrival, &mut expected).expect("single");
    split.render_add(arrival, &mut actual).expect("split");
    assert_eq!(actual, expected);
}

#[test]
fn distant_travel_adds_no_retained_pcm_or_silence() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0, 0.5, 0.0])]);
    let near = prepare(&bank, &[emission([1.0, 0.0, 0.0])], unfiltered());
    let far = prepare(&bank, &[emission([20_000.0, 0.0, 0.0])], unfiltered());
    assert_eq!(near.allocated_bytes(), far.allocated_bytes());
    assert!(far.earliest_arrival_frame() > near.earliest_arrival_frame());
    assert_eq!(
        far.end_frame() - far.earliest_arrival_frame().expect("arrival"),
        3
    );
    assert!(!far.emission_info(0).expect("info").filtered);
    assert_eq!(
        far.emission_info(0).expect("info").stereo_gain,
        [0.0, 0.001]
    );
}

#[test]
fn reference_distance_bypasses_color_and_reuses_the_source() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0, -0.4, 0.0])]);
    let source = emission([20.0, 0.0, 0.0]);
    let plain = prepare(&bank, &[source], unfiltered());
    let configured = prepare(&bank, &[source], PropagationConfig::default());
    assert_eq!(plain.allocated_bytes(), configured.allocated_bytes());
    assert_eq!(plain.end_frame(), configured.end_frame());
    assert!(!configured.emission_info(0).expect("info").filtered);
    let mut a = [[0.0; 2]; 3];
    let mut b = a;
    let arrival = plain.earliest_arrival_frame().expect("arrival");
    plain.render_add(arrival, &mut a).expect("plain");
    configured.render_add(arrival, &mut b).expect("configured");
    assert_eq!(a, b);
}

#[test]
fn filtered_copy_admits_and_retains_its_finite_causal_tail() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0, 0.0, 0.0])]);
    let source = emission([40.0, 0.0, 0.0]);
    let plain = prepare(&bank, &[source], unfiltered());
    let event = prepare(&bank, &[source], PropagationConfig::default());
    let info = event.emission_info(0).expect("info");
    assert!(info.filtered);
    assert_eq!(info.end_frame - info.arrival_frame, 3 + 16_800);
    assert!(event.allocated_bytes() >= plain.allocated_bytes() + (3 + 16_800) * 4);
    let mut start = [[0.0; 2]; 3];
    event
        .render_add(info.arrival_frame, &mut start)
        .expect("start");
    assert!(start[0][1] > 0.0 && start[0][1] < 0.5);
    assert!(start[1][1] > 0.0);
    let mut tail = [[0.0; 2]; 2];
    event
        .render_add(info.end_frame - 1, &mut tail)
        .expect("tail");
    assert_eq!(tail, [[0.0; 2]; 2]);
    let limits = EventLimits {
        max_bytes: event.allocated_bytes() - 1,
        ..EventLimits::default()
    };
    assert!(matches!(
        PreparedThunderEvent::prepare(
            &bank,
            &[source],
            ListenerPose::default(),
            PropagationConfig::default(),
            limits
        ),
        Err(EventError::MemoryBudget)
    ));
}

#[test]
fn invalid_emissions_and_missing_sources_are_rejected() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0])]);
    let base = emission([0.0; 3]);
    for source in [
        TextureEmission {
            gain: f32::NAN,
            ..base
        },
        TextureEmission { gain: -0.1, ..base },
        TextureEmission { gain: 17.0, ..base },
        TextureEmission {
            position_m: [f64::INFINITY, 0.0, 0.0],
            ..base
        },
        TextureEmission {
            emission_time_us: u64::MAX,
            ..base
        },
    ] {
        assert!(matches!(
            PreparedThunderEvent::prepare(
                &bank,
                &[source],
                ListenerPose::default(),
                unfiltered(),
                EventLimits::default()
            ),
            Err(EventError::InvalidEmission)
        ));
    }
    assert!(matches!(
        PreparedThunderEvent::prepare(
            &bank,
            &[TextureEmission {
                source: key(8),
                ..base
            }],
            ListenerPose::default(),
            unfiltered(),
            EventLimits::default()
        ),
        Err(EventError::MissingSource)
    ));
    assert!(matches!(
        PreparedThunderEvent::prepare(
            &bank,
            &[emission([30_001.0, 0.0, 0.0])],
            ListenerPose::default(),
            unfiltered(),
            EventLimits::default()
        ),
        Err(EventError::DistanceLimit)
    ));
}

#[test]
fn invalid_listener_configuration_and_hard_limits_are_rejected() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0])]);
    for listener in [
        ListenerPose {
            right: [0.0; 3],
            ..ListenerPose::default()
        },
        ListenerPose {
            position_m: [f64::NAN, 0.0, 0.0],
            ..ListenerPose::default()
        },
    ] {
        assert!(matches!(
            PreparedThunderEvent::prepare(
                &bank,
                &[],
                listener,
                unfiltered(),
                EventLimits::default()
            ),
            Err(EventError::InvalidListener)
        ));
    }
    for config in [
        PropagationConfig {
            sound_speed_m_per_s: 0.0,
            ..unfiltered()
        },
        PropagationConfig {
            near_distance_m: f64::NAN,
            ..unfiltered()
        },
        PropagationConfig {
            max_distance_m: 1.0,
            ..unfiltered()
        },
        PropagationConfig {
            distance_lowpass_hz: Some(0.0),
            ..unfiltered()
        },
        PropagationConfig {
            filter_tail_s: 0.0,
            ..PropagationConfig::default()
        },
    ] {
        assert!(matches!(
            PreparedThunderEvent::prepare(
                &bank,
                &[],
                ListenerPose::default(),
                config,
                EventLimits::default()
            ),
            Err(EventError::InvalidConfiguration)
        ));
    }
    for limits in [
        EventLimits {
            max_emissions: 65,
            ..EventLimits::default()
        },
        EventLimits {
            max_bytes: HARD_EVENT_BYTES + 1,
            ..EventLimits::default()
        },
    ] {
        assert!(matches!(
            PreparedThunderEvent::prepare(
                &bank,
                &[],
                ListenerPose::default(),
                unfiltered(),
                limits
            ),
            Err(EventError::InvalidConfiguration)
        ));
    }
}

#[test]
fn admission_counts_silent_sources_and_all_filtered_bytes() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0])]);
    let sources = [TextureEmission {
        gain: 0.0,
        ..emission([0.0; 3])
    }; 17];
    assert!(matches!(
        PreparedThunderEvent::prepare(
            &bank,
            &sources,
            ListenerPose::default(),
            unfiltered(),
            EventLimits::default()
        ),
        Err(EventError::EmissionBudget)
    ));
    let limits = EventLimits {
        max_bytes: 1,
        ..EventLimits::default()
    };
    assert!(matches!(
        PreparedThunderEvent::prepare(
            &bank,
            &sources[..1],
            ListenerPose::default(),
            unfiltered(),
            limits
        ),
        Err(EventError::MemoryBudget)
    ));
    let silent = prepare(&bank, &sources[..1], unfiltered());
    assert_eq!(silent.emission_count(), 1);
    assert_eq!(silent.earliest_arrival_frame(), None);
    assert_eq!(silent.end_frame(), 0);
    let empty = prepare(&bank, &[], unfiltered());
    assert_eq!(empty.emission_count(), 0);
    assert_eq!(empty.end_frame(), 0);
}

#[test]
fn render_overflow_is_rejected_before_any_output_changes() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0])]);
    let event = prepare(&bank, &[emission([0.0; 3])], unfiltered());
    let mut output = [[0.25, -0.5]; 2];
    let original = output;
    assert_eq!(
        event.render_add(u64::MAX, &mut output),
        Err(EventError::TimeOverflow)
    );
    assert_eq!(output, original);
}

#[test]
fn enormous_travel_time_is_rejected_without_silence_allocation() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0])]);
    let config = PropagationConfig {
        max_distance_m: 1.0e30,
        ..unfiltered()
    };
    assert!(matches!(
        PreparedThunderEvent::prepare(
            &bank,
            &[emission([1.0e30, 0.0, 0.0])],
            ListenerPose::default(),
            config,
            EventLimits::default()
        ),
        Err(EventError::TimeOverflow)
    ));
}

#[test]
fn extreme_finite_reference_distance_does_not_overflow_gain() {
    let bank = testing_bank(48_000, &[(key(7), &[1.0])]);
    let source = TextureEmission {
        gain: 16.0,
        ..emission([0.0; 3])
    };
    let config = PropagationConfig {
        near_distance_m: 1.0e308,
        max_distance_m: 1.0e308,
        ..unfiltered()
    };
    let event = prepare(&bank, &[source], config);
    let mut output = [[0.0; 2]; 1];
    event.render_add(0, &mut output).expect("finite gain");
    assert!(output[0].iter().all(|sample| sample.is_finite()));
}
