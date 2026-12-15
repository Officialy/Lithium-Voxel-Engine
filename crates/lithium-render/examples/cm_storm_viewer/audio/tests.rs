use std::sync::OnceLock;

use super::*;
use lithium_atmosphere::lightning::{
    graph::{ChannelGraph, LeaderPolarity, NodeId},
    pulse::{HeidlerConfig, HeidlerPulse, MtleConfig},
    thunder::mapping::{MappingConfig, MappingLimits, MappingPulse, SourcePalette},
};
use lithium_audio::{
    cm_acoustics::{CmAcousticError, CmAcousticTable, CmAcousticUnavailable},
    thunder::CompletionReason,
};
use lithium_core::{
    centimetres::RegionKey,
    cm_store::RegistryKey,
    cm_tree::{TreeLimits, TreeWorld},
};

fn bank() -> Arc<PreparedThunderBank> {
    static BANK: OnceLock<Arc<PreparedThunderBank>> = OnceLock::new();
    Arc::clone(BANK.get_or_init(|| {
        Arc::new(PreparedThunderBank::prepare(48_000, &CLAPS, BankLimits::default()).unwrap())
    }))
}

pub(super) fn host() -> AudioHost {
    host_with_onset(100_000)
}

fn host_with_onset(onset_time_us: u64) -> AudioHost {
    let mut graph = ChannelGraph::new([0; 3], [1.0; 3], 0, 2).unwrap();
    graph
        .append(NodeId(0), [2.0, 1.0, 1.0], 10, LeaderPolarity::Positive)
        .unwrap();
    let mapping = MappedThunder::prepare(
        &graph,
        &[MappingPulse {
            pulse_id: 1,
            origin: NodeId(0),
            onset_time_us,
            envelope: HeidlerPulse::new(HeidlerConfig {
                peak_current_a: 1000.0,
                rise_time_s: 2.0e-6,
                decay_time_s: 50.0e-6,
                exponent: 3.0,
            })
            .unwrap(),
            propagation: MtleConfig {
                speed_m_per_s: 1.0e8,
                attenuation_length_m: 1500.0,
            },
            integration_duration_s: 0.02,
            initial_current_share: 1.0,
        }],
        SourcePalette {
            claps: &CLAPS,
            rolls: &ROLLS,
        },
        MappingConfig {
            cell_size_m: 2.0,
            max_edge_length_m: 1.0,
            clap_distance_m: 100.0,
            reference_heating_a2_s_m: 1.0e4,
            pressure_scale: 0.65,
            max_total_pressure_gain: 4.0,
            seed: 7,
        },
        MappingLimits::default(),
    )
    .unwrap();
    assert_eq!(mapping.emissions().len(), 1);
    AudioHost::with_backend(
        Arc::new(mapping),
        Backend::Manual(Box::new(CaptureBackend::capture(48_000, 1.0).unwrap())),
        bank(),
    )
    .unwrap()
}

pub(super) fn world() -> TreeWorld {
    let mut world = TreeWorld::new(
        RegistryKey([0x71; 32]),
        TreeLimits {
            leaf_bytes: 4096,
            leaf_entries: 16,
            branches: 64,
            regions: 2,
            edits: 64,
        },
    );
    world
        .fill_region(0, RegionKey::new([0; 3]).unwrap(), 0)
        .unwrap();
    world
}

pub(super) fn listener() -> ListenerSample {
    ListenerSample::from_q12([0; 3], [25 * 4096, 100 * 4096, 100 * 4096], [1.0, 0.0, 0.0]).unwrap()
}

