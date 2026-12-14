use super::*;
use crate::lightning::thunder::prepared::{
    EventLimits, ListenerPose, PropagationConfig, TextureEmission, testing_bank,
};
use std::sync::Arc;

const KEY: SourceKey = SourceKey {
    kind: SourceKind::Roll,
    seed: 7,
};

fn emission(position_m: [f64; 3]) -> TextureEmission {
    TextureEmission {
        source: KEY,
        position_m,
        emission_time_us: 0,
        gain: 1.0,
    }
}

fn config() -> PropagationConfig {
    PropagationConfig {
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    }
}

fn event(samples: &[f32], source: TextureEmission) -> OwnedThunderEvent {
    OwnedThunderEvent::prepare(
        Arc::new(testing_bank(48_000, &[(KEY, samples)])),
        &[source],
        ListenerPose::default(),
        config(),
        EventLimits::default(),
    )
    .unwrap()
}

#[test]
fn unchanged_dry_motion_is_sample_identical_to_fixed_event() {
    let samples: Vec<_> = (0..1024)
        .map(|i| ((i * 19 % 1024) as f32 - 512.0) / 1024.0)
        .collect();
    let event = event(&samples, emission([2.0, 1.0, -3.0]));
    let mut moving = MovingThunderState::new(&event).unwrap();
    let mut actual = vec![[0.0; 2]; moving.end_frame() as usize];
    let mut expected = actual.clone();
    event.render_add(0, &mut expected).unwrap();
    let mut first = 0;
    for block in actual.chunks_mut(127) {
        moving.render_add(&event, first, block).unwrap();
        first += block.len() as u64;
    }
    assert_eq!(actual, expected);
}

#[test]
fn active_motion_preserves_phase_and_first_ramp_value() {
    let samples: Vec<_> = (0..2048).map(|i| (i as f32 - 1024.0) / 2048.0).collect();
    let source = emission([0.0; 3]);
    let event = event(&samples, source);
    let mut moving = MovingThunderState::new(&event).unwrap();
    moving.render_add(&event, 0, &mut [[0.0; 2]; 128]).unwrap();
    let before_end = moving.end_frame();
    let update = MotionUpdate::prepare(
        &event,
        &[source],
        ListenerPose {
            position_m: [-1000.0, 0.0, 0.0],
            right: [1.0, 0.0, 0.0],
        },
        config(),
        &[PathTransfer::default()],
        64,
    )
    .unwrap();
    moving.apply_update(&update, 128).unwrap();
    assert_eq!(moving.end_frame(), before_end);
    let mut block = [[0.0; 2]; 65];
    moving.render_add(&event, 128, &mut block).unwrap();
    let initial_gain = event.emission_info(0).unwrap().stereo_gain;
    assert_eq!(block[0], initial_gain.map(|gain| gain * samples[128]));
    assert_eq!(block[64][0], 0.0);
    assert_eq!(block[64][1], samples[192] * 0.02);
}

#[test]
fn pending_motion_changes_arrival_and_skips_elapsed_prefix_without_replay() {
    let samples = vec![0.5; 2048];
    let source = emission([100.0, 0.0, 0.0]);
    let event = event(&samples, source);
    let mut moving = MovingThunderState::new(&event).unwrap();
    let mut silence = [[0.0; 2]; 512];
    moving.render_add(&event, 0, &mut silence).unwrap();
    assert_eq!(silence, [[0.0; 2]; 512]);
    let update = MotionUpdate::prepare(
        &event,
        &[source],
        ListenerPose {
            position_m: [100.0, 0.0, 0.0],
            ..ListenerPose::default()
        },
        config(),
        &[PathTransfer::default()],
        64,
    )
    .unwrap();
    moving.apply_update(&update, 512).unwrap();
    assert_eq!(moving.earliest_arrival_frame(), Some(0));
    let mut block = [[0.0; 2]; 65];
    moving.render_add(&event, 512, &mut block).unwrap();
    assert_eq!(block[0], [0.0; 2]);
    assert!(block[64][0] > 0.35 && block[64][1] > 0.35);
    assert!(moving.end_frame() < event.end_frame());
}

