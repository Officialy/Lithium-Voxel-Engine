//! Deterministic bounded storm-event timing, independent of wall clocks or worlds.

mod snapshot;
#[cfg(test)]
mod tests;

/// Hard maximum events returned by one schedule poll.
pub const MAX_DUE_EVENTS: usize = 1024;

/// Stable event identity; a host assigns a persistent storm lineage.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct EventKey {
    /// Host-owned storm identity, preserved across save/load.
    pub lineage: u64,
    /// Monotonically increasing event serial within that lineage, starting at zero.
    pub serial: u64,
}

/// Explicit integer-time controls for a deterministic event stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScheduleConfig {
    /// Persistent host-owned storm identity.
    pub lineage: u64,
    /// Seed for independent interval and strike streams.
    pub seed: u64,
    /// Simulation time of the first event, in microseconds.
    pub first_time_us: u64,
    /// Nominal positive interval between events, in microseconds.
    pub interval_us: u64,
    /// Integer interval variation in ±jitter_us; must be less than interval_us.
    pub jitter_us: u64,
    /// Maximum due events returned in one poll, in 1..=1024.
    pub max_due_per_poll: usize,
}

/// One due event, with timing and seed independent of poll partitioning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScheduledEvent {
    /// Persistent storm lineage and event serial.
    pub key: EventKey,
    /// Original scheduled simulation time, including while catching up a backlog.
    pub time_us: u64,
    /// Deterministically derived preparation seed, independent of interval jitter.
    pub source_seed: u64,
}

/// Borrowed bounded batch plus the explicit remaining-backlog state.
#[derive(Debug)]
pub struct SchedulePoll<'a> {
    /// Earliest due events, in serial and simulation-time order.
    pub events: &'a [ScheduledEvent],
    /// More events are already due; another poll may use the same clock value.
    pub backlog: bool,
    /// Time of the next unconsumed event, which can still be in the past.
    pub next_time_us: u64,
}

/// Invalid controls, backwards clocks or unrepresentable continuation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ScheduleError {
    /// Invalid interval, jitter, batch bound or restored state.
    #[error("invalid storm schedule configuration or snapshot")]
    InvalidConfiguration,
    /// The caller supplied a simulation time before its previous successful poll.
    #[error("storm simulation time moved backwards")]
    BackwardsTime,
    /// The next event serial or simulation time cannot be represented.
    #[error("storm schedule time or serial overflow")]
    Overflow,
    /// Bounded due-batch reservation failed.
    #[error("unable to reserve storm schedule batch")]
    Allocation,
    /// Snapshot header, reserved fields or exact length is invalid.
    #[error("invalid storm schedule snapshot encoding")]
    InvalidEncoding,
    /// The encoded schedule model/version is not supported.
    #[error("unsupported storm schedule snapshot version {0}")]
    UnsupportedVersion(u16),
}

/// Copyable continuation state; use its checked versioned encoding for storage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScheduleSnapshot {
    config: ScheduleConfig,
    next_serial: u64,
    next_time_us: u64,
    last_poll_us: Option<u64>,
}

/// One bounded deterministic stream with FIFO catch-up and no silent skips.
///
/// Time is supplied by the host. Polling late retains every overdue event in the
/// implicit serial stream and emits at most one configured batch. No backlog
/// queue grows. Overflow refuses the complete batch before advancing state.
pub struct StormSchedule {
    state: ScheduleSnapshot,
    due: Vec<ScheduledEvent>,
}

impl StormSchedule {
    /// Reserve one bounded due batch and start the serial stream at zero.
    pub fn new(config: ScheduleConfig) -> Result<Self, ScheduleError> {
        Self::restore(ScheduleSnapshot {
            config,
            next_serial: 0,
            next_time_us: config.first_time_us,
            last_poll_us: None,
        })
    }

    /// Restore continuation without replaying old intervals or generating events.
    pub fn restore(state: ScheduleSnapshot) -> Result<Self, ScheduleError> {
        state.validate()?;
        let mut due = Vec::new();
        due.try_reserve_exact(state.config.max_due_per_poll)
            .map_err(|_| ScheduleError::Allocation)?;
        Ok(Self { state, due })
    }

    /// Snapshot the complete deterministic continuation, including backlog state.
    pub fn snapshot(&self) -> ScheduleSnapshot {
        self.state
    }

    /// Emit the next bounded due batch, retaining original times during catch-up.
    ///
    /// Equal repeated times are allowed. A backwards clock or arithmetic overflow
    /// leaves continuation state unchanged; no partial batch is published.
    pub fn poll(&mut self, now_us: u64) -> Result<SchedulePoll<'_>, ScheduleError> {
        if self.state.last_poll_us.is_some_and(|last| now_us < last) {
            return Err(ScheduleError::BackwardsTime);
        }
        let mut next = self.state;
        self.due.clear();
        while next.next_time_us <= now_us && self.due.len() < next.config.max_due_per_poll {
            let event = ScheduledEvent {
                key: EventKey {
                    lineage: next.config.lineage,
                    serial: next.next_serial,
                },
                time_us: next.next_time_us,
                source_seed: stream_value(next.config, next.next_serial, 0xa13f_7328_25ba_9c17),
            };
            let serial = next.next_serial.checked_add(1);
            let time = next
                .next_time_us
                .checked_add(interval(next.config, next.next_serial));
            let (Some(serial), Some(time)) = (serial, time) else {
                self.due.clear();
                return Err(ScheduleError::Overflow);
            };
            next.next_serial = serial;
            next.next_time_us = time;
            self.due.push(event);
        }
        next.last_poll_us = Some(now_us);
        self.state = next;
        Ok(SchedulePoll {
            events: &self.due,
            backlog: self.state.next_time_us <= now_us,
            next_time_us: self.state.next_time_us,
        })
    }
}

fn interval(config: ScheduleConfig, serial: u64) -> u64 {
    let width = 2 * config.jitter_us + 1;
    config.interval_us - config.jitter_us
        + stream_value(config, serial, 0x69df_c85b_742d_0e31) % width
}

fn stream_value(config: ScheduleConfig, serial: u64, domain: u64) -> u64 {
    mix(config.seed ^ mix(config.lineage) ^ mix(serial) ^ domain)
}

fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}