fn settled_service_without_alloc(
    host: &mut AudioHost,
    listener: ListenerSample,
    query: &CmAcousticQuery<'_>,
) -> HostStatus {
    #[cfg(debug_assertions)]
    assert_no_alloc::assert_no_alloc(|| host.poll(listener, query).unwrap());
    #[cfg(not(debug_assertions))]
    host.poll(listener, query).unwrap();
    // Waiting and optional caller-side traversal are explicit in deterministic tests.
    host.poll_offline(listener, query).unwrap();
    #[cfg(debug_assertions)]
    {
        assert_no_alloc::assert_no_alloc(|| host.poll(listener, query).unwrap())
    }
    #[cfg(not(debug_assertions))]
    {
        host.poll(listener, query).unwrap()
    }
}

#[test]
fn manual_cursor_matches_partial_blocks_and_replay_waits_for_retirement() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host();
    let StartOutcome::Started(first) = host.start_offline(listener(), &query).unwrap() else {
        panic!("first strike must be admitted");
    };
    assert_eq!(first.start_device_frame, 24_000);
    assert_eq!(first.start_simulation_us, 500_000);
    assert_eq!(
        host.start_offline(listener(), &query).unwrap(),
        StartOutcome::Busy
    );
    assert!(host.is_busy());
    assert!(matches!(
        host.render_manual(&mut [0.0; 3]),
        Err(AudioHostError::ManualBuffer)
    ));
    assert_eq!(host.clock().next_device_frame, 0);
    let mut rendered = 0;
    let mut nonzero = false;
    for frames in [256, 800, 17, 1] {
        let mut block = vec![0.0; frames * 2];
        host.render_manual(&mut block).unwrap();
        rendered += frames as u64;
        assert_eq!(host.clock().next_device_frame, rendered);
        assert!(block.iter().all(|sample| *sample == 0.0));
    }
    let initial_probes = host.report().tree_probes;
    let mut block = [0.0; 1600];
    for _ in 0..600 {
        host.render_manual(&mut block).unwrap();
        rendered += 800;
        nonzero |= block.iter().any(|sample| *sample != 0.0);
        let status = host.poll_offline(listener(), &query).unwrap();
        assert_eq!(status.clock.next_device_frame, rendered);
        if !status.active {
            break;
        }
    }
    let finished = host.status();
    assert_eq!(
        finished.completion.unwrap().reason,
        CompletionReason::Finished
    );
    assert_eq!(finished.schedule, Some(first));
    assert!(nonzero);
    assert!(!host.is_busy());
    assert_eq!(
        host.report().voice_bytes,
        host.report().voice_baseline_bytes
    );
    assert_eq!(host.report().tree_probes, initial_probes);
    assert_eq!(host.report().path_updates, 1);
    assert_eq!(host.report().manual_frames, rendered);
    let StartOutcome::Started(second) = host.start_offline(listener(), &query).unwrap() else {
        panic!("retired strike must allow replay");
    };
    assert_eq!(second.id, first.id + 1);
    assert!(second.start_device_frame >= rendered + 24_000);
    assert_eq!(host.status().completion, None);
    assert_eq!(host.report().starts, 2);
    assert_eq!(host.report().completions, 1);
}

