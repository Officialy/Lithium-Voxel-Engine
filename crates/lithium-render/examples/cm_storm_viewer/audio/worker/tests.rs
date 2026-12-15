use super::*;
use lithium_audio::cm_acoustics::{CmAcousticTable, CmAcousticUnavailable};
use lithium_core::{
    centimetres::RegionKey,
    cm_store::RegistryKey,
    cm_tree::{TreeLimits, TreeWorld},
};

fn world() -> TreeWorld {
    let mut world = TreeWorld::new(
        RegistryKey([0x81; 32]),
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

fn listener() -> ListenerSample {
    ListenerSample::from_q12([0; 3], [4096; 3], [1.0, 0.0, 0.0]).unwrap()
}

fn sources() -> [Option<CmAcousticPoint>; MAX_COMPONENTS] {
    let mut sources = [None; MAX_COMPONENTS];
    sources[0] = Some(CmAcousticPoint::from_local_metres([0; 3], [1.0; 3]).unwrap());
    sources
}

fn target(query: &CmAcousticQuery<'_>, generation: u64) -> Target {
    Target {
        generation,
        pose_generation: generation,
        event_id: 1,
        listener: listener(),
        identity: query.identity(),
    }
}

#[test]
fn contested_mailboxes_return_without_allocating_and_coalesce_to_latest_target() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut worker = AcousticWorker::new(sources(), 1).unwrap();
    let mailbox = Arc::clone(&worker.mailbox);
    let ingress = mailbox.ingress.lock().unwrap();
    let result = mailbox.result.lock().unwrap();
    let exercise = || {
        for generation in 1..=5 {
            worker.request(target(&query, generation), &query);
            assert!(worker.poll().is_none());
        }
    };
    #[cfg(debug_assertions)]
    assert_no_alloc::assert_no_alloc(exercise);
    #[cfg(not(debug_assertions))]
    {
        let mut exercise = exercise;
        exercise();
    }
    assert_eq!(worker.report().submitted, 0);
    assert_eq!(worker.report().coalesced, 4);
    assert_eq!(worker.pending.as_ref().unwrap().target.generation, 5);
    drop(result);
    drop(ingress);
    worker.wait_ready_offline();
    while !worker.in_flight {
        worker.wait_ready_offline();
    }
    let completed = worker.poll().unwrap();
    assert_eq!(completed.target().generation, 5);
    assert_eq!(completed.result.unwrap().paths.known, 1);
    assert_eq!(worker.report().submitted, 1);
    assert_eq!(worker.report().completed, 1);
    assert!(!worker.is_pending());
}

#[test]
fn in_flight_owner_is_retained_and_only_one_replacement_is_submitted() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut worker = AcousticWorker::new(sources(), 1).unwrap();
    worker.request(target(&query, 1), &query);
    while !worker.in_flight {
        worker.wait_ready_offline();
    }
    worker.wait_ready_offline();
    for generation in 2..=12 {
        worker.request(target(&query, generation), &query);
    }
    assert_eq!(worker.report().submitted, 1);
    assert_eq!(worker.report().coalesced, 10);
    assert_eq!(worker.pending.as_ref().unwrap().target.generation, 12);
    drop(snapshot);
    drop(world);
    let first = worker.poll().unwrap();
    assert_eq!(first.target().generation, 1);
    assert_eq!(first.result.unwrap().paths.known, 1);
    worker.wait_ready_offline();
    let last = worker.poll().unwrap();
    assert_eq!(last.target().generation, 12);
    assert_eq!(last.result.unwrap().paths.known, 1);
    assert_eq!(last.report.cache_hits, 1);
    assert_eq!(worker.report().completed, 2);
    assert!(!worker.is_pending());
}

#[test]
fn exhausted_queries_are_explicitly_muted_with_exact_budget_accounting() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut worker = AcousticWorker::with_probe_limit(sources(), 1, 0).unwrap();
    worker.request(target(&query, 1), &query);
    while !worker.in_flight {
        worker.wait_ready_offline();
    }
    worker.wait_ready_offline();
    let result = worker.poll().unwrap();
    let targets = result.result.unwrap();
    assert_eq!(targets.paths.known, 0);
    assert_eq!(targets.paths.muted, 1);
    assert_eq!(
        targets.paths.first_unavailable,
        Some(CmAcousticUnavailable::BudgetExceeded)
    );
    assert_eq!(targets.transfers[0], MUTED);
    assert_eq!(result.report.path_queries, 1);
    assert_eq!(result.report.tree_probes, 0);
    assert_eq!(result.report.unavailable_queries, 1);
}

#[test]
fn shutdown_reclaims_results_and_cancels_the_coalesced_owner_on_control() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut worker = AcousticWorker::new(sources(), 1).unwrap();
    let mailbox = Arc::clone(&worker.mailbox);
    worker.request(target(&query, 1), &query);
    while !worker.in_flight {
        worker.wait_ready_offline();
    }
    worker.wait_ready_offline();
    worker.request(target(&query, 2), &query);
    assert_eq!(worker.report().submitted, 1);
    drop(worker);
    assert!(mailbox.result.lock().unwrap().is_none());
    let ingress = mailbox.ingress.lock().unwrap();
    assert!(ingress.closed);
    assert!(ingress.request.is_none());
}

#[test]
fn fixed_payload_and_offline_assistance_preserve_one_cache_across_fast_requests() {
    let world = world();
    let snapshot = world.snapshot();
    let table = CmAcousticTable::new(snapshot.registry());
    let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
    let mut worker = AcousticWorker::new(sources(), 1).unwrap();
    assert!(worker.payload_bytes() <= (64 << 10));
    eprintln!(
        "Acoustic payload: {} bytes; cache: {} bytes",
        worker.payload_bytes(),
        worker.cache_bytes()
    );
    for generation in 1..=32 {
        worker.request(target(&query, generation), &query);
        let completed = loop {
            worker.wait_ready_offline();
            if let Some(completed) = worker.poll() {
                break completed;
            }
        };
        assert_eq!(completed.target().generation, generation);
        assert_eq!(completed.report.cache_hits, generation - 1);
        assert_eq!(completed.report.cache_misses, 1);
        assert_eq!(
            completed.report.tree_probes,
            if generation == 1 { 1 } else { 0 }
        );
    }
    assert_eq!(worker.report().submitted, 32);
    assert_eq!(worker.report().completed, 32);
    assert!(!worker.is_pending());
}
