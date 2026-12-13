// SPDX-License-Identifier: Apache-2.0
// Derived from Thoralf-M/thunder-synth at 55f605981cdc27d81b5740acc9ada133715eaab5.
// Modified for Lithium: bounded work, fallible allocation and explicit errors.
// See ORIGIN.md and LICENSE-APACHE-2.0 in this directory.

//! Worker-only procedural sources preserving the accepted native PCM character.
//!
//! Source generation owns all temporary vectors. Their cumulative actual capacity
//! is charged without release credits, providing a conservative upper bound on
//! simultaneously live vector payload bytes. Fixed stack/static data and allocator
//! bookkeeping are outside that figure. Every stochastic event loop shares one
//! iteration allowance; no partially generated source is published on failure.

mod bands;
mod clap;
mod clap_data;
mod dsp;
mod faint;
mod roll;

use std::mem::size_of;
use thiserror::Error;

/// Native source rate; output resampling belongs to worker preparation.
pub const SAMPLE_RATE: u32 = 22_050;
const HARD_BYTES: usize = 256 * 1024 * 1024;
const HARD_EVENTS: usize = 65_536;

/// Source families whose sound character is independently seeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    /// A close crack and decaying textured tail, exactly three seconds long.
    Clap,
    /// A far roll with a seed-dependent faint crackle, 66,000 native frames.
    Roll,
}

/// Admission limits for one worker render, including all temporary vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceLimits {
    /// Cumulative actual vector capacity bytes; never credited when vectors drop.
    pub max_allocated_bytes: usize,
    /// Aggregate iterations across random event loops, including terminating draws.
    pub max_events: usize,
}

impl Default for SourceLimits {
    fn default() -> Self {
        Self {
            max_allocated_bytes: 64 * 1024 * 1024,
            max_events: 8_192,
        }
    }
}

impl SourceLimits {
    /// Validate admission without reserving storage, including for an empty bank.
    pub fn validate(&self) -> Result<(), SourceError> {
        if self.max_allocated_bytes == 0
            || self.max_allocated_bytes > HARD_BYTES
            || self.max_events == 0
            || self.max_events > HARD_EVENTS
        {
            Err(SourceError::InvalidLimits)
        } else {
            Ok(())
        }
    }
}

/// Explicit failure leaves no source available for playback.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SourceError {
    /// Limits must be positive and no greater than the implementation hard caps.
    #[error("source limits exceed the positive 256 MiB / 65536 event bounds")]
    InvalidLimits,
    /// A requested or actual reserved vector capacity would exceed admission.
    #[error("source allocation needs {requested_bytes} cumulative bytes, limit is {limit_bytes}")]
    MemoryBudget {
        /// Required cumulative vector payload bytes, or usize::MAX on overflow.
        requested_bytes: usize,
        /// Configured cumulative allocation limit.
        limit_bytes: usize,
    },
    /// Stochastic event work is exhausted without silently truncating the source.
    #[error("source stochastic work exceeds {limit} iterations")]
    WorkBudget {
        /// Configured total stochastic-iteration limit.
        limit: usize,
    },
    /// The allocator rejected an otherwise admitted reservation.
    #[error("source allocation reservation failed")]
    AllocationFailure,
    /// An internal numerical result is invalid and cannot be published.
    #[error("source synthesis produced an invalid numerical result")]
    NonFinite,
}

/// Immutable-by-convention native samples and their preparation cost accounting.
#[derive(Debug)]
pub struct SynthesizedSource {
    /// Mono PCM16-equivalent floats: upstream truncating i16 values divided by 32768.
    pub samples: Vec<f32>,
    /// Cumulative actual vector payload capacity reserved during preparation.
    pub allocated_bytes: usize,
    /// Aggregate iterations consumed across stochastic event loops.
    pub stochastic_events: usize,
}

/// Fixed frame count known before synthesis and independent of the event seed.
pub const fn frame_count(kind: SourceKind) -> usize {
    match kind {
        SourceKind::Clap => 66_150,
        SourceKind::Roll => 66_000,
    }
}

pub(super) struct Budget {
    limits: SourceLimits,
    allocated_bytes: usize,
    stochastic_events: usize,
}

impl Budget {
    fn new(limits: SourceLimits) -> Result<Self, SourceError> {
        limits.validate()?;
        Ok(Self {
            limits,
            allocated_bytes: 0,
            stochastic_events: 0,
        })
    }

