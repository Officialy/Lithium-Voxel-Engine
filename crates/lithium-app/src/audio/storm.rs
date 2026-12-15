//! Session-local storm presentation for the ordinary clipmap world.

mod acoustics;
mod geometry;
use super::StormKind;
use super::thunder_demo::{bank, dry_propagation, filtered_propagation, map};
use acoustics::Sources;
use anyhow::{Context, Result};
use glam::{DVec3, Vec3};
use lithium_atmosphere::lightning::{
    schedule::{ScheduleConfig, StormSchedule},
    thunder::{
        mapping::MappedThunder,
        motion::{MotionDescription, MotionUpdate, PathTransfer},
        playback::DeviceClockEpoch,
        prepared::{EventLimits, ListenerPose},
    },
};
use lithium_audio::acoustics::AcousticMaterials;
use lithium_audio::{
    AudioEngine,
    mixer::ListenerPose as Ear,
    thunder::{ThunderControl, ThunderError, ThunderVoice, ThunderVoiceLimits},
};
use lithium_core::{
    World,
    work::{self, Priority},
};
use lithium_render::storm_channels::{ChannelFrame, Channels};
use std::sync::Arc;

const MAX_SOURCES: usize = 32;
const LEAD_US: u64 = 250_000;
const NEAR_FIELD_M: f32 = 48.0;

struct Template {
    channels: Arc<Channels>,
    kind: StormKind,
    contact: Option<DVec3>,
    sound: MappedThunder,
    onset_us: u64,
    center: DVec3,
}

struct Active {
    id: u64,
    index: usize,
    anchor: DVec3,
    onset: u64,
    origin_frame: u64,
    sources: Sources,
    batches: u64,
    elapsed: std::time::Duration,
    worst: std::time::Duration,
    next_query: u64,
    description: MotionDescription,
    last_pose: ListenerPose,
    transfers: [PathTransfer; MAX_SOURCES],
}

pub(super) struct Storm {
    templates: [Template; 2],
    kind: StormKind,
    materials: AcousticMaterials,
    control: ThunderControl,
    epoch: DeviceClockEpoch,
    schedule: StormSchedule,
    active: Option<Active>,

    stopped: bool,
    capture: bool,
    growing: Option<(u64, work::Task<Result<Template>>)>,
}

fn pose(ear: Ear, anchor: DVec3) -> ListenerPose {
    ListenerPose {
        position_m: (ear.position - anchor).to_array(),
        right: (ear.rotation() * Vec3::X).as_dvec3().to_array(),
    }
}

fn enabled(serial: u64, storm: f32) -> bool {
    serial < 2 || storm >= 1.5
}

fn brightness(frame: u64, onset: u64, rate: u32) -> f32 {
    let Some(age) = frame.checked_sub(onset) else {
        return 0.0;
    };
    let t = age as f32 / rate as f32;
    if t >= 0.4 {
        return 0.0;
    }
    12.0 * (-t / 0.078).exp() * (1.0 - t / 0.4)
}

impl Storm {
    pub(super) fn install(engine: &mut AudioEngine, seed: u64, kind: StormKind) -> Result<Self> {
        let rate = engine.backend().sample_rate();
        let epoch = DeviceClockEpoch::new(0, 0, rate)?;
        let (bank, templates) = work::engine().install(Priority::Background, || -> Result<_> {
            Ok((
                bank(rate)?,
                [
                    Template::grow(seed, 0, seed, kind)?,
                    Template::grow(seed, 1, seed.wrapping_add(1), kind)?,
                ],
            ))
        })?;
        let schedule = StormSchedule::new(ScheduleConfig {
            lineage: seed,
            seed,
            first_time_us: 0,
            interval_us: 15_000_000,
            jitter_us: 2_000_000,
            max_due_per_poll: 1,
        })?;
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
        engine.install_thunder_voice(voice)?;
        Ok(Self {
            templates,
            kind,
            materials: engine.acoustic_materials().clone(),
            control,
            epoch,
            schedule,
            active: None,
            stopped: false,
            capture: engine.capture_output().is_some(),
            growing: None,
        })
    }

