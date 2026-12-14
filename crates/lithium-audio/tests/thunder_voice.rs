//! Real callback publication/retirement and actual headless Kira acceptance.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use lithium_atmosphere::lightning::thunder::motion::{MotionUpdate, PathTransfer};
use lithium_atmosphere::lightning::thunder::playback::DeviceClockEpoch;
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, EventLimits, ListenerPose, PreparedThunderBank, PreparedThunderEvent,
    PropagationConfig, SourceKey, SourceKind, TextureEmission,
};
use lithium_audio::mixer::CaptureBackend;
use lithium_audio::thunder::{
    self, CompletionReason, ThunderControl, ThunderError, ThunderVoice, ThunderVoiceLimits,
};
use lithium_audio::voice::{StereoFrame, Voice};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const KEY: SourceKey = SourceKey {
    kind: SourceKind::Roll,
    seed: 8,
};

fn guarded<T>(operation: impl FnOnce() -> T) -> T {
    #[cfg(debug_assertions)]
    {
        assert_no_alloc::assert_no_alloc(operation)
    }
    #[cfg(not(debug_assertions))]
    {
        operation()
    }
}

fn bank(rate: u32) -> Arc<PreparedThunderBank> {
    Arc::new(PreparedThunderBank::prepare(rate, &[KEY], BankLimits::default()).unwrap())
}

fn dry() -> PropagationConfig {
    PropagationConfig {
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    }
}

fn emission() -> TextureEmission {
    TextureEmission {
        source: KEY,
        position_m: [0.0; 3],
        emission_time_us: 0,
        gain: 0.05,
    }
}

fn pipeline(
    bank: Arc<PreparedThunderBank>,
    limits: ThunderVoiceLimits,
) -> (ThunderControl, ThunderVoice) {
    let epoch = DeviceClockEpoch::new(0, 0, bank.sample_rate_hz()).unwrap();
    ThunderVoice::new(bank, epoch, limits).unwrap()
}

fn prepare(control: &mut ThunderControl, id: u64, time_us: u64) {
    control
        .prepare(
            id,
            time_us,
            &[emission()],
            ListenerPose::default(),
            dry(),
            EventLimits::default(),
        )
        .unwrap();
}

#[test]
fn actual_kira_capture_preserves_the_prepared_stereo_signal() {
    let bank = bank(48_000);
    let source = TextureEmission {
        position_m: [9.0, 1.0, -4.0],
        ..emission()
    };
    let reference = PreparedThunderEvent::prepare(
        &bank,
        &[source],
        ListenerPose::default(),
        dry(),
        EventLimits::default(),
    )
    .unwrap();
    let frames = reference.end_frame() as usize + 256;
    let mut expected = vec![[0.0; 2]; frames];
    reference.render_add(0, &mut expected).unwrap();
    let (mut control, voice) = pipeline(Arc::clone(&bank), ThunderVoiceLimits::default());
    control
        .prepare(
            37,
            0,
            &[source],
            ListenerPose::default(),
            dry(),
            EventLimits::default(),
        )
        .unwrap();
    control.publish(37).unwrap();
    let charged = control.budget().retained_event_bytes;
    let mut capture = CaptureBackend::capture(48_000, 1.0).unwrap();
    thunder::install(&mut capture, voice).unwrap();
    let mut actual = vec![0.0; frames * 2];
    for block in actual.chunks_mut(2 * 997) {
        guarded(|| capture.output().render_into(block));
    }
    let max_error = actual
        .as_chunks::<2>()
        .0
        .iter()
        .zip(&expected)
        .flat_map(|(a, b)| [f32::abs(a[0] - b[0]), f32::abs(a[1] - b[1])])
        .fold(0.0, f32::max);
    assert!(
        max_error <= 3.0e-8,
        "Kira path altered prepared signal by {max_error}"
    );
    assert!(actual.iter().any(|sample| sample.abs() > 1.0e-4));
    assert_eq!(control.budget().retained_event_bytes, charged);
    let completion = control.poll_completion().unwrap();
    assert_eq!(
        (completion.id, completion.reason),
        (37, CompletionReason::Finished)
    );
    assert_eq!(control.budget().retained_event_bytes, 0);
    assert!(control.status().next_device_frame >= frames as u64);
}

