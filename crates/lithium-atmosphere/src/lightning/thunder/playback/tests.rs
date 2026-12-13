use std::mem::size_of;

use super::*;
use crate::lightning::thunder::prepared::{
    EventLimits, ListenerPose, PreparedThunderBank, PreparedThunderEvent, PropagationConfig,
    SourceKey, SourceKind, TextureEmission, testing_bank,
};

fn key() -> SourceKey {
    SourceKey {
        kind: SourceKind::Clap,
        seed: 7,
    }
}

fn bank(rate: u32) -> PreparedThunderBank {
    testing_bank(rate, &[(key(), &[1.0, -0.5, 0.25, 0.0])])
}

fn event(bank: &PreparedThunderBank, time_us: u64, gain: f32) -> PreparedThunderEvent<'_> {
    PreparedThunderEvent::prepare(
        bank,
        &[TextureEmission {
            source: key(),
            position_m: [0.0; 3],
            emission_time_us: time_us,
            gain,
        }],
        ListenerPose::default(),
        PropagationConfig {
            distance_lowpass_hz: None,
            ..PropagationConfig::default()
        },
        EventLimits::default(),
    )
    .expect("finite synthetic source")
}

fn clock() -> DeviceClockEpoch {
    DeviceClockEpoch::new(1_000_000, 500, 48_000).expect("supported epoch")
}

#[test]
fn signed_epoch_conversion_matches_integer_oracle_at_large_timestamps() {
    for rate in [22_050, 44_100, 48_000, 96_000] {
        for (time, frame) in [(0, 0), (1_000_000, 500), (u64::MAX - 100, 1 << 60)] {
            let epoch = DeviceClockEpoch::new(time, frame, rate).unwrap();
            for timestamp in [
                0,
                1,
                999_999,
                1_000_000,
                u64::MAX - 101,
                u64::MAX - 99,
                u64::MAX,
            ] {
                let delta = i128::from(timestamp) - i128::from(time);
                let frames = (delta * i128::from(rate) + 999_999).div_euclid(1_000_000);
                let expected = i128::from(frame) + frames;
                let expected = u64::try_from(expected).map_err(|_| PlaybackError::FrameOverflow);
                assert_eq!(epoch.frame_at(timestamp), expected);
            }
            assert_eq!(epoch.frame_at(time), Ok(frame));
            assert_eq!(epoch.simulation_time_us(), time);
            assert_eq!(epoch.device_frame(), frame);
            assert_eq!(epoch.sample_rate_hz(), rate);
        }
    }
}

#[test]
fn subframe_signed_rounding_is_causal_and_preserves_single_microseconds() {
    let epoch = DeviceClockEpoch::new(u64::MAX - 1_000, 1 << 60, 48_000).unwrap();
    let time = epoch.simulation_time_us();
    let frame = epoch.device_frame();
    assert_eq!(epoch.frame_at(time + 1), Ok(frame + 1));
    assert_eq!(epoch.frame_at(time - 1), Ok(frame));
    assert_eq!(epoch.frame_at(time + 21), Ok(frame + 2));
    assert_eq!(epoch.frame_at(time - 21), Ok(frame - 1));
    let zero = DeviceClockEpoch::new(1_000_000, 0, 48_000).unwrap();
    assert_eq!(zero.frame_at(999_999), Ok(0));
    assert_eq!(zero.frame_at(999_979), Err(PlaybackError::FrameOverflow));
    let top = DeviceClockEpoch::new(0, u64::MAX, 48_000).unwrap();
    assert_eq!(top.frame_at(0), Ok(u64::MAX));
    assert_eq!(top.frame_at(1), Err(PlaybackError::FrameOverflow));
}

