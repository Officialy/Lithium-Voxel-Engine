use std::mem::size_of;

use thiserror::Error;

use super::super::prepared::PreparedThunderEvent;
use super::DeviceClockEpoch;

const HARD_EVENTS: usize = 128;
const HARD_BYTES: usize = 512 * 1024 * 1024;
const HARD_BLOCK_FRAMES: usize = 65_536;

/// Bounds shared by pending, active and completed-but-unreclaimed events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackLimits {
    /// Maximum retained event slots, in `1..=128`.
    pub max_events: usize,
    /// Timeline owner, slot capacity and event heap capacities; at most 512 MiB.
    ///
    /// Source banks are independently owned and excluded. The caller must bound
    /// their lifetime/storage and any events prepared before admission separately.
    pub max_bytes: usize,
    /// Maximum caller-buffer frames per render call, in `1..=65_536`.
    pub max_block_frames: usize,
}

impl Default for PlaybackLimits {
    fn default() -> Self {
        Self {
            max_events: 16,
            max_bytes: 64 * 1024 * 1024,
            max_block_frames: 2_048,
        }
    }
}

/// Scheduling, clock or bounded-retention failure.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum PlaybackError {
    /// The epoch rate is not supported by the prepared source bank.
    #[error("thunder device clock has an unsupported sample rate")]
    InvalidSampleRate,
    /// Requested event count or byte ceiling exceeds the hard bounds.
    #[error("thunder playback limits are outside their supported bounds")]
    InvalidLimits,
    /// Complete timeline/slot/event retention exceeds its byte ceiling.
    #[error("thunder playback exceeds its retained byte budget")]
    MemoryBudget,
    /// Initial fixed slot allocation failed.
    #[error("thunder playback slot allocation failed")]
    AllocationFailed,
    /// A callback exceeds the admitted fixed work window.
    #[error("thunder callback exceeds its frame budget")]
    BlockBudget,
    /// A timestamp, mapped interval or callback end is outside `u64` frames.
    #[error("thunder device frame interval cannot be represented")]
    FrameOverflow,
    /// A callback attempted to skip, repeat or rewind device samples.
    #[error("thunder callback starts at frame {actual}, expected {expected}")]
    ClockDiscontinuity {
        /// First frame required by the current timeline.
        expected: u64,
        /// First frame supplied by the caller.
        actual: u64,
    },
    /// IDs must be unique while any slot with that ID is retained.
    #[error("thunder event ID is already retained")]
    DuplicateId,
    /// All admitted slots are occupied, including completed retained events.
    #[error("thunder playback event slots are full")]
    EventBudget,
    /// An event's prepared sample rate differs from the epoch rate.
    #[error("thunder event sample rate differs from the device epoch")]
    SampleRateMismatch,
    /// The caller's publication slot did not contain an event.
    #[error("thunder publication slot contains no event")]
    MissingEvent,
    /// Some audible support would precede the next callback frame.
    #[error("thunder event first arrival {first_arrival} precedes cursor {cursor}")]
    LateEvent {
        /// Earliest admitted nonzero-gain emission arrival.
        first_arrival: u64,
        /// The next device frame to be rendered.
        cursor: u64,
    },
    /// No retained slot has the requested ID.
    #[error("thunder event ID is not retained")]
    UnknownEvent,
    /// Reclamation is allowed only after the complete event support was rendered.
    #[error("thunder event has not completed")]
    NotCompleted,
}

/// State at the next device frame, with completed owners still retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    /// The next device frame precedes the event's first audible arrival.
    Pending,
    /// The next frame is within the event's audible-support interval.
    Active,
    /// Its exclusive end has been reached, or every emission is silent.
    Completed,
}

/// Counts of all retained slots, without allocating a status collection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaybackCounts {
    /// Retained events whose first audible arrival is still in the future.
    pub pending: usize,
    /// Retained events whose support includes the next device frame.
    pub active: usize,
    /// Retained owners awaiting explicit control-side reclamation.
    pub completed: usize,
}

/// Immutable absolute timing and current lifecycle metadata for one slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduledEventInfo {
    /// Caller identity; IDs are unique while retained and may be reused afterward.
    pub id: u64,
    /// Device frame corresponding to this event's relative frame zero.
    pub start_frame: u64,
    /// First nonzero-gain arrival, or `None` for an entirely silent event.
    pub first_arrival_frame: Option<u64>,
    /// Exclusive end of audible support, or `start_frame` for a silent event.
    pub end_frame: u64,
    /// State at the timeline's next device frame.
    pub state: PlaybackState,
}

#[derive(Debug)]
struct Slot<'bank> {
    event: PreparedThunderEvent<'bank>,
    info: ScheduledEventInfo,
    heap_bytes: usize,
}