#[test]
fn voice_matches_borrowed_reference_at_every_supported_rate_and_block_size() {
    for rate in [22_050, 44_100, 48_000, 96_000] {
        let bank = bank(rate);
        let reference = PreparedThunderEvent::prepare(
            &bank,
            &[emission()],
            ListenerPose::default(),
            dry(),
            EventLimits::default(),
        )
        .unwrap();
        let mut expected = vec![[0.0; 2]; 12_345];
        reference.render_add(0, &mut expected).unwrap();
        let (mut control, mut voice) = pipeline(
            Arc::clone(&bank),
            ThunderVoiceLimits {
                max_block_frames: 31,
                ..ThunderVoiceLimits::default()
            },
        );
        prepare(&mut control, 1, 0);
        control.publish(1).unwrap();
        let mut actual = vec![StereoFrame::ZERO; expected.len()];
        let mut cursor = 0;
        for block in [1, 17, 256, 2_048, 10_023] {
            guarded(|| voice.render(&mut actual[cursor..cursor + block]));
            cursor += block;
        }
        assert_eq!(cursor, expected.len());
        for (actual, expected) in actual.iter().zip(expected) {
            assert_eq!([actual.left, actual.right], expected, "rate {rate}");
        }
    }
}

#[test]
fn fixed_filtered_copies_match_and_retire_outside_render() {
    let bank = bank(22_050);
    let source = TextureEmission {
        position_m: [60.0, 0.0, 0.0],
        ..emission()
    };
    let config = PropagationConfig::default();
    let reference = PreparedThunderEvent::prepare(
        &bank,
        &[source],
        ListenerPose::default(),
        config,
        EventLimits::default(),
    )
    .unwrap();
    let frames = reference.end_frame() as usize + 1;
    let mut expected = vec![[0.0; 2]; frames];
    reference.render_add(0, &mut expected).unwrap();
    let (mut control, mut voice) = pipeline(Arc::clone(&bank), ThunderVoiceLimits::default());
    control
        .prepare(
            1,
            0,
            &[source],
            ListenerPose::default(),
            config,
            EventLimits::default(),
        )
        .unwrap();
    assert!(control.budget().retained_event_bytes > 200_000);
    control.publish(1).unwrap();
    let mut actual = vec![StereoFrame::ZERO; frames];
    guarded(|| voice.render(&mut actual));
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| [a.left, a.right] == b)
    );
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::Finished
    );
}

#[test]
fn budgets_cover_staged_queued_active_and_uncollected_owners() {
    let bank = bank(22_050);
    let (mut control, mut voice) = pipeline(
        Arc::clone(&bank),
        ThunderVoiceLimits {
            max_events: 2,
            max_commands: 1,
            ..ThunderVoiceLimits::default()
        },
    );
    let baseline = control.budget().total_bytes();
    prepare(&mut control, 1, 1_000_000);
    prepare(&mut control, 2, 1_000_000);
    let charged = control.budget().retained_event_bytes;
    assert_eq!(control.budget().unpublished_events, 2);
    assert!(matches!(
        control.prepare(
            3,
            0,
            &[],
            ListenerPose::default(),
            dry(),
            EventLimits::default()
        ),
        Err(ThunderError::EventCapacity)
    ));
    control.publish(1).unwrap();
    assert!(matches!(
        control.publish(2),
        Err(ThunderError::Backpressure)
    ));
    assert!(control.staged_event(2).is_some());
    let mut output = [StereoFrame::ZERO; 16];
    guarded(|| voice.render(&mut output));
    control.publish(2).unwrap();
    guarded(|| voice.render(&mut output));
    control.cancel(1).unwrap();
    guarded(|| voice.render(&mut output));
    control.cancel(2).unwrap();
    guarded(|| voice.render(&mut output));
    assert_eq!(control.budget().reserved_events, 2);
    assert_eq!(control.budget().retained_event_bytes, charged);
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::Cancelled
    );
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::Cancelled
    );
    assert!(control.poll_completion().is_none());
    assert_eq!(control.budget().total_bytes(), baseline);
    prepare(&mut control, 1, 2_000_000);
    control.cancel(1).unwrap();
    assert_eq!(control.budget().total_bytes(), baseline);
}