#[test]
fn unsupported_rates_and_limits_fail_before_timeline_publication() {
    for rate in [0, 1, 8_000, 48_001, u32::MAX] {
        assert_eq!(
            DeviceClockEpoch::new(0, 0, rate),
            Err(PlaybackError::InvalidSampleRate)
        );
    }
    let defaults = PlaybackLimits::default();
    for limits in [
        PlaybackLimits {
            max_events: 0,
            ..defaults
        },
        PlaybackLimits {
            max_events: 129,
            ..defaults
        },
        PlaybackLimits {
            max_bytes: 512 * 1024 * 1024 + 1,
            ..defaults
        },
        PlaybackLimits {
            max_block_frames: 0,
            ..defaults
        },
        PlaybackLimits {
            max_block_frames: 65_537,
            ..defaults
        },
    ] {
        assert_eq!(
            ThunderPlayback::new(clock(), limits).unwrap_err(),
            PlaybackError::InvalidLimits
        );
    }
    assert_eq!(
        ThunderPlayback::new(
            clock(),
            PlaybackLimits {
                max_bytes: 0,
                ..defaults
            }
        )
        .unwrap_err(),
        PlaybackError::MemoryBudget
    );
}

#[test]
fn pending_active_and_complete_follow_exclusive_frame_boundaries() {
    let bank = bank(48_000);
    let mut playback = ThunderPlayback::new(clock(), PlaybackLimits::default()).unwrap();
    let baseline = playback.allocated_bytes();
    let event = event(&bank, 41, 1.0);
    let heap = event.allocated_bytes() - size_of::<PreparedThunderEvent<'_>>();
    let mut pending = Some(event);
    playback.schedule(17, 1_000_010, &mut pending).unwrap();
    assert!(pending.is_none());
    assert_eq!(
        playback.event_info(17),
        Some(ScheduledEventInfo {
            id: 17,
            start_frame: 501,
            first_arrival_frame: Some(503),
            end_frame: 507,
            state: PlaybackState::Pending,
        })
    );
    assert_eq!(
        playback.counts(),
        PlaybackCounts {
            pending: 1,
            active: 0,
            completed: 0
        }
    );
    assert_eq!(playback.allocated_bytes(), baseline + heap);
    assert_eq!(
        playback.take_completed(17).unwrap_err(),
        PlaybackError::NotCompleted
    );
    playback.render_add(500, &mut []).unwrap();
    assert_eq!(playback.next_frame(), 500);
    let mut before = [[0.0; 2]; 3];
    playback.render_add(500, &mut before).unwrap();
    assert_eq!(before, [[0.0; 2]; 3]);
    assert_eq!(playback.counts().active, 1);
    let mut first = [[0.0; 2]; 1];
    playback.render_add(503, &mut first).unwrap();
    assert_eq!(first[0], [std::f32::consts::FRAC_1_SQRT_2; 2]);
    assert_eq!(playback.counts().active, 1);
    let mut tail = [[0.0; 2]; 3];
    playback.render_add(504, &mut tail).unwrap();
    assert_eq!(
        playback.counts(),
        PlaybackCounts {
            pending: 0,
            active: 0,
            completed: 1
        }
    );
    assert_eq!(playback.next_frame(), 507);
    assert_eq!(playback.retained_events(), 1);
    assert_eq!(playback.allocated_bytes(), baseline + heap);
    let owner = playback.take_completed(17).unwrap();
    assert_eq!(owner.end_frame(), 6);
    assert_eq!(playback.retained_events(), 0);
    assert_eq!(playback.allocated_bytes(), baseline);
    assert_eq!(
        playback.take_completed(17).unwrap_err(),
        PlaybackError::UnknownEvent
    );
}

#[test]
fn callback_partition_and_insertion_order_produce_identical_samples() {
    let bank = bank(48_000);
    let mut first = ThunderPlayback::new(clock(), PlaybackLimits::default()).unwrap();
    let mut second = ThunderPlayback::new(clock(), PlaybackLimits::default()).unwrap();
    for id in [3, 1, 2] {
        first
            .schedule(
                id,
                1_000_000,
                &mut Some(event(&bank, id * 21, (id as f32) * 0.2)),
            )
            .unwrap();
    }
    for id in [2, 3, 1] {
        second
            .schedule(
                id,
                1_000_000,
                &mut Some(event(&bank, id * 21, (id as f32) * 0.2)),
            )
            .unwrap();
    }
    let mut whole = [[0.125, -0.25]; 31];
    let mut partitioned = whole;
    first.render_add(500, &mut whole).unwrap();
    let mut offset = 0;
    for length in [1, 7, 3, 13, 7] {
        second
            .render_add(
                500 + offset as u64,
                &mut partitioned[offset..offset + length],
            )
            .unwrap();
        offset += length;
    }
    assert_eq!(whole, partitioned);
    assert_eq!(first.counts(), second.counts());
    assert_eq!(first.next_frame(), second.next_frame());
    for id in [1, 2, 3] {
        assert_eq!(first.event_info(id), second.event_info(id));
    }
}

