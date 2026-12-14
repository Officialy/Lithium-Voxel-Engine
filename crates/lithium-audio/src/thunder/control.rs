//! Worker/control endpoint. Owner allocation, rejection and destruction live here.

use lithium_atmosphere::lightning::thunder::prepared::{
    EventLimits, ListenerPose, PropagationConfig, TextureEmission,
};
use rtrb::PushError;

use super::*;

impl ThunderControl {
    /// Read the latest callback cursor and packed rate request without blocking it.
    ///
    /// The cursor can advance immediately after this snapshot. Publication is
    /// checked again by the callback, and a late event is returned explicitly.
    pub fn status(&self) -> ThunderStatus {
        // Reading acknowledgement first acquires the preceding packed revision
        // write, so a reset acknowledgement cannot report its prior revision.
        let reset_ack = self.shared.reset_ack.load(Ordering::Acquire);
        let packed = self.shared.requested.load(Ordering::Acquire);
        let rate_revision = (packed >> 32) as u32;
        let sample_rate_bits = packed as u32;
        ThunderStatus {
            next_device_frame: self.shared.next_frame.load(Ordering::Acquire),
            sample_rate_hz: supported_rate(sample_rate_bits),
            sample_rate_bits,
            rate_revision,
            ready: self.shared.accepted_revision.load(Ordering::Acquire) == rate_revision,
            reset_acknowledged: self
                .pending_reset_token
                .is_none_or(|token| reset_ack >= token),
        }
    }

    /// Current exact simulation/device correspondence; explicit resets replace it.
    pub fn epoch(&self) -> DeviceClockEpoch {
        self.epoch
    }

    /// The immutable source bank used for new preparations and moving updates.
    pub fn bank(&self) -> &Arc<PreparedThunderBank> {
        &self.bank
    }

    /// Complete retained accounting, including unpublished and uncollected owners.
    pub fn budget(&self) -> ThunderBudget {
        ThunderBudget {
            fixed_bytes: self.fixed_bytes,
            shared_bank_bytes: bank_bytes(&self.bank),
            retained_event_bytes: self.retained_event_bytes,
            reserved_events: self.reservations.iter().flatten().count(),
            unpublished_events: self
                .reservations
                .iter()
                .flatten()
                .filter(|r| r.staged.is_some())
                .count(),
            max_bytes: self.limits.max_bytes,
        }
    }

    /// Prepare and reserve an unpublished fixed-listener event on this thread.
    ///
    /// The remaining complete budget limits temporary conversion overlap as
    /// well as final retained copies. Failure releases all temporary work and
    /// consumes no event slot. Call `publish` when its result should become audible.
    pub fn prepare(
        &mut self,
        id: u64,
        simulation_time_us: u64,
        emissions: &[TextureEmission],
        listener: ListenerPose,
        propagation: PropagationConfig,
        limits: EventLimits,
    ) -> Result<(), ThunderError> {
        self.prepare_inner(
            id,
            simulation_time_us,
            emissions,
            listener,
            propagation,
            limits,
            false,
        )
    }

    /// Prepare dry sources with bounded moving-listener filter/cursor state.
    ///
    /// Set `propagation.distance_lowpass_hz` to `None`; a worker's `MotionUpdate`
    /// supplies subsequent air/material filtering. The native B source is shared.
    pub fn prepare_moving(
        &mut self,
        id: u64,
        simulation_time_us: u64,
        emissions: &[TextureEmission],
        listener: ListenerPose,
        propagation: PropagationConfig,
        limits: EventLimits,
    ) -> Result<(), ThunderError> {
        self.prepare_inner(
            id,
            simulation_time_us,
            emissions,
            listener,
            propagation,
            limits,
            true,
        )
    }

