//! Bounded immutable acoustic requests served by the shared Background pool.

use std::sync::{Arc, Condvar, Mutex, TryLockError};
use std::thread::JoinHandle;

use lithium_atmosphere::lightning::thunder::motion::PathTransfer;
use lithium_audio::cm_acoustics::{
    CmAcousticBudget, CmAcousticCache, CmAcousticCacheLimits, CmAcousticError, CmAcousticIdentity,
    CmAcousticPoint, CmAcousticQuery, CmAcousticScene,
};
use lithium_core::work::{self, Lane, Priority};

use super::{ListenerSample, MAX_COMPONENTS, MUTED, PathStatus, Result};

#[path = "worker/transport.rs"]
mod transport;

/// Every admitted target names the event, exact pose and full immutable scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Target {
    pub generation: u64,
    pub pose_generation: u64,
    pub event_id: u64,
    pub listener: ListenerSample,
    pub identity: CmAcousticIdentity,
}

struct Request {
    target: Target,
    // This owner returns with the result and is released by the control thread.
    scene: CmAcousticScene,
}

#[derive(Clone, Copy)]
pub(super) struct Targets {
    pub transfers: [PathTransfer; MAX_COMPONENTS],
    pub paths: PathStatus,
}

#[derive(Clone, Copy, Debug, thiserror::Error)]
pub(crate) enum WorkerError {
    #[error(transparent)]
    Query(#[from] CmAcousticError),
    #[error("the bounded acoustic worker panicked")]
    Panicked,
    #[error("the acoustic work lane rejected its single admitted request")]
    Rejected,
}

#[derive(Clone, Copy, Default)]
pub(super) struct TraceReport {
    pub path_queries: u64,
    pub tree_probes: u64,
    pub unavailable_queries: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
}

pub(super) struct Completion {
    request: Request,
    pub result: std::result::Result<Targets, WorkerError>,
    pub report: TraceReport,
}

impl Completion {
    pub fn target(&self) -> Target {
        self.request.target
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct WorkerReport {
    pub requested: u64,
    pub submitted: u64,
    pub completed: u64,
    pub coalesced: u64,
    pub poll_contention: u64,
}

struct Ingress {
    request: Option<Request>,
    closed: bool,
}

struct Mailbox {
    ingress: Mutex<Ingress>,
    wake: Condvar,
    result: Mutex<Option<Completion>>,
    finished: Condvar,
}

struct QueryState {
    cache: CmAcousticCache,
    sources: [Option<CmAcousticPoint>; MAX_COMPONENTS],
    count: usize,
    per_path_probes: usize,
    last_report: TraceReport,
}

impl QueryState {
    fn trace(&mut self, request: &Request) -> std::result::Result<Targets, WorkerError> {
        let query = request.scene.query();
        self.cache.retain_identity(query.identity());
        let mut budget = CmAcousticBudget::new(
            self.count,
            MAX_COMPONENTS * self.per_path_probes,
            self.per_path_probes,
        )?;
        let mut targets = Targets {
            transfers: [MUTED; MAX_COMPONENTS],
            paths: PathStatus {
                generation: request.target.generation,
                ..PathStatus::default()
            },
        };
        for index in 0..self.count {
            let source = self.sources[index]
                .expect("every admitted emission has a prepared Q12 source point");
            match self.cache.trace(
                &query,
                request.target.listener.position,
                source,
                &mut budget,
            ) {
                Ok(path) => {
                    targets.transfers[index] = path.path.transfer;
                    targets.paths.known += 1;
                }
                Err(reason) => {
                    targets.paths.muted += 1;
                    targets.paths.first_unavailable.get_or_insert(reason);
                }
            }
        }
        self.last_report = TraceReport {
            path_queries: budget.paths_used() as u64,
            tree_probes: budget.probes_charged() as u64,
            unavailable_queries: targets.paths.muted as u64,
            cache_hits: self.cache.hits(),
            cache_misses: self.cache.misses(),
        };
        Ok(targets)
    }
}

/// One active/queued request plus one replaceable control-side request.
///
/// A sleeping dispatcher performs only pool submission. Rayon may allocate a
/// scheduler token when its tier wakes, so that operation is kept off the frame
/// thread. Geometry and cache work run on the shared Background lane. The frame
/// thread only copies fixed data, increments snapshot owners and try-locks slots.
pub(super) struct AcousticWorker {
    lane: Arc<Lane<Request>>,
    mailbox: Arc<Mailbox>,
    dispatcher: Option<JoinHandle<()>>,
    pending: Option<Request>,
    in_flight: bool,
    report: WorkerReport,
    cache_bytes: usize,
}

impl AcousticWorker {
    pub fn new(sources: [Option<CmAcousticPoint>; MAX_COMPONENTS], count: usize) -> Result<Self> {
        Self::with_probe_limit(sources, count, 4096)
    }

    fn with_probe_limit(
        sources: [Option<CmAcousticPoint>; MAX_COMPONENTS],
        count: usize,
        per_path_probes: usize,
    ) -> Result<Self> {
        CmAcousticBudget::new(count, MAX_COMPONENTS * per_path_probes, per_path_probes)?;
        let cache = CmAcousticCache::new(CmAcousticCacheLimits::default())?;
        let cache_bytes = cache.allocated_bytes();
        let mailbox = Arc::new(Mailbox {
            ingress: Mutex::new(Ingress {
                request: None,
                closed: false,
            }),
            wake: Condvar::new(),
            result: Mutex::new(None),
            finished: Condvar::new(),
        });
        let sink = Arc::clone(&mailbox);
        let lane = Arc::new(work::engine().lane(
            Priority::Background,
            1,
            1,
            move || {
                QueryState {
                    cache: CmAcousticCache::new(CmAcousticCacheLimits::default())
                        .expect("the fixed acoustic cache limit was validated at construction"),
                    sources,
                    count,
                    per_path_probes,
                    last_report: TraceReport::default(),
                }
            },
            move |state, request| transport::execute(&sink, state, request),
        ));
        let dispatcher = transport::spawn(Arc::clone(&mailbox), Arc::clone(&lane))?;
        Ok(Self {
            lane,
            mailbox,
            dispatcher: Some(dispatcher),
            pending: None,
            in_flight: false,
            report: WorkerReport::default(),
            cache_bytes,
        })
    }

    /// Replace only the unsubmitted target; active work always returns its owner.
    pub fn request(&mut self, target: Target, query: &CmAcousticQuery<'_>) {
        debug_assert_eq!(target.identity, query.identity());
        self.report.requested = self.report.requested.saturating_add(1);
        if self
            .pending
            .replace(Request {
                target,
                scene: query.retain(),
            })
            .is_some()
        {
            self.report.coalesced = self.report.coalesced.saturating_add(1);
        }
        self.pump();
    }

    /// Reclaim a completed immutable scene on this thread; never wait for work.
    pub fn poll(&mut self) -> Option<Completion> {
        let completed = match self.mailbox.result.try_lock() {
            Ok(mut slot) => slot.take(),
            Err(TryLockError::Poisoned(error)) => error.into_inner().take(),
            Err(TryLockError::WouldBlock) => {
                self.report.poll_contention = self.report.poll_contention.saturating_add(1);
                None
            }
        };
        if completed.is_some() {
            self.in_flight = false;
            self.report.completed = self.report.completed.saturating_add(1);
        }
        self.pump();
        completed
    }

    fn pump(&mut self) {
        if self.in_flight || self.pending.is_none() {
            return;
        }
        let mut ingress = match self.mailbox.ingress.try_lock() {
            Ok(ingress) => ingress,
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
            Err(TryLockError::WouldBlock) => {
                self.report.poll_contention = self.report.poll_contention.saturating_add(1);
                return;
            }
        };
        if ingress.closed || ingress.request.is_some() {
            return;
        }
        ingress.request = self.pending.take();
        self.in_flight = true;
        self.report.submitted = self.report.submitted.saturating_add(1);
        self.mailbox.wake.notify_one();
    }

    /// Drop a superseded unsubmitted owner here; queued work is retired by poll.
    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }

    pub fn is_pending(&self) -> bool {
        self.in_flight || self.pending.is_some()
    }

    /// Only capture/test/shutdown paths may wait or help the lane on this thread.
    pub fn wait_ready_offline(&mut self) {
        self.pump();
        if self.in_flight {
            transport::wait_ready_offline(&self.mailbox, &self.lane);
        }
    }

    pub fn report(&self) -> WorkerReport {
        self.report
    }

    pub fn cache_bytes(&self) -> usize {
        self.cache_bytes
    }

    /// Fixed acoustic payload slots, excluding shared geometry and runtime metadata.
    pub fn payload_bytes(&self) -> usize {
        size_of::<Self>()
            + size_of::<Mailbox>()
            + size_of::<Request>()
            + size_of::<QueryState>()
            + size_of::<[Option<CmAcousticPoint>; MAX_COMPONENTS]>()
    }
}

impl Drop for AcousticWorker {
    fn drop(&mut self) {
        self.cancel_pending();
        // Shutdown is outside the live service path. Reclaim the retained scene
        // before stopping the dispatcher; neither callback nor worker destroys it.
        self.wait_ready_offline();
        drop(self.poll());
        {
            let mut ingress = self
                .mailbox
                .ingress
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            ingress.closed = true;
            self.mailbox.wake.notify_one();
        }
        if let Some(dispatcher) = self.dispatcher.take() {
            let _ = dispatcher.join();
        }
    }
}

#[cfg(test)]
#[path = "worker/tests.rs"]
mod tests;
