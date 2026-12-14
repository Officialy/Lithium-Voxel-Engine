//! Kira's real voice callback crosses a headless device-rate restart.

use std::sync::Arc;

use lithium_atmosphere::lightning::thunder::playback::DeviceClockEpoch;
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, EventLimits, ListenerPose, PreparedThunderBank, PropagationConfig, SourceKey,
    SourceKind, TextureEmission,
};
use lithium_audio::mixer::{AudioBackend, CaptureBackend};
use lithium_audio::thunder::{self, CompletionReason, ThunderVoice, ThunderVoiceLimits};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn callback(capture: &mut CaptureBackend, output: &mut [f32]) {
    #[cfg(debug_assertions)]
    assert_no_alloc::assert_no_alloc(|| capture.output().render_into(output));
    #[cfg(not(debug_assertions))]
    capture.output().render_into(output);
}

#[test]
fn kira_voice_mutes_and_requires_worker_epoch_after_restart() {
    let key = SourceKey {
        kind: SourceKind::Clap,
        seed: 5,
    };
    let bank =
        |rate| Arc::new(PreparedThunderBank::prepare(rate, &[key], BankLimits::default()).unwrap());
    let initial_bank = bank(48_000);
    let first_source_frame = initial_bank
        .source(key)
        .unwrap()
        .iter()
        .position(|sample| *sample != 0.0)
        .unwrap();
    let epoch = DeviceClockEpoch::new(0, 0, 48_000).unwrap();
    let (mut control, voice) =
        ThunderVoice::new(initial_bank, epoch, ThunderVoiceLimits::default()).unwrap();
    let emissions = [TextureEmission {
        source: key,
        position_m: [0.0; 3],
        emission_time_us: 0,
        gain: 0.05,
    }];
    let config = PropagationConfig {
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    };
    control
        .prepare(
            1,
            0,
            &emissions,
            ListenerPose::default(),
            config,
            EventLimits::default(),
        )
        .unwrap();
    control.publish(1).unwrap();
    let mut capture = CaptureBackend::capture(48_000, 0.7).unwrap();
    thunder::install(&mut capture, voice).unwrap();
    assert!(capture.change_sample_rate(0).is_err());
    assert!(capture.change_sample_rate(u32::MAX).is_err());
    assert_eq!(capture.sample_rate(), 48_000);
    // Native textures may begin with silence. Exercise an actually audible
    // source frame rather than assuming its acoustic onset is its first sample.
    let mut output = vec![0.0; (first_source_frame + 1) * 2];
    callback(&mut capture, &mut output);
    assert!(output.iter().any(|sample| *sample != 0.0));
    output.resize(512, 0.0);

    // Kira rebuilds existing effect buffers while the device is stopped. The
    // following process call delivers Voice::set_sample_rate under the guard.
    capture.change_sample_rate(44_100).unwrap();
    assert_eq!(capture.sample_rate(), 44_100);
    callback(&mut capture, &mut output);
    assert!(output.iter().all(|sample| *sample == 0.0));
    assert!(!control.status().ready);
    assert_eq!(control.status().sample_rate_hz, Some(44_100));
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::EpochChanged
    );
    let next = control.status().next_device_frame;
    let replacement = bank(44_100);
    let first_replacement_frame = replacement
        .source(key)
        .unwrap()
        .iter()
        .position(|sample| *sample != 0.0)
        .unwrap();
    control
        .install_epoch(replacement, DeviceClockEpoch::new(0, next, 44_100).unwrap())
        .unwrap();
    callback(&mut capture, &mut output);
    assert!(control.status().ready);
    control
        .prepare(
            2,
            100_000,
            &emissions,
            ListenerPose::default(),
            config,
            EventLimits::default(),
        )
        .unwrap();
    control.publish(2).unwrap();
    let audible_end =
        control.epoch().frame_at(100_000).unwrap() + first_replacement_frame as u64 + 1;
    output.resize(
        (audible_end - control.status().next_device_frame) as usize * 2,
        0.0,
    );
    callback(&mut capture, &mut output);
    assert!(output.iter().any(|sample| *sample != 0.0));
    control.request_reset().unwrap();
    callback(&mut capture, &mut output);
    assert!(output.iter().all(|sample| *sample == 0.0));
    assert_eq!(
        control.poll_completion().unwrap().reason,
        CompletionReason::Cancelled
    );
    assert_eq!(control.budget().reserved_events, 0);
}