    // Fixed and moving preparation share one admission calculation and reservation.
    #[allow(clippy::too_many_arguments)]
    fn prepare_inner(
        &mut self,
        id: u64,
        simulation_time_us: u64,
        emissions: &[TextureEmission],
        listener: ListenerPose,
        propagation: PropagationConfig,
        mut limits: EventLimits,
        moving: bool,
    ) -> Result<(), ThunderError> {
        self.require_ready()?;
        if self
            .reservations
            .iter()
            .flatten()
            .any(|reservation| reservation.id == id)
        {
            return Err(ThunderError::DuplicateId);
        }
        let slot = self
            .reservations
            .iter()
            .position(Option::is_none)
            .ok_or(ThunderError::EventCapacity)?;
        let first_frame = self.epoch.frame_at(simulation_time_us)?;
        let overhead = size_of::<PlaybackOwner>() - size_of::<OwnedThunderEvent>()
            + if moving {
                size_of::<MovingThunderState>()
            } else {
                0
            };
        let available = self
            .limits
            .max_bytes
            .checked_sub(self.budget().total_bytes())
            .and_then(|bytes| bytes.checked_sub(overhead))
            .ok_or(ThunderError::MemoryBudget)?;
        limits.max_bytes = limits.max_bytes.min(available);
        let event = OwnedThunderEvent::prepare(
            Arc::clone(&self.bank),
            emissions,
            listener,
            propagation,
            limits,
        )?;
        first_frame
            .checked_add(event.end_frame())
            .ok_or(ThunderError::FrameOverflow)?;
        if let Some(arrival) = event.earliest_arrival_frame() {
            let absolute = first_frame
                .checked_add(arrival)
                .ok_or(ThunderError::FrameOverflow)?;
            if absolute < self.status().next_device_frame {
                return Err(ThunderError::Late);
            }
        }
        let motion_description = if moving {
            Some(MotionDescription::from_event(&event)?)
        } else {
            None
        };
        let moving = if moving {
            Some(Box::new(MovingThunderState::new(&event)?))
        } else {
            None
        };
        if let Some(state) = &moving {
            first_frame
                .checked_add(state.end_frame())
                .ok_or(ThunderError::FrameOverflow)?;
        }
        let bytes = event.allocated_bytes() + overhead;
        self.reservations[slot] = Some(Reservation {
            id,
            first_frame,
            revision: self.revision,
            bytes,
            staged: Some(Box::new(PlaybackOwner { event, moving })),
            motion_description,
        });
        self.retained_event_bytes += bytes;
        Ok(())
    }

    /// Publish an admitted owner without waiting. Full queues leave it staged.
    pub fn publish(&mut self, id: u64) -> Result<(), ThunderError> {
        self.require_ready()?;
        if self.commands.is_full() {
            return Err(ThunderError::Backpressure);
        }
        let slot = self.slot(id)?;
        let reservation = self.reservations[slot]
            .as_mut()
            .ok_or(ThunderError::UnknownId)?;
        let owner = reservation
            .staged
            .take()
            .ok_or(ThunderError::AlreadyPublished)?;
        let command = Command::Publish {
            slot,
            active: Active {
                id,
                revision: reservation.revision,
                first_frame: reservation.first_frame,
                owner,
                retirement: None,
            },
        };
        match self.commands.push(command) {
            Ok(()) => Ok(()),
            Err(PushError::Full(Command::Publish { active, .. })) => {
                reservation.staged = Some(active.owner);
                Err(ThunderError::Backpressure)
            }
            // `push` returns exactly the command it was given; no other variant
            // can occur, and only the control thread can enter this branch.
            Err(_) => unreachable!("publication failure returns its publication"),
        }
    }

    /// Cancel locally staged work immediately, or queue cancellation for playback.
    ///
    /// Published owners are released only by `poll_completion`. Unpublished
    /// cancellation releases the reservation and all its resources on this thread.
    pub fn cancel(&mut self, id: u64) -> Result<(), ThunderError> {
        let slot = self.slot(id)?;
        if self.reservations[slot]
            .as_ref()
            .is_some_and(|r| r.staged.is_some())
        {
            if let Some(reservation) = self.reservations[slot].take() {
                self.retained_event_bytes -= reservation.bytes;
            }
            return Ok(());
        }
        self.send(Command::Cancel { slot, id })
    }

    /// Apply a worker-validated target to staged state, or queue bounded Copy data.
    pub fn update_motion(&mut self, id: u64, update: MotionUpdate) -> Result<(), ThunderError> {
        self.require_ready()?;
        let slot = self.slot(id)?;
        let reservation = self.reservations[slot]
            .as_mut()
            .ok_or(ThunderError::UnknownId)?;
        if reservation.motion_description.is_none() {
            return Err(ThunderError::NotMoving);
        }
        if let Some(owner) = reservation.staged.as_mut() {
            let moving = owner.moving.as_mut().ok_or(ThunderError::NotMoving)?;
            let mut candidate = (**moving).clone();
            candidate.apply_update(&update, 0)?;
            reservation
                .first_frame
                .checked_add(candidate.end_frame())
                .ok_or(ThunderError::FrameOverflow)?;
            **moving = candidate;
            return Ok(());
        }
        self.send(Command::Motion { slot, id, update })
    }

    /// Borrow a staged immutable event to compute its first moving target.
    ///
    /// After publication use `motion_description` on the worker; callback
    /// owners are not borrowed.
    pub fn staged_event(&self, id: u64) -> Option<&OwnedThunderEvent> {
        self.reservations
            .iter()
            .flatten()
            .find(|r| r.id == id)
            .and_then(|r| r.staged.as_ref())
            .map(|owner| &owner.event)
    }

