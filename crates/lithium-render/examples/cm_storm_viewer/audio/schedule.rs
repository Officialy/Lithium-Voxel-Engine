//! Explicit strike preparation/publication, separate from allocation-free polling.

use lithium_atmosphere::lightning::thunder::prepared::{EventLimits, ListenerPose};

use super::*;

impl AudioHost {
    /// Begin or retry one explicit start intent after the previous owner retires.
    ///
    /// Initial queries return `Preparing` without publishing a voice. Poll collects
    /// them without waiting; retry this method to prepare and publish the event.
    /// Only this explicit start command allocates a new playback owner.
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
        self.next_id
            .checked_add(1)
            .ok_or(AudioHostError::EventIds)?;
        if !self.preparing {
            listener.pose(self.mapping.anchor_cm())?;
            self.preparing = true;
            if let Err(error) = self.admit_target(listener, query) {
                self.preparing = false;
                return Err(error);
            }
        }
        self.poll(listener, query)?;
        let Some(targets) = self.ready_start else {
            return Ok(StartOutcome::Preparing);
        };
        let target = self
            .desired
            .expect("ready initial paths retain their admitted target");
        self.publish_start(target, targets)
    }

    /// Explicit manual capture only: finish initial paths before scheduling sound.
    /// The device cursor does not advance while this method waits for query work.
    pub fn start_offline(
        &mut self,
        listener: ListenerSample,
        query: &CmAcousticQuery<'_>,
    ) -> Result<StartOutcome> {
        if !matches!(self.backend, Backend::Manual(_)) {
            return Err(AudioHostError::NotManual);
        }
        loop {
            let outcome = self.start(listener, query)?;
            if outcome != StartOutcome::Preparing {
                return Ok(outcome);
            }
            self.poll_offline(listener, query)?;
        }
    }

    fn publish_start(&mut self, target: Target, targets: Targets) -> Result<StartOutcome> {
        let pose = target.listener.pose(self.mapping.anchor_cm())?;
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or(AudioHostError::EventIds)?;
        let status = self.clock();
        // A slow worker spends no scheduling lead: both media get this same fresh origin.
        let instant =
            clock::schedule_after(self.control.epoch(), status.next_device_frame, LEAD_US)?;
        let next_update_frame = status
            .next_device_frame
            .checked_add(self.update_interval())
            .ok_or(ClockError::Overflow)?;
        let id = self.next_id;
        let mut initial_emissions = [self.mapping.emissions()[0]; MAX_COMPONENTS];
        for ((initial, emission), transfer) in initial_emissions
            .iter_mut()
            .zip(self.mapping.emissions())
            .zip(targets.transfers)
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
        self.preparing = false;
        self.ready_start = None;
        self.completion = None;
        self.paths = targets.paths;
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
                self.refresh();
                Ok(StartOutcome::RestartRequired)
            }
            ThunderError::Backpressure => {
                self.preparing = false;
                self.ready_start = None;
                self.desired = None;
                self.pending = None;
                self.worker.cancel_pending();
                self.paths.pending = false;
                Ok(StartOutcome::Backpressure)
            }
            other => Err(other.into()),
        }
    }
}