#[test]
fn filter_and_gain_updates_are_partition_invariant() {
    let samples: Vec<_> = (0..4096)
        .map(|i| if i % 7 < 3 { 0.5 } else { -0.4 })
        .collect();
    let source = emission([0.0; 3]);
    let event = event(&samples, source);
    let update = MotionUpdate::prepare(
        &event,
        &[source],
        ListenerPose {
            position_m: [1.0, 0.0, 0.0],
            ..ListenerPose::default()
        },
        config(),
        &[PathTransfer {
            pressure_gain: 0.3,
            lowpass_hz: Some(600.0),
        }],
        200,
    )
    .unwrap();
    let mut whole = MovingThunderState::new(&event).unwrap();
    let mut split = MovingThunderState::new(&event).unwrap();
    whole.render_add(&event, 0, &mut [[0.0; 2]; 100]).unwrap();
    split.render_add(&event, 0, &mut [[0.0; 2]; 100]).unwrap();
    whole.apply_update(&update, 100).unwrap();
    split.apply_update(&update, 100).unwrap();
    let mut a = [[0.0; 2]; 704];
    let mut b = a;
    whole.render_add(&event, 100, &mut a).unwrap();
    let mut first = 100;
    for block in b.chunks_mut(17) {
        split.render_add(&event, first, block).unwrap();
        first += block.len() as u64;
    }
    assert_eq!(a, b);
    assert!(a.iter().flatten().all(|value| value.is_finite()));
}

#[test]
fn rejected_cursor_overflow_and_configuration_leave_output_untouched() {
    let event = event(&[0.5; 32], emission([0.0; 3]));
    let mut moving = MovingThunderState::new(&event).unwrap();
    let mut out = [[0.25; 2]; 2];
    assert_eq!(
        moving.render_add(&event, u64::MAX, &mut out),
        Err(MotionError::TimeOverflow)
    );
    assert_eq!(out, [[0.25; 2]; 2]);
    moving.render_add(&event, 0, &mut out).unwrap();
    let unchanged = out;
    assert_eq!(
        moving.render_add(&event, 1, &mut out),
        Err(MotionError::DiscontinuousCursor)
    );
    assert_eq!(out, unchanged);
    assert!(matches!(
        MotionUpdate::prepare(
            &event,
            &[emission([0.0; 3])],
            ListenerPose::default(),
            config(),
            &[PathTransfer::default()],
            0
        ),
        Err(MotionError::TransitionLimit)
    ));
}

#[test]
fn metadata_prepares_updates_after_source_owner_leaves_worker() {
    let source = emission([0.0; 3]);
    let event = event(&[0.5; 32], source);
    let description = MotionDescription::from_event(&event).unwrap();
    drop(event);
    let update = MotionUpdate::prepare_description(
        &description,
        &[source],
        ListenerPose::default(),
        config(),
        &[PathTransfer::default()],
        32,
    )
    .unwrap();
    assert_eq!(update.emission_count(), 1);
    assert_eq!(description.sample_rate_hz(), 48_000);
}

#[test]
fn filtered_event_and_invalid_transfers_are_rejected() {
    let source = emission([100.0, 0.0, 0.0]);
    let filtered = OwnedThunderEvent::prepare(
        Arc::new(testing_bank(48_000, &[(KEY, &[0.5; 32])])),
        &[source],
        ListenerPose::default(),
        PropagationConfig::default(),
        EventLimits::default(),
    )
    .unwrap();
    assert!(matches!(
        MovingThunderState::new(&filtered),
        Err(MotionError::UnsupportedEvent)
    ));
    let event = event(&[0.5; 32], source);
    for transfer in [
        PathTransfer {
            pressure_gain: f32::NAN,
            lowpass_hz: None,
        },
        PathTransfer {
            pressure_gain: 1.1,
            lowpass_hz: None,
        },
        PathTransfer {
            pressure_gain: 1.0,
            lowpass_hz: Some(0.0),
        },
    ] {
        assert!(matches!(
            MotionUpdate::prepare(
                &event,
                &[source],
                ListenerPose::default(),
                config(),
                &[transfer],
                32
            ),
            Err(MotionError::InvalidParameters)
        ));
    }
    let invalid_config = PropagationConfig {
        filter_tail_s: f64::NAN,
        ..config()
    };
    assert!(matches!(
        MotionUpdate::prepare(
            &event,
            &[source],
            ListenerPose::default(),
            invalid_config,
            &[PathTransfer::default()],
            32
        ),
        Err(MotionError::InvalidParameters)
    ));
}