/// Fixed-capacity, single-owner reference scheduling for prepared thunder.
///
/// Construct, schedule, reclaim and destroy outside rendering. `render_add`
/// requires contiguous device frames and advances only metadata. Events stay
/// sorted by caller ID, so mixing order does not depend on insertion order.
/// Complete owners remain charged until `take_completed` transfers them out.
///
/// The source banks must outlive this value. This type does not install a device
/// callback, communicate across threads, correct drift, or reset a live clock.
#[derive(Debug)]
pub struct ThunderPlayback<'bank> {
    epoch: DeviceClockEpoch,
    limits: PlaybackLimits,
    slots: Vec<Slot<'bank>>,
    next_frame: u64,
    allocated_bytes: usize,
}

impl<'bank> ThunderPlayback<'bank> {
    /// Preallocate all event slots and start at the epoch's device frame.
    pub fn new(epoch: DeviceClockEpoch, limits: PlaybackLimits) -> Result<Self, PlaybackError> {
        if limits.max_events == 0
            || limits.max_events > HARD_EVENTS
            || limits.max_bytes > HARD_BYTES
            || limits.max_block_frames == 0
            || limits.max_block_frames > HARD_BLOCK_FRAMES
        {
            return Err(PlaybackError::InvalidLimits);
        }
        if owner_bytes(limits.max_events)? > limits.max_bytes {
            return Err(PlaybackError::MemoryBudget);
        }
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(limits.max_events)
            .map_err(|_| PlaybackError::AllocationFailed)?;
        let allocated_bytes = owner_bytes(slots.capacity())?;
        if allocated_bytes > limits.max_bytes {
            return Err(PlaybackError::MemoryBudget);
        }
        Ok(Self {
            epoch,
            limits,
            slots,
            next_frame: epoch.device_frame(),
            allocated_bytes,
        })
    }

    /// Admit an owned event without truncation, eviction or automatic dropping.
    ///
    /// Call outside rendering. A past event epoch is valid while every audible
    /// arrival is at or after `next_frame`. Any missed audible start rejects the
    /// entire event. Admission errors leave `event` and the timeline unchanged;
    /// success takes the owner and leaves `None`. IDs need only be unique among
    /// currently retained slots. A missing caller owner returns `MissingEvent`.
    pub fn schedule(
        &mut self,
        id: u64,
        simulation_time_us: u64,
        event: &mut Option<PreparedThunderEvent<'bank>>,
    ) -> Result<(), PlaybackError> {
        let candidate = event.as_ref().ok_or(PlaybackError::MissingEvent)?;
        let (index, info, heap_bytes) = self.admit(id, simulation_time_us, candidate)?;
        let Some(event) = event.take() else {
            return Err(PlaybackError::MissingEvent);
        };
        // Construction reserves every admitted slot. Insertion moves owners
        // only on the control side and cannot grow beyond that fixed capacity.
        self.slots.insert(
            index,
            Slot {
                event,
                info,
                heap_bytes,
            },
        );
        self.allocated_bytes += heap_bytes;
        Ok(())
    }