#[test]
fn discontinuity_and_oversized_blocks_leave_output_and_slots_unchanged() {
    let bank = bank(48_000);
    let limits = PlaybackLimits {
        max_block_frames: 2,
        ..PlaybackLimits::default()
    };
    let mut playback = ThunderPlayback::new(clock(), limits).unwrap();
    playback
        .schedule(1, 1_000_000, &mut Some(event(&bank, 0, 1.0)))
        .unwrap();
    let bytes = playback.allocated_bytes();
    let info = playback.event_info(1);
    let mut out = [[0.25; 2]; 3];
    assert_eq!(
        playback.render_add(500, &mut out),
        Err(PlaybackError::BlockBudget)
    );
    assert_eq!(playback.next_frame(), 500);
    assert_eq!(playback.allocated_bytes(), bytes);
    assert_eq!(playback.event_info(1), info);
    assert_eq!(out, [[0.25; 2]; 3]);
    for actual in [499, 501] {
        assert_eq!(
            playback.render_add(actual, &mut out[..1]),
            Err(PlaybackError::ClockDiscontinuity {
                expected: 500,
                actual
            })
        );
        assert_eq!(playback.next_frame(), 500);
        assert_eq!(playback.event_info(1), info);
        assert_eq!(out, [[0.25; 2]; 3]);
    }
    playback.render_add(500, &mut out[..1]).unwrap();
    let snapshot = out;
    assert_eq!(
        playback.render_add(500, &mut out[..1]),
        Err(PlaybackError::ClockDiscontinuity {
            expected: 501,
            actual: 500
        })
    );
    assert_eq!(out, snapshot);
}

#[test]
fn old_event_epoch_is_valid_until_its_first_arrival_has_been_missed() {
    let bank = bank(48_000);
    let mut playback = ThunderPlayback::new(clock(), PlaybackLimits::default()).unwrap();
    playback
        .schedule(1, 999_000, &mut Some(event(&bank, 2_000, 1.0)))
        .unwrap();
    let info = playback.event_info(1).unwrap();
    assert_eq!(info.start_frame, 452);
    assert_eq!(info.first_arrival_frame, Some(548));
    let mut before = [[0.0; 2]; 48];
    playback.render_add(500, &mut before).unwrap();
    assert!(before.iter().flatten().all(|value| *value == 0.0));
    playback
        .schedule(2, 999_000, &mut Some(event(&bank, 2_000, 1.0)))
        .unwrap();
    playback.render_add(548, &mut [[0.0; 2]; 1]).unwrap();
    let count = playback.retained_events();
    let bytes = playback.allocated_bytes();
    let mut pending = Some(event(&bank, 2_000, 1.0));
    let rejected = playback.schedule(3, 999_000, &mut pending).unwrap_err();
    assert_eq!(
        rejected,
        PlaybackError::LateEvent {
            first_arrival: 548,
            cursor: 549
        }
    );
    assert_eq!(pending.as_ref().unwrap().earliest_arrival_frame(), Some(96));
    assert_eq!(playback.retained_events(), count);
    assert_eq!(playback.allocated_bytes(), bytes);
    assert_eq!(playback.next_frame(), 549);
}

