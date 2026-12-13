//! Immutable source cache with complete retained-size admission before synthesis.

use std::mem::size_of;

use thiserror::Error;

use super::super::source::{self, SourceError, SourceKind, SourceLimits};
use super::resample::{MAX_RESAMPLER_BYTES, Resampler};

const HARD_SOURCE_COUNT: usize = 64;
const HARD_BANK_BYTES: usize = 128 * 1024 * 1024;

/// Stable texture identity within a bank's model revision and sample rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceKey {
    /// Clap attack or rolling body; no recorded audio is used.
    pub kind: SourceKind,
    /// Seed used by the pinned source model, independent of visual detail.
    pub seed: u64,
}

/// Explicit retained-bank limits and a separate per-source preparation budget.
#[derive(Clone, Copy, Debug)]
pub struct BankLimits {
    /// Unique source count; default 16, absolute maximum 64.
    pub max_sources: usize,
    /// Bank struct, source-vector capacity and PCM capacities; at most 128 MiB.
    pub max_bytes: usize,
    /// Cumulative allocation and stochastic-work cap for each sequential source.
    pub source_limits: SourceLimits,
}

impl Default for BankLimits {
    fn default() -> Self {
        Self {
            max_sources: 16,
            max_bytes: 16 * 1024 * 1024,
            source_limits: SourceLimits::default(),
        }
    }
}

/// Source-bank preparation failed without publishing a partial bank.
#[derive(Debug, Error)]
pub enum BankError {
    /// Only the explicitly bounded native/device rates are supported.
    #[error("thunder bank supports 22050, 44100, 48000 or 96000 Hz")]
    UnsupportedSampleRate,
    /// Count or byte settings exceed the finite implementation limits.
    #[error("thunder bank limits are invalid")]
    InvalidLimits,
    /// Requests exceed the caller's unique-source budget.
    #[error("thunder bank source count exceeds its budget")]
    SourceBudget,
    /// Duplicate keys would duplicate cached work and are rejected.
    #[error("thunder bank requests must contain unique source keys")]
    DuplicateSource,
    /// Source descriptors, PCM or resampler storage exceed their admitted cap.
    #[error("thunder bank retained or temporary allocation exceeds its budget")]
    MemoryBudget,
    /// A fallible reservation failed even though the request fit its budget.
    #[error("thunder bank allocation failed")]
    AllocationFailure,
    /// A prepared waveform violated finite fixed-source assumptions.
    #[error("thunder source returned invalid samples or length")]
    InvalidSource,
    /// The independently bounded synthesizer rejected this source.
    #[error(transparent)]
    Source(#[from] SourceError),
}

/// Reproducible identity and preparation-accounting information for one clip.
#[derive(Clone, Copy, Debug)]
pub struct SourceInfo {
    /// Stable source kind and seed.
    pub key: SourceKey,
    /// Active output frames; leading travel silence is never included.
    pub frames: usize,
    /// Retained sample-vector capacity in bytes, excluding the bank descriptor.
    pub retained_bytes: usize,
    /// Cumulative allocated capacities during native synthesis, not peak usage.
    pub synthesis_allocated_bytes: usize,
    /// Charged stochastic-event iterations, including terminating attempts.
    pub stochastic_events: usize,
}

struct SourceClip {
    key: SourceKey,
    samples: Vec<f32>,
    synthesis_allocated_bytes: usize,
    stochastic_events: usize,
}

/// Immutable worker-owned source cache; preparing it may allocate and be costly.
///
/// Requested sources are prepared sequentially in their explicit input order.
/// The complete minimum retained size is admitted before synthesis begins;
/// actual capacities are checked again. No partially built bank is returned.
/// This object has no device, thread, engine clock or automatic cache eviction.
pub struct PreparedThunderBank {
    sample_rate_hz: u32,
    clips: Vec<SourceClip>,
    allocated_bytes: usize,
    preparation_peak_bound_bytes: usize,
}

impl PreparedThunderBank {
    /// Synthesize and resample each unique key once outside an audio callback.
    ///
    /// Resampling uses a centered Kaiser-windowed sinc filter (beta 5), rational
    /// phase addressing and zero extension, matching the R03 comparison's filter
    /// construction. Floating-point roundoff is not promised equal across hosts.
    pub fn prepare(
        sample_rate_hz: u32,
        requests: &[SourceKey],
        limits: BankLimits,
    ) -> Result<Self, BankError> {
        validate(sample_rate_hz, requests, limits)?;
        let descriptor_bytes = requests.len() * size_of::<SourceClip>();
        let mut minimum = size_of::<Self>() + descriptor_bytes;
        for request in requests {
            minimum = minimum
                .checked_add(output_frames(source::frame_count(request.kind), sample_rate_hz) * 4)
                .ok_or(BankError::MemoryBudget)?;
        }
        if minimum > limits.max_bytes {
            return Err(BankError::MemoryBudget);
        }

        let mut clips = Vec::new();
        clips
            .try_reserve_exact(requests.len())
            .map_err(|_| BankError::AllocationFailure)?;
        let mut allocated_bytes = size_of::<Self>() + clips.capacity() * size_of::<SourceClip>();
        if allocated_bytes > limits.max_bytes {
            return Err(BankError::MemoryBudget);
        }
        let resampler = Resampler::new(sample_rate_hz)?;
        for &key in requests {
            let native = source::render(key.kind, key.seed, limits.source_limits)?;
            if native.samples.len() != source::frame_count(key.kind)
                || native.samples.iter().any(|sample| !sample.is_finite())
            {
                return Err(BankError::InvalidSource);
            }
            let samples = if sample_rate_hz == source::SAMPLE_RATE {
                native.samples
            } else {
                resampler.render(&native.samples, limits.max_bytes - allocated_bytes)?
            };
            allocated_bytes = allocated_bytes
                .checked_add(samples.capacity() * size_of::<f32>())
                .filter(|bytes| *bytes <= limits.max_bytes)
                .ok_or(BankError::MemoryBudget)?;
            clips.push(SourceClip {
                key,
                samples,
                synthesis_allocated_bytes: native.allocated_bytes,
                stochastic_events: native.stochastic_events,
            });
        }
        // Source allocation accounting is cumulative: it conservatively bounds
        // live source temporaries. Previous/final PCM lies within max_bytes.
        let preparation_peak_bound_bytes = limits
            .max_bytes
            .checked_add(limits.source_limits.max_allocated_bytes)
            .and_then(|bytes| bytes.checked_add(MAX_RESAMPLER_BYTES))
            .ok_or(BankError::MemoryBudget)?;
        Ok(Self {
            sample_rate_hz,
            clips,
            allocated_bytes,
            preparation_peak_bound_bytes,
        })
    }

