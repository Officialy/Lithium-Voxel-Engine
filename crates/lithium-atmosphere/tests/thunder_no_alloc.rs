//! Check the borrowed renderer with both shared and worker-filtered sources.
//!
//! assert_no_alloc's default disable_release feature removes its allocator in
//! release builds. This debug-only guard checks allocation and deallocation;
//! production scheduling, locks and device deadlines require separate profiling.
#![cfg(debug_assertions)]

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use lithium_atmosphere::lightning::thunder::playback::{
    DeviceClockEpoch, PlaybackError, PlaybackLimits, ThunderPlayback,
};
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, EventLimits, ListenerPose, PreparedThunderBank, PreparedThunderEvent,
    PropagationConfig, SourceKey, SourceKind, TextureEmission,
};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn prepared_playback_does_not_allocate_or_deallocate() {
    let keys = [
        SourceKey {
            kind: SourceKind::Clap,
            seed: 42,
        },
        SourceKey {
            kind: SourceKind::Roll,
            seed: 7,
        },
    ];
    let bank = PreparedThunderBank::prepare(48_000, &keys, BankLimits::default()).unwrap();
    let sources = [
        TextureEmission {
            source: keys[0],
            position_m: [0.0, 0.0, 343.0],
            emission_time_us: 0,
            gain: 0.5,
        },
        TextureEmission {
            source: keys[1],
            position_m: [343.0, 0.0, 343.0],
            emission_time_us: 1_000_000,
            gain: 0.2,
        },
    ];
    for filter in [None, Some(12_000.0)] {
        let config = PropagationConfig {
            near_distance_m: 100.0,
            distance_lowpass_hz: filter,
            ..PropagationConfig::default()
        };
        let event = PreparedThunderEvent::prepare(
            &bank,
            &sources,
            ListenerPose::default(),
            config,
            EventLimits::default(),
        )
        .unwrap();
        let retained = event.allocated_bytes();
        let mut block = [[0.0; 2]; 257];
        let mut peak = 0.0_f32;
        for first in (0..event.end_frame() + 1024).step_by(block.len()) {
            block.fill([0.0; 2]);
            let result = assert_no_alloc(|| event.render_add(first, &mut block));
            result.unwrap();
            peak = block
                .iter()
                .flatten()
                .fold(peak, |maximum, value| maximum.max(value.abs()));
        }
        assert!(peak > 0.0);
        assert_eq!(event.allocated_bytes(), retained);
        let unchanged = block;
        let result = assert_no_alloc(|| event.render_add(u64::MAX, &mut block));
        assert!(result.is_err());
        assert_eq!(block, unchanged);
        // event and owned filter copies are deliberately destroyed outside the guard.
    }
}

#[test]
fn scheduled_playback_retains_completed_owners_without_callback_allocation() {
    let key = SourceKey {
        kind: SourceKind::Clap,
        seed: 42,
    };
    let bank = PreparedThunderBank::prepare(48_000, &[key], BankLimits::default()).unwrap();
    let emission = [TextureEmission {
        source: key,
        position_m: [0.0, 0.0, 343.0],
        emission_time_us: 0,
        gain: 0.5,
    }];
    let simulation_origin = u64::MAX - 20_000_000;
    let device_origin = (1u64 << 53) + 7;
    let epoch = DeviceClockEpoch::new(simulation_origin, device_origin, 48_000).unwrap();
    let mut timeline = ThunderPlayback::new(
        epoch,
        PlaybackLimits {
            max_events: 2,
            max_block_frames: 257,
            ..PlaybackLimits::default()
        },
    )
    .unwrap();
    let empty_bytes = timeline.allocated_bytes();
    for (id, offset_us, filter) in [(9, 0, None), (3, 200_000, Some(12_000.0))] {
        let event = PreparedThunderEvent::prepare(
            &bank,
            &emission,
            ListenerPose::default(),
            PropagationConfig {
                near_distance_m: 100.0,
                distance_lowpass_hz: filter,
                ..PropagationConfig::default()
            },
            EventLimits::default(),
        )
        .unwrap();
        let mut pending = Some(event);
        timeline
            .schedule(id, simulation_origin + offset_us, &mut pending)
            .unwrap();
        assert!(pending.is_none());
    }
    let retained_bytes = timeline.allocated_bytes();
    assert!(retained_bytes > empty_bytes);
    assert_eq!(timeline.counts().pending, 2);
    let end = [3, 9]
        .map(|id| timeline.event_info(id).unwrap().end_frame)
        .into_iter()
        .max()
        .unwrap()
        + 33;
    let mut block = [[0.0; 2]; 257];
    let mut peak = 0.0_f32;
    while timeline.next_frame() < end {
        let count = (end - timeline.next_frame()).min(block.len() as u64) as usize;
        block.fill([0.0; 2]);
        assert_no_alloc(|| timeline.render_add(timeline.next_frame(), &mut block[..count]))
            .unwrap();
        peak = block
            .iter()
            .flatten()
            .fold(peak, |maximum, sample| maximum.max(sample.abs()));
    }
    assert!(peak > 0.0);
    assert_eq!(timeline.counts().completed, 2);
    assert_eq!(timeline.retained_events(), 2);
    assert_eq!(timeline.allocated_bytes(), retained_bytes);

    let before = block;
    let cursor = timeline.next_frame();
    let result = assert_no_alloc(|| timeline.render_add(cursor + 1, &mut block));
    assert!(matches!(
        result,
        Err(PlaybackError::ClockDiscontinuity { .. })
    ));
    assert_eq!(block, before);
    assert_eq!(timeline.next_frame(), cursor);
    let mut oversized = [[0.125; 2]; 258];
    let result = assert_no_alloc(|| timeline.render_add(cursor, &mut oversized));
    assert!(result.is_err());
    assert_eq!(oversized, [[0.125; 2]; 258]);
    assert_eq!(timeline.allocated_bytes(), retained_bytes);
    assert_eq!(timeline.next_frame(), cursor);

    // Reclamation and destruction are control-side work, outside the guard.
    drop(timeline.take_completed(3).unwrap());
    drop(timeline.take_completed(9).unwrap());
    assert_eq!(timeline.retained_events(), 0);
    assert_eq!(timeline.allocated_bytes(), empty_bytes);
}
