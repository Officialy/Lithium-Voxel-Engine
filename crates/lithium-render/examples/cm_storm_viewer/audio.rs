//! One bounded thunder voice shared by hardware playback and manual Kira capture.

use std::sync::Arc;

use lithium_atmosphere::lightning::thunder::{
    mapping::MappedThunder,
    motion::{MotionUpdate, PathTransfer},
    playback::DeviceClockEpoch,
    prepared::{BankLimits, PreparedThunderBank, PropagationConfig, SourceKey, SourceKind},
};
use lithium_audio::{
    cm_acoustics::{CmAcousticPoint, CmAcousticQuery},
    mixer::{AudioBackend, CaptureBackend, KiraBackend, Volumes},
    thunder::{
        self, ThunderBudget, ThunderCompletion, ThunderControl, ThunderError, ThunderStatus,
        ThunderVoice, ThunderVoiceLimits,
    },
};
use lithium_core::work::{self, Priority};

use super::clock::{self, ClockError};

const LEAD_US: u64 = 500_000;
const MAX_COMPONENTS: usize = 64;
const MUTED: PathTransfer = PathTransfer {
    pressure_gain: 0.0,
    lowpass_hz: None,
};

/// Existing B-model clap identity; the physical mapper shares this palette.
pub(super) const CLAPS: [SourceKey; 1] = [SourceKey {
    kind: SourceKind::Clap,
    seed: 42,
}];
/// Existing B-model roll identities; neither source synthesis nor seeds change.
pub(super) const ROLLS: [SourceKey; 2] = [
    SourceKey {
        kind: SourceKind::Roll,
        seed: 7,
    },
    SourceKey {
        kind: SourceKind::Roll,
        seed: 1234,
    },
];

type Result<T> = std::result::Result<T, AudioHostError>;

#[path = "audio/schedule.rs"]
mod schedule;
#[path = "audio/types.rs"]
mod types;
#[path = "audio/worker.rs"]
mod worker;
pub(super) use types::{
    AudioHostError, AudioReport, HostStatus, ListenerSample, PathStatus, Readiness, StartOutcome,
    StrikeSchedule,
};
use worker::{AcousticWorker, Target, Targets};

enum Backend {
    Live(Box<KiraBackend>),
    Manual(Box<CaptureBackend>),
}

impl Backend {
    fn audio(&mut self) -> &mut dyn AudioBackend {
        match self {
            Self::Live(backend) => backend.as_mut(),
            Self::Manual(backend) => backend.as_mut(),
        }
    }
}

#[derive(Clone, Copy)]
struct PendingMotion {
    update: MotionUpdate,
    target: Target,
    paths: PathStatus,
}

/// Main-thread owner: construct before the frame loop, then poll and render blocks.
pub(super) struct AudioHost {
    // Fields drop in declaration order: stop backend callbacks before control.
    backend: Backend,
    control: ThunderControl,
    mapping: Arc<MappedThunder>,
    worker: AcousticWorker,
    transfers: [PathTransfer; MAX_COMPONENTS],
    schedule: Option<StrikeSchedule>,
    active: bool,
    preparing: bool,
    ready_start: Option<Targets>,
    completion: Option<ThunderCompletion>,
    paused: bool,
    initial_rate: u32,
    initial_revision: u32,
    next_id: u64,
    next_update_frame: u64,
    desired: Option<Target>,
    generation: u64,
    pose_generation: u64,
    pending: Option<PendingMotion>,
    paths: PathStatus,
    counters: AudioReport,
}

impl AudioHost {
    /// Open real hardware explicitly; no-device and unsupported-rate errors propagate.
    pub fn live(mapping: Arc<MappedThunder>) -> Result<Self> {
        let backend = KiraBackend::open_device(1.0)?;
        let bank = prepare_bank(backend.sample_rate())?;
        Self::with_backend(mapping, Backend::Live(Box::new(backend)), bank)
    }

    /// Prepare the same B source and Kira path for deterministic, device-free output.
    pub fn manual(mapping: Arc<MappedThunder>, rate: u32) -> Result<Self> {
        let bank = prepare_bank(rate)?;
        Self::with_backend(
            mapping,
            Backend::Manual(Box::new(CaptureBackend::capture(rate, 1.0)?)),
            bank,
        )
    }