    fn start(&mut self, serial: u64, now_us: u64, world: &World, ear: Ear) -> Result<()> {
        let index = (serial % 2) as usize;
        let template = &self.templates[index];
        let rate = self.epoch.sample_rate_hz();
        let id = serial.checked_add(1).context("storm serial overflow")?;
        let origin = now_us
            .checked_add(LEAD_US)
            .context("storm clock overflow")?;
        let onset = self.epoch.frame_at(
            origin
                .checked_add(template.onset_us)
                .context("pulse overflow")?,
        )?;
        let angle = ear.yaw + if index == 0 { -0.22 } else { 0.32 };
        let distance = if index == 0 { 920.0 } else { 650.0 };
        let forward = DVec3::new(-f64::from(angle.sin()), 0., -f64::from(angle.cos()));
        let Some(anchor) = template.placement(world, ear.position, forward, distance) else {
            log::warn!("storm {id}: no unobstructed loaded contact");
            return Ok(());
        };
        let last_pose = pose(ear, anchor);
        let sources = Sources::new(
            world,
            &self.materials,
            ear.position,
            anchor,
            template.sound.emissions(),
        );
        let timer = std::time::Instant::now();
        let transfers = sources.paths(world, &self.materials, ear.position, anchor);
        let elapsed = timer.elapsed();
        let emissions = sources.emissions.as_slice();
        log::info!(
            "storm {id} {:?}: {} segments, {} direct, {} echoes, anchor {anchor:?}",
            template.kind,
            template.channels.len(),
            template.sound.emissions().len(),
            emissions.len() - template.sound.emissions().len()
        );
        self.control.prepare_moving(
            id,
            origin,
            emissions,
            last_pose,
            dry_propagation(),
            EventLimits {
                max_emissions: MAX_SOURCES,
                ..Default::default()
            },
        )?;
        let publish = (|| -> Result<_> {
            let description = MotionDescription::from_event(
                self.control
                    .staged_event(id)
                    .context("missing staged storm")?,
            )?;
            let update = MotionUpdate::prepare_description(
                &description,
                emissions,
                last_pose,
                filtered_propagation(),
                &transfers[..emissions.len()],
                rate / 20,
            )?;
            self.control.update_motion(id, update)?;
            self.control.publish(id)?;
            Ok(description)
        })();
        let description = match publish {
            Ok(value) => value,
            Err(error) => {
                self.control.cancel(id)?;
                return Err(error);
            }
        };
        log::info!(
            "storm event {id} template {index}, flash frame {onset}, {} sources, {} obstructed",
            emissions.len(),
            transfers.iter().filter(|t| t.pressure_gain < 1.0).count()
        );
        self.active = Some(Active {
            id,
            index,
            anchor,
            onset,
            description,
            origin_frame: self.epoch.frame_at(origin)?,
            sources,
            elapsed,
            worst: elapsed,
            batches: 1,
            last_pose,
            transfers,
            next_query: self
                .control
                .status()
                .next_device_frame
                .saturating_add(u64::from(rate / 20)),
        });
        Ok(())
    }

    pub(super) fn update(&mut self, world: &World, ear: Ear) {
        while let Some(done) = self.control.poll_completion() {
            log::info!("storm event {} retired ({:?})", done.id, done.reason);
            if let Some(active) = self.active.take() {
                log::info!(
                    "storm path batches {}, mean {:.3} ms, max {:.3} ms",
                    active.batches,
                    active.elapsed.as_secs_f64() * 1000. / active.batches as f64,
                    active.worst.as_secs_f64() * 1000.
                );
            }
        }
        if self.stopped {
            return;
        }
        if let Err(error) = self.advance(world, ear) {
            log::warn!("storm presentation stopped: {error:#}");
            self.stopped = true;
            if let Some(active) = self.active.as_ref() {
                let _ = self.control.cancel(active.id);
            }
        }
    }

