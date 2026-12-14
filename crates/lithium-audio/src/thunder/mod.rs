//! Bounded publication of worker-prepared thunder into the engine's real voice.
//!
//! A [`ThunderControl`] owns preparation and retirement. The [`ThunderVoice`]
//! receives owners through a fixed SPSC queue and returns them through a second
//! queue; it never releases PCM, shared banks, boxes or queue storage while
//! rendering. Keep the control on a worker/control thread, drain completions,
//! and destroy the backend only after stopping its callback. Dropping the
//! control early leaves bounded owners in the voice/queues until that teardown.

use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use lithium_atmosphere::lightning::thunder::motion::{
    MotionDescription, MotionError, MotionUpdate, MovingThunderState,
};
use lithium_atmosphere::lightning::thunder::playback::{DeviceClockEpoch, PlaybackError};
use lithium_atmosphere::lightning::thunder::prepared::{
    EventError, OwnedThunderEvent, PreparedThunderBank,
};
use rtrb::{Consumer, Producer, RingBuffer};
use thiserror::Error;

mod callback;
mod control;
mod install;
pub use install::install;

const HARD_EVENTS: usize = 128;
const HARD_COMMANDS: usize = 512;
const HARD_BYTES: usize = 512 * 1024 * 1024;
const HARD_BLOCK_FRAMES: usize = 65_536;

/// Fixed pipeline capacities, including unpublished and completed reservations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThunderVoiceLimits {
    /// Maximum admitted event owners across every stage; default 16, maximum 128.
    pub max_events: usize,
    /// Publication/control commands queued at once; default 32, maximum 512.
    pub max_commands: usize,
    /// Entire retained payload including bank, queues, scratch and owners.
    /// Default 64 MiB, maximum 512 MiB; allocator bookkeeping is excluded.
    /// Bank synthesis precedes admission and has its own `BankLimits` bound;
    /// this does not include other caller-held banks or synthesis workspaces.
    pub max_bytes: usize,
    /// Reusable stereo scratch capacity; larger callback buffers are chunked.
    pub max_block_frames: usize,
}

impl Default for ThunderVoiceLimits {
    fn default() -> Self {
        Self {
            max_events: 16,
            max_commands: 32,
            max_bytes: 64 * 1024 * 1024,
            max_block_frames: 2048,
        }
    }
}

/// Admission or control failure; no failed publication loses the staged owner.
#[derive(Debug, Error)]
pub enum ThunderError {
    /// A capacity is zero or exceeds its finite implementation maximum.
    #[error("thunder voice limits are invalid")]
    InvalidLimits,
    /// Payload or preparation overlap would exceed the complete byte budget.
    #[error("thunder voice memory budget is exhausted")]
    MemoryBudget,
    /// A fallible control-side vector reservation failed.
    #[error("thunder voice allocation failed")]
    AllocationFailed,
    /// The bank and simulation/device correspondence have different rates.
    #[error("thunder bank and device epoch sample rates differ")]
    SampleRateMismatch,
    /// Device changes or an explicit reset require a worker-prepared new epoch.
    #[error("thunder voice needs a supported, acknowledged device epoch")]
    EpochRequired,
    /// Every reservation remains occupied until its completion is collected.
    #[error("thunder voice event capacity is exhausted")]
    EventCapacity,
    /// Event IDs must remain unique through completion acknowledgement.
    #[error("thunder event ID is already reserved")]
    DuplicateId,
    /// There is no reservation bearing this ID.
    #[error("thunder event ID is unknown")]
    UnknownId,
    /// An already-published event cannot be published again.
    #[error("thunder event is already published")]
    AlreadyPublished,
    /// A nonblocking publication queue has no free command slot.
    #[error("thunder control queue is full; retry after callback progress")]
    Backpressure,
    /// The backend has destroyed its voice; preparation cannot be published.
    #[error("thunder voice has disconnected")]
    Disconnected,
    /// The first audible source would begin before the observed callback cursor.
    #[error("thunder event would start in the rendered past")]
    Late,
    /// Old reservations must be cancelled or collected before replacing a bank.
    #[error("thunder epoch reset still has retained event owners")]
    OwnersRetained,
    /// Event-relative or device frame arithmetic overflowed.
    #[error("thunder event frame interval overflows")]
    FrameOverflow,
    /// The finite explicit-reset command token space has been exhausted.
    #[error("thunder reset acknowledgement tokens are exhausted")]
    ResetTokensExhausted,
    /// The finite callback device revision space requires a fresh voice.
    #[error("thunder device revisions are exhausted; reconstruct the voice")]
    DeviceRevisionsExhausted,
    /// A moving update requires an event prepared with moving state.
    #[error("thunder event has no moving-listener state")]
    NotMoving,
    /// Source/event preparation rejected the input.
    #[error(transparent)]
    Event(#[from] EventError),
    /// Exact simulation/device clock conversion rejected the timestamp.
    #[error(transparent)]
    Clock(#[from] PlaybackError),
    /// Moving propagation rejected the initial or subsequent target.
    #[error(transparent)]
    Motion(#[from] MotionError),
}

/// Why an admitted owner was returned to its control thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionReason {
    /// Every source and any finite propagation tail has completed.
    Finished,
    /// The host cancelled it or reset the timeline.
    Cancelled,
    /// Device rate changed after this event was prepared.
    EpochChanged,
    /// Queue latency made its first audible sample late; it was never truncated.
    Late,
    /// A moving update failed validation; its event stopped at a block boundary.
    MotionRejected,
    /// A checked render/frame invariant failed; no owner was freed in callback.
    RenderRejected,
}

/// Completion acknowledgement returned only after worker-side owner retirement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThunderCompletion {
    /// Stable ID released for later reuse.
    pub id: u64,
    /// The explicit terminal outcome.
    pub reason: CompletionReason,
    /// Payload bytes released from the pipeline's budget.
    pub released_bytes: usize,
}

/// A nonblocking snapshot of the voice's device frame cursor and epoch request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThunderStatus {
    /// Next frame address in this voice's monotonic device-frame counter.
    pub next_device_frame: u64,
    /// Requested device rate when supported; unsupported/fractional rates are `None`.
    pub sample_rate_hz: Option<u32>,
    /// Raw device `f32` rate bits, retained even for unsupported requests.
    pub sample_rate_bits: u32,
    /// Revision token changed by every rate change or explicit reset.
    pub rate_revision: u32,
    /// An epoch matching this request has been acknowledged by the callback.
    pub ready: bool,
    /// The last explicit reset has reached the callback, or none is outstanding.
    /// A rate change alone does not acknowledge a subsequently queued reset.
    pub reset_acknowledged: bool,
}

