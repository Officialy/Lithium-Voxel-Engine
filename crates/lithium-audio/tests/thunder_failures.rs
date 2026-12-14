//! Deterministic mixing and rare callback rejections preserve owner contracts.

use std::sync::Arc;

use lithium_atmosphere::lightning::thunder::motion::{MotionUpdate, PathTransfer};
use lithium_atmosphere::lightning::thunder::playback::DeviceClockEpoch;
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, EventLimits, ListenerPose, OwnedThunderEvent, PreparedThunderBank,
    PreparedThunderEvent, PropagationConfig, SourceKey, SourceKind, TextureEmission,
};
use lithium_audio::thunder::{CompletionReason, ThunderError, ThunderVoice, ThunderVoiceLimits};
use lithium_audio::voice::{StereoFrame, Voice};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const KEY: SourceKey = SourceKey {
    kind: SourceKind::Roll,
    seed: 8,
};

fn bank() -> Arc<PreparedThunderBank> {
    Arc::new(PreparedThunderBank::prepare(22_050, &[KEY], BankLimits::default()).unwrap())
}

fn emission() -> TextureEmission {
    TextureEmission {
        source: KEY,
        position_m: [0.0; 3],
        emission_time_us: 0,
        gain: 0.05,
    }
}

fn dry() -> PropagationConfig {
    PropagationConfig {
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    }
}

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

#[test]
fn moving_tail_overflow_rejects_without_reserving_an_owner() {
    let bank = bank();
    let origin = u64::MAX - bank.source(KEY).unwrap().len() as u64;
    let epoch = DeviceClockEpoch::new(0, origin, 22_050).unwrap();
    let (mut control, _voice) =
        ThunderVoice::new(bank, epoch, ThunderVoiceLimits::default()).unwrap();
    let baseline = control.budget().total_bytes();
    assert!(matches!(
        control.prepare_moving(
            1,
            0,
            &[emission()],
            ListenerPose::default(),
            dry(),
            EventLimits::default()
        ),
        Err(ThunderError::FrameOverflow)
    ));
    assert_eq!(control.budget().total_bytes(), baseline);
    assert_eq!(control.budget().reserved_events, 0);
}

#[test]
fn staged_motion_absolute_overflow_leaves_the_original_plan_unchanged() {
    let bank = bank();
    let length = bank.source(KEY).unwrap().len() as u64;
    let origin = u64::MAX - length - 1103 - 10;
    let epoch = DeviceClockEpoch::new(0, origin, 22_050).unwrap();
    let (mut control, mut voice) =
        ThunderVoice::new(Arc::clone(&bank), epoch, ThunderVoiceLimits::default()).unwrap();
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
    let update = MotionUpdate::prepare_description(
        control.motion_description(1).unwrap(),
        &emissions,
        ListenerPose {
            position_m: [1.0, 0.0, 0.0],
            ..ListenerPose::default()
        },
        dry(),
        &[PathTransfer::default()],
        10,
    )
    .unwrap();
    assert!(matches!(
        control.update_motion(1, update),
        Err(ThunderError::FrameOverflow)
    ));
    control.publish(1).unwrap();
    let mut actual = [StereoFrame::ZERO; 1024];
    guarded(|| voice.render(&mut actual));
    let reference = PreparedThunderEvent::prepare(
        &bank,
        &emissions,
        ListenerPose::default(),
        dry(),
        EventLimits::default(),
    )
    .unwrap();
    let mut expected = [[0.0; 2]; 1024];
    reference.render_add(0, &mut expected).unwrap();
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| [a.left, a.right] == b)
    );
    assert!(actual.iter().any(|sample| sample.left != 0.0));
}