    fn advance(&mut self, world: &World, ear: Ear) -> Result<()> {
        let status = self.control.status();
        if !status.ready {
            return Ok(());
        }
        let frame = status.next_device_frame;
        let rate = self.epoch.sample_rate_hz();
        let now = u64::try_from(u128::from(frame) * 1_000_000 / u128::from(rate))?;
        if let Some(active) = self.active.as_mut() {
            if frame < active.next_query {
                return Ok(());
            }
            active.next_query = frame.saturating_add(u64::from(rate / 20));

            let listener = pose(ear, active.anchor);
            let timer = std::time::Instant::now();
            let transfers =
                active
                    .sources
                    .paths(world, &self.materials, ear.position, active.anchor);
            let elapsed = timer.elapsed();
            active.batches += 1;
            active.elapsed += elapsed;
            active.worst = active.worst.max(elapsed);
            if listener == active.last_pose && transfers == active.transfers {
                return Ok(());
            }
            let emissions = active.sources.emissions.as_slice();
            let target = MotionUpdate::prepare_description(
                &active.description,
                emissions,
                listener,
                filtered_propagation(),
                &transfers[..emissions.len()],
                rate / 20,
            )?;
            match self.control.update_motion(active.id, target) {
                Ok(()) => {
                    active.last_pose = listener;
                    active.transfers = transfers;
                }
                Err(ThunderError::Backpressure | ThunderError::EpochRequired) => {}
                Err(error) => return Err(error.into()),
            }
            return Ok(());
        }
        // Only a due, weather-admitted event wakes the field solver.
        // Recheck weather on completion, since preparation can outlive a storm.
        if self.growing.is_none() {
            let Some(event) = self.schedule.poll(now)?.events.first().copied() else {
                return Ok(());
            };
            let serial = event.key.serial;
            if !enabled(serial, world.wind.storm(world.clock.step)) {
                return Ok(());
            }
            if serial < 2 {
                return self.start(serial, now, world, ear);
            }
            let kind = self.kind;
            self.growing = Some((
                serial,
                work::engine().spawn(Priority::Background, move || {
                    Template::grow(event.key.lineage, serial, event.source_seed, kind)
                }),
            ));
        }
        if let Some((_, task)) = &self.growing
            && !self.capture
            && !task.is_finished()
        {
            return Ok(());
        }
        if let Some((serial, task)) = self.growing.take() {
            let prepared = task.join().context("storm growth worker")?;
            if enabled(serial, world.wind.storm(world.clock.step)) {
                match prepared {
                    Ok(template) => {
                        self.templates[(serial % 2) as usize] = template;
                        self.start(serial, now, world, ear)?;
                    }
                    Err(error) => log::warn!("storm growth refused for serial {serial}: {error:#}"),
                }
            }
        }
        Ok(())
    }

    pub(super) fn flash(&self, eye: DVec3) -> (Vec3, Option<ChannelFrame>) {
        let Some(event) = &self.active else {
            return (Vec3::ZERO, None);
        };
        let status = self.control.status();
        let frame = status.next_device_frame;
        if self.stopped || !status.ready || frame < event.origin_frame {
            return (Vec3::ZERO, None);
        }
        let rate = self.epoch.sample_rate_hz();
        let template = &self.templates[event.index];
        let second = event
            .onset
            .saturating_add((u64::from(rate) * 92).div_ceil(1000));
        let intensity =
            brightness(frame, event.onset, rate) + 0.48 * brightness(frame, second, rate);
        if frame >= event.onset && intensity == 0. {
            return (Vec3::ZERO, None);
        }
        let direction = event.anchor - eye + template.center;
        let age_us = (frame - event.origin_frame) * 1_000_000 / u64::from(rate);
        (
            direction.as_vec3().normalize_or_zero() * intensity,
            Some(ChannelFrame {
                channels: Arc::clone(&template.channels),
                anchor: event.anchor,
                age_us,
                fired: frame >= event.onset,
                intensity,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_first_two_previews_bypass_weather() {
        for serial in 0..2 {
            assert!(enabled(serial, 1.0));
        }
        assert!(!enabled(2, 1.0));
        assert!(enabled(2, 4.5));
    }

    #[test]
    fn pulse_uses_device_time_and_does_not_reflash_after_a_stall() {
        for rate in [22_050, 44_100, 48_000, 96_000] {
            let onset = DeviceClockEpoch::new(0, 0, rate)
                .unwrap()
                .frame_at(273_011)
                .unwrap();
            assert_eq!(brightness(onset - 1, onset, rate), 0.0);
            let peak = brightness(onset, onset, rate);
            assert!(peak > brightness(onset + u64::from(rate / 20), onset, rate));
            assert_eq!(brightness(onset + u64::from(rate), onset, rate), 0.0);
        }
    }
}
