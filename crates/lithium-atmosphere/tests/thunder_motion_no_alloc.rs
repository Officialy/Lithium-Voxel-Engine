//! Moving-source playback and parameter commands retain all owners off-callback.
#![cfg(debug_assertions)]

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use lithium_atmosphere::lightning::thunder::motion::{
    MotionDescription, MotionUpdate, MovingThunderState, PathTransfer,
};
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, EventLimits, ListenerPose, OwnedThunderEvent, PreparedThunderBank,
    PropagationConfig, SourceKey, SourceKind, TextureEmission,
};
use std::sync::Arc;

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn listener_updates_filter_tails_and_completion_do_not_allocate_or_deallocate() {
    let key = SourceKey {
        kind: SourceKind::Roll,
        seed: 7,
    };
    let bank =
        Arc::new(PreparedThunderBank::prepare(48_000, &[key], BankLimits::default()).unwrap());
    let weak = Arc::downgrade(&bank);
    let source = TextureEmission {
        source: key,
        position_m: [0.0, 0.0, 5.0],
        emission_time_us: 0,
        gain: 0.5,
    };
    let config = PropagationConfig {
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    };
    let event = OwnedThunderEvent::prepare(
        bank,
        &[source],
        ListenerPose::default(),
        config,
        EventLimits::default(),
    )
    .unwrap();
    let description = MotionDescription::from_event(&event).unwrap();
    let update = MotionUpdate::prepare_description(
        &description,
        &[source],
        ListenerPose {
            position_m: [1.0, 0.0, 0.0],
            ..ListenerPose::default()
        },
        config,
        &[PathTransfer {
            pressure_gain: 0.25,
            lowpass_hz: Some(600.0),
        }],
        480,
    )
    .unwrap();
    let mut moving = MovingThunderState::new(&event).unwrap();
    let mut block = [[0.0; 2]; 257];
    let mut first = 0;
    let mut peak = 0.0_f32;
    while first < moving.end_frame() + 257 {
        block.fill([0.0; 2]);
        assert_no_alloc(|| {
            if first == 257 {
                moving.apply_update(&update, first).unwrap();
            }
            moving.render_add(&event, first, &mut block).unwrap();
        });
        peak = block
            .iter()
            .flatten()
            .fold(peak, |peak, sample| peak.max(sample.abs()));
        first += block.len() as u64;
    }
    assert!(peak > 0.0);
    assert!(weak.upgrade().is_some());
    let untouched = block;
    assert!(assert_no_alloc(|| moving.render_add(&event, first - 1, &mut block)).is_err());
    assert_eq!(block, untouched);
    drop(event);
    assert!(weak.upgrade().is_none());
}
