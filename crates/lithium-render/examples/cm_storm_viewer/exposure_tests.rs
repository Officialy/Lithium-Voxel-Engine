use super::*;
use lithium_atmosphere::lightning::{
    graph::{ChannelGraph, LeaderPolarity, NodeId},
    pulse::{HeidlerConfig, HeidlerPulse, MtleConfig},
    refinement::RefinementConfig,
    thunder::mapping::MappingPulse,
};
use lithium_core::{centimetres::RegionKey, cm_tree::ExportWindow};
use lithium_render::cm_lightning::{LightningLimits, LightningStyle};
use std::sync::OnceLock;

// assert_no_alloc removes its allocator in release. The debug-only guard checks
// both allocation and deallocation during host exposure operations.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

struct Fixture {
    prepared: PreparedLightning,
    bank: ExposureBank,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let mut graph = ChannelGraph::new([0; 3], [1.0, 1.0, 1.0], 0, 4).unwrap();
        let branch = graph
            .append(NodeId(0), [2.0, 1.0, 1.0], 1, LeaderPolarity::Positive)
            .unwrap();
        graph
            .append(branch, [2.0, 2.0, 1.0], 2, LeaderPolarity::Positive)
            .unwrap();
        graph
            .append(branch, [2.0, 0.5, 1.0], 3, LeaderPolarity::Negative)
            .unwrap();
        let mut pulse = MappingPulse {
            pulse_id: 1,
            origin: NodeId(0),
            onset_time_us: 100_050,
            envelope: HeidlerPulse::new(HeidlerConfig {
                peak_current_a: 30_000.0,
                rise_time_s: 2e-6,
                decay_time_s: 50e-6,
                exponent: 3.0,
            })
            .unwrap(),
            propagation: MtleConfig {
                speed_m_per_s: 1e8,
                attenuation_length_m: 1500.0,
            },
            integration_duration_s: 0.001_023,
            initial_current_share: 1.0,
        };
        let primary = pulse;
        pulse.pulse_id = 2;
        pulse.onset_time_us += 40_000;
        pulse.envelope = HeidlerPulse::new(HeidlerConfig {
            peak_current_a: 18_000.0,
            ..pulse.envelope.config()
        })
        .unwrap();
        let window = ExportWindow::new(RegionKey::new([0; 3]).unwrap(), [1; 3]).unwrap();
        let prepared = PreparedLightning::new(
            &graph,
            &[primary, pulse],
            window,
            RefinementConfig::default(),
            LightningStyle {
                exposure_a2_s: 500.0,
                ..Default::default()
            },
            LightningLimits::default(),
        )
        .unwrap();
        let bank = ExposureBank::prepare(&prepared, 100_050..141_073).unwrap();
        Fixture { prepared, bank }
    })
}

fn zeros() -> [LightningEnergy; 3] {
    [LightningEnergy::zeroed(); 3]
}

fn schedule() -> StrikeSchedule {
    StrikeSchedule {
        id: 7,
        // A large simulation timestamp is deliberately unrelated to the local
        // sample delta used by exposure. No float conversion touches this origin.
        start_simulation_us: u64::MAX - 1_000_000,
        start_device_frame: (1u64 << 53) + 17,
        sample_rate_hz: 48_000,
        rate_revision: 9,
    }
}

fn status(schedule: StrikeSchedule, offset: u64) -> ThunderStatus {
    ThunderStatus {
        next_device_frame: schedule.start_device_frame + offset,
        sample_rate_hz: Some(schedule.sample_rate_hz),
        sample_rate_bits: (schedule.sample_rate_hz as f32).to_bits(),
        rate_revision: schedule.rate_revision,
        ready: true,
        reset_acknowledged: true,
    }
}

#[test]
fn table_admits_memory_before_work_and_preserves_invalid_output() {
    let Fixture { prepared, bank } = fixture();
    assert!(matches!(
        ExposureBank::prepare(prepared, 7..7),
        Err(ExposureError::Support)
    ));
    assert!(matches!(
        ExposureBank::prepare(prepared, 0..u64::MAX),
        Err(ExposureError::Budget)
    ));
    assert!(bank.allocated_bytes() < MAX_BYTES);
    assert_eq!(bank.support(), 100_050..141_073);
    assert_eq!(bank.edge_count(), 3);
    let sentinel = LightningEnergy {
        value: 123.0,
        reserved: [0; 3],
    };
    let mut output = [sentinel; 3];
    assert!(matches!(
        bank.write(2, 1, &mut output),
        Err(ExposureError::Interval)
    ));
    assert_eq!(output, [sentinel; 3]);
    assert!(matches!(
        bank.write(1, 2, &mut output[..2]),
        Err(ExposureError::OutputCount)
    ));
    assert_eq!(output, [sentinel; 3]);
}

