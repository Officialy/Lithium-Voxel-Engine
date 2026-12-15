//! Typed camera, schedule, readiness and budget observations for the audio owner.

use super::Result;
use crate::clock::ClockError;
use lithium_atmosphere::lightning::thunder::{
    motion::MotionError,
    prepared::{BankError, ListenerPose},
};
use lithium_audio::{
    cm_acoustics::{
        ACOUSTIC_TICKS_PER_CM, CmAcousticError, CmAcousticPoint, CmAcousticUnavailable,
    },
    mixer::AudioError,
    thunder::{ThunderCompletion, ThunderError, ThunderStatus},
};
use lithium_core::centimetres::WorldVoxel;

/// Errors are returned on the host side, never constructed in the voice callback.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AudioHostError {
    #[error(transparent)]
    Output(#[from] AudioError),
    #[error(transparent)]
    Bank(#[from] BankError),
    #[error(transparent)]
    Thunder(#[from] ThunderError),
    #[error(transparent)]
    Acoustic(#[from] CmAcousticError),
    #[error(transparent)]
    Motion(#[from] MotionError),
    #[error(transparent)]
    Clock(#[from] ClockError),
    #[error("cannot start the acoustic dispatcher: {0}")]
    Dispatcher(#[from] std::io::Error),
    #[error(transparent)]
    Worker(#[from] super::worker::WorkerError),
    #[error("storm audio requires 1..=64 emissions from its prepared B palette")]
    Mapping,
    #[error("storm listener orientation must be finite and nonzero")]
    Listener,
    #[error("manual audio output requires 1..=65536 interleaved stereo frames")]
    ManualBuffer,
    #[error("manual audio rendering requires the explicitly selected capture backend")]
    NotManual,
    #[error(
        "Kira output and thunder voice cursors disagree: expected {expected}, observed {observed}"
    )]
    Cursor { expected: u64, observed: u64 },
    #[error("storm event IDs are exhausted")]
    EventIds,
    #[error("storm acoustic target generations are exhausted")]
    Generations,
    #[error("admitted moving event has no retained description")]
    MissingDescription,
}

/// The accepted render camera's exact origin and orientation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ListenerSample {
    pub position: CmAcousticPoint,
    pub right: [f64; 3],
}

impl ListenerSample {
    /// Split signed local Q12 ticks before adding an integer world anchor.
    pub fn from_q12(anchor_cm: [i64; 3], ticks: [i64; 3], right: [f64; 3]) -> Result<Self> {
        let cell = WorldVoxel::new(anchor_cm)
            .and_then(|anchor| {
                anchor.checked_offset(ticks.map(|tick| tick.div_euclid(ACOUSTIC_TICKS_PER_CM)))
            })
            .map_err(|_| CmAcousticError::Coordinate)?;
        let position = CmAcousticPoint::new(
            cell,
            ticks.map(|tick| tick.rem_euclid(ACOUSTIC_TICKS_PER_CM) as u16),
        )?;
        let listener = Self { position, right };
        listener.pose(anchor_cm)?;
        Ok(listener)
    }

    pub(super) fn pose(self, anchor_cm: [i64; 3]) -> Result<ListenerPose> {
        let norm = self
            .right
            .iter()
            .map(|value| value * value)
            .sum::<f64>()
            .sqrt();
        if !norm.is_finite() || norm < 1e-12 {
            return Err(AudioHostError::Listener);
        }
        Ok(ListenerPose {
            position_m: self.position.relative_metres(anchor_cm)?,
            right: self.right.map(|value| value / norm),
        })
    }
}

/// One common start address for the physical event's sound and visual exposure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StrikeSchedule {
    pub id: u64,
    pub start_simulation_us: u64,
    pub start_device_frame: u64,
    pub sample_rate_hz: u32,
    pub rate_revision: u32,
}

/// A rate/revision change pauses this host until it is explicitly reconstructed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Readiness {
    Ready,
    RestartRequired,
}

/// Start failures never publish a partial event or consume an extra event ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartOutcome {
    Started(StrikeSchedule),
    /// The bounded initial path query is pending; retry the explicit start intent.
    Preparing,
    Busy,
    Backpressure,
    RestartRequired,
}

/// Latest material targets; unavailable components ramp to explicit silence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PathStatus {
    pub known: usize,
    pub muted: usize,
    pub first_unavailable: Option<CmAcousticUnavailable>,
    /// A newer admitted target awaits query completion or command publication.
    pub pending: bool,
    /// Latest admitted target; unknown geometry remains separate from worker wait.
    pub generation: u64,
}

/// A nonallocating host observation; finished schedules remain available to video.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HostStatus {
    pub clock: ThunderStatus,
    pub readiness: Readiness,
    pub schedule: Option<StrikeSchedule>,
    pub active: bool,
    /// An explicit start is awaiting paths or the caller's publication retry.
    pub preparing: bool,
    pub completion: Option<ThunderCompletion>,
    pub paths: PathStatus,
}

/// Cumulative host work and current bounded ownership; no timing estimate of DAC.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AudioReport {
    pub starts: u64,
    pub completions: u64,
    pub path_updates: u64,
    pub path_queries: u64,
    pub tree_probes: u64,
    pub unavailable_queries: u64,
    pub motion_updates: u64,
    pub backpressure_retries: u64,
    pub manual_frames: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_bytes: usize,
    pub voice_baseline_bytes: usize,
    pub voice_bytes: usize,
    pub reserved_events: usize,
    pub acoustic_requested: u64,
    pub acoustic_submitted: u64,
    pub acoustic_completed: u64,
    pub acoustic_coalesced: u64,
    pub acoustic_stale_results: u64,
    pub acoustic_poll_contention: u64,
    /// Fixed host/request/result/cache payload slots; excludes shared tree storage.
    pub acoustic_payload_bytes: usize,
}