    fn with_backend(
        mapping: Arc<MappedThunder>,
        mut backend: Backend,
        bank: Arc<PreparedThunderBank>,
    ) -> Result<Self> {
        if mapping.emissions().is_empty()
            || mapping.emissions().len() > MAX_COMPONENTS
            || mapping
                .emissions()
                .iter()
                .any(|emission| bank.source(emission.source).is_none())
        {
            return Err(AudioHostError::Mapping);
        }
        let mut source_points = [None; MAX_COMPONENTS];
        for (target, emission) in source_points.iter_mut().zip(mapping.emissions()) {
            *target = Some(CmAcousticPoint::from_local_metres(
                mapping.anchor_cm(),
                emission.position_m,
            )?);
        }
        // Admit the fallible dispatcher before installing the callback, so a
        // thread-creation failure cannot drop control ahead of a live voice.
        let worker = AcousticWorker::new(source_points, mapping.emissions().len())?;
        let rate = bank.sample_rate_hz();
        let epoch = DeviceClockEpoch::new(0, 0, rate).map_err(|_| ClockError::UnsupportedRate)?;
        let (control, voice) = ThunderVoice::new(
            bank,
            epoch,
            ThunderVoiceLimits {
                max_events: 1,
                max_commands: 8,
                max_bytes: 16 << 20,
                max_block_frames: 256,
            },
        )?;
        let initial_revision = control.status().rate_revision;
        let baseline = control.budget().total_bytes();
        backend.audio().set_volumes(&Volumes {
            master_db: 0.0,
            ambience_db: 0.0,
            events_db: 0.0,
        });
        thunder::install(backend.audio(), voice)?;
        Ok(Self {
            backend,
            control,
            mapping,
            worker,
            transfers: [MUTED; MAX_COMPONENTS],
            schedule: None,
            active: false,
            preparing: false,
            ready_start: None,
            completion: None,
            paused: false,
            initial_rate: rate,
            initial_revision,
            next_id: 1,
            next_update_frame: 0,
            desired: None,
            generation: 0,
            pose_generation: 0,
            pending: None,
            paths: PathStatus::default(),
            counters: AudioReport {
                voice_baseline_bytes: baseline,
                ..AudioReport::default()
            },
        })
    }

    /// Retire owners and accept bounded immutable requests without waiting for work.
    ///
    /// Pose admission runs at 20 Hz of the rendered sample clock. A scene,
    /// snapshot, registry or profile change invalidates the old target immediately;
    /// its unverified transfer ramps to silence while the new query is pending.
    pub fn poll(
        &mut self,
        listener: ListenerSample,
        query: &CmAcousticQuery<'_>,
    ) -> Result<HostStatus> {
        self.refresh();
        if (self.active || self.preparing) && !self.paused {
            let changed_scene = self
                .desired
                .is_none_or(|target| target.identity != query.identity());
            let changed_pose = self
                .desired
                .is_none_or(|target| target.listener != listener);
            if changed_scene
                || (changed_pose && self.clock().next_device_frame >= self.next_update_frame)
            {
                self.admit_target(listener, query)?;
            }
        }
        if let Some(completed) = self.worker.poll() {
            self.accept_result(completed)?;
        }
        if self.active && !self.paused {
            self.publish_pending()?;
        }
        self.refresh();
        Ok(self.status())
    }

    /// Deterministic manual capture only: finish all admitted work before PCM advances.
    /// This may execute bounded geometry on the caller or wait for the worker.
    pub fn poll_offline(
        &mut self,
        listener: ListenerSample,
        query: &CmAcousticQuery<'_>,
    ) -> Result<HostStatus> {
        if !matches!(self.backend, Backend::Manual(_)) {
            return Err(AudioHostError::NotManual);
        }
        loop {
            let status = self.poll(listener, query)?;
            if !self.worker.is_pending() {
                return Ok(status);
            }
            self.worker.wait_ready_offline();
        }
    }