#[test]
fn late_publication_returns_the_owner_and_never_truncates_into_audio() {
    let (mut control, mut voice) = pipeline(bank(22_050), ThunderVoiceLimits::default());
    prepare(&mut control, 9, 0);
    let mut output = [StereoFrame::ZERO; 64];
    guarded(|| voice.render(&mut output));
    control.publish(9).unwrap();
    guarded(|| voice.render(&mut output));
    assert!(output.iter().all(|frame| *frame == StereoFrame::ZERO));
    assert_eq!(control.budget().reserved_events, 1);
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::Late
    );
}

#[test]
fn unsupported_rate_then_worker_reprepare_completes_the_epoch_handshake() {
    let (mut control, mut voice) = pipeline(bank(22_050), ThunderVoiceLimits::default());
    prepare(&mut control, 1, 0);
    control.publish(1).unwrap();
    let mut output = [StereoFrame {
        left: 0.25,
        right: -0.25,
    }; 32];
    guarded(|| voice.set_sample_rate(44_099.5));
    guarded(|| voice.render(&mut output));
    assert_eq!(
        output,
        [StereoFrame {
            left: 0.25,
            right: -0.25
        }; 32]
    );
    assert_eq!(control.status().sample_rate_hz, None);
    assert!(!control.status().ready);
    assert!(matches!(
        control.prepare(
            2,
            0,
            &[],
            ListenerPose::default(),
            dry(),
            EventLimits::default()
        ),
        Err(ThunderError::EpochRequired)
    ));
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::EpochChanged
    );
    guarded(|| voice.set_sample_rate(44_100.0));
    let next = control.status().next_device_frame;
    let epoch = DeviceClockEpoch::new(0, next, 44_100).unwrap();
    control.install_epoch(bank(44_100), epoch).unwrap();
    assert!(!control.status().ready);
    guarded(|| voice.render(&mut output));
    assert!(control.status().ready);
    assert_eq!(control.status().next_device_frame, next + 32);
    prepare(&mut control, 3, 10_000);
    control.publish(3).unwrap();
    let mut resumed = [StereoFrame::ZERO; 2048];
    guarded(|| voice.render(&mut resumed));
    assert!(resumed.iter().any(|frame| frame.left != 0.0));
}

#[test]
fn explicit_reset_releases_staged_work_and_acknowledges_active_owners() {
    let bank = bank(22_050);
    let (mut control, mut voice) = pipeline(Arc::clone(&bank), ThunderVoiceLimits::default());
    prepare(&mut control, 1, 0);
    prepare(&mut control, 2, 0);
    control.publish(1).unwrap();
    let mut output = [StereoFrame::ZERO; 32];
    guarded(|| voice.render(&mut output));
    control.request_reset().unwrap();
    assert_eq!(control.budget().unpublished_events, 0);
    guarded(|| voice.render(&mut output));
    let epoch = DeviceClockEpoch::new(0, control.status().next_device_frame, 22_050).unwrap();
    assert!(matches!(
        control.install_epoch(Arc::clone(&bank), epoch),
        Err(ThunderError::OwnersRetained)
    ));
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::Cancelled
    );
    control.install_epoch(bank, epoch).unwrap();
    guarded(|| voice.render(&mut output));
    assert!(control.status().ready);
    assert_eq!(control.budget().retained_event_bytes, 0);
}

#[test]
fn dropped_control_never_frees_the_last_bank_on_callback_completion() {
    let bank = bank(22_050);
    let weak = Arc::downgrade(&bank);
    let (mut control, mut voice) = pipeline(bank, ThunderVoiceLimits::default());
    prepare(&mut control, 1, 0);
    control.publish(1).unwrap();
    let mut output = [StereoFrame::ZERO; 1024];
    guarded(|| voice.render(&mut output));
    drop(control);
    for _ in 0..100 {
        guarded(|| voice.render(&mut output));
    }
    assert!(
        weak.upgrade().is_some(),
        "retirement queue keeps the abandoned owner bounded"
    );
    drop(voice);
    assert!(
        weak.upgrade().is_none(),
        "stopped-backend teardown releases all owners"
    );
}