#[test]
fn callback_rejection_of_an_unrelated_motion_returns_its_owner() {
    let bank = bank();
    let epoch = DeviceClockEpoch::new(0, 0, 22_050).unwrap();
    let (mut control, mut voice) =
        ThunderVoice::new(Arc::clone(&bank), epoch, ThunderVoiceLimits::default()).unwrap();
    control
        .prepare_moving(
            1,
            0,
            &[emission()],
            ListenerPose::default(),
            dry(),
            EventLimits::default(),
        )
        .unwrap();
    control.publish(1).unwrap();
    let unrelated = OwnedThunderEvent::prepare(
        bank,
        &[emission(), emission()],
        ListenerPose::default(),
        dry(),
        EventLimits::default(),
    )
    .unwrap();
    let update = MotionUpdate::prepare(
        &unrelated,
        &[emission(), emission()],
        ListenerPose::default(),
        dry(),
        &[PathTransfer::default(); 2],
        16,
    )
    .unwrap();
    control.update_motion(1, update).unwrap();
    let mut output = [StereoFrame::ZERO; 16];
    guarded(|| voice.render(&mut output));
    assert!(output.iter().all(|frame| *frame == StereoFrame::ZERO));
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::MotionRejected
    );
}

#[test]
fn frame_counter_overflow_mutes_and_returns_owners_without_deallocation() {
    let epoch = DeviceClockEpoch::new(0, u64::MAX - 1, 22_050).unwrap();
    let (mut control, mut voice) =
        ThunderVoice::new(bank(), epoch, ThunderVoiceLimits::default()).unwrap();
    control
        .prepare(
            1,
            0,
            &[],
            ListenerPose::default(),
            dry(),
            EventLimits::default(),
        )
        .unwrap();
    control.publish(1).unwrap();
    let mut output = [StereoFrame::ZERO; 2];
    guarded(|| voice.render(&mut output));
    assert!(!control.status().ready);
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::RenderRejected
    );
}

#[test]
fn reset_while_rate_change_is_unacknowledged_waits_for_its_own_command() {
    let bank = bank();
    let epoch = DeviceClockEpoch::new(0, 0, 22_050).unwrap();
    let (mut control, mut voice) =
        ThunderVoice::new(Arc::clone(&bank), epoch, ThunderVoiceLimits::default()).unwrap();
    guarded(|| voice.set_sample_rate(44_100.0));
    guarded(|| voice.set_sample_rate(22_050.0));
    assert!(!control.status().ready);
    control.request_reset().unwrap();
    control.request_reset().unwrap();
    assert!(!control.status().reset_acknowledged);
    assert!(matches!(
        control.install_epoch(Arc::clone(&bank), epoch),
        Err(ThunderError::EpochRequired)
    ));
    let mut output = [StereoFrame::ZERO; 8];
    guarded(|| voice.render(&mut output));
    assert!(control.status().reset_acknowledged);
    assert!(!control.status().ready);
    let epoch = DeviceClockEpoch::new(0, control.status().next_device_frame, 22_050).unwrap();
    control.install_epoch(bank, epoch).unwrap();
    guarded(|| voice.render(&mut output));
    assert!(control.status().ready);
}

#[test]
fn publication_order_and_callback_partition_do_not_change_overlapping_mix() {
    fn render(bank: Arc<PreparedThunderBank>, ids: [u64; 3], block: usize) -> Vec<StereoFrame> {
        let epoch = DeviceClockEpoch::new(0, 0, 22_050).unwrap();
        let (mut control, mut voice) =
            ThunderVoice::new(bank, epoch, ThunderVoiceLimits::default()).unwrap();
        for id in ids {
            let source = TextureEmission {
                gain: match id {
                    1 => 0.01,
                    4 => 0.000_01,
                    _ => 0.03,
                },
                emission_time_us: id * 713,
                ..emission()
            };
            control
                .prepare(
                    id,
                    0,
                    &[source],
                    ListenerPose::default(),
                    dry(),
                    EventLimits::default(),
                )
                .unwrap();
            control.publish(id).unwrap();
        }
        let mut output = vec![StereoFrame::ZERO; 8192];
        for chunk in output.chunks_mut(block) {
            guarded(|| voice.render(chunk));
        }
        output
    }
    let bank = bank();
    let first = render(Arc::clone(&bank), [9, 1, 4], 17);
    let second = render(bank, [4, 9, 1], 4096);
    assert!(first.iter().any(|frame| frame.left != 0.0));
    assert_eq!(first, second);
}
