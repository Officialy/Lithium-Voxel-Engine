//! Callback-only moves and arithmetic. No source owner is destroyed here.

use rtrb::PushError;

use super::*;
use crate::voice::{StereoFrame, Voice};

impl Voice for ThunderVoice {
    fn set_sample_rate(&mut self, sample_rate: f32) {
        let bits = sample_rate.to_bits();
        if bits != self.requested_rate_bits {
            self.begin_reset(bits, CompletionReason::EpochChanged);
        }
    }

    fn render(&mut self, out: &mut [StereoFrame]) {
        self.flush_retired();
        self.read_commands();
        self.flush_retired();
        self.order.clear();
        for (index, active) in self.slots.iter().enumerate() {
            if active
                .as_ref()
                .is_some_and(|active| active.retirement.is_none())
            {
                self.order.push(index);
            }
        }
        self.order.sort_unstable_by_key(|index| {
            self.slots[*index]
                .as_ref()
                .map_or(u64::MAX, |active| active.id)
        });
        for output in out.chunks_mut(self.scratch.len()) {
            let Some(end_frame) = self.next_frame.checked_add(output.len() as u64) else {
                self.begin_reset(self.requested_rate_bits, CompletionReason::RenderRejected);
                self.flush_retired();
                return;
            };
            self.scratch[..output.len()].fill([0.0; 2]);
            if self.ready {
                for &index in &self.order {
                    let Some(active) = self.slots[index].as_mut() else {
                        continue;
                    };
                    if active.retirement.is_some() {
                        continue;
                    }
                    let first = self.next_frame.max(active.first_frame);
                    if first < end_frame {
                        let output_start = (first - self.next_frame) as usize;
                        let local_frame = first - active.first_frame;
                        let destination = &mut self.scratch[output_start..output.len()];
                        let result = if let Some(moving) = active.owner.moving.as_mut() {
                            moving
                                .render_add(&active.owner.event, local_frame, destination)
                                .map_err(|_| CompletionReason::RenderRejected)
                        } else {
                            active
                                .owner
                                .event
                                .render_add(local_frame, destination)
                                .map_err(|_| CompletionReason::RenderRejected)
                        };
                        if let Err(reason) = result {
                            active.retirement = Some(reason);
                        }
                    }
                    let event_end = active.owner.moving.as_ref().map_or_else(
                        || active.owner.event.end_frame(),
                        |moving| moving.end_frame(),
                    );
                    if active.retirement.is_none() {
                        match active.first_frame.checked_add(event_end) {
                            Some(end) if end_frame >= end => {
                                active.retirement = Some(CompletionReason::Finished)
                            }
                            None => active.retirement = Some(CompletionReason::RenderRejected),
                            _ => {}
                        }
                    }
                }
            }
            for (output, source) in output.iter_mut().zip(&self.scratch) {
                output.left += source[0];
                output.right += source[1];
            }
            self.next_frame = end_frame;
            self.shared.next_frame.store(end_frame, Ordering::Release);
            self.flush_retired();
        }
    }
}

impl ThunderVoice {
    fn read_commands(&mut self) {
        // Even if a concurrent producer continuously fills the queue, a callback
        // processes no more than its configured command capacity at a boundary.
        for _ in 0..self.max_commands {
            let Ok(command) = self.commands.pop() else {
                break;
            };
            match command {
                Command::Publish { slot, mut active } => {
                    active.retirement = if !self.ready
                        || active.revision != self.revision
                        || active.owner.event.sample_rate_hz() != self.epoch.sample_rate_hz()
                    {
                        Some(CompletionReason::EpochChanged)
                    } else {
                        active
                            .owner
                            .moving
                            .as_ref()
                            .map_or_else(
                                || active.owner.event.earliest_arrival_frame(),
                                |moving| moving.earliest_arrival_frame(),
                            )
                            .and_then(|arrival| match active.first_frame.checked_add(arrival) {
                                Some(frame) if frame < self.next_frame => {
                                    Some(CompletionReason::Late)
                                }
                                None => Some(CompletionReason::RenderRejected),
                                _ => None,
                            })
                    };
                    // Only the control owns reservation reuse, and it cannot
                    // reuse this index until this voice has returned its owner.
                    debug_assert!(self.slots[slot].is_none());
                    self.slots[slot] = Some(active);
                }
                Command::Cancel { slot, id } => {
                    if let Some(active) = self.slots[slot].as_mut().filter(|active| active.id == id)
                    {
                        active.retirement = Some(CompletionReason::Cancelled);
                    }
                }
                Command::Motion { slot, id, update } => {
                    if let Some(active) = self.slots[slot]
                        .as_mut()
                        .filter(|active| active.id == id && active.retirement.is_none())
                    {
                        let local_frame = self.next_frame.saturating_sub(active.first_frame);
                        let valid = active.owner.moving.as_mut().is_some_and(|moving| {
                            moving.apply_update(&update, local_frame).is_ok()
                        });
                        if !valid {
                            active.retirement = Some(CompletionReason::MotionRejected);
                        } else if active.owner.moving.as_ref().is_some_and(|moving| {
                            active.first_frame.checked_add(moving.end_frame()).is_none()
                        }) {
                            active.retirement = Some(CompletionReason::RenderRejected);
                        }
                    }
                }
                Command::Reset { token } => {
                    self.begin_reset(self.requested_rate_bits, CompletionReason::Cancelled);
                    self.shared.reset_ack.store(token, Ordering::Release);
                }
                Command::InstallEpoch { revision, epoch } => {
                    if !self.ready
                        && revision == self.revision
                        && self.revision != u32::MAX
                        && supported_rate(self.requested_rate_bits) == Some(epoch.sample_rate_hz())
                        && self.slots.iter().all(Option::is_none)
                    {
                        self.epoch = epoch;
                        self.ready = true;
                        self.shared
                            .accepted_revision
                            .store(revision, Ordering::Release);
                    }
                }
            }
        }
    }

    fn begin_reset(&mut self, rate_bits: u32, reason: CompletionReason) {
        self.ready = false;
        self.requested_rate_bits = rate_bits;
        // Zero is reserved as "unacknowledged". A practically unreachable
        // exhausted revision keeps the voice muted until backend reconstruction.
        self.revision = self.revision.saturating_add(1);
        self.shared.accepted_revision.store(0, Ordering::Release);
        self.shared
            .requested
            .store(request(self.revision, rate_bits), Ordering::Release);
        for active in self.slots.iter_mut().flatten() {
            active.retirement = Some(reason);
        }
    }

    fn flush_retired(&mut self) {
        for (slot, active) in self.slots.iter_mut().enumerate() {
            if active
                .as_ref()
                .is_none_or(|active| active.retirement.is_none())
            {
                continue;
            }
            if self.retired.is_full() {
                break;
            }
            let owner = active.take().expect("retiring slots contain their owner");
            if let Err(PushError::Full(returned)) = self.retired.push(Retired {
                slot,
                active: owner,
            }) {
                // The ring is single producer, but retaining the returned owner
                // also makes a failed nonblocking push safe under any pressure.
                *active = Some(returned.active);
                break;
            }
        }
    }
}