    /// Immutable source identity and rate metadata retained after publication.
    ///
    /// `MotionUpdate::prepare_description` computes subsequent targets from this
    /// snapshot without retaining a second PCM owner on the worker.
    pub fn motion_description(&self, id: u64) -> Option<&MotionDescription> {
        self.reservations
            .iter()
            .flatten()
            .find(|r| r.id == id)
            .and_then(|reservation| reservation.motion_description.as_ref())
    }

    /// Consume one completion and destroy its owner on this control thread.
    ///
    /// A slot and its byte charge remain occupied until this acknowledgement.
    /// This method may deallocate and must never be called from an audio callback.
    pub fn poll_completion(&mut self) -> Option<ThunderCompletion> {
        let retired = self.retired.pop().ok()?;
        let reservation = self.reservations[retired.slot]
            .take()
            .expect("every returned owner retains its reservation until acknowledgement");
        let completion = ThunderCompletion {
            id: retired.active.id,
            reason: retired
                .active
                .retirement
                .expect("only terminal owners enter retirement"),
            released_bytes: reservation.bytes,
        };
        self.retained_event_bytes -= reservation.bytes;
        drop(retired);
        Some(completion)
    }

    /// Request a block-boundary mute/cancel and a new explicit epoch handshake.
    ///
    /// Staged owners are cancelled locally after the reset command is admitted.
    /// Poll until `status().reset_acknowledged` is true and `ready` is false,
    /// collect all completions, then prepare a matching bank and call
    /// `install_epoch`. Repeated requests before installation are idempotent.
    pub fn request_reset(&mut self) -> Result<(), ThunderError> {
        if self.commands.is_abandoned() {
            return Err(ThunderError::Disconnected);
        }
        if self.pending_reset_token.is_some() {
            return Ok(());
        }
        let token = self.next_reset_token;
        let next_token = token
            .checked_add(1)
            .ok_or(ThunderError::ResetTokensExhausted)?;
        self.send(Command::Reset { token })?;
        self.next_reset_token = next_token;
        self.pending_reset_token = Some(token);
        // No preparation may race ahead of our own queued reset. Zero is never
        // a valid device revision, so readiness stays disabled until install.
        self.revision = 0;
        for reservation in &mut self.reservations {
            if reservation.as_ref().is_some_and(|r| r.staged.is_some())
                && let Some(reservation) = reservation.take()
            {
                self.retained_event_bytes -= reservation.bytes;
            }
        }
        Ok(())
    }

    /// Install worker-prepared sources after all old reservations were reclaimed.
    ///
    /// The callback validates the request revision again. It preserves its
    /// monotonic frame cursor; `epoch` binds simulation time to that cursor using
    /// the host's chosen correspondence. Preparation stays disabled until ack.
    /// Both old and new banks are charged during their control-side overlap.
    pub fn install_epoch(
        &mut self,
        bank: Arc<PreparedThunderBank>,
        epoch: DeviceClockEpoch,
    ) -> Result<(), ThunderError> {
        if self.reservations.iter().any(Option::is_some) {
            return Err(ThunderError::OwnersRetained);
        }
        let status = self.status();
        if status.rate_revision == u32::MAX {
            return Err(ThunderError::DeviceRevisionsExhausted);
        }
        if status.ready || !status.reset_acknowledged {
            return Err(ThunderError::EpochRequired);
        }
        if status.sample_rate_hz != Some(bank.sample_rate_hz())
            || bank.sample_rate_hz() != epoch.sample_rate_hz()
        {
            return Err(ThunderError::SampleRateMismatch);
        }
        let overlap = if Arc::ptr_eq(&bank, &self.bank) {
            0
        } else {
            bank_bytes(&self.bank)
        };
        if self.fixed_bytes + bank_bytes(&bank) + overlap > self.limits.max_bytes {
            return Err(ThunderError::MemoryBudget);
        }
        self.send(Command::InstallEpoch {
            revision: status.rate_revision,
            epoch,
        })?;
        self.bank = bank;
        self.epoch = epoch;
        self.revision = status.rate_revision;
        self.pending_reset_token = None;
        Ok(())
    }

    fn slot(&self, id: u64) -> Result<usize, ThunderError> {
        self.reservations
            .iter()
            .position(|r| r.as_ref().is_some_and(|r| r.id == id))
            .ok_or(ThunderError::UnknownId)
    }

    fn require_ready(&self) -> Result<(), ThunderError> {
        if self.commands.is_abandoned() {
            return Err(ThunderError::Disconnected);
        }
        let status = self.status();
        if !status.ready || status.rate_revision != self.revision {
            return Err(ThunderError::EpochRequired);
        }
        Ok(())
    }

    fn send(&mut self, command: Command) -> Result<(), ThunderError> {
        if self.commands.is_abandoned() {
            return Err(ThunderError::Disconnected);
        }
        self.commands
            .push(command)
            .map_err(|_| ThunderError::Backpressure)
    }
}
