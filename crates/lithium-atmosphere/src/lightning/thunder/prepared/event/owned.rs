//! Transferable events retain an immutable bank and own only filtered copies.

use std::sync::Arc;

use super::*;

enum Samples {
    Bank(SourceKey),
    Filtered(Vec<f32>),
}

struct OwnedComponent {
    samples: Samples,
    info: EmissionInfo,
}

/// An immutable, transferable event with no borrowed or self-referential data.
///
/// The bank is shared through an `Arc`; unfiltered sources retain only their
/// keys. Filtered PCM is moved from preparation without copying its samples.
/// Construction and destruction must happen on a worker or control thread.
/// Hosts transferring this owner to a callback must return it for retirement.
pub struct OwnedThunderEvent {
    bank: Arc<PreparedThunderBank>,
    components: Vec<OwnedComponent>,
    config: PropagationConfig,
    listener: ListenerPose,
    allocated_bytes: usize,
    preparation_peak_bytes: usize,
    earliest_arrival: Option<u64>,
    end_frame: u64,
}

impl OwnedThunderEvent {
    /// Prepare the same fixed-listener signal as [`PreparedThunderEvent`].
    ///
    /// `limits.max_bytes` bounds this owner's retained payload and the temporary
    /// descriptor overlap during conversion, excluding the shared bank. Source
    /// generation and resampling have already finished in the bank. No waveform
    /// is copied merely to make this event transferable.
    pub fn prepare(
        bank: Arc<PreparedThunderBank>,
        emissions: &[TextureEmission],
        listener: ListenerPose,
        config: PropagationConfig,
        limits: EventLimits,
    ) -> Result<Self, EventError> {
        if limits.max_bytes > HARD_EVENT_BYTES || emissions.len() > HARD_EMISSIONS {
            return Err(EventError::InvalidConfiguration);
        }
        let own_descriptors = emissions
            .len()
            .checked_mul(size_of::<OwnedComponent>())
            .and_then(|bytes| bytes.checked_add(size_of::<Self>()))
            .ok_or(EventError::MemoryBudget)?;
        let temporary_limit = limits
            .max_bytes
            .checked_sub(own_descriptors)
            .ok_or(EventError::MemoryBudget)?;
        let prepared = PreparedThunderEvent::prepare(
            &bank,
            emissions,
            listener,
            config,
            EventLimits {
                max_bytes: temporary_limit,
                ..limits
            },
        )?;
        let mut components = Vec::new();
        components
            .try_reserve_exact(emissions.len())
            .map_err(|_| EventError::AllocationFailed)?;
        let owner_bytes = size_of::<Self>() + components.capacity() * size_of::<OwnedComponent>();
        let preparation_peak_bytes = owner_bytes
            .checked_add(prepared.allocated_bytes)
            .filter(|bytes| *bytes <= limits.max_bytes)
            .ok_or(EventError::MemoryBudget)?;
        let mut allocated_bytes = owner_bytes;
        for component in prepared.components {
            let samples = match component.samples {
                Cow::Borrowed(_) => Samples::Bank(component.info.source),
                Cow::Owned(samples) => {
                    allocated_bytes += samples.capacity() * size_of::<f32>();
                    Samples::Filtered(samples)
                }
            };
            components.push(OwnedComponent {
                samples,
                info: component.info,
            });
        }
        Ok(Self {
            components,
            config: prepared.config,
            listener: prepared.listener,
            allocated_bytes,
            preparation_peak_bytes,
            earliest_arrival: prepared.earliest_arrival,
            end_frame: prepared.end_frame,
            bank,
        })
    }

    /// Add an arbitrary event-relative interval in stable source order.
    ///
    /// This follows the borrowed reference's arithmetic and does not allocate,
    /// change ownership, lock, synthesize, resample or normalize the result.
    pub fn render_add(&self, first_frame: u64, out: &mut [[f32; 2]]) -> Result<(), EventError> {
        let count = u64::try_from(out.len()).map_err(|_| EventError::TimeOverflow)?;
        let output_end = first_frame
            .checked_add(count)
            .ok_or(EventError::TimeOverflow)?;
        for (index, component) in self.components.iter().enumerate() {
            let first = first_frame.max(component.info.arrival_frame);
            let end = output_end.min(component.info.end_frame);
            if first >= end {
                continue;
            }
            let output_start = (first - first_frame) as usize;
            let source_start = (first - component.info.arrival_frame) as usize;
            let length = (end - first) as usize;
            let samples = self
                .component_samples(index)
                .ok_or(EventError::MissingSource)?;
            for (frame, sample) in out[output_start..output_start + length]
                .iter_mut()
                .zip(&samples[source_start..source_start + length])
            {
                frame[0] += sample * component.info.stereo_gain[0];
                frame[1] += sample * component.info.stereo_gain[1];
            }
        }
        Ok(())
    }