    /// Admitted PCM rate shared by all cached clips and event render buffers.
    pub fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    /// Source lookup by stable key; no allocation, mutation or synthesized work.
    pub fn source(&self, key: SourceKey) -> Option<&[f32]> {
        self.clips
            .iter()
            .find(|clip| clip.key == key)
            .map(|clip| clip.samples.as_slice())
    }

    /// Number of cached sources, including unused sources retained by the owner.
    pub fn source_count(&self) -> usize {
        self.clips.len()
    }

    /// Bank struct, descriptor-vector capacity and all retained PCM capacities.
    pub fn allocated_bytes(&self) -> usize {
        self.allocated_bytes
    }

    /// Conservative heap-payload/struct bound during this bank's preparation.
    ///
    /// Includes the configured retained-bank limit, one sequential source's
    /// cumulative allocation limit, and the fixed resampler storage allowance.
    /// Excludes allocator metadata, stack, code and other concurrent owners.
    pub fn preparation_peak_bound_bytes(&self) -> usize {
        self.preparation_peak_bound_bytes
    }

    /// Source metadata in explicit input order, without allocating a report Vec.
    pub fn source_info(&self) -> impl ExactSizeIterator<Item = SourceInfo> + '_ {
        self.clips.iter().map(|clip| SourceInfo {
            key: clip.key,
            frames: clip.samples.len(),
            retained_bytes: clip.samples.capacity() * size_of::<f32>(),
            synthesis_allocated_bytes: clip.synthesis_allocated_bytes,
            stochastic_events: clip.stochastic_events,
        })
    }
}

fn validate(rate: u32, requests: &[SourceKey], limits: BankLimits) -> Result<(), BankError> {
    if !matches!(rate, 22_050 | 44_100 | 48_000 | 96_000) {
        return Err(BankError::UnsupportedSampleRate);
    }
    if limits.max_sources == 0
        || limits.max_sources > HARD_SOURCE_COUNT
        || limits.max_bytes < size_of::<PreparedThunderBank>()
        || limits.max_bytes > HARD_BANK_BYTES
    {
        return Err(BankError::InvalidLimits);
    }
    limits.source_limits.validate()?;
    if requests.len() > limits.max_sources {
        return Err(BankError::SourceBudget);
    }
    for (index, key) in requests.iter().enumerate() {
        if requests[..index].contains(key) {
            return Err(BankError::DuplicateSource);
        }
    }
    Ok(())
}

pub(super) fn output_frames(native: usize, rate: u32) -> usize {
    // Native frames <=66150 and rates <=96000: this product fits even 32 bits
    // only in u64, so keep the conversion after the bounded division.
    (native as u64 * u64::from(rate)).div_ceil(u64::from(source::SAMPLE_RATE)) as usize
}

#[cfg(test)]
pub(super) fn testing_bank(rate: u32, sources: &[(SourceKey, &[f32])]) -> PreparedThunderBank {
    let clips: Vec<_> = sources
        .iter()
        .map(|(key, samples)| SourceClip {
            key: *key,
            samples: samples.to_vec(),
            synthesis_allocated_bytes: 0,
            stochastic_events: 0,
        })
        .collect();
    let allocated_bytes = size_of::<PreparedThunderBank>()
        + clips.capacity() * size_of::<SourceClip>()
        + clips
            .iter()
            .map(|clip| clip.samples.capacity() * size_of::<f32>())
            .sum::<usize>();
    PreparedThunderBank {
        sample_rate_hz: rate,
        clips,
        allocated_bytes,
        preparation_peak_bound_bytes: allocated_bytes,
    }
}

#[cfg(test)]
#[path = "bank_tests.rs"]
mod tests;