#[test]
fn complete_bins_and_sixty_hz_frames_preserve_oracle_energy() {
    let Fixture { prepared, bank } = fixture();
    let mut actual = zeros();
    let mut reference = zeros();
    for bin in [0, 1, 2, 3, 7, 9, 400, 401, 402, 409, 410] {
        let start = bank.support.start + bin * BIN_US;
        let end = (start + BIN_US).min(bank.support.end);
        bank.write(start, end, &mut actual).unwrap();
        prepared.write_exposure(start, end, &mut reference).unwrap();
        for (actual, expected) in actual.iter().zip(reference) {
            assert!(
                (actual.value - expected.value).abs() <= expected.value.abs() * 1e-6 + 1e-12,
                "bin {bin}: {actual:?} vs {expected:?}"
            );
        }
    }
    let mut summed = [0.0_f64; 3];
    for frame in 0..18 {
        let start = frame * 1_000_000 / 60;
        let end = (frame + 1) * 1_000_000 / 60;
        bank.write(start, end, &mut actual).unwrap();
        prepared.write_exposure(start, end, &mut reference).unwrap();
        for edge in 0..3 {
            let difference = (actual[edge].value - reference[edge].value).abs();
            assert!(difference <= reference[edge].value.abs() * 1e-6 + 1e-8);
            summed[edge] += f64::from(actual[edge].value);
        }
    }
    prepared.write_exposure(0, 300_000, &mut reference).unwrap();
    for edge in 0..3 {
        assert!((summed[edge] - f64::from(reference[edge].value)).abs() < 1e-5);
    }
}

#[test]
fn subbin_redistribution_is_bounded_and_support_is_causal() {
    let Fixture { prepared, bank } = fixture();
    let mut actual = zeros();
    for (start, end) in [
        (0, 100_050),
        (100_049, 100_050),
        (100_050, 100_050),
        (141_073, u64::MAX),
    ] {
        bank.write(start, end, &mut actual).unwrap();
        assert_eq!(actual, zeros());
    }
    let mut reference = zeros();
    let mut boundary = zeros();
    for (start, end) in [
        (100_051, 100_073),
        (100_072, 100_198),
        (100_149, 140_101),
        (140_088, 140_140),
    ] {
        bank.write(start, end, &mut actual).unwrap();
        prepared.write_exposure(start, end, &mut reference).unwrap();
        let mut error_bound = [0.0; 3];
        for time in [start, end] {
            let lower = bank.support.start + (time - bank.support.start) / BIN_US * BIN_US;
            prepared
                .write_exposure(lower, (lower + BIN_US).min(bank.support.end), &mut boundary)
                .unwrap();
            for edge in 0..3 {
                error_bound[edge] += boundary[edge].value;
            }
        }
        for edge in 0..3 {
            // A nonnegative integral's cumulative interpolation error cannot
            // exceed the energy of the two partially included boundary bins.
            assert!(
                (actual[edge].value - reference[edge].value).abs()
                    <= error_bound[edge] * 1.000_001 + 1e-6
            );
            assert!(actual[edge].value >= 0.0);
        }
    }
}

#[test]
fn rejected_proposals_do_not_consume_time_or_poison_reused_output() {
    let bank = &fixture().bank;
    let schedule = schedule();
    let mut cursor = ExposureCursor::default();
    let mut output = zeros();
    let first = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 5600),
            true,
            &mut output,
        )
        .unwrap();
    assert_eq!(first.interval_us, Some([0, 116_666]));
    assert!(output[0].value > 0.0);
    let accepted = output;
    cursor.commit(first).unwrap();
    let rejected = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 6400),
            true,
            &mut output,
        )
        .unwrap();
    assert_eq!(rejected.interval_us, Some([116_666, 133_333]));
    assert_eq!(output, zeros());
    // The owner rejects that camera. At the accepted clock, reconstruct the
    // prior integral rather than trusting the now-overwritten caller scratch.
    let reused = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 5600),
            true,
            &mut output,
        )
        .unwrap();
    assert_eq!(reused.kind, ExposureKind::Reused);
    assert_eq!(output, accepted);
    cursor.commit(reused).unwrap();
    assert!(matches!(cursor.commit(rejected), Err(ExposureError::Stale)));
    assert!(matches!(cursor.commit(reused), Err(ExposureError::Stale)));
    assert!(matches!(
        cursor.stage(
            bank,
            Some(schedule),
            status(schedule, 5599),
            true,
            &mut output
        ),
        Err(ExposureError::FrameRewind)
    ));
    assert_eq!(output, accepted);
}