    /// Source samples in descriptor order, including an admitted filter tail.
    ///
    /// The borrowed slice cannot outlive this owned event. A moving propagation
    /// renderer should use an event prepared without distance filtering and
    /// retain its own bounded filter state.
    pub fn component_samples(&self, index: usize) -> Option<&[f32]> {
        match &self.components.get(index)?.samples {
            Samples::Bank(key) => self.bank.source(*key),
            Samples::Filtered(samples) => Some(samples),
        }
    }

    /// Device rate of every source and frame address.
    pub fn sample_rate_hz(&self) -> u32 {
        self.bank.sample_rate_hz()
    }

    /// Validated fixed-listener propagation configuration.
    pub fn config(&self) -> PropagationConfig {
        self.config
    }

    /// Initial listener with a normalized right direction.
    pub fn listener(&self) -> ListenerPose {
        self.listener
    }

    /// Number of descriptors, including silent components.
    pub fn emission_count(&self) -> usize {
        self.components.len()
    }

    /// Propagation metadata in the original stable source order.
    pub fn emission_info(&self, index: usize) -> Option<EmissionInfo> {
        self.components.get(index).map(|component| component.info)
    }

    /// Earliest potentially audible arrival, or `None` for silent events.
    pub fn earliest_arrival_frame(&self) -> Option<u64> {
        self.earliest_arrival
    }

    /// Exclusive end of all initially audible components.
    pub fn end_frame(&self) -> u64 {
        self.end_frame
    }

    /// Owner, descriptor capacity and owned PCM, excluding its shared bank.
    pub fn allocated_bytes(&self) -> usize {
        self.allocated_bytes
    }

    /// Conservative descriptor-overlap preparation peak, excluding the bank.
    pub fn preparation_peak_bytes(&self) -> usize {
        self.preparation_peak_bytes
    }

    /// Complete shared-bank payload, which a host counts once per bank identity.
    ///
    /// Includes the two `Arc` counters as well as the bank's retained sizes;
    /// allocator bookkeeping is excluded from all payload accounting.
    pub fn shared_bank_bytes(&self) -> usize {
        self.bank.allocated_bytes() + 2 * size_of::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lightning::thunder::prepared::{SourceKind, testing_bank};

    #[test]
    fn owns_bank_and_matches_borrowed_filtered_and_dry() {
        let key = SourceKey {
            kind: SourceKind::Clap,
            seed: 7,
        };
        for filtered in [false, true] {
            let bank = Arc::new(testing_bank(22_050, &[(key, &[0.1, -0.2, 0.3, 0.0])]));
            let emissions = [TextureEmission {
                source: key,
                position_m: [30.0, 0.0, 0.0],
                emission_time_us: 13,
                gain: 0.5,
            }];
            let config = PropagationConfig {
                distance_lowpass_hz: filtered.then_some(12_000.0),
                ..PropagationConfig::default()
            };
            let borrowed = PreparedThunderEvent::prepare(
                &bank,
                &emissions,
                ListenerPose::default(),
                config,
                EventLimits::default(),
            )
            .unwrap();
            let owned = OwnedThunderEvent::prepare(
                Arc::clone(&bank),
                &emissions,
                ListenerPose::default(),
                config,
                EventLimits::default(),
            )
            .unwrap();
            let mut expected = vec![[0.0; 2]; borrowed.end_frame() as usize + 1];
            let mut actual = expected.clone();
            borrowed.render_add(0, &mut expected).unwrap();
            drop(borrowed);
            drop(bank);
            owned.render_add(0, &mut actual).unwrap();
            assert_eq!(actual, expected);
            assert!(owned.allocated_bytes() <= owned.preparation_peak_bytes());
        }
    }

    #[test]
    fn transfers_across_threads_without_leaking_a_bank() {
        let key = SourceKey {
            kind: SourceKind::Roll,
            seed: 1,
        };
        let bank = Arc::new(testing_bank(48_000, &[(key, &[0.25, -0.5])]));
        let weak = Arc::downgrade(&bank);
        let event = OwnedThunderEvent::prepare(
            Arc::clone(&bank),
            &[TextureEmission {
                source: key,
                position_m: [0.0; 3],
                emission_time_us: 0,
                gain: 1.0,
            }],
            ListenerPose::default(),
            PropagationConfig::default(),
            EventLimits::default(),
        )
        .unwrap();
        drop(bank);
        let output = std::thread::spawn(move || {
            let mut output = [[0.0; 2]; 2];
            event.render_add(0, &mut output).unwrap();
            output
        })
        .join()
        .unwrap();
        assert!(output[0][0] > 0.0);
        assert!(weak.upgrade().is_none());
    }
}
