// SPDX-License-Identifier: Apache-2.0
// Derived from Thoralf-M/thunder-synth at 55f605981cdc27d81b5740acc9ada133715eaab5.
// Modified for Lithium: bounded work, fallible allocation and explicit errors.
// See ORIGIN.md and LICENSE-APACHE-2.0 in this directory.

//! A far roll: 28 ERB-spaced bands of noise
//! under one loudness made of booms (a fast rise, a slow fall), the high
//! bands following them less than the low ones; a spectrum peaked at 86 Hz
//! with a growl around 330 Hz, each band wobbling a little on its own, and
//! fast grit.
//!
//! The numbers came out of a search scored by an AudioSet classifier
//! (P(Thunder), penalised for rain, wind, water and explosion) and checked
//! by two other models the search never saw; this roll was then rated best
//! blind (3.3 and 4.0 against 2.7 to 3.0 for the recorded rolls' resynthesis).

use super::dsp::{self, RATE, Rng};
use super::{Budget, SourceError};

/// A roll's length: players start the next roll ROLL_OVERLAP (0.5 s) before
/// one ends.
pub(super) const ROLL_LEN: usize = 66_000;
const BANDS: usize = 28;
/// The spectrum: peaked at PEAK_HZ, falling SLOPE dB/oct above it and
/// rising BELOW dB/oct up to it, plus a growl: GROWL_DB at GROWL_HZ, a
/// Gaussian GROWL_OCT octaves wide. Darker and flatter rolls were rated
/// "wind", "gusts" or "water drizzling"; the classifier heard them as
/// "explosion" until the growl.
const PEAK_HZ: f32 = 86.0593;
const SLOPE: f32 = -10.4501;
const BELOW: f32 = 13.6616;
const GROWL_HZ: f32 = 333.7029;
const GROWL_DB: f32 = 8.7027;
const GROWL_OCT: f32 = 0.9664;
/// Booms a second, their rise and fall ranges (s), their sizes' spread
/// (dB), and the floor between them: slow long booms over a high floor;
/// 6 a second over a 0.02 floor was rated "wobbling".
const BOOMS: f32 = 5.5867;
const RISE: (f32, f32) = (0.005, 0.106);
const FALL: (f32, f32) = (0.3088, 1.3545);
const SPREAD_DB: f32 = 1.3109;
const FLOOR: f32 = 0.6547;
/// How much less the top band follows the booms than the lowest: at 0.2
/// the highs rose with every boom ("gusts of wind").
const FOLLOW_OFF: f32 = 0.4664;
/// The drift over the booms (dB, Hz), each band's own wobble (dB, Hz), and
/// the band-passes' width (an ERB over this).
const DRIFT: (f32, f32) = (0.0535, 2.8294);
const OWN: (f32, f32) = (3.8705, 6.0);
const Q_DIV: f32 = 2.0835;
/// Grit (fast log-amplitude modulation, dB), lowest band to highest.
const GRIT: (f32, f32) = (2.1511, 2.5814);
/// RMS a roll is levelled to, dBFS: 2 dB over the recordings' roll-to-clap
/// ratio, rated too quiet.
const RMS_DB: f32 = -21.0;

/// ERB-rate spaced centres, 30 Hz .. 10 kHz.
fn centres() -> [f32; BANDS] {
    let erb = |f: f32| 21.4 * (1.0 + 0.00437 * f).log10();
    let inv = |e: f32| (10f32.powf(e / 21.4) - 1.0) / 0.00437;
    let (a, b) = (erb(30.0), erb(10_000.0));
    std::array::from_fn(|i| inv(a + (b - a) * i as f32 / (BANDS - 1) as f32))
}

fn level(f: f32) -> f32 {
    let oct = (f / PEAK_HZ).log2();
    let base = if oct > 0.0 { SLOPE * oct } else { BELOW * oct };
    let g = (f / GROWL_HZ).log2() / GROWL_OCT;
    10f32.powf((base + GROWL_DB * (-g * g).exp()) / 20.0)
}

/// The loudness every band follows, as logs (every band raises it to its
/// own power, per sample): booms over a floor, a slow drift.
fn loudness(n: usize, rng: &mut Rng, budget: &mut Budget) -> Result<Vec<f32>, SourceError> {
    let mut loud = budget.filled(n, FLOOR)?;
    let mut t = -0.5;
    while t < n as f32 / RATE {
        budget.event()?;
        t += rng.exp(1.0 / BOOMS);
        let (c, w) = (t * RATE, rng.range(FALL.0, FALL.1) * RATE);
        let a = 10f32.powf(rng.gauss() * SPREAD_DB / 20.0);
        let rise = rng.range(RISE.0, RISE.1) * RATE;
        for (i, v) in loud.iter_mut().enumerate() {
            let x = i as f32 - c;
            if x > -rise && x < 5.0 * w {
                *v += a * if x < 0.0 {
                    1.0 + x / rise
                } else {
                    (-x / w).exp()
                };
            }
        }
    }
    let wob = dsp::wobble(n, DRIFT.1, DRIFT.0, rng, budget)?;
    let mut out = budget.vector(n)?;
    out.extend(loud.iter().zip(&wob).map(|(v, w)| (v * w).ln()));
    Ok(out)
}

/// One band's noise: two RBJ band-passes, with grit.
fn carrier(
    fc: f32,
    n: usize,
    grit_db: f32,
    rng: &mut Rng,
    budget: &mut Budget,
) -> Result<Vec<f32>, SourceError> {
    let mut c = dsp::white(n, rng, budget)?;
    let q = fc / (24.7 * (1.0 + 0.00437 * fc)) / Q_DIV;
    dsp::bandpass(&mut c, fc, q);
    dsp::bandpass(&mut c, fc, q);
    let g = dsp::wobble(n, 150.0, grit_db, rng, budget)?;
    c.iter_mut().zip(&g).for_each(|(v, g)| *v *= g);
    dsp::unit(&mut c);
    Ok(c)
}

/// One roll, at its level, faded in and out.
pub(super) fn roll(seed: u64, budget: &mut Budget) -> Result<Vec<f32>, SourceError> {
    let mut rng = Rng::new(seed);
    let n = ROLL_LEN;
    let ln_loud = loudness(n, &mut rng, budget)?;
    let mut out = budget.filled(n, 0.0)?;
    for (b, fc) in centres().into_iter().enumerate() {
        let hi = b as f32 / (BANDS - 1) as f32;
        let car = carrier(fc, n, GRIT.0 + (GRIT.1 - GRIT.0) * hi, &mut rng, budget)?;
        let own = dsp::wobble(n, OWN.1, OWN.0, &mut rng, budget)?;
        let (lv, follow) = (level(fc), 1.0 - FOLLOW_OFF * hi);
        for (i, o) in out.iter_mut().enumerate() {
            *o += car[i] * lv * (follow * ln_loud[i]).exp() * own[i];
        }
    }
    dsp::highpass(&mut out, 25.0);
    // fades for chaining rolls: in over 0.25 s, out over the last 0.8
    Ok(dsp::finish(out, RMS_DB, 0.25, 0.8))
}
