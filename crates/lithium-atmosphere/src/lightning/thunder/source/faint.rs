// SPDX-License-Identifier: Apache-2.0
// Derived from Thoralf-M/thunder-synth at 55f605981cdc27d81b5740acc9ada133715eaab5.
// Modified for Lithium: bounded work, fallible allocation and explicit errors.
// See ORIGIN.md and LICENSE-APACHE-2.0 in this directory.

//! The faint crackle some rolls carry: a far lightning's light crackle
//! that builds, peaks and trails off over about two seconds. Modelled on
//! the recorded crackle that rated best of 15: small crackles at random, 16
//! to 32 a second, about 7 dB out of a crisp bed (highs only 2 to 8 dB under
//! the mids), coming in bunches, growing over a second from quiet, then a
//! slow fall.

use super::dsp::{self, RATE, Rng};
use super::{Budget, SourceError};

/// How long it lasts (s).
const LEN: f32 = 2.4;
/// Its level over time (dB): from RISE_DB under the peak, up over RISE s,
/// held HOLD s, then down FALL_DB by the end; a slow WANDER_DB drift on top.
const RISE_DB: f32 = 12.0;
const RISE: (f32, f32) = (0.6, 1.1);
const HOLD: (f32, f32) = (0.15, 0.4);
const FALL_DB: f32 = 15.0;
const WANDER_DB: f32 = 2.0;
/// The bed's colour, (centre Hz, dB), as the rated recording's crackle.
const BED: [(f32, f32); 6] = [
    (150.0, 1.0),
    (400.0, 0.0),
    (800.0, -1.0),
    (1600.0, -13.0),
    (3200.0, -21.0),
    (6400.0, -40.0),
];
/// The bed under the crackles (dB): quiet enough to drop away between
/// them. Level with them it was "noisy, not so crispy" (2 ms levels
/// spreading 9 dB in 1 to 4 kHz, the rated crackle 11.5).
const BED_DB: f32 = -3.0;
/// Crackles a second at the peak, fewer as the level falls (rate with the
/// level to this power); each a shock pulse (an N-wave, CRACK_SECS long,
/// log-uniform) CRACK_DB over the bed, Pareto sizes.
const CRACKS: f32 = 320.0;
const CRACK_FOLLOW: f32 = 0.7;
const CRACK_SECS: (f32, f32) = (0.0008, 0.004);
const CRACK_DB: f32 = 8.0;
const CRACK_ALPHA: f32 = 3.0;
/// A crackle is smeared, not a clean pop (single pulses were "firework
/// crackles, not thunder"; a real crackle stays within 6 dB of its peak
/// for 6 to 7 ms, ours were 4). Each in a band of its own was "like rain":
/// the rated crackle's bands move together (fast levels of bands far apart
/// correlating 0.26). PULSES pulses about PULSE_GAP s apart, each
/// PULSE_DROP of the last, and a noise tail (decay TAIL_SECS, band
/// TAIL_HZ) TAIL_SHARE as loud.
const PULSES: (usize, usize) = (2, 4);
const PULSE_GAP: f32 = 0.0025;
const PULSE_DROP: f32 = 0.6;
const TAIL_SECS: (f32, f32) = (0.003, 0.008);
const TAIL_HZ: (f32, f32) = (400.0, 1500.0);
const TAIL_SHARE: f32 = 0.7;
/// Tears: the crackles come in bunches (TEARS a second, each a swell
/// rising over TEAR_RISE and falling over TEAR_FALL s, Pareto sizes) over
/// a floor of TEAR_FLOOR; crackles are more and bigger in a tear, the bed
/// does not follow. An even stream of crackles was "firework
/// sparkling": the rated crackle bunches (counts per 100 ms vary 1.6 times
/// as much as an even stream's, ours 0.9 to 1.3) and swells (3.9 dB
/// around its trend at 20 ms, ours 3); more and stronger bunches (up to
/// 1.6 to 2.7 times, swelling 5 to 7 dB) were "too harsh".
const TEARS: f32 = 14.0;
const TEAR_RISE: f32 = 0.01;
const TEAR_FALL: (f32, f32) = (0.015, 0.06);
const TEAR_ALPHA: f32 = 1.5;
const TEAR_FLOOR: f32 = 0.1;
/// Highs softened above this, twice (the rated crackle is 30 dB down over
/// 4 kHz against its 250 Hz to 1 kHz band).
const SOFT_HZ: f32 = 2200.0;
/// RMS it is levelled to (dBFS), like a clap's.
const RMS_DB: f32 = -20.0;

fn bed(n: usize, rng: &mut Rng, budget: &mut Budget) -> Result<Vec<f32>, SourceError> {
    let mut out = budget.filled(n, 0.0)?;
    for (fc, db) in BED {
        let mut b = dsp::white(n, rng, budget)?;
        dsp::bandpass(&mut b, fc, 1.0);
        dsp::unit(&mut b);
        let g = 10f32.powf(db / 20.0);
        out.iter_mut().zip(&b).for_each(|(o, v)| *o += g * v);
    }
    dsp::unit(&mut out);
    Ok(out)
}

/// The level over time, linear, peak about 1.
fn shape(n: usize, rng: &mut Rng, budget: &mut Budget) -> Result<Vec<f32>, SourceError> {
    let (rise, hold) = (rng.range(RISE.0, RISE.1), rng.range(HOLD.0, HOLD.1));
    let wander = dsp::wobble(n, 1.5, WANDER_DB, rng, budget)?;
    let mut out = budget.vector(n)?;
    for (i, wander) in wander.iter().enumerate() {
        let t = i as f32 / RATE;
        let db = if t < rise {
            -RISE_DB * (1.0 - t / rise)
        } else if t < rise + hold {
            0.0
        } else {
            -FALL_DB * (t - rise - hold) / (LEN - rise - hold)
        };
        out.push(10f32.powf(db / 20.0) * wander);
    }
    Ok(out)
}

