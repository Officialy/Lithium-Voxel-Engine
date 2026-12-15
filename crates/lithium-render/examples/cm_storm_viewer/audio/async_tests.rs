use super::tests::{host, listener, world};
use super::*;
use lithium_audio::cm_acoustics::{CmAcousticTable, CmAcousticUnavailable};
use lithium_core::centimetres::RegionKey;

fn service(
    host: &mut AudioHost,
    listener: ListenerSample,
    query: &CmAcousticQuery<'_>,
) -> HostStatus {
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
fn initial_result_waits_for_an_explicit_start_with_a_fresh_common_origin() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host();
    // Hold the explicit intent before publication so worker scheduling cannot
    // make this test depend on which thread wins its first wakeup.
    host.preparing = true;
    host.admit_target(listener(), &query).unwrap();
    assert!(host.status().paths.pending);
    assert!(host.is_busy());
    assert_eq!(host.budget().reserved_events, 0);
    let mut output = [0.0; 16_000];
    host.render_manual(&mut output).unwrap();
    assert!(output.iter().all(|sample| *sample == 0.0));
    host.worker.wait_ready_offline();
    let ready = service(&mut host, listener(), &query);
    assert!(ready.preparing);
    assert!(!ready.active);
    assert!(!ready.paths.pending);
    assert_eq!(ready.paths.known, 1);
    assert_eq!(host.budget().reserved_events, 0);
    let StartOutcome::Started(schedule) = host.start(listener(), &query).unwrap() else {
        panic!("completed initial paths must allow explicit publication");
    };
    // The existing epoch rounds the fractional-microsecond cursor upward before
    // frame conversion, so this nonintegral boundary carries one extra frame.
    assert_eq!(schedule.start_simulation_us, 666_667);
    assert_eq!(schedule.start_device_frame, 32_001);
    assert!(!host.status().preparing);
    assert_eq!(host.report().starts, 1);
}

#[test]
fn stale_pose_result_is_rejected_before_latest_motion_without_poll_allocation() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host();
    host.start_offline(listener(), &query).unwrap();
    let old = ListenerSample {
        right: [0.0, 0.0, 1.0],
        ..listener()
    };
    host.admit_target(old, &query).unwrap();
    host.worker.wait_ready_offline();
    let current = ListenerSample {
        right: [-1.0, 0.0, 0.0],
        ..listener()
    };
    host.admit_target(current, &query).unwrap();
    let generation = host.desired.unwrap().generation;
    let status = service(&mut host, current, &query);
    assert!(status.paths.pending);
    assert_eq!(host.report().acoustic_stale_results, 1);
    assert_eq!(host.report().motion_updates, 0);
    host.poll_offline(current, &query).unwrap();
    assert_eq!(host.report().motion_updates, 1);
    assert_eq!(host.status().paths.generation, generation);
    assert!(!host.status().paths.pending);
    assert_eq!(host.desired.unwrap().pose_generation, 3);
    assert_eq!(host.report().cache_hits, 2);
}

#[test]
fn snapshot_then_profile_changes_discard_old_work_and_publish_only_current_semantics() {
    let mut world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host();
    host.start_offline(listener(), &query).unwrap();
    host.admit_target(listener(), &query).unwrap();
    host.worker.wait_ready_offline();
    world
        .fill_region(snapshot.revision(), RegionKey::new([0; 3]).unwrap(), 4)
        .unwrap();
    let changed = world.snapshot();
    let unknown = CmAcousticQuery::new(1, &changed, &table).unwrap();
    let status = service(&mut host, listener(), &unknown);
    assert!(status.paths.pending);
    assert_eq!(status.paths.known, 0);
    assert_eq!(status.paths.muted, 1);
    assert_eq!(host.report().acoustic_stale_results, 1);
    host.poll_offline(listener(), &unknown).unwrap();
    assert_eq!(
        host.status().paths.first_unavailable,
        Some(CmAcousticUnavailable::UnmappedMaterial(4))
    );
    let mut profile = table.clone();
    profile.set_material(4, [0.5, 0.2, 0.05]).unwrap();
    let known = CmAcousticQuery::new(1, &changed, &profile).unwrap();
    service(&mut host, listener(), &known);
    host.poll_offline(listener(), &known).unwrap();
    assert_eq!(host.desired.unwrap().identity, known.identity());
    assert_eq!(host.status().paths.known, 1);
    assert_eq!(host.status().paths.muted, 0);
    assert!(host.transfers[0].pressure_gain > 0.0 && host.transfers[0].pressure_gain < 1.0);
}

