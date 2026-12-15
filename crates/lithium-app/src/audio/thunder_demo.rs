//! Opt-in audio demonstration hosted by the actual application sound engine.

use std::sync::Arc;

use anyhow::{Context, Result};
use lithium_atmosphere::lightning::laboratory::{DipoleConfig, DipoleDischarge};
use lithium_atmosphere::lightning::thunder::mapping::{
    MappedThunder, MappingConfig, MappingError, MappingLimits, SourcePalette,
};
use lithium_atmosphere::lightning::thunder::motion::{
    MotionDescription, MotionUpdate, PathTransfer,
};
use lithium_atmosphere::lightning::thunder::playback::DeviceClockEpoch;
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, EventLimits, ListenerPose, PreparedThunderBank, PropagationConfig, SourceKey,
    SourceKind,
};
use lithium_audio::AudioEngine;
use lithium_audio::mixer::ListenerPose as EngineListener;
use lithium_audio::thunder::{ThunderControl, ThunderError, ThunderVoice, ThunderVoiceLimits};
use lithium_core::work::{self, Priority};

const EVENT_ID: u64 = 1;
const CLAPS: [SourceKey; 1] = [SourceKey {
    kind: SourceKind::Clap,
    seed: 42,
}];
const ROLLS: [SourceKey; 2] = [
    SourceKey {
        kind: SourceKind::Roll,
        seed: 7,
    },
    SourceKey {
        kind: SourceKind::Roll,
        seed: 1234,
    },
];

/// All persistent data needed to steer one published event without its PCM owner.
pub(super) struct ThunderDemo {
    control: ThunderControl,
    description: MotionDescription,
    mapping: MappedThunder,
    initial_world_position: glam::DVec3,
    next_update_frame: u64,
    active: bool,
    last_listener: ListenerPose,
}

impl ThunderDemo {
    /// Synthesize and grow on the common work pool, then publish before install.
    /// This setup is called once before the interactive or offline frame loop.
    pub(super) fn install(
        engine: &mut AudioEngine,
        listener: EngineListener,
        seed: u64,
    ) -> Result<Self> {
        let rate = engine.backend().sample_rate();
        let (bank, mapping) =
            work::engine().install(Priority::Background, || prepare(seed, rate))?;
        let epoch = DeviceClockEpoch::new(0, 0, rate)?;
        let (mut control, voice) = ThunderVoice::new(
            bank,
            epoch,
            ThunderVoiceLimits {
                max_events: 1,
                max_commands: 8,
                max_bytes: 16 * 1024 * 1024,
                max_block_frames: 256,
            },
        )?;
        let pose = pose(listener, listener.position);
        control.prepare_moving(
            EVENT_ID,
            0,
            mapping.emissions(),
            pose,
            dry_propagation(),
            EventLimits {
                max_emissions: 32,
                ..EventLimits::default()
            },
        )?;
        let description = MotionDescription::from_event(
            control
                .staged_event(EVENT_ID)
                .context("staged thunder description")?,
        )?;
        let transfers = [PathTransfer::default(); 64];
        let initial = MotionUpdate::prepare_description(
            &description,
            mapping.emissions(),
            pose,
            filtered_propagation(),
            &transfers[..mapping.emissions().len()],
            (rate / 20).max(1),
        )?;
        control.update_motion(EVENT_ID, initial)?;
        control.publish(EVENT_ID)?;
        engine.install_thunder_voice(voice)?;
        log::info!(
            "thunder: field-grown demonstration seed {seed}, {} sources at {rate} Hz; camera-driven direct path",
            mapping.emissions().len()
        );
        Ok(Self {
            control,
            description,
            mapping,
            initial_world_position: listener.position,
            next_update_frame: u64::from(rate / 20),
            active: true,
            last_listener: pose,
        })
    }