#[test]
fn unchanged_pose_sleeps_orientation_reuses_geometry_and_revisions_wake_queries() {
    let mut world = world();
    let snapshot = world.snapshot();
    let mut table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host();
    host.start_offline(listener(), &query).unwrap();
    let before = host.report();
    let turn = ListenerSample {
        right: [0.0, 0.0, 1.0],
        ..listener()
    };
    settled_service_without_alloc(&mut host, turn, &query);
    assert_eq!(host.report().path_updates, before.path_updates);
    host.render_manual(&mut [0.0; 4800]).unwrap();
    settled_service_without_alloc(&mut host, turn, &query);
    let turned = host.report();
    assert_eq!(turned.path_updates, before.path_updates + 1);
    assert_eq!(turned.tree_probes, before.tree_probes);
    assert_eq!(turned.cache_hits, before.cache_hits + 1);
    for _ in 0..8 {
        host.poll_offline(turn, &query).unwrap();
    }
    assert_eq!(host.report().path_updates, turned.path_updates);

    world
        .fill_region(snapshot.revision(), RegionKey::new([0; 3]).unwrap(), 4)
        .unwrap();
    let solid = world.snapshot();
    let query = CmAcousticQuery::new(1, &solid, &table).unwrap();
    host.render_manual(&mut [0.0; 4800]).unwrap();
    let unavailable = host.poll_offline(turn, &query).unwrap();
    assert_eq!(unavailable.paths.muted, 1);
    assert_eq!(
        unavailable.paths.first_unavailable,
        Some(CmAcousticUnavailable::UnmappedMaterial(4))
    );
    assert_eq!(host.transfers[0], MUTED);

    table.set_material(4, [0.1, 0.02, 0.001]).unwrap();
    let query = CmAcousticQuery::new(1, &solid, &table).unwrap();
    host.render_manual(&mut [0.0; 4800]).unwrap();
    let known = settled_service_without_alloc(&mut host, turn, &query);
    assert_eq!(
        known.paths,
        PathStatus {
            known: 1,
            muted: 0,
            first_unavailable: None,
            generation: known.paths.generation,
            pending: false,
        }
    );
    assert!(host.transfers[0].pressure_gain > 0.0 && host.transfers[0].pressure_gain < 1.0);
    assert!(host.transfers[0].lowpass_hz.is_some());
    assert!(host.report().tree_probes > turned.tree_probes);
}

#[test]
fn missing_geometry_is_explicit_and_initial_unknown_sources_are_silent() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host_with_onset(10);
    let outside = ListenerSample::from_q12(
        [0; 3],
        [600 * 4096, 100 * 4096, 100 * 4096],
        [1.0, 0.0, 0.0],
    )
    .unwrap();
    host.start_offline(outside, &query).unwrap();
    assert_eq!(host.status().paths.known, 0);
    assert_eq!(host.status().paths.muted, 1);
    assert!(matches!(
        host.status().paths.first_unavailable,
        Some(CmAcousticUnavailable::Pending(_))
    ));
    let mut block = [0.0; 1600];
    for _ in 0..600 {
        host.render_manual(&mut block).unwrap();
        assert!(block.iter().all(|sample| *sample == 0.0));
        if !host.poll_offline(outside, &query).unwrap().active {
            break;
        }
    }
    assert_eq!(
        host.status().completion.unwrap().reason,
        CompletionReason::Finished
    );
    assert_eq!(host.report().unavailable_queries, 1);
    assert_eq!(host.report().reserved_events, 0);
}

#[test]
fn initially_unknown_components_restore_their_current_source_cursor_then_mute() {
    let mut world = world();
    world
        .fill_region(
            world.snapshot().revision(),
            RegionKey::new([0; 3]).unwrap(),
            4,
        )
        .unwrap();
    let snapshot = world.snapshot();
    let mut table = CmAcousticTable::new(snapshot.registry());
    let unknown = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut known_table = CmAcousticTable::new(snapshot.registry());
    known_table.set_material(4, [1.0; 3]).unwrap();
    let known = CmAcousticQuery::new(2, &snapshot, &known_table).unwrap();
    let mut resumed = host_with_onset(10);
    let mut reference = host_with_onset(10);
    resumed.start_offline(listener(), &unknown).unwrap();
    reference.start_offline(listener(), &known).unwrap();
    assert_eq!(
        resumed
            .control
            .motion_description(1)
            .unwrap()
            .emission_count(),
        1
    );
    let schedule = resumed.schedule();
    let mut actual = [0.0; 1600];
    let mut expected = [0.0; 1600];
    let mut reference_audible = false;
    for _ in 0..45 {
        resumed.render_manual(&mut actual).unwrap();
        reference.render_manual(&mut expected).unwrap();
        assert!(actual.iter().all(|sample| *sample == 0.0));
        reference_audible |= expected.iter().any(|sample| *sample != 0.0);
    }
    assert!(reference_audible);
    table.set_material(4, [1.0; 3]).unwrap();
    let restored = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let status = settled_service_without_alloc(&mut resumed, listener(), &restored);
    assert_eq!(status.paths.known, 1);
    assert_eq!(status.paths.muted, 0);
    for _ in 0..4 {
        resumed.render_manual(&mut actual).unwrap();
        reference.render_manual(&mut expected).unwrap();
    }
    // After the 50 ms ramp, exact samples agree with the continuously running
    // source at this cursor. Restoring geometry has not replayed its onset.
    assert!(actual.iter().any(|sample| *sample != 0.0));
    assert_eq!(actual, expected);
    assert_eq!(resumed.schedule(), schedule);
    assert_eq!(resumed.report().starts, 1);

    let unbound_table = CmAcousticTable::new(snapshot.registry());
    let unbound = CmAcousticQuery::new(3, &snapshot, &unbound_table).unwrap();
    let status = settled_service_without_alloc(&mut resumed, listener(), &unbound);
    assert_eq!(status.paths.muted, 1);
    for _ in 0..4 {
        resumed.render_manual(&mut actual).unwrap();
    }
    assert!(actual.iter().all(|sample| *sample == 0.0));
    assert_eq!(resumed.schedule(), schedule);
    assert_eq!(resumed.report().starts, 1);
}

