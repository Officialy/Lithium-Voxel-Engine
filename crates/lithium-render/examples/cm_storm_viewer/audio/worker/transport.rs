//! Off-frame pool wakeups and the explicitly blocking capture/shutdown path.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use lithium_core::work::Lane;

use super::{Completion, Mailbox, QueryState, Request, TraceReport, WorkerError};

pub(super) fn spawn(
    mailbox: Arc<Mailbox>,
    lane: Arc<Lane<Request>>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("storm-acoustic-dispatch".into())
        .stack_size(512 << 10)
        .spawn(move || {
            loop {
                let request = {
                    let mut ingress = mailbox.ingress.lock().unwrap_or_else(|e| e.into_inner());
                    while !ingress.closed && ingress.request.is_none() {
                        ingress = mailbox
                            .wake
                            .wait(ingress)
                            .unwrap_or_else(|e| e.into_inner());
                    }
                    if ingress.closed {
                        return;
                    }
                    ingress.request.take()
                };
                if let Some(request) = request
                    && let Err(request) = lane.submit(request)
                {
                    publish(
                        &mailbox,
                        Completion {
                            request,
                            result: Err(WorkerError::Rejected),
                            report: TraceReport::default(),
                        },
                    );
                }
            }
        })
}

pub(super) fn execute(mailbox: &Mailbox, state: &mut QueryState, request: Request) {
    state.last_report = TraceReport::default();
    let result = catch_unwind(AssertUnwindSafe(|| state.trace(&request)))
        .unwrap_or(Err(WorkerError::Panicked));
    publish(
        mailbox,
        Completion {
            request,
            result,
            report: state.last_report,
        },
    );
}

fn publish(mailbox: &Mailbox, completion: Completion) {
    let mut slot = mailbox.result.lock().unwrap_or_else(|e| e.into_inner());
    // One admitted request remains in flight until the control side takes this
    // slot. No second result can replace an owner or release it on the worker.
    debug_assert!(slot.is_none());
    *slot = Some(completion);
    mailbox.finished.notify_one();
}

/// Offline only: callers may execute bounded geometry themselves or wait for it.
pub(super) fn wait_ready_offline(mailbox: &Mailbox, lane: &Lane<Request>) {
    loop {
        if mailbox
            .result
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
        {
            return;
        }
        // `run_here` deliberately bypasses a lane's runner limit. Do not start
        // a replacement until the previous handler returned its persistent cache.
        // With one outstanding job, a pool/caller race can only steal that same
        // queued job; it cannot create a second live query state.
        if lane.running() == 0 && lane.run_here() {
            continue;
        }
        // The dispatcher may not have submitted yet. A short timed wait lets the
        // caller help queued work even when every Background worker is occupied.
        let slot = mailbox.result.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return;
        }
        drop(
            mailbox
                .finished
                .wait_timeout(slot, Duration::from_millis(1))
                .unwrap_or_else(|e| e.into_inner()),
        );
    }
}
