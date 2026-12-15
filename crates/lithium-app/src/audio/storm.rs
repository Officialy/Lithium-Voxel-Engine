//! Session-local intracloud presentation for the ordinary clipmap world.

use super::thunder_demo::{bank, dry_propagation, filtered_propagation, map};
use anyhow::{Context, Result};
use glam::{DVec3, Vec3};
use lithium_atmosphere::lightning::{
    laboratory::{DipoleConfig, DipoleDischarge},
    record::{AcceptedEvent, RecordLimits},
    schedule::{EventKey, ScheduleConfig, StormSchedule},
    thunder::{
        mapping::MappedThunder,
        motion::{MotionDescription, MotionUpdate, PathTransfer},
        playback::DeviceClockEpoch,
        prepared::{EventLimits, ListenerPose},
    },
};
use lithium_audio::{
    AudioEngine,
    mixer::ListenerPose as Ear,
    thunder::{ThunderControl, ThunderError, ThunderVoice, ThunderVoiceLimits},
};
use lithium_core::{
    Ray, World,
    raycast::MAX_TOTAL_ITERATIONS,
    work::{self, Priority},
};

const MAX_SOURCES: usize = 32;
const LEAD_US: u64 = 250_000;
const NEAR_FIELD_M: f32 = 48.0;

struct Template {
    sound: MappedThunder,
    onset_us: u64,
    center: DVec3,
}

impl Template {
    fn grow(lineage: u64, serial: u64, seed: u64) -> Result<Self> {
        let discharge = DipoleDischarge::generate(DipoleConfig {
            seed,
            ..Default::default()
        })?;
        let event = AcceptedEvent::capture(
            EventKey { lineage, serial },
            seed,
            [1, 0, 0, 0],
            discharge.graph(),
            &[discharge.pulse(30_000.0)?],
            RecordLimits::default(),
        )?;
        let sound = map(seed, event.graph(), event.pulses())?;
        let mut center = DVec3::ZERO;
        let mut weight = 0.0;
        for source in sound.emissions() {
            let power = f64::from(source.gain).powi(2);
            center += DVec3::from_array(source.position_m) * power;
            weight += power;
        }
        anyhow::ensure!(weight > 0.0, "empty discharge");
        Ok(Self {
            sound,
            onset_us: event.pulses()[0].onset_time_us,
            center: center / weight,
        })
    }
}

struct Active {
    id: u64,
    index: usize,
    anchor: DVec3,
    onset: u64,
    next_query: u64,
    description: MotionDescription,
    last_pose: ListenerPose,
    transfers: [PathTransfer; MAX_SOURCES],
}

pub(super) struct Storm {
    templates: [Template; 2],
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

// A local first-hit approximation for the legacy clipmap. Its coarsest
// unloaded cells read as air. This cannot certify a physical ground contact.
fn paths(
    world: &World,
    ear: Ear,
    anchor: DVec3,
    template: &Template,
) -> [PathTransfer; MAX_SOURCES] {
    let mut transfers = [PathTransfer::default(); MAX_SOURCES];
    for (slot, source) in transfers.iter_mut().zip(template.sound.emissions()) {
        let delta = (anchor - ear.position + DVec3::from_array(source.position_m)).as_vec3();
        *slot = transfer(world, ear.position, delta);
    }
    transfers
}

fn transfer(world: &World, eye: DVec3, delta: Vec3) -> PathTransfer {
    let mut slot = PathTransfer::default();
    let distance = delta.length().min(NEAR_FIELD_M);
    if distance <= 0.01 {
        return slot;
    }
    let result = world.trace(Ray::from_world(eye, delta), 0.0, distance);
    if result.iterations >= MAX_TOTAL_ITERATIONS {
        slot.pressure_gain = 0.0;
    } else if result.hit.is_some() {
        slot = PathTransfer {
            pressure_gain: 0.38,
            lowpass_hz: Some(950.0),
        };
    }
    slot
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
    pub(super) fn install(engine: &mut AudioEngine, seed: u64) -> Result<Self> {
        let rate = engine.backend().sample_rate();
        let epoch = DeviceClockEpoch::new(0, 0, rate)?;
        let (bank, templates) = work::engine().install(Priority::Background, || -> Result<_> {
            Ok((
                bank(rate)?,
                [
                    Template::grow(seed, 0, seed)?,
                    Template::grow(seed, 1, seed.wrapping_add(1))?,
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
        let anchor = ear.position
            + DVec3::new(-f64::from(angle.sin()), 0.0, -f64::from(angle.cos())) * distance;
        let last_pose = pose(ear, anchor);
        let transfers = paths(world, ear, anchor, template);
        let emissions = template.sound.emissions();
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
            self.active = None;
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
            let template = &self.templates[active.index];
            let listener = pose(ear, active.anchor);
            let transfers = paths(world, ear, active.anchor, template);
            if listener == active.last_pose && transfers == active.transfers {
                return Ok(());
            }
            let emissions = template.sound.emissions();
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
            self.growing = Some((
                serial,
                work::engine().spawn(Priority::Background, move || {
                    Template::grow(event.key.lineage, serial, event.source_seed)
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

    pub(super) fn flash(&self, eye: DVec3) -> Vec3 {
        let Some(event) = &self.active else {
            return Vec3::ZERO;
        };
        let status = self.control.status();
        if self.stopped || !status.ready {
            return Vec3::ZERO;
        }
        let direction = event.anchor - eye + self.templates[event.index].center;
        direction.as_vec3().normalize_or_zero()
            * brightness(
                status.next_device_frame,
                event.onset,
                self.epoch.sample_rate_hz(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{IVec3, UVec3};
    use lithium_core::config::{LevelConfig, WorldConfig};

    #[test]
    fn unchanged_listener_responds_to_wall_add_and_remove() {
        let mut cfg = WorldConfig::from_levels(vec![LevelConfig {
            dims: UVec3::splat(4),
            max_trace_distance: f32::INFINITY,
        }]);
        cfg.brick_pool_capacity = 64;
        let mut world = lithium_core::testutil::world(cfg);
        world
            .recenter_level(0, IVec3::ZERO, &mut Default::default())
            .unwrap();
        let eye = DVec3::splat(0.03125);
        let ray = Vec3::X * 500.0;
        let wall = IVec3::new(16, 0, 0);
        let open = transfer(&world, eye, ray);
        assert_eq!(open, PathTransfer::default());
        world.set_voxel(0, wall, 1).unwrap();
        let blocked = transfer(&world, eye, ray);
        assert!(blocked.pressure_gain < open.pressure_gain && blocked.lowpass_hz.is_some());
        assert_eq!(transfer(&world, eye, Vec3::X * 0.5), open);
        world.set_voxel(0, wall, 0).unwrap();
        assert_eq!(transfer(&world, eye, ray), open);
    }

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