#[test]
fn prestart_rate_reset_and_replay_have_explicit_zero_or_new_origin() {
    let bank = &fixture().bank;
    let mut schedule = schedule();
    let mut cursor = ExposureCursor::default();
    let mut output = zeros();
    let mut before = status(schedule, 0);
    before.next_device_frame -= 1;
    let prestart = cursor
        .stage(bank, Some(schedule), before, true, &mut output)
        .unwrap();
    assert_eq!(prestart.kind, ExposureKind::Prestart);
    assert_eq!(output, zeros());
    cursor.commit(prestart).unwrap();
    let mut reset = status(schedule, 5600);
    reset.reset_acknowledged = false;
    let invalid = cursor
        .stage(bank, Some(schedule), reset, true, &mut output)
        .unwrap();
    assert_eq!(invalid.kind, ExposureKind::EpochInvalid);
    assert_eq!(output, zeros());
    cursor.commit(invalid).unwrap();
    for clock in [
        ThunderStatus {
            ready: false,
            ..reset
        },
        ThunderStatus {
            sample_rate_hz: None,
            ..status(schedule, 5600)
        },
        ThunderStatus {
            rate_revision: 10,
            ..status(schedule, 5600)
        },
        ThunderStatus {
            sample_rate_hz: Some(44_100),
            ..status(schedule, 5600)
        },
    ] {
        let step = cursor
            .stage(bank, Some(schedule), clock, true, &mut output)
            .unwrap();
        assert_eq!(step.kind, ExposureKind::EpochInvalid);
        assert_eq!(output, zeros());
        cursor.commit(step).unwrap();
    }
    schedule.id += 1;
    schedule.start_device_frame += 96_000;
    let replay = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 5600),
            true,
            &mut output,
        )
        .unwrap();
    assert_eq!(replay.interval_us, Some([0, 116_666]));
    assert_eq!(replay.start_device_frame, schedule.start_device_frame);
    assert!(output[0].value > 0.0);
}

#[test]
fn hidden_and_long_gaps_skip_stale_flash_with_transactional_counters() {
    let bank = &fixture().bank;
    let schedule = schedule();
    let mut cursor = ExposureCursor::default();
    let mut output = zeros();
    let accepted = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 5600),
            true,
            &mut output,
        )
        .unwrap();
    cursor.commit(accepted).unwrap();
    let before_hide = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 6000),
            true,
            &mut output,
        )
        .unwrap();
    let hidden = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 6000),
            false,
            &mut output,
        )
        .unwrap();
    assert_eq!(hidden.kind, ExposureKind::Hidden);
    assert_eq!(output, zeros());
    assert!(matches!(
        cursor.commit(before_hide),
        Err(ExposureError::Stale)
    ));
    assert!(matches!(cursor.commit(hidden), Err(ExposureError::Stale)));
    let resume = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 7200),
            true,
            &mut output,
        )
        .unwrap();
    assert_eq!(resume.kind, ExposureKind::Skipped);
    assert_eq!(resume.interval_us, Some([133_333, 150_000]));
    assert_eq!(resume.skipped_frames, 800);
    assert!(output[0].value > 0.0, "recent restrike remains visible");
    assert_eq!(cursor.skipped_frames(), 0);
    cursor.commit(resume).unwrap();
    assert_eq!(cursor.skipped_frames(), 800);
    let late = cursor
        .stage(
            bank,
            Some(schedule),
            status(schedule, 48_000),
            true,
            &mut output,
        )
        .unwrap();
    assert_eq!(late.kind, ExposureKind::Skipped);
    assert_eq!(late.interval_us, Some([983_333, 1_000_000]));
    assert_eq!(late.skipped_frames, 40_000);
    assert_eq!(output, zeros());
    cursor.commit(late).unwrap();
    assert_eq!(cursor.skipped_frames(), 40_800);
}

#[cfg(debug_assertions)]
#[test]
fn exposure_staging_commit_reuse_and_error_paths_do_not_allocate_or_free() {
    let bank = &fixture().bank;
    let schedule = schedule();
    let mut cursor = ExposureCursor::default();
    let mut output = zeros();
    for frame in 0..24 {
        assert_no_alloc::assert_no_alloc(|| {
            let step = cursor
                .stage(
                    bank,
                    Some(schedule),
                    status(schedule, frame * 800),
                    true,
                    &mut output,
                )
                .unwrap();
            cursor.commit(step).unwrap();
            let reused = cursor
                .stage(
                    bank,
                    Some(schedule),
                    status(schedule, frame * 800),
                    true,
                    &mut output,
                )
                .unwrap();
            cursor.commit(reused).unwrap();
        });
    }
    assert_no_alloc::assert_no_alloc(|| {
        let hidden = cursor
            .stage(
                bank,
                Some(schedule),
                status(schedule, 24_000),
                false,
                &mut output,
            )
            .unwrap();
        assert!(cursor.commit(hidden).is_err());
        assert!(bank.write(1, 0, &mut output).is_err());
        assert!(
            cursor
                .stage(bank, None, status(schedule, 24_000), true, &mut output[..2])
                .is_err()
        );
        let reset = cursor
            .stage(bank, None, status(schedule, 24_000), true, &mut output)
            .unwrap();
        cursor.commit(reset).unwrap();
    });
}
