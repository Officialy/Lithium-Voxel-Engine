//! One bounded thunder voice shared by hardware playback and manual Kira capture.

use std::sync::Arc;

use lithium_atmosphere::lightning::thunder::{
    mapping::MappedThunder,
    motion::{MotionUpdate, PathTransfer},
    playback::DeviceClockEpoch,
    prepared::{
        BankLimits, EventLimits, ListenerPose, PreparedThunderBank, PropagationConfig, SourceKey,
        SourceKind,
    },
};
use lithium_audio::{
    cm_acoustics::{
        CmAcousticBudget, CmAcousticCache, CmAcousticCacheLimits, CmAcousticIdentity,
        CmAcousticPoint, CmAcousticQuery,
    },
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

#[path = "audio/types.rs"]
mod types;
pub(super) use types::{
    AudioHostError, AudioReport, HostStatus, ListenerSample, PathStatus, Readiness, StartOutcome,
    StrikeSchedule,
};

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
    listener: ListenerSample,
    identity: CmAcousticIdentity,
    paths: PathStatus,
}

/// Main-thread owner: construct before the frame loop, then poll and render blocks.
pub(super) struct AudioHost {
    // Fields drop in declaration order: stop backend callbacks before control.
    backend: Backend,
    control: ThunderControl,
    mapping: Arc<MappedThunder>,
    source_points: [Option<CmAcousticPoint>; MAX_COMPONENTS],
    cache: CmAcousticCache,
    transfers: [PathTransfer; MAX_COMPONENTS],
    schedule: Option<StrikeSchedule>,
    active: bool,
    completion: Option<ThunderCompletion>,
    paused: bool,
    initial_rate: u32,
    initial_revision: u32,
    next_id: u64,
    next_update_frame: u64,
    last_listener: Option<ListenerSample>,
    last_identity: Option<CmAcousticIdentity>,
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
            source_points,
            cache: CmAcousticCache::new(CmAcousticCacheLimits::default())?,
            transfers: [MUTED; MAX_COMPONENTS],
            schedule: None,
            active: false,
            completion: None,
            paused: false,
            initial_rate: rate,
            initial_revision,
            next_id: 1,
            next_update_frame: 0,
            last_listener: None,
            last_identity: None,
            pending: None,
            paths: PathStatus::default(),
            counters: AudioReport {
                voice_baseline_bytes: baseline,
                ..AudioReport::default()
            },
        })
    }

    /// Publish one future event only after the previous owner was fully reclaimed.
    pub fn start(
        &mut self,
        listener: ListenerSample,
        query: &CmAcousticQuery<'_>,
    ) -> Result<StartOutcome> {
        self.refresh();
        if self.paused {
            return Ok(StartOutcome::RestartRequired);
        }
        if self.active {
            return Ok(StartOutcome::Busy);
        }
        let pose = listener.pose(self.mapping.anchor_cm())?;
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or(AudioHostError::EventIds)?;
        // Trace before choosing the future deadline; a slow path query spends no lead.
        let paths = self.trace_paths(listener.position, query)?;
        let status = self.clock();
        let instant =
            clock::schedule_after(self.control.epoch(), status.next_device_frame, LEAD_US)?;
        let next_update_frame = status
            .next_device_frame
            .checked_add(self.update_interval())
            .ok_or(ClockError::Overflow)?;
        let id = self.next_id;
        // An unknown initial path must be silent from its very first sample,
        // including pulses born before the first moving-parameter ramp finishes.
        let mut initial_emissions = [self.mapping.emissions()[0]; MAX_COMPONENTS];
        for ((initial, emission), transfer) in initial_emissions
            .iter_mut()
            .zip(self.mapping.emissions())
            .zip(self.transfers)
        {
            *initial = *emission;
            initial.gain *= transfer.pressure_gain;
        }
        if let Err(error) = self.control.prepare_moving(
            id,
            instant.simulation_us,
            &initial_emissions[..self.mapping.emissions().len()],
            pose,
            dry_config(),
            EventLimits {
                max_emissions: MAX_COMPONENTS,
                max_bytes: 8 << 20,
            },
        ) {
            return self.start_error(error);
        }
        let result = self
            .initial_update(id, pose)
            .and_then(|()| self.control.publish(id).map_err(AudioHostError::from));
        if let Err(error) = result {
            self.control.cancel(id)?;
            return match error {
                AudioHostError::Thunder(error) => self.start_error(error),
                other => Err(other),
            };
        }
        let schedule = StrikeSchedule {
            id,
            start_simulation_us: instant.simulation_us,
            start_device_frame: instant.device_frame,
            sample_rate_hz: self.initial_rate,
            rate_revision: status.rate_revision,
        };
        self.next_id = next_id;
        self.schedule = Some(schedule);
        self.active = true;
        self.completion = None;
        self.paths = paths;
        self.last_listener = Some(listener);
        self.last_identity = Some(query.identity());
        self.pending = None;
        self.next_update_frame = next_update_frame;
        self.counters.starts = self.counters.starts.saturating_add(1);
        Ok(StartOutcome::Started(schedule))
    }

    fn initial_update(&mut self, id: u64, pose: ListenerPose) -> Result<()> {
        let description = self
            .control
            .motion_description(id)
            .ok_or(AudioHostError::MissingDescription)?;
        let update = MotionUpdate::prepare_description(
            description,
            self.mapping.emissions(),
            pose,
            moving_config(),
            &self.transfers[..self.mapping.emissions().len()],
            self.initial_rate.div_ceil(20),
        )?;
        self.control.update_motion(id, update)?;
        Ok(())
    }

    fn start_error(&mut self, error: ThunderError) -> Result<StartOutcome> {
        match error {
            ThunderError::EpochRequired => {
                self.paused = true;
                Ok(StartOutcome::RestartRequired)
            }
            ThunderError::Backpressure => Ok(StartOutcome::Backpressure),
            other => Err(other.into()),
        }
    }

    /// Retire owners and submit at most 20 changed-pose targets per sample second.
    pub fn poll(
        &mut self,
        listener: ListenerSample,
        query: &CmAcousticQuery<'_>,
    ) -> Result<HostStatus> {
        self.refresh();
        if self.active && !self.paused {
            self.publish_pending()?;
            let status = self.clock();
            if !self.paused
                && status.next_device_frame >= self.next_update_frame
                && (self.last_listener != Some(listener)
                    || self.last_identity != Some(query.identity()))
            {
                let pose = listener.pose(self.mapping.anchor_cm())?;
                self.next_update_frame = status
                    .next_device_frame
                    .checked_add(self.update_interval())
                    .ok_or(ClockError::Overflow)?;
                let paths = self.trace_paths(listener.position, query)?;
                let id = self
                    .schedule
                    .expect("an active event retains its common schedule")
                    .id;
                let description = self
                    .control
                    .motion_description(id)
                    .ok_or(AudioHostError::MissingDescription)?;
                let update = MotionUpdate::prepare_description(
                    description,
                    self.mapping.emissions(),
                    pose,
                    moving_config(),
                    &self.transfers[..self.mapping.emissions().len()],
                    self.initial_rate.div_ceil(20),
                )?;
                self.pending = Some(PendingMotion {
                    update,
                    listener,
                    identity: query.identity(),
                    paths,
                });
                self.publish_pending()?;
            }
        }
        self.refresh();
        Ok(self.status())
    }

    fn publish_pending(&mut self) -> Result<()> {
        let Some(pending) = self.pending.take() else {
            return Ok(());
        };
        let id = self
            .schedule
            .expect("pending motion belongs to an active schedule")
            .id;
        match self.control.update_motion(id, pending.update) {
            Ok(()) => {
                self.last_listener = Some(pending.listener);
                self.last_identity = Some(pending.identity);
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

    fn trace_paths(
        &mut self,
        listener: CmAcousticPoint,
        query: &CmAcousticQuery<'_>,
    ) -> Result<PathStatus> {
        self.cache.retain_identity(query.identity());
        let mut budget =
            CmAcousticBudget::new(self.mapping.emissions().len(), MAX_COMPONENTS * 4096, 4096)?;
        let mut status = PathStatus::default();
        for index in 0..self.mapping.emissions().len() {
            let source = self.source_points[index]
                .expect("every admitted emission has a prepared Q12 source point");
            match self.cache.trace(query, listener, source, &mut budget) {
                Ok(path) => {
                    self.transfers[index] = path.path.transfer;
                    status.known += 1;
                }
                Err(reason) => {
                    self.transfers[index] = MUTED;
                    status.muted += 1;
                    status.first_unavailable.get_or_insert(reason);
                }
            }
        }
        self.counters.path_updates = self.counters.path_updates.saturating_add(1);
        self.counters.path_queries = self
            .counters
            .path_queries
            .saturating_add(budget.paths_used() as u64);
        self.counters.tree_probes = self
            .counters
            .tree_probes
            .saturating_add(budget.probes_charged() as u64);
        self.counters.unavailable_queries = self
            .counters
            .unavailable_queries
            .saturating_add(status.muted as u64);
        Ok(status)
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
            self.completion = Some(completion);
            self.counters.completions = self.counters.completions.saturating_add(1);
        }
        let clock = self.clock();
        if clock.rate_revision != self.initial_revision
            || clock.sample_rate_hz != Some(self.initial_rate)
            || !clock.ready
            || !clock.reset_acknowledged
        {
            self.paused = true;
            self.pending = None;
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
            completion: self.completion,
            paths: self.paths,
        }
    }

    /// Reservations remain busy through completion until a host poll retires them.
    pub fn is_busy(&self) -> bool {
        self.control.budget().reserved_events != 0
    }

    /// Current voice accounting, including completed owners awaiting retirement.
    pub fn budget(&self) -> ThunderBudget {
        self.control.budget()
    }

    /// Snapshot cumulative work without allocation; bank bytes are inside voice bytes.
    pub fn report(&self) -> AudioReport {
        let budget = self.control.budget();
        AudioReport {
            cache_hits: self.cache.hits(),
            cache_misses: self.cache.misses(),
            cache_bytes: self.cache.allocated_bytes(),
            voice_bytes: budget.total_bytes(),
            reserved_events: budget.reserved_events,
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