    /// Drain owners on the control thread, then steer at most 20 times per audio second.
    pub(super) fn update(&mut self, listener: EngineListener) {
        while let Some(completion) = self.control.poll_completion() {
            log::info!(
                "thunder: event {} retired ({:?})",
                completion.id,
                completion.reason
            );
            self.active = false;
        }
        if !self.active {
            return;
        }
        let status = self.control.status();
        if !status.ready {
            // The voice safely mutes and retires the old-rate event. A one-shot
            // demonstration must not replay an already heard strike after reset.
            return;
        }
        if status.next_device_frame < self.next_update_frame {
            return;
        }
        let pose = pose(listener, self.initial_world_position);
        let rate = self.description.sample_rate_hz();
        self.next_update_frame = status
            .next_device_frame
            .saturating_add(u64::from(rate / 20));
        if pose == self.last_listener {
            return;
        }
        let transfers = [PathTransfer::default(); 64];
        let target = MotionUpdate::prepare_description(
            &self.description,
            self.mapping.emissions(),
            pose,
            filtered_propagation(),
            &transfers[..self.mapping.emissions().len()],
            (rate / 20).max(1),
        );
        match target
            .map_err(ThunderError::from)
            .and_then(|target| self.control.update_motion(EVENT_ID, target))
        {
            Ok(()) => self.last_listener = pose,
            Err(ThunderError::Backpressure | ThunderError::EpochRequired) => {}
            Err(error) => {
                log::warn!("thunder: listener target refused: {error}");
                if self.control.cancel(EVENT_ID).is_ok() {
                    self.active = false;
                }
            }
        }
    }
}

fn prepare(seed: u64, rate: u32) -> Result<(Arc<PreparedThunderBank>, MappedThunder)> {
    let discharge = DipoleDischarge::generate(DipoleConfig {
        seed,
        ..DipoleConfig::default()
    })?;
    let mapping = map(seed, discharge.graph(), &[discharge.pulse(30_000.0)?])?;
    Ok((bank(rate)?, mapping))
}

pub(super) fn map(
    seed: u64,
    graph: &lithium_atmosphere::lightning::graph::ChannelGraph,
    pulses: &[lithium_atmosphere::lightning::thunder::mapping::MappingPulse],
) -> Result<MappedThunder> {
    // Multiple return strokes and diagonal branches can exceed the single
    // stroke pressure budget. Reduce all source gains together on admission.
    let prepare = |pressure_scale| {
        MappedThunder::prepare(
            graph,
            pulses,
            SourcePalette {
                claps: &CLAPS,
                rolls: &ROLLS,
            },
            MappingConfig {
                cell_size_m: 500.0,
                max_edge_length_m: 80.0,
                clap_distance_m: 100.0,
                reference_heating_a2_s_m: 1.0e6,
                pressure_scale,
                max_total_pressure_gain: 4.0,
                seed,
            },
            MappingLimits {
                max_nodes: 192,
                max_pulses: pulses.len(),
                max_regions: if pulses.len() == 1 { 32 } else { 30 },
                max_edge_visits: 4096,
                max_bytes: 1024 * 1024,
            },
        )
    };
    let mut scale = 1.0;
    loop {
        match prepare(scale) {
            Err(MappingError::GainBudget) if pulses.len() > 1 && scale > 0.0625 => scale *= 0.5,
            result => return Ok(result?),
        }
    }
}

pub(super) fn bank(rate: u32) -> Result<Arc<PreparedThunderBank>> {
    let bank =
        PreparedThunderBank::prepare(rate, &[CLAPS[0], ROLLS[0], ROLLS[1]], BankLimits::default())?;
    Ok(Arc::new(bank))
}

pub(super) fn dry_propagation() -> PropagationConfig {
    PropagationConfig {
        near_distance_m: 200.0,
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    }
}

pub(super) fn filtered_propagation() -> PropagationConfig {
    PropagationConfig {
        distance_lowpass_hz: Some(12_000.0),
        ..dry_propagation()
    }
}

fn pose(listener: EngineListener, initial: glam::DVec3) -> ListenerPose {
    let relative = listener.position - initial + glam::DVec3::new(100.0, 2.0, 500.0);
    let right = listener.rotation() * glam::Vec3::X;
    ListenerPose {
        position_m: relative.to_array(),
        right: right.as_dvec3().to_array(),
    }
}