/// Main/worker-side accounting. Completed owners remain charged until polling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThunderBudget {
    /// Fixed control/voice structs, slots, command rings, atomics and scratch.
    pub fixed_bytes: usize,
    /// One immutable bank and its `Arc` counters.
    pub shared_bank_bytes: usize,
    /// All event descriptors, filtered copies and moving states in any stage.
    pub retained_event_bytes: usize,
    /// Number of unpublished, queued, active or awaiting-retirement reservations.
    pub reserved_events: usize,
    /// Owners still awaiting explicit `publish`, included in the total above.
    pub unpublished_events: usize,
    /// The hard byte budget passed at construction.
    pub max_bytes: usize,
}

impl ThunderBudget {
    /// Complete currently retained pipeline payload.
    pub fn total_bytes(self) -> usize {
        self.fixed_bytes + self.shared_bank_bytes + self.retained_event_bytes
    }
}

struct Shared {
    requested: AtomicU64,
    accepted_revision: AtomicU32,
    next_frame: AtomicU64,
    reset_ack: AtomicU64,
}

struct PlaybackOwner {
    event: OwnedThunderEvent,
    moving: Option<Box<MovingThunderState>>,
}

struct Active {
    id: u64,
    revision: u32,
    first_frame: u64,
    owner: Box<PlaybackOwner>,
    retirement: Option<CompletionReason>,
}

struct Retired {
    slot: usize,
    active: Active,
}

struct Reservation {
    id: u64,
    revision: u32,
    first_frame: u64,
    bytes: usize,
    staged: Option<Box<PlaybackOwner>>,
    motion_description: Option<MotionDescription>,
}

// Motion targets are bounded Copy data. Keeping them inline avoids transferring
// a heap allocation which the callback would otherwise need to retire.
#[allow(clippy::large_enum_variant)]
enum Command {
    Publish {
        slot: usize,
        active: Active,
    },
    Cancel {
        slot: usize,
        id: u64,
    },
    Motion {
        slot: usize,
        id: u64,
        update: MotionUpdate,
    },
    Reset {
        token: u64,
    },
    InstallEpoch {
        revision: u32,
        epoch: DeviceClockEpoch,
    },
}

/// Dedicated Kira-compatible thunder voice. Construct it outside the callback.
///
/// Its frame origin is `epoch.device_frame()` at the first call to `render`.
/// The host supplies that correspondence when installing it into a running
/// mixer. No clock is sampled from the simulation or wall time in rendering.
pub struct ThunderVoice {
    commands: Consumer<Command>,
    retired: Producer<Retired>,
    slots: Vec<Option<Active>>,
    order: Vec<usize>,
    scratch: Vec<[f32; 2]>,
    shared: Arc<Shared>,
    epoch: DeviceClockEpoch,
    revision: u32,
    requested_rate_bits: u32,
    ready: bool,
    next_frame: u64,
    max_commands: usize,
}