    fn admit(
        &self,
        id: u64,
        simulation_time_us: u64,
        event: &PreparedThunderEvent<'bank>,
    ) -> Result<(usize, ScheduledEventInfo, usize), PlaybackError> {
        let index = match self.slots.binary_search_by_key(&id, |slot| slot.info.id) {
            Ok(_) => return Err(PlaybackError::DuplicateId),
            Err(index) => index,
        };
        if self.slots.len() >= self.limits.max_events {
            return Err(PlaybackError::EventBudget);
        }
        if event.sample_rate_hz() != self.epoch.sample_rate_hz() {
            return Err(PlaybackError::SampleRateMismatch);
        }
        let start_frame = self.epoch.frame_at(simulation_time_us)?;
        let first_arrival_frame = event
            .earliest_arrival_frame()
            .map(|relative| {
                start_frame
                    .checked_add(relative)
                    .ok_or(PlaybackError::FrameOverflow)
            })
            .transpose()?;
        let end_frame = start_frame
            .checked_add(event.end_frame())
            .ok_or(PlaybackError::FrameOverflow)?;
        if let Some(first_arrival) = first_arrival_frame
            && first_arrival < self.next_frame
        {
            return Err(PlaybackError::LateEvent {
                first_arrival,
                cursor: self.next_frame,
            });
        }
        let heap_bytes = event
            .allocated_bytes()
            .checked_sub(size_of::<PreparedThunderEvent<'bank>>())
            .ok_or(PlaybackError::MemoryBudget)?;
        if self
            .allocated_bytes
            .checked_add(heap_bytes)
            .is_none_or(|bytes| bytes > self.limits.max_bytes)
        {
            return Err(PlaybackError::MemoryBudget);
        }
        let mut info = ScheduledEventInfo {
            id,
            start_frame,
            first_arrival_frame,
            end_frame,
            state: PlaybackState::Pending,
        };
        info.state = state_at(info, self.next_frame);
        Ok((index, info, heap_bytes))
    }

    /// Add the next contiguous frame interval without allocating or retiring.
    ///
    /// Repeated, rewound and skipped intervals are errors. An empty interval at
    /// the current cursor is a no-op. Range errors leave output/state unchanged.
    /// The caller owns mix headroom, limiting and its output buffer allocation.
    pub fn render_add(
        &mut self,
        first_device_frame: u64,
        out: &mut [[f32; 2]],
    ) -> Result<(), PlaybackError> {
        if first_device_frame != self.next_frame {
            return Err(PlaybackError::ClockDiscontinuity {
                expected: self.next_frame,
                actual: first_device_frame,
            });
        }
        if out.len() > self.limits.max_block_frames {
            return Err(PlaybackError::BlockBudget);
        }
        let count = u64::try_from(out.len()).map_err(|_| PlaybackError::FrameOverflow)?;
        let output_end = first_device_frame
            .checked_add(count)
            .ok_or(PlaybackError::FrameOverflow)?;
        for slot in &mut self.slots {
            if slot.info.state == PlaybackState::Completed {
                continue;
            }
            let first = first_device_frame.max(slot.info.start_frame);
            let end = output_end.min(slot.info.end_frame);
            if first < end {
                let offset = (first - first_device_frame) as usize;
                let length = (end - first) as usize;
                // The relative interval cannot overflow: its nonnegative base
                // is subtracted from an already checked absolute interval.
                slot.event
                    .render_add(
                        first - slot.info.start_frame,
                        &mut out[offset..offset + length],
                    )
                    .map_err(|_| PlaybackError::FrameOverflow)?;
            }
            slot.info.state = state_at(slot.info, output_end);
        }
        self.next_frame = output_end;
        Ok(())
    }

    /// Transfer a completed owner out for reuse or destruction on the control side.
    ///
    /// This releases its slot and heap charge but retains the fixed slot capacity.
    /// Calling it before completion leaves both ownership and accounting unchanged.
    pub fn take_completed(
        &mut self,
        id: u64,
    ) -> Result<PreparedThunderEvent<'bank>, PlaybackError> {
        let index = self
            .slots
            .binary_search_by_key(&id, |slot| slot.info.id)
            .map_err(|_| PlaybackError::UnknownEvent)?;
        if self.slots[index].info.state != PlaybackState::Completed {
            return Err(PlaybackError::NotCompleted);
        }
        let slot = self.slots.remove(index);
        self.allocated_bytes -= slot.heap_bytes;
        Ok(slot.event)
    }

    /// Fixed simulation/device correspondence for this timeline.
    pub fn epoch(&self) -> DeviceClockEpoch {
        self.epoch
    }

    /// First device frame required by the next nonempty or empty render call.
    pub fn next_frame(&self) -> u64 {
        self.next_frame
    }

    /// Current retained owner, fixed slot capacity and event heap payload charge.
    pub fn allocated_bytes(&self) -> usize {
        self.allocated_bytes
    }

    /// Configured shared admission ceilings.
    pub fn limits(&self) -> PlaybackLimits {
        self.limits
    }

    /// Number of occupied slots, including completed retained owners.
    pub fn retained_events(&self) -> usize {
        self.slots.len()
    }

    /// Read one retained event's absolute interval and lifecycle state.
    pub fn event_info(&self, id: u64) -> Option<ScheduledEventInfo> {
        self.slots
            .binary_search_by_key(&id, |slot| slot.info.id)
            .ok()
            .map(|index| self.slots[index].info)
    }

    /// Count retained lifecycle states without allocating a collection.
    pub fn counts(&self) -> PlaybackCounts {
        let mut counts = PlaybackCounts::default();
        for slot in &self.slots {
            match slot.info.state {
                PlaybackState::Pending => counts.pending += 1,
                PlaybackState::Active => counts.active += 1,
                PlaybackState::Completed => counts.completed += 1,
            }
        }
        counts
    }
}

fn state_at(info: ScheduledEventInfo, frame: u64) -> PlaybackState {
    match info.first_arrival_frame {
        None => PlaybackState::Completed,
        Some(_) if frame >= info.end_frame => PlaybackState::Completed,
        Some(first) if frame >= first => PlaybackState::Active,
        Some(_) => PlaybackState::Pending,
    }
}

fn owner_bytes(capacity: usize) -> Result<usize, PlaybackError> {
    capacity
        .checked_mul(size_of::<Slot<'_>>())
        .and_then(|bytes| bytes.checked_add(size_of::<ThunderPlayback<'_>>()))
        .ok_or(PlaybackError::MemoryBudget)
}
