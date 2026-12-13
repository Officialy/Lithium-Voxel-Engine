// SPDX-License-Identifier: Apache-2.0
// Derived from Thoralf-M/thunder-synth at 55f605981cdc27d81b5740acc9ada133715eaab5.
// Modified for Lithium: bounded work, fallible allocation and explicit errors.
// See ORIGIN.md and LICENSE-APACHE-2.0 in this directory.

//! Noise, filters and envelopes: what std lacks and the thunder needs.

use super::{Budget, SourceError};
use std::f32::consts::PI;

pub(super) const RATE: f32 = 22_050.0;

/// xorshift64*: noise needs no crate.
pub(super) struct Rng(u64);

impl Rng {
    /// splitmix64 first, so neighbouring seeds (2k, 2k+1) give unrelated
    /// streams: xorshift's `| 1` alone would make them one sound.
    pub(super) fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }
    /// Uniform in [0, 1).
    pub(super) fn uni(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    }
    pub(super) fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.uni()
    }
    /// Standard normal (Box-Muller).
    pub(super) fn gauss(&mut self) -> f32 {
        let u = self.uni().max(1e-12);
        let v = self.uni();
        (-2.0 * u.ln()).sqrt() * (2.0 * PI * v).cos()
    }
    /// Exponential with this mean.
    pub(super) fn exp(&mut self, mean: f32) -> f32 {
        -mean * (1.0 - self.uni()).max(1e-12).ln()
    }
}

/// RBJ band-pass (0 dB peak), direct form I.
pub(super) fn bandpass(s: &mut [f32], fc: f32, q: f32) {
    let w = 2.0 * PI * fc.clamp(1.0, RATE * 0.49) / RATE;
    let (c, al) = (w.cos(), w.sin() / (2.0 * q));
    let a0 = 1.0 + al;
    let (b0, b2, a1, a2) = (al / a0, -al / a0, -2.0 * c / a0, (1.0 - al) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for v in s.iter_mut() {
        let y = b0 * *v + b2 * x2 - a1 * y1 - a2 * y2;
        (x2, x1, y2, y1) = (x1, *v, y1, y);
        *v = y;
    }
}

/// RBJ high-pass, Q 0.707: out of DC and sub-sonic rumble.
pub(super) fn highpass(s: &mut [f32], fc: f32) {
    let w = 2.0 * PI * fc / RATE;
    let (c, al) = (w.cos(), w.sin() / (2.0 * 0.707));
    let a0 = 1.0 + al;
    let (b0, b1, a1, a2) = (
        (1.0 + c) / 2.0 / a0,
        -(1.0 + c) / a0,
        -2.0 * c / a0,
        (1.0 - al) / a0,
    );
    let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for v in s.iter_mut() {
        let y = b0 * *v + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
        (x2, x1, y2, y1) = (x1, *v, y1, y);
        *v = y;
    }
}

/// One-pole low-pass at `fc` Hz, run at `rate`.
pub(super) fn onepole(s: &mut [f32], fc: f32, rate: f32) {
    let a = 1.0 - (-2.0 * PI * fc / rate).exp();
    let mut z = 0.0;
    for v in s.iter_mut() {
        z += a * (*v - z);
        *v = z;
    }
}

/// Gaussian noise, both of each Box-Muller pair used: noise is most of a
/// render, and half of it was thrown away.
pub(super) fn white(n: usize, rng: &mut Rng, budget: &mut Budget) -> Result<Vec<f32>, SourceError> {
    let mut out = budget.vector(n + 1)?;
    while out.len() < n {
        let r = (-2.0 * rng.uni().max(1e-12).ln()).sqrt();
        let (s, c) = (2.0 * PI * rng.uni()).sin_cos();
        out.extend([r * c, r * s]);
    }
    out.truncate(n);
    Ok(out)
}

pub(super) fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
}

pub(super) fn scale(s: &mut [f32], g: f32) {
    s.iter_mut().for_each(|v| *v *= g);
}

/// To unit RMS.
pub(super) fn unit(s: &mut [f32]) {
    let r = rms(s).max(1e-12);
    scale(s, 1.0 / r);
}