#[test]
fn supported_and_unsupported_rate_changes_pause_both_media_without_replay() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    for rate in [44_100, 32_000] {
        let mut host = host();
        let StartOutcome::Started(schedule) = host.start_offline(listener(), &query).unwrap()
        else {
            panic!("initial rate is supported");
        };
        host.render_manual(&mut [0.0; 512]).unwrap();
        let Backend::Manual(backend) = &mut host.backend else {
            panic!("manual host uses capture output");
        };
        backend.change_sample_rate(rate).unwrap();
        let mut block = [0.0; 512];
        host.render_manual(&mut block).unwrap();
        assert!(block.iter().all(|sample| *sample == 0.0));
        let status = host.poll_offline(listener(), &query).unwrap();
        assert_eq!(status.readiness, Readiness::RestartRequired);
        assert_eq!(
            status.clock.sample_rate_hz,
            (rate == 44_100).then_some(rate)
        );
        assert_ne!(status.clock.rate_revision, schedule.rate_revision);
        assert_eq!(status.schedule, Some(schedule));
        assert_eq!(
            status.completion.unwrap().reason,
            CompletionReason::EpochChanged
        );
        assert!(!status.active);
        assert_eq!(
            host.start_offline(listener(), &query).unwrap(),
            StartOutcome::RestartRequired
        );
        assert_eq!(host.budget().reserved_events, 0);
        assert_eq!(host.report().starts, 1);
    }
}

#[test]
fn accepted_listener_uses_exact_negative_q12_ticks_at_a_far_anchor() {
    let anchor = [12_345_678_900, -1_234_567_800, 10];
    let sample = ListenerSample::from_q12(anchor, [-1, -4097, 8193], [2.0, 0.0, 0.0]).unwrap();
    assert_eq!(
        sample.position.cell().cm(),
        [anchor[0] - 1, anchor[1] - 2, anchor[2] + 2]
    );
    assert_eq!(sample.position.fraction_q12(), [4095, 4095, 1]);
    let pose = sample.pose(anchor).unwrap();
    assert_eq!(
        pose.position_m,
        [-1.0 / 409_600.0, -4097.0 / 409_600.0, 8193.0 / 409_600.0]
    );
    assert_eq!(pose.right, [1.0, 0.0, 0.0]);
    assert!(matches!(
        ListenerSample::from_q12(anchor, [0; 3], [0.0; 3]),
        Err(AudioHostError::Listener)
    ));
    assert!(matches!(
        ListenerSample::from_q12([i64::MAX; 3], [0; 3], [1.0, 0.0, 0.0]),
        Err(AudioHostError::Acoustic(CmAcousticError::Coordinate))
    ));
}