#[test]
fn completed_slots_keep_capacity_and_memory_until_explicit_reclamation() {
    let bank = bank(48_000);
    let limits = PlaybackLimits {
        max_events: 1,
        ..PlaybackLimits::default()
    };
    let mut playback = ThunderPlayback::new(clock(), limits).unwrap();
    let baseline = playback.allocated_bytes();
    playback
        .schedule(44, 1_000_000, &mut Some(event(&bank, 0, 1.0)))
        .unwrap();
    let occupied = playback.allocated_bytes();
    let duplicate = playback
        .schedule(44, 1_000_000, &mut Some(event(&bank, 0, 1.0)))
        .unwrap_err();
    assert_eq!(duplicate, PlaybackError::DuplicateId);
    let full = playback
        .schedule(45, 1_000_000, &mut Some(event(&bank, 0, 1.0)))
        .unwrap_err();
    assert_eq!(full, PlaybackError::EventBudget);
    playback.render_add(500, &mut [[0.0; 2]; 4]).unwrap();
    assert_eq!(playback.counts().completed, 1);
    assert_eq!(playback.allocated_bytes(), occupied);
    let mut pending = Some(event(&bank, 0, 1.0));
    let full = playback.schedule(45, 1_001_000, &mut pending).unwrap_err();
    assert_eq!(full, PlaybackError::EventBudget);
    assert!(pending.is_some());
    drop(playback.take_completed(44).unwrap());
    assert_eq!(playback.allocated_bytes(), baseline);
    playback.schedule(44, 1_001_000, &mut pending).unwrap();
    assert!(pending.is_none());
    assert_eq!(playback.counts().pending, 1);
    assert_eq!(playback.retained_events(), 1);
    assert_eq!(playback.allocated_bytes(), occupied);
}

#[test]
fn entirely_silent_events_complete_immediately_but_still_retain_owners() {
    let bank = bank(48_000);
    let mut playback = ThunderPlayback::new(clock(), PlaybackLimits::default()).unwrap();
    let baseline = playback.allocated_bytes();
    playback
        .schedule(1, 2_000_000, &mut Some(event(&bank, 0, 0.0)))
        .unwrap();
    assert_eq!(playback.counts().completed, 1);
    assert_eq!(playback.event_info(1).unwrap().first_arrival_frame, None);
    assert_eq!(playback.event_info(1).unwrap().end_frame, 48_500);
    assert!(playback.allocated_bytes() > baseline);
    let mut out = [[0.25; 2]; 5];
    playback.render_add(500, &mut out).unwrap();
    assert_eq!(out, [[0.25; 2]; 5]);
    drop(playback.take_completed(1).unwrap());
    let empty = PreparedThunderEvent::prepare(
        &bank,
        &[],
        ListenerPose::default(),
        PropagationConfig::default(),
        EventLimits::default(),
    )
    .unwrap();
    playback.schedule(2, 1_000_000, &mut Some(empty)).unwrap();
    assert_eq!(playback.allocated_bytes(), baseline);
    assert_eq!(playback.counts().completed, 1);
    drop(playback.take_completed(2).unwrap());
    assert_eq!(playback.retained_events(), 0);
}

#[test]
fn sample_rate_mismatch_returns_the_unchanged_event() {
    let bank = bank(22_050);
    let mut playback = ThunderPlayback::new(clock(), PlaybackLimits::default()).unwrap();
    let baseline = playback.allocated_bytes();
    let mut pending = Some(event(&bank, 0, 1.0));
    let rejected = playback.schedule(1, 1_000_000, &mut pending).unwrap_err();
    assert_eq!(rejected, PlaybackError::SampleRateMismatch);
    assert_eq!(pending.as_ref().unwrap().sample_rate_hz(), 22_050);
    assert_eq!(playback.retained_events(), 0);
    assert_eq!(playback.allocated_bytes(), baseline);
}

#[test]
fn missing_publication_owner_is_an_explicit_error_without_mutation() {
    let mut playback = ThunderPlayback::new(clock(), PlaybackLimits::default()).unwrap();
    let baseline = playback.allocated_bytes();
    let mut pending = None;
    assert_eq!(
        playback.schedule(1, 1_000_000, &mut pending),
        Err(PlaybackError::MissingEvent)
    );
    assert!(pending.is_none());
    assert_eq!(playback.retained_events(), 0);
    assert_eq!(playback.allocated_bytes(), baseline);
    assert_eq!(playback.next_frame(), 500);
}