    fn checked_total<T>(&self, length: usize) -> Result<usize, SourceError> {
        let total = length
            .checked_mul(size_of::<T>())
            .and_then(|bytes| self.allocated_bytes.checked_add(bytes));
        match total {
            Some(bytes) if bytes <= self.limits.max_allocated_bytes => Ok(bytes),
            _ => Err(SourceError::MemoryBudget {
                requested_bytes: total.unwrap_or(usize::MAX),
                limit_bytes: self.limits.max_allocated_bytes,
            }),
        }
    }

    /// Reserve exactly once; callers must never push beyond the admitted capacity.
    pub(super) fn vector<T>(&mut self, length: usize) -> Result<Vec<T>, SourceError> {
        self.checked_total::<T>(length)?;
        let mut out = Vec::new();
        out.try_reserve_exact(length)
            .map_err(|_| SourceError::AllocationFailure)?;
        self.allocated_bytes = self.checked_total::<T>(out.capacity())?;
        Ok(out)
    }

    pub(super) fn filled<T: Clone>(
        &mut self,
        length: usize,
        value: T,
    ) -> Result<Vec<T>, SourceError> {
        let mut out = self.vector(length)?;
        out.resize(length, value);
        Ok(out)
    }

    pub(super) fn copied<T: Copy>(&mut self, values: &[T]) -> Result<Vec<T>, SourceError> {
        let mut out = self.vector(values.len())?;
        out.extend_from_slice(values);
        Ok(out)
    }

    pub(super) fn event(&mut self) -> Result<(), SourceError> {
        if self.stochastic_events >= self.limits.max_events {
            return Err(SourceError::WorkBudget {
                limit: self.limits.max_events,
            });
        }
        self.stochastic_events += 1;
        Ok(())
    }

    pub(super) fn remaining_events(&self) -> usize {
        self.limits.max_events - self.stochastic_events
    }
}

fn faint_parameters(seed: u64) -> Option<(u64, f32, f32)> {
    let mut rng = dsp::Rng::new(seed ^ 0x0066_6169_6e74);
    let has = rng.uni() < 0.35;
    let (at, db) = (rng.range(0.05, 0.4), rng.range(12.0, 16.0));
    has.then_some((seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 1, at, db))
}

fn with_faint(
    mut source: Vec<f32>,
    seed: u64,
    budget: &mut Budget,
) -> Result<Vec<f32>, SourceError> {
    if let Some((crackle_seed, at, db)) = faint_parameters(seed) {
        let c = faint::crackle(crackle_seed, budget)?;
        let g = 10f32.powf((-0.71 - db - (-0.56)) / 20.0);
        let (n, from, fade) = (source.len(), (at * dsp::RATE) as usize, 0.8 * dsp::RATE);
        for (i, v) in c.iter().enumerate().take(n.saturating_sub(from)) {
            let k = from + i;
            source[k] += g * v * ((n - 1 - k) as f32 / fade).min(1.0);
        }
    }
    Ok(source)
}

fn limit(value: f32) -> f32 {
    let a = value.abs();
    if a < 0.9 {
        value
    } else {
        value.signum() * (0.9 + 0.099 * ((a - 0.9) / 0.099).tanh())
    }
}

/// Prepare one bounded native source on a worker, preserving the audition's PCM.
///
/// This retains the original limiter and truncating PCM16 conversion before
/// exposing float samples. It does not manufacture additional source precision.
/// The same platform/toolchain and seed reproduce the reference waveform;
/// cross-platform transcendental bit identity is not promised.
pub fn render(
    kind: SourceKind,
    seed: u64,
    limits: SourceLimits,
) -> Result<SynthesizedSource, SourceError> {
    let mut budget = Budget::new(limits)?;
    budget.checked_total::<f32>(frame_count(kind))?;
    let (mut samples, db) = match kind {
        SourceKind::Clap => (clap::clap(seed, 3.0, &mut budget)?, -0.71),
        SourceKind::Roll => {
            let source = roll::roll(seed, &mut budget)?;
            (with_faint(source, seed, &mut budget)?, -0.56)
        }
    };
    let gain = 10f32.powf(db / 20.0);
    for value in &mut samples {
        *value *= gain;
        if !value.is_finite() {
            return Err(SourceError::NonFinite);
        }
        *value = f32::from((limit(*value) * 32767.0) as i16) / 32768.0;
    }
    if samples.len() != frame_count(kind) {
        return Err(SourceError::NonFinite);
    }
    Ok(SynthesizedSource {
        samples,
        allocated_bytes: budget.allocated_bytes,
        stochastic_events: budget.stochastic_events,
    })
}

#[cfg(test)]
mod tests;