    fn admit_target(
        &mut self,
        listener: ListenerSample,
        query: &CmAcousticQuery<'_>,
    ) -> Result<()> {
        listener.pose(self.mapping.anchor_cm())?;
        let generation = self
            .generation
            .checked_add(1)
            .ok_or(AudioHostError::Generations)?;
        let pose_generation = if self
            .desired
            .is_none_or(|target| target.listener != listener)
        {
            self.pose_generation
                .checked_add(1)
                .ok_or(AudioHostError::Generations)?
        } else {
            self.pose_generation
        };
        let next_update_frame = self
            .clock()
            .next_device_frame
            .checked_add(self.update_interval())
            .ok_or(ClockError::Overflow)?;
        let target = Target {
            generation,
            pose_generation,
            event_id: if self.preparing {
                self.next_id
            } else {
                self.schedule
                    .expect("an active event retains its common schedule")
                    .id
            },
            listener,
            identity: query.identity(),
        };
        let changed_scene = self
            .desired
            .is_none_or(|previous| previous.identity != target.identity);
        self.generation = generation;
        self.pose_generation = pose_generation;
        self.desired = Some(target);
        self.ready_start = None;
        self.pending = None;
        self.next_update_frame = next_update_frame;
        self.paths.pending = true;
        self.paths.generation = generation;
        if changed_scene {
            self.transfers = [MUTED; MAX_COMPONENTS];
            self.paths = PathStatus {
                muted: self.mapping.emissions().len(),
                pending: true,
                generation,
                ..PathStatus::default()
            };
            if self.active {
                self.queue_motion(target, self.paths)?;
            }
        }
        self.worker.request(target, query);
        Ok(())
    }

    fn accept_result(&mut self, completed: worker::Completion) -> Result<()> {
        let report = completed.report;
        self.counters.path_updates = self.counters.path_updates.saturating_add(1);
        self.counters.path_queries = self
            .counters
            .path_queries
            .saturating_add(report.path_queries);
        self.counters.tree_probes = self.counters.tree_probes.saturating_add(report.tree_probes);
        self.counters.unavailable_queries = self
            .counters
            .unavailable_queries
            .saturating_add(report.unavailable_queries);
        self.counters.cache_hits = self.counters.cache_hits.max(report.cache_hits);
        self.counters.cache_misses = self.counters.cache_misses.max(report.cache_misses);
        let target = completed.target();
        if self.desired != Some(target) || self.paused || (!self.active && !self.preparing) {
            self.counters.acoustic_stale_results =
                self.counters.acoustic_stale_results.saturating_add(1);
            return Ok(());
        }
        let targets = completed.result?;
        self.transfers = targets.transfers;
        if self.preparing {
            self.ready_start = Some(targets);
            self.paths = targets.paths;
        } else {
            self.queue_motion(target, targets.paths)?;
        }
        // `completed` returns the snapshot/table owner to this control-side drop.
        Ok(())
    }

    fn queue_motion(&mut self, target: Target, paths: PathStatus) -> Result<()> {
        let description = self
            .control
            .motion_description(target.event_id)
            .ok_or(AudioHostError::MissingDescription)?;
        let update = MotionUpdate::prepare_description(
            description,
            self.mapping.emissions(),
            target.listener.pose(self.mapping.anchor_cm())?,
            moving_config(),
            &self.transfers[..self.mapping.emissions().len()],
            self.initial_rate.div_ceil(20),
        )?;
        self.pending = Some(PendingMotion {
            update,
            target,
            paths,
        });
        Ok(())
    }