/// Single-producer control endpoint; all preparation, polling and drops are off callback.
pub struct ThunderControl {
    commands: Producer<Command>,
    retired: Consumer<Retired>,
    reservations: Vec<Option<Reservation>>,
    shared: Arc<Shared>,
    bank: Arc<PreparedThunderBank>,
    epoch: DeviceClockEpoch,
    revision: u32,
    limits: ThunderVoiceLimits,
    fixed_bytes: usize,
    retained_event_bytes: usize,
    next_reset_token: u64,
    pending_reset_token: Option<u64>,
}

impl ThunderVoice {
    /// Build the bounded queues, slots and scratch, charging the shared bank once.
    pub fn new(
        bank: Arc<PreparedThunderBank>,
        epoch: DeviceClockEpoch,
        limits: ThunderVoiceLimits,
    ) -> Result<(ThunderControl, Self), ThunderError> {
        if limits.max_events == 0
            || limits.max_events > HARD_EVENTS
            || limits.max_commands == 0
            || limits.max_commands > HARD_COMMANDS
            || limits.max_block_frames == 0
            || limits.max_block_frames > HARD_BLOCK_FRAMES
            || limits.max_bytes > HARD_BYTES
        {
            return Err(ThunderError::InvalidLimits);
        }
        if bank.sample_rate_hz() != epoch.sample_rate_hz() {
            return Err(ThunderError::SampleRateMismatch);
        }
        let estimated = fixed_bytes(
            limits.max_events,
            limits.max_events,
            limits.max_events,
            limits.max_block_frames,
            limits.max_commands,
        );
        if estimated + bank_bytes(&bank) > limits.max_bytes {
            return Err(ThunderError::MemoryBudget);
        }
        let slots = empty_slots(limits.max_events)?;
        let reservations = empty_slots(limits.max_events)?;
        let mut order = Vec::new();
        order
            .try_reserve_exact(limits.max_events)
            .map_err(|_| ThunderError::AllocationFailed)?;
        let mut scratch = Vec::new();
        scratch
            .try_reserve_exact(limits.max_block_frames)
            .map_err(|_| ThunderError::AllocationFailed)?;
        scratch.resize(limits.max_block_frames, [0.0; 2]);
        let fixed_bytes = fixed_bytes(
            slots.capacity(),
            reservations.capacity(),
            order.capacity(),
            scratch.capacity(),
            limits.max_commands,
        );
        if fixed_bytes + bank_bytes(&bank) > limits.max_bytes {
            return Err(ThunderError::MemoryBudget);
        }
        let (send_commands, commands) = RingBuffer::new(limits.max_commands);
        let (retired, receive_retired) = RingBuffer::new(limits.max_events);
        let revision = 1;
        let rate_bits = (epoch.sample_rate_hz() as f32).to_bits();
        let shared = Arc::new(Shared {
            requested: AtomicU64::new(request(revision, rate_bits)),
            accepted_revision: AtomicU32::new(revision),
            next_frame: AtomicU64::new(epoch.device_frame()),
            reset_ack: AtomicU64::new(0),
        });
        let control = ThunderControl {
            commands: send_commands,
            retired: receive_retired,
            reservations,
            shared: Arc::clone(&shared),
            bank,
            epoch,
            revision,
            limits,
            fixed_bytes,
            retained_event_bytes: 0,
            next_reset_token: 1,
            pending_reset_token: None,
        };
        let voice = Self {
            commands,
            retired,
            slots,
            order,
            scratch,
            shared,
            epoch,
            revision,
            requested_rate_bits: rate_bits,
            ready: true,
            next_frame: epoch.device_frame(),
            max_commands: limits.max_commands,
        };
        Ok((control, voice))
    }
}

fn empty_slots<T>(count: usize) -> Result<Vec<Option<T>>, ThunderError> {
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(count)
        .map_err(|_| ThunderError::AllocationFailed)?;
    slots.resize_with(count, || None);
    Ok(slots)
}

fn fixed_bytes(
    slots: usize,
    reservations: usize,
    order: usize,
    scratch: usize,
    commands: usize,
) -> usize {
    size_of::<ThunderVoice>()
        + size_of::<ThunderControl>()
        + size_of::<Shared>()
        + 2 * size_of::<usize>()
        + slots * size_of::<Option<Active>>()
        + reservations * size_of::<Option<Reservation>>()
        + order * size_of::<usize>()
        + scratch * size_of::<[f32; 2]>()
        + size_of::<RingBuffer<Command>>()
        + commands * size_of::<Command>()
        + size_of::<RingBuffer<Retired>>()
        + slots * size_of::<Retired>()
}

fn bank_bytes(bank: &PreparedThunderBank) -> usize {
    bank.allocated_bytes() + 2 * size_of::<usize>()
}

fn request(revision: u32, rate_bits: u32) -> u64 {
    (u64::from(revision) << 32) | u64::from(rate_bits)
}

fn supported_rate(bits: u32) -> Option<u32> {
    let rate = f32::from_bits(bits);
    [22_050, 44_100, 48_000, 96_000]
        .into_iter()
        .find(|candidate| *candidate as f32 == rate)
}
