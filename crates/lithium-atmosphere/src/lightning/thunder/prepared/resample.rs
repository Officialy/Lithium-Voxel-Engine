//! Original rational FIR interpolation, matching the audition's Kaiser design.
//!
//! Centered phase addressing avoids a streaming phase accumulator and includes
//! no latency in the retained source. Samples beyond each finite clip are zero.

use std::{f64::consts::PI, mem::size_of};

use super::super::source::SAMPLE_RATE;
use super::bank::{BankError, output_frames};

pub(super) const MAX_RESAMPLER_BYTES: usize = 128 * 1024;

pub(super) struct Resampler {
    rate: u32,
    up: i64,
    down: i64,
    half: i64,
    kernel: Vec<f64>,
}

impl Resampler {
    pub(super) fn new(rate: u32) -> Result<Self, BankError> {
        if !matches!(rate, 22_050 | 44_100 | 48_000 | 96_000) {
            return Err(BankError::UnsupportedSampleRate);
        }
        let divisor = gcd(rate, SAMPLE_RATE);
        let up = i64::from(rate / divisor);
        let down = i64::from(SAMPLE_RATE / divisor);
        let half = 10 * up.max(down);
        let count = if rate == SAMPLE_RATE {
            0
        } else {
            (2 * half + 1) as usize
        };
        if size_of::<Self>() + count * size_of::<f64>() > MAX_RESAMPLER_BYTES {
            return Err(BankError::MemoryBudget);
        }
        let mut kernel = Vec::new();
        kernel
            .try_reserve_exact(count)
            .map_err(|_| BankError::AllocationFailure)?;
        if size_of::<Self>() + kernel.capacity() * size_of::<f64>() > MAX_RESAMPLER_BYTES {
            return Err(BankError::MemoryBudget);
        }
        let cutoff = 1.0 / up.max(down) as f64;
        let i0_beta = bessel_i0(5.0);
        for index in 0..count {
            let offset = index as i64 - half;
            let argument = cutoff * offset as f64;
            let sinc = if offset == 0 {
                1.0
            } else {
                (PI * argument).sin() / (PI * argument)
            };
            let unit = offset as f64 / half as f64;
            let window = bessel_i0(5.0 * (1.0 - unit * unit).max(0.0).sqrt()) / i0_beta;
            kernel.push(cutoff * sinc * window);
        }
        if !kernel.is_empty() {
            let sum: f64 = kernel.iter().sum();
            for coefficient in &mut kernel {
                *coefficient *= up as f64 / sum;
            }
        }
        Ok(Self {
            rate,
            up,
            down,
            half,
            kernel,
        })
    }

    pub(super) fn render(&self, input: &[f32], byte_budget: usize) -> Result<Vec<f32>, BankError> {
        if input.len() > 66_150 || input.iter().any(|sample| !sample.is_finite()) {
            return Err(BankError::InvalidSource);
        }
        let count = output_frames(input.len(), self.rate);
        if count * size_of::<f32>() > byte_budget {
            return Err(BankError::MemoryBudget);
        }
        let mut output = Vec::new();
        output
            .try_reserve_exact(count)
            .map_err(|_| BankError::AllocationFailure)?;
        if output.capacity() * size_of::<f32>() > byte_budget {
            return Err(BankError::MemoryBudget);
        }
        if self.rate == SAMPLE_RATE {
            output.extend_from_slice(input);
            return Ok(output);
        }
        for frame in 0..count {
            let center = frame as i64 * self.down;
            let first = (center - self.half).div_euclid(self.up).max(0);
            let last = (center + self.half)
                .div_euclid(self.up)
                .min(input.len() as i64 - 1);
            let mut sum = 0.0;
            for source_frame in first..=last {
                let coefficient = self.half + center - source_frame * self.up;
                if let Some(&weight) = self.kernel.get(coefficient as usize) {
                    sum += f64::from(input[source_frame as usize]) * weight;
                }
            }
            output.push(sum as f32);
        }
        Ok(output)
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn bessel_i0(value: f64) -> f64 {
    // Positive series with fixed work; the only arguments here are in [0,5].
    let quarter = 0.25 * value * value;
    let (mut term, mut sum) = (1.0, 1.0);
    for order in 1..=32 {
        term *= quarter / f64::from(order * order);
        sum += term;
    }
    sum
}

#[cfg(test)]
#[path = "resample_tests.rs"]
mod tests;