/// A random gain per sample: noise smoothed at `fc` Hz, `db` dB RMS. Made
/// at 16 times `fc` and interpolated: smoothed that far, the full rate
/// adds nothing but cost.
pub(super) fn wobble(
    n: usize,
    fc: f32,
    db: f32,
    rng: &mut Rng,
    budget: &mut Budget,
) -> Result<Vec<f32>, SourceError> {
    wobble_by(n, fc, db, |_| 1.0, rng, budget)
}

/// `wobble` with its depth scaled per sample by `depth(i)`.
pub(super) fn wobble_by(
    n: usize,
    fc: f32,
    db: f32,
    depth: impl Fn(usize) -> f32,
    rng: &mut Rng,
    budget: &mut Budget,
) -> Result<Vec<f32>, SourceError> {
    let step = ((RATE / (fc * 16.0)) as usize).max(1);
    let m = n / step + 2;
    let mut g = white(m, rng, budget)?;
    onepole(&mut g, fc, RATE / step as f32);
    onepole(&mut g, fc, RATE / step as f32);
    let sd = rms(&g).max(1e-9);
    // 10^(x/20) as exp: powf per sample is most of a render
    let k = db / sd / 20.0 * std::f32::consts::LN_10;
    let mut out = budget.vector(n)?;
    for i in 0..n {
        let (j, u) = (i / step, (i % step) as f32 / step as f32);
        out.push((k * depth(i) * (g[j] + (g[j + 1] - g[j]) * u)).exp());
    }
    Ok(out)
}

/// Unit-variance Gaussian process at `fps` whose autocorrelation falls to
/// 1/e after `tau` s (two one-poles: 1/e at 2.15 time constants).
pub(super) fn gp(
    n: usize,
    tau: f32,
    fps: f32,
    rng: &mut Rng,
    budget: &mut Budget,
) -> Result<Vec<f32>, SourceError> {
    let a = 1.0 - (-2.15 / (tau * fps).max(0.3)).exp();
    let (mut p, mut q) = (0.0, 0.0);
    // run in first, so the start is as random as the rest
    let warm = (tau * fps * 4.0) as usize;
    let mut out = budget.vector(n)?;
    for i in 0..n + warm {
        p += a * (rng.gauss() - p);
        q += a * (p - q);
        if i >= warm {
            out.push(q);
        }
    }
    let m = out.iter().sum::<f32>() / n.max(1) as f32;
    out.iter_mut().for_each(|v| *v -= m);
    unit(&mut out);
    Ok(out)
}

/// RMS to `rms_db` (peak at most 0.98), a raised-cosine fade-in over
/// `fade_in` s and a linear fade-out over the last `fade` s: every seed as
/// loud, no clicks.
pub(super) fn finish(mut s: Vec<f32>, rms_db: f32, fade_in: f32, fade: f32) -> Vec<f32> {
    let n = s.len();
    let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-9);
    let gain = (10f32.powf(rms_db / 20.0) / rms(&s).max(1e-9)).min(0.98 / peak);
    let (fi, fo) = ((fade_in * RATE).max(100.0), ((fade * RATE) as usize).min(n));
    for (i, v) in s.iter_mut().enumerate() {
        let up = 0.5 - 0.5 * (PI * (i as f32 / fi).min(1.0)).cos();
        *v *= up * ((n - 1 - i) as f32 / fo as f32).min(1.0) * gain;
    }
    s
}

/// One band-passed (`fc`, Q 1.5), decaying (`tau` samples) noise click at
/// sample `at`, `g` loud: a drop, or one crack of a crackle.
pub(super) fn click(
    out: &mut [f32],
    at: usize,
    fc: f32,
    tau: f32,
    g: f32,
    rng: &mut Rng,
    budget: &mut Budget,
) -> Result<(), SourceError> {
    let len = ((5.0 * tau) as usize).min(out.len().saturating_sub(at));
    let mut b = budget.vector(len)?;
    for i in 0..len {
        b.push(rng.gauss() * (-(i as f32) / tau).exp());
    }
    bandpass(&mut b, fc, 1.5);
    (out[at..at + len].iter_mut().zip(&b)).for_each(|(o, v)| *o += g * v);
    Ok(())
}