#[test]
fn changed_scene_identity_invalidates_equal_snapshot_and_profile_revisions() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let first = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let second = CmAcousticQuery::new(2, &snapshot, &table).unwrap();
    let mut host = host();
    host.start_offline(listener(), &first).unwrap();
    host.admit_target(listener(), &first).unwrap();
    host.worker.wait_ready_offline();
    service(&mut host, listener(), &second);
    assert_eq!(host.report().acoustic_stale_results, 1);
    host.poll_offline(listener(), &second).unwrap();
    assert_eq!(host.desired.unwrap().identity.scene_id, 2);
    assert_eq!(host.report().cache_hits, 1);
    assert_eq!(host.report().cache_misses, 2);
}

#[test]
fn motion_backpressure_cannot_publish_a_superseded_pose() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host();
    host.start_offline(listener(), &query).unwrap();
    let original = host.desired.unwrap();
    host.queue_motion(original, host.paths).unwrap();
    let update = host.pending.take().unwrap().update;
    // The unpublished voice command plus these seven targets fill its fixed ring.
    for _ in 0..7 {
        host.control
            .update_motion(original.event_id, update)
            .unwrap();
    }
    let old = ListenerSample {
        right: [0.0, 0.0, 1.0],
        ..listener()
    };
    host.admit_target(old, &query).unwrap();
    host.worker.wait_ready_offline();
    service(&mut host, old, &query);
    assert!(host.pending.is_some());
    assert!(host.report().backpressure_retries > 0);
    let current = ListenerSample {
        right: [-1.0, 0.0, 0.0],
        ..listener()
    };
    host.admit_target(current, &query).unwrap();
    assert!(host.pending.is_none());
    host.render_manual(&mut [0.0; 512]).unwrap();
    host.poll_offline(current, &query).unwrap();
    assert_eq!(host.report().motion_updates, 1);
    assert_eq!(host.paths.generation, host.desired.unwrap().generation);
    assert_eq!(host.desired.unwrap().listener, current);
    assert!(host.pending.is_none());
}

#[test]
fn rate_change_retires_preparation_without_publishing_an_event() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host();
    host.preparing = true;
    host.admit_target(listener(), &query).unwrap();
    host.worker.wait_ready_offline();
    let Backend::Manual(backend) = &mut host.backend else {
        panic!("capture backend");
    };
    backend.change_sample_rate(44_100).unwrap();
    host.render_manual(&mut [0.0; 512]).unwrap();
    let status = service(&mut host, listener(), &query);
    assert_eq!(status.readiness, Readiness::RestartRequired);
    assert!(!status.preparing);
    assert!(!status.active);
    assert_eq!(host.report().starts, 0);
    assert_eq!(host.report().reserved_events, 0);
    assert_eq!(host.report().acoustic_stale_results, 1);
    assert_eq!(
        host.start(listener(), &query).unwrap(),
        StartOutcome::RestartRequired
    );
}

#[test]
fn completed_voice_rejects_late_work_before_replay_reserves_a_new_event() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut host = host();
    host.start_offline(listener(), &query).unwrap();
    let first = host.schedule().unwrap();
    host.admit_target(listener(), &query).unwrap();
    let old_generation = host.desired.unwrap().generation;
    host.worker.wait_ready_offline();
    // Let the voice finish while its old material result remains uncollected.
    let mut pcm = [0.0; 4096];
    for _ in 0..300 {
        host.render_manual(&mut pcm).unwrap();
    }
    let retired = host.poll(listener(), &query).unwrap();
    assert!(!retired.active);
    assert!(retired.completion.is_some());
    assert_eq!(host.report().acoustic_stale_results, 1);
    assert_eq!(host.report().reserved_events, 0);
    assert_eq!(
        host.report().voice_bytes,
        host.report().voice_baseline_bytes
    );
    assert!(!host.is_busy());
    let StartOutcome::Started(second) = host.start_offline(listener(), &query).unwrap() else {
        panic!("a retired voice allows the explicit replay");
    };
    assert_eq!(second.id, first.id + 1);
    assert_eq!(host.desired.unwrap().event_id, second.id);
    assert!(host.desired.unwrap().generation > old_generation);
    assert!(second.start_device_frame >= host.clock().next_device_frame + 24_000);
}