#[test]
fn published_motion_updates_use_retained_metadata_without_pcm_copies() {
    let (mut control, mut voice) = pipeline(bank(22_050), ThunderVoiceLimits::default());
    let emissions = [emission()];
    control
        .prepare_moving(
            1,
            0,
            &emissions,
            ListenerPose::default(),
            dry(),
            EventLimits::default(),
        )
        .unwrap();
    let retained = control.budget().retained_event_bytes;
    control.publish(1).unwrap();
    let mut output = [StereoFrame::ZERO; 256];
    guarded(|| voice.render(&mut output));
    let update = MotionUpdate::prepare_description(
        control.motion_description(1).unwrap(),
        &emissions,
        ListenerPose {
            position_m: [-2.0, 0.0, 0.0],
            ..ListenerPose::default()
        },
        dry(),
        &[PathTransfer {
            pressure_gain: 0.3,
            lowpass_hz: Some(250.0),
        }],
        100,
    )
    .unwrap();
    control.update_motion(1, update).unwrap();
    output.fill(StereoFrame::ZERO);
    guarded(|| voice.render(&mut output));
    assert_eq!(control.budget().retained_event_bytes, retained);
    assert!(control.poll_completion().is_none());
    assert!(
        output
            .iter()
            .all(|frame| frame.left.is_finite() && frame.right.is_finite())
    );
    assert!(output.iter().any(|frame| frame.right != 0.0));
}

#[test]
fn concurrent_publication_and_retirement_stay_bounded() {
    let (mut control, mut voice) = pipeline(
        bank(22_050),
        ThunderVoiceLimits {
            max_events: 3,
            max_commands: 2,
            ..ThunderVoiceLimits::default()
        },
    );
    let finished = Arc::new(AtomicBool::new(false));
    let worker_finished = Arc::clone(&finished);
    let worker = std::thread::spawn(move || {
        let baseline = control.budget().total_bytes();
        let mut completions = 0;
        for id in 0..200 {
            loop {
                match control.prepare(
                    id,
                    0,
                    &[],
                    ListenerPose::default(),
                    dry(),
                    EventLimits::default(),
                ) {
                    Ok(()) => break,
                    Err(ThunderError::EventCapacity) => {
                        while control.poll_completion().is_some() {
                            completions += 1;
                        }
                        std::thread::yield_now();
                    }
                    Err(error) => panic!("unexpected prepare: {error}"),
                }
            }
            loop {
                match control.publish(id) {
                    Ok(()) => break,
                    Err(ThunderError::Backpressure) => std::thread::yield_now(),
                    Err(error) => panic!("unexpected publish: {error}"),
                }
            }
            assert!(control.budget().total_bytes() <= control.budget().max_bytes);
        }
        while completions < 200 {
            if control.poll_completion().is_some() {
                completions += 1;
            } else {
                std::thread::yield_now();
            }
        }
        assert_eq!(control.budget().total_bytes(), baseline);
        worker_finished.store(true, Ordering::Release);
        control
    });
    let mut output = [StereoFrame::ZERO; 16];
    while !finished.load(Ordering::Acquire) {
        guarded(|| voice.render(&mut output));
        std::thread::yield_now();
    }
    let control = worker.join().unwrap();
    assert_eq!(control.budget().reserved_events, 0);
}

#[test]
fn failed_preparation_consumes_neither_reservation_nor_bytes() {
    let (mut control, _voice) = pipeline(bank(22_050), ThunderVoiceLimits::default());
    let baseline = control.budget().total_bytes();
    let invalid = TextureEmission {
        gain: f32::NAN,
        ..emission()
    };
    for _ in 0..4 {
        assert!(
            control
                .prepare(
                    1,
                    0,
                    &[invalid],
                    ListenerPose::default(),
                    dry(),
                    EventLimits::default()
                )
                .is_err()
        );
    }
    assert!(
        control
            .prepare(
                1,
                0,
                &[emission()],
                ListenerPose::default(),
                dry(),
                EventLimits {
                    max_bytes: 0,
                    ..EventLimits::default()
                }
            )
            .is_err()
    );
    assert_eq!(control.budget().reserved_events, 0);
    assert_eq!(control.budget().total_bytes(), baseline);
}