#[test]
fn event_and_callback_overflow_are_atomic_at_the_last_device_frame() {
    let bank = bank(48_000);
    let epoch = DeviceClockEpoch::new(0, u64::MAX - 3, 48_000).unwrap();
    let mut playback = ThunderPlayback::new(epoch, PlaybackLimits::default()).unwrap();
    let mut pending = Some(event(&bank, 0, 1.0));
    let rejected = playback.schedule(1, 0, &mut pending).unwrap_err();
    assert_eq!(rejected, PlaybackError::FrameOverflow);
    assert_eq!(pending.as_ref().unwrap().end_frame(), 4);
    assert_eq!(playback.retained_events(), 0);
    let mut out = [[0.5; 2]; 4];
    assert_eq!(
        playback.render_add(u64::MAX - 3, &mut out),
        Err(PlaybackError::FrameOverflow)
    );
    assert_eq!(out, [[0.5; 2]; 4]);
    assert_eq!(playback.next_frame(), u64::MAX - 3);
    playback.render_add(u64::MAX - 3, &mut out[..3]).unwrap();
    assert_eq!(playback.next_frame(), u64::MAX);
    playback.render_add(u64::MAX, &mut []).unwrap();
    assert_eq!(
        playback.render_add(u64::MAX, &mut out[..1]),
        Err(PlaybackError::FrameOverflow)
    );
    assert_eq!(out, [[0.5; 2]; 4]);
}

#[test]
fn filtered_heap_admission_and_retirement_account_exact_retained_capacities() {
    let bank = bank(48_000);
    let filtered = || {
        PreparedThunderEvent::prepare(
            &bank,
            &[TextureEmission {
                source: key(),
                position_m: [0.0, 0.0, 100.0],
                emission_time_us: 0,
                gain: 1.0,
            }],
            ListenerPose::default(),
            PropagationConfig {
                filter_tail_s: 0.05,
                ..PropagationConfig::default()
            },
            EventLimits::default(),
        )
        .unwrap()
    };
    let event = filtered();
    let heap = event.allocated_bytes() - size_of::<PreparedThunderEvent<'_>>();
    assert!(heap > 2_400 * size_of::<f32>());
    let limits = PlaybackLimits {
        max_events: 2,
        ..PlaybackLimits::default()
    };
    let baseline = ThunderPlayback::new(clock(), limits)
        .unwrap()
        .allocated_bytes();
    let mut too_small = ThunderPlayback::new(
        clock(),
        PlaybackLimits {
            max_bytes: baseline + heap - 1,
            ..limits
        },
    )
    .unwrap();
    let mut pending = Some(event);
    let rejected = too_small.schedule(1, 1_000_000, &mut pending).unwrap_err();
    assert_eq!(rejected, PlaybackError::MemoryBudget);
    assert!(pending.is_some());
    assert_eq!(too_small.retained_events(), 0);
    assert_eq!(too_small.allocated_bytes(), baseline);
    let mut exact = ThunderPlayback::new(
        clock(),
        PlaybackLimits {
            max_bytes: baseline + heap,
            ..limits
        },
    )
    .unwrap();
    exact.schedule(1, 1_000_000, &mut pending).unwrap();
    assert!(pending.is_none());
    assert_eq!(exact.allocated_bytes(), baseline + heap);
    let mut second = Some(filtered());
    assert_eq!(
        exact.schedule(2, 2_000_000, &mut second),
        Err(PlaybackError::MemoryBudget)
    );
    assert!(second.is_some());
    let end = exact.event_info(1).unwrap().end_frame;
    let mut scratch = [[0.0; 2]; 2_048];
    while exact.next_frame() < end {
        let frames = (end - exact.next_frame()).min(scratch.len() as u64) as usize;
        exact
            .render_add(exact.next_frame(), &mut scratch[..frames])
            .unwrap();
    }
    assert_eq!(exact.counts().completed, 1);
    assert_eq!(exact.allocated_bytes(), baseline + heap);
    assert_eq!(
        exact.schedule(2, 2_000_000, &mut second),
        Err(PlaybackError::MemoryBudget)
    );
    assert!(second.is_some());
    let owner = exact.take_completed(1).unwrap();
    assert_eq!(
        owner.allocated_bytes() - size_of::<PreparedThunderEvent<'_>>(),
        heap
    );
    assert_eq!(exact.allocated_bytes(), baseline);
    exact.schedule(2, 2_000_000, &mut second).unwrap();
    assert!(second.is_none());
    assert_eq!(exact.allocated_bytes(), baseline + heap);
}