/// The tears over time: about 1 in a tear, TEAR_FLOOR between.
fn tears(n: usize, rng: &mut Rng, budget: &mut Budget) -> Result<Vec<f32>, SourceError> {
    let mut m = budget.filled(n, 0.0f32)?;
    let mut t = rng.exp(1.0 / TEARS) - 0.1;
    while ((t * RATE) as isize) < n as isize {
        budget.event()?;
        let a = (1.0 - rng.uni()).max(1e-4).powf(-1.0 / TEAR_ALPHA).min(3.0);
        let fall = rng.range(TEAR_FALL.0, TEAR_FALL.1);
        let c = t * RATE;
        let from = ((c - TEAR_RISE * RATE).max(0.0)) as usize;
        let to = ((c + 5.0 * fall * RATE) as usize).min(n);
        for (i, v) in m.iter_mut().enumerate().take(to).skip(from) {
            let u = (i as f32 - c) / RATE;
            *v += a * if u < 0.0 {
                1.0 + u / TEAR_RISE
            } else {
                (-u / fall).exp()
            };
        }
        t += rng.exp(1.0 / TEARS);
    }
    let mut sorted = budget.copied(&m)?;
    // Finite values' percentile is unchanged; this sort requires no scratch heap.
    sorted.sort_unstable_by(f32::total_cmp);
    let top = sorted[sorted.len() * 95 / 100].max(1e-6);
    let mut out = budget.vector(n)?;
    out.extend(m.iter().map(|v| TEAR_FLOOR + (1.0 - TEAR_FLOOR) * v / top));
    Ok(out)
}

/// One N-wave at `at`: +g falling linearly to -g over `len` samples.
fn n_wave(out: &mut [f32], at: usize, len: usize, g: f32) {
    let end = (at + len).min(out.len());
    for (i, o) in out[at.min(end)..end].iter_mut().enumerate() {
        *o += g * (1.0 - 2.0 * i as f32 / len as f32);
    }
}

/// One smeared crackle at `at`: a few pulses and a short noise tail.
fn crack(
    out: &mut [f32],
    at: usize,
    len: f32,
    g: f32,
    rng: &mut Rng,
    budget: &mut Budget,
) -> Result<(), SourceError> {
    let pulses = PULSES.0 + (rng.uni() * (PULSES.1 - PULSES.0 + 1) as f32) as usize;
    let tau = rng.range(TAIL_SECS.0, TAIL_SECS.1) * RATE;
    let span = (pulses as f32 * 3.0 * PULSE_GAP * RATE + 6.0 * tau) as usize;
    let mut local = budget.filled(span.min(out.len().saturating_sub(at)), 0.0)?;
    let (mut k, mut gk) = (0, g);
    for _ in 0..pulses {
        let l = ((len * rng.range(0.6, 1.4) * RATE) as usize).max(2);
        n_wave(&mut local, k, l, gk);
        k += (rng.exp(PULSE_GAP) * RATE) as usize;
        gk *= PULSE_DROP;
    }
    let fc = rng.range(TAIL_HZ.0, TAIL_HZ.1);
    dsp::click(&mut local, 0, fc, tau, TAIL_SHARE * g.abs(), rng, budget)?;
    (out[at..at + local.len()].iter_mut().zip(&local)).for_each(|(o, v)| *o += v);
    Ok(())
}

/// The faint crackle for `seed`, at a clap's loudness.
pub(super) fn crackle(seed: u64, budget: &mut Budget) -> Result<Vec<f32>, SourceError> {
    let mut rng = Rng::new(seed);
    let n = (LEN * RATE) as usize;
    let level = shape(n, &mut rng, budget)?;
    let tear = tears(n, &mut rng, budget)?;
    let bed = bed(n, &mut rng, budget)?;
    let mut out = budget.vector(n)?;
    out.extend(
        bed.iter()
            .zip(&level)
            .map(|(b, l)| b * l * 10f32.powf(BED_DB / 20.0)),
    );
    drop(bed);
    // crackles at random, thinned from the peak rate by the level
    let mut t = rng.exp(1.0 / CRACKS);
    while ((t * RATE) as usize) < n {
        budget.event()?;
        let at = (t * RATE) as usize;
        if rng.uni() < (level[at].min(1.0).powf(CRACK_FOLLOW) * tear[at]).min(1.0) {
            let len = CRACK_SECS.0 * (CRACK_SECS.1 / CRACK_SECS.0).powf(rng.uni());
            let size = (1.0 - rng.uni())
                .max(1e-4)
                .powf(-1.0 / CRACK_ALPHA)
                .min(2.0);
            let sign = if rng.uni() < 0.5 { -1.0 } else { 1.0 };
            let g = sign * size * level[at] * tear[at] * 10f32.powf(CRACK_DB / 20.0);
            crack(&mut out, at, len, g, &mut rng, budget)?;
        }
        t += rng.exp(1.0 / CRACKS);
    }
    dsp::highpass(&mut out, 80.0);
    dsp::onepole(&mut out, SOFT_HZ, RATE);
    dsp::onepole(&mut out, SOFT_HZ, RATE);
    let g = 10f32.powf(RMS_DB / 20.0) / dsp::rms(&out).max(1e-9);
    dsp::scale(&mut out, g);
    Ok(out)
}