    fn publish_pending(&mut self) -> Result<()> {
        let Some(pending) = self.pending.take() else {
            return Ok(());
        };
        if self.desired != Some(pending.target) {
            return Ok(());
        }
        match self
            .control
            .update_motion(pending.target.event_id, pending.update)
        {
            Ok(()) => {
                self.paths = pending.paths;
                self.counters.motion_updates = self.counters.motion_updates.saturating_add(1);
            }
            Err(ThunderError::Backpressure) => {
                self.pending = Some(pending);
                self.counters.backpressure_retries =
                    self.counters.backpressure_retries.saturating_add(1);
            }
            Err(ThunderError::EpochRequired) => self.paused = true,
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }

    /// Advance only explicit manual output; its actual Kira cursor must agree exactly.
    pub fn render_manual(&mut self, output: &mut [f32]) -> Result<()> {
        if output.is_empty() || !output.len().is_multiple_of(2) || output.len() / 2 > 65_536 {
            return Err(AudioHostError::ManualBuffer);
        }
        let frames = (output.len() / 2) as u64;
        let expected = self
            .clock()
            .next_device_frame
            .checked_add(frames)
            .ok_or(ClockError::Overflow)?;
        let Backend::Manual(backend) = &mut self.backend else {
            return Err(AudioHostError::NotManual);
        };
        backend.output().render_into(output);
        let observed = self.clock().next_device_frame;
        if observed != expected {
            return Err(AudioHostError::Cursor { expected, observed });
        }
        self.counters.manual_frames = self.counters.manual_frames.saturating_add(frames);
        Ok(())
    }

    fn refresh(&mut self) {
        while let Some(completion) = self.control.poll_completion() {
            self.active = false;
            self.pending = None;
            self.desired = None;
            self.ready_start = None;
            self.worker.cancel_pending();
            self.paths.pending = false;
            self.completion = Some(completion);
            self.counters.completions = self.counters.completions.saturating_add(1);
        }
        let clock = self.clock();
        if self.paused
            || clock.rate_revision != self.initial_revision
            || clock.sample_rate_hz != Some(self.initial_rate)
            || !clock.ready
            || !clock.reset_acknowledged
        {
            self.paused = true;
            self.preparing = false;
            self.ready_start = None;
            self.desired = None;
            self.pending = None;
            self.worker.cancel_pending();
            self.paths.pending = false;
        }
    }

    fn update_interval(&self) -> u64 {
        u64::from(self.initial_rate.div_ceil(20))
    }

    /// Render-cursor observation only; this is not physical DAC presentation time.
    pub fn clock(&self) -> ThunderStatus {
        self.control.status()
    }

    /// The latest shared origin survives completion so a final video interval can submit.
    pub fn schedule(&self) -> Option<StrikeSchedule> {
        self.schedule
    }

    /// Current readiness, retained schedule, completion and material targets.
    pub fn status(&self) -> HostStatus {
        let clock = self.clock();
        let paused = self.paused
            || clock.rate_revision != self.initial_revision
            || clock.sample_rate_hz != Some(self.initial_rate)
            || !clock.ready
            || !clock.reset_acknowledged;
        HostStatus {
            clock,
            readiness: if paused {
                Readiness::RestartRequired
            } else {
                Readiness::Ready
            },
            schedule: self.schedule(),
            active: self.active,
            preparing: self.preparing && !paused,
            completion: self.completion,
            paths: self.paths,
        }
    }

    /// Reservations remain busy through completion until a host poll retires them.
    pub fn is_busy(&self) -> bool {
        self.preparing || self.worker.is_pending() || self.control.budget().reserved_events != 0
    }

    /// Current voice accounting, including completed owners awaiting retirement.
    pub fn budget(&self) -> ThunderBudget {
        self.control.budget()
    }

    /// Snapshot cumulative work without allocation; bank bytes are inside voice bytes.
    pub fn report(&self) -> AudioReport {
        let budget = self.control.budget();
        let worker = self.worker.report();
        AudioReport {
            cache_bytes: self.worker.cache_bytes(),
            voice_bytes: budget.total_bytes(),
            reserved_events: budget.reserved_events,
            acoustic_requested: worker.requested,
            acoustic_submitted: worker.submitted,
            acoustic_completed: worker.completed,
            acoustic_coalesced: worker.coalesced,
            acoustic_poll_contention: worker.poll_contention,
            acoustic_payload_bytes: self.worker.payload_bytes(),
            ..self.counters
        }
    }
}

fn prepare_bank(rate: u32) -> Result<Arc<PreparedThunderBank>> {
    Ok(Arc::new(work::engine().install(
        Priority::Background,
        || {
            PreparedThunderBank::prepare(
                rate,
                &[CLAPS[0], ROLLS[0], ROLLS[1]],
                BankLimits::default(),
            )
        },
    )?))
}

fn dry_config() -> PropagationConfig {
    PropagationConfig {
        near_distance_m: 1.5,
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    }
}

fn moving_config() -> PropagationConfig {
    PropagationConfig {
        distance_lowpass_hz: Some(12_000.0),
        ..dry_config()
    }
}

#[cfg(test)]
#[path = "audio/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "audio/async_tests.rs"]
mod async_tests;
