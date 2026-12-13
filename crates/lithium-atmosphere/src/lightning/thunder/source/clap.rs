// SPDX-License-Identifier: Apache-2.0
// Derived from Thoralf-M/thunder-synth at 55f605981cdc27d81b5740acc9ada133715eaab5.
// Modified for Lithium: bounded work, fallible allocation and explicit errors.
// See ORIGIN.md and LICENSE-APACHE-2.0 in this directory.

//! A clap drawn from statistics (clap_data): per band the mean decay curve
//! of the recorded claps, stretched and tilted anew every seed, with
//! roughness of the measured depth on top, a crisp first 70 ms, a few
//! peals, and a tail of small broadband grains over a gentle wander. Noise
//! carriers as the recordings' texture fits have them, their grit fading
//! after the crack.
//!
//! The numbers came out of a search toward the recorded claps' measured
//! character (full for 0.1 s, then a lumpy rolling tail, standing 13 dB
//! over the roll): rated blind 4.0, level with them. AI audio classifiers
//! are no guide here: to them a close crack is an "explosion", and
//! following them rated 1.0 ("no clap at all").

use super::bands::{self, NB};
use super::clap_data::*;
use super::dsp::{self, RATE, Rng};
use super::{Budget, SourceError};

/// Per-seed decay stretch: faster than the mean curve (0.85..1.2 was rated
/// "too deep and long").
const STRETCH: (f32, f32) = (0.7307, 0.8676);
/// Per-seed band offsets, share of the measured clap-to-clap spread.
const SPREAD: f32 = 0.1119;
/// Roughness: the part every band shares, and each band's own; the
/// recorded claps' lumpiness (3.4 dB in the low bands) needs both near 1.
const ROUGH: (f32, f32) = (0.9325, 1.1344);
/// dB above 2 kHz over the first CRISP_SECS, and the attack (s): the final
/// clap should be "crisp".
const CRISP_DB: f32 = 4.9794;
const CRISP_SECS: f32 = 0.0711;
const ATTACK: f32 = 0.0008;
/// The tail (from 0.25 s) wanders this much (dB), decaying this much
/// faster than the mean curve from 0.2 s on (dB/s): the recorded claps
/// roll on, lumpy; a smooth tail was "too much reverb", "too long"; at
/// 4.5 dB/s it sank to -33 dB by 2 s where the recording keeps rolling
/// between -18 and -23 ("not as rich as the recording").
const TAIL_DB: f32 = 2.0;
const TAIL_TRIM: f32 = 2.5;
/// How long the tail's level holds a direction, s: an irregular wander, no
/// events. A train of fast-rising swells (2.6 a second) pumped "quieter and
/// louder in an artificial interval", and a big one half a second in was
/// "the initial clap repeated, just delayed and not so loud".
const TAIL_TAU: f32 = 0.15;
/// The low boom falls this much more (dB) from LOW_TRIM_AT over 0.4 s,
/// fully at 65 Hz, none from 400 Hz: a lingering deep boom was "too deep".
const LOW_TRIM_DB: f32 = 2.0;
const LOW_TRIM_AT: f32 = 0.041;
/// A tilt over the whole clap, dB per octave above 800 Hz, at most TILT_MAX.
const TILT: f32 = -0.2462;
const TILT_MAX: f32 = 5.0;
/// The mean curve's first PUNCH s played twice as fast (averaged over three
/// claps, its peak is wide).
const PUNCH: f32 = 0.047;
/// The tail's wander: this share is the same in every band, the rest each
/// band's own, within TAIL_CLIP standard deviations either way. A tail
/// moving as one block was less rich than the recording (its far bands
/// correlate 0.82, ours were 0.88); deep dips were "goes silent, then comes
/// back loud".
const TAIL_SHARE: f32 = 0.4;
const TAIL_CLIP: f32 = 1.5;
/// Grains: the tail's texture, small broadband bumps at random times,
/// GRAINS a second from GRAIN_FROM s on, GRAIN_DB high, rising and falling
/// over GRAIN_RISE and GRAIN_FALL s, each tilted up to GRAIN_TILT dB/oct
/// about 1 kHz (so none is a copy of another or of the crack). The
/// recording's tail jitters 2.9 dB from 10 ms to 10 ms; a
/// smooth tail (1.9) was "roaring, like a TIE fighter".
const GRAINS: f32 = 20.0;
const GRAIN_FROM: f32 = 0.08;
const GRAIN_DB: (f32, f32) = (2.0, 7.0);
const GRAIN_RISE: (f32, f32) = (0.005, 0.015);
const GRAIN_FALL: (f32, f32) = (0.02, 0.08);
const GRAIN_TILT: f32 = 3.0;

/// One grain: at s, linear gain over 1, rise s, fall s, tilt dB/oct.
type Grain = (f32, f32, f32, f32, f32);
/// Peals: swells after the crack, PEALS a second within PEAL_AT s, PEAL_DB
/// over the tail's level at that moment, rising and falling over PEAL_RISE
/// and PEAL_FALL s, PEAL_DARK dB darker at 8 kHz. Set against the body's
/// level instead, a late peal came 16 dB out of near-silence: "goes silent,
/// then comes back loud with a similar sound"; earlier than 0.6 s or more
/// than 6 dB over the tail, one came within 3 dB of the crack itself.
const PEALS: f32 = 0.3548;
const PEAL_AT: (f32, f32) = (0.6, 2.2);
const PEAL_DB: (f32, f32) = (2.0, 6.0);
const PEAL_RISE: (f32, f32) = (0.0205, 0.0999);
const PEAL_FALL: (f32, f32) = (0.2438, 0.2682);
const PEAL_DARK: f32 = 20.0;
/// RMS a clap is levelled to, dBFS: the recordings' roll-to-clap ratio.
const RMS_DB: f32 = -20.0;
/// The tail sinks QUIET_DB from 0.1 s to 0.4 s under the crack: the
/// recording's tail (0.5 to 1.5 s) sits 12 to 15 dB under its crack, ours
/// sat 9 to 11, and a loud tail is heard as distance ("farther away").
const QUIET_DB: f32 = 4.0;

/// How deep a band is: 1 at 65 Hz, 0 from 400 Hz, log-linear between.
fn deep(fc: f32) -> f32 {
    ((400.0 / fc).log2() / (400.0f32 / 65.0).log2()).clamp(0.0, 1.0)
}

fn quiet(t: f32) -> f32 {
    -QUIET_DB * ((t - 0.1) / 0.3).clamp(0.0, 1.0)
}

fn low_trim(fc: f32, t: f32) -> f32 {
    -LOW_TRIM_DB * deep(fc) * ((t - LOW_TRIM_AT) / 0.4).clamp(0.0, 1.0)
}

fn tilt(fc: f32) -> f32 {
    (TILT * (fc / 800.0).log2().max(0.0)).min(TILT_MAX)
}

/// The grit's depth: full over the crack, from 0.15 s after the onset down
/// to 30 % by 0.8 s; grit all through the tail was rated "distorted".
fn grit_depth(i: usize) -> f32 {
    let t = i as f32 / RATE - PRE;
    1.0 - 0.7 * ((t - 0.15) / 0.65).clamp(0.0, 1.0)
}

/// Envelope frames per second.
const FPS: f32 = 1000.0;
/// The clap starts this long before its onset, as the recorded ones did.
const PRE: f32 = 0.06;

/// The recordings' texture fit: band noise with its own envelope
/// flattened (`beta`) and fast log-amplitude grit added (`sigma` dB).
fn carrier(
    n: usize,
    b: usize,
    rng: &mut Rng,
    budget: &mut Budget,
) -> Result<Vec<f32>, SourceError> {
    let band = &bands::bands()?[b];
    let mut c = dsp::white(n, rng, budget)?;
    bands::filter(&band.sos, &mut c);
    dsp::unit(&mut c);
    let (beta, sigma) = (CLAP_BETA[b], CLAP_SIGMA[b]);
    if beta > 0.0 {
        let mut env = budget.vector(c.len())?;
        env.extend(c.iter().map(|v| v.abs()));
        dsp::onepole(&mut env, band.env_fc, RATE);
        let m = env.iter().sum::<f32>() / n as f32;
        c.iter_mut()
            .zip(&env)
            .for_each(|(v, e)| *v *= (-beta * (e / m + 1e-3).ln()).exp());
        dsp::unit(&mut c);
    }
    if sigma > 0.0 {
        let g = dsp::wobble_by(n, 150.0, sigma, grit_depth, rng, budget)?;
        c.iter_mut().zip(&g).for_each(|(v, g)| *v *= g);
        dsp::unit(&mut c);
    }
    Ok(c)
}

fn punch(t: f32) -> f32 {
    if t < PUNCH { 2.0 * t } else { t + PUNCH }
}

/// Band `b`'s mean curve at `t` s after onset, dB.
fn curve(b: usize, t: f32) -> f32 {
    let i = CLAP_T
        .iter()
        .position(|&x| x > t)
        .unwrap_or(CLAP_T.len() - 1)
        .max(1);
    let (t0, t1) = (CLAP_T[i - 1], CLAP_T[i]);
    let u = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
    CLAP_DB[b][i - 1] + (CLAP_DB[b][i] - CLAP_DB[b][i - 1]) * u
}

/// What one band shares with the others this seed.
struct Shared {
    stretch: f32,
    off: Vec<f32>,
    rough: Vec<f32>,
    tail: Vec<f32>,
    /// Peals: at s, dB, rise s, fall s.
    peals: Vec<(f32, f32, f32, f32)>,
    grains: Vec<Grain>,
}

fn envelope(
    b: usize,
    frames: usize,
    s: &Shared,
    rng: &mut Rng,
    budget: &mut Budget,
) -> Result<Vec<f32>, SourceError> {
    let own = dsp::gp(frames, 0.004, FPS, rng, budget)?;
    let own_tail = dsp::gp(frames, TAIL_TAU, FPS, rng, budget)?;
    let own_share = (1.0 - TAIL_SHARE * TAIL_SHARE).sqrt();
    let fc = bands::bands()?[b].centre;
    let high = fc > 2000.0;
    let mut out = budget.vector(frames)?;
    for k in 0..frames {
        let t = k as f32 / FPS - PRE;
        if t < -0.01 {
            out.push(0.0);
            continue;
        }
        let d = curve(b, punch(if t > 0.0 { t / s.stretch } else { t }));
        let rough = CLAP_FLUCT[b] * (ROUGH.0 * s.rough[k] + ROUGH.1 * own[k]);
        let crisp = if high && t < CRISP_SECS {
            CRISP_DB * (1.0 - t.max(0.0) / CRISP_SECS)
        } else {
            0.0
        };
        // the tail rumbles as the upper channel's sound arrives
        let swell = (TAIL_SHARE * s.tail[k] + own_share * own_tail[k]).clamp(-TAIL_CLIP, TAIL_CLIP);
        let tail = TAIL_DB * swell * ((t - 0.25) / 0.25).clamp(0.0, 1.0)
            - TAIL_TRIM * (t - 0.2).max(0.0)
            + quiet(t);
        let ramp = ((t + 0.01) / ATTACK).clamp(0.0, 1.0);
        let common = s.off[b] * CLAP_SPREAD[b] * SPREAD + rough + tail + tilt(fc);
        let main = ramp * 10f32.powf((d + common + crisp + low_trim(fc, t)) / 20.0);
        let dark = -PEAL_DARK * ((fc / 500.0).log2() / 4.0).clamp(0.0, 1.0);
        // the main tail's level where a peal starts, without its roughness
        let level_at = |at: f32| {
            curve(b, punch(at / s.stretch)) + low_trim(fc, at) - TAIL_TRIM * (at - 0.2).max(0.0)
                + quiet(at)
        };
        let peals: f32 = (s.peals.iter())
            .filter(|p| t > p.0 - p.2)
            .map(|&(at, g, rise, fall)| {
                let u = t - at;
                let shape = if u < 0.0 {
                    1.0 + u / rise
                } else {
                    (-u / fall).exp()
                };
                shape
                    * 10f32.powf(
                        (level_at(at) + g + dark + rough + s.off[b] * CLAP_SPREAD[b] * SPREAD)
                            / 20.0,
                    )
            })
            .sum();
        // the grains lift whatever is there, each with its own tilt
        let lift: f32 = (s.grains.iter())
            .filter(|g| t > g.0 - g.2 && t < g.0 + 5.0 * g.3)
            .map(|&(at, gain, rise, fall, tilt)| {
                let u = t - at;
                let shape = if u < 0.0 {
                    1.0 + u / rise
                } else {
                    (-u / fall).exp()
                };
                gain * shape * 10f32.powf(tilt * (fc / 1000.0).log2() / 20.0)
            })
            .sum();
        out.push((main + peals) * (1.0 + lift));
    }
    Ok(out)
}

fn grains(secs: f32, rng: &mut Rng, budget: &mut Budget) -> Result<Vec<Grain>, SourceError> {
    let mut out = budget.vector(budget.remaining_events())?;
    let mut t = GRAIN_FROM;
    loop {
        budget.event()?;
        t += rng.exp(1.0 / GRAINS);
        if t > secs {
            return Ok(out);
        }
        let gain = 10f32.powf(rng.range(GRAIN_DB.0, GRAIN_DB.1) / 20.0) - 1.0;
        let (rise, fall) = (
            rng.range(GRAIN_RISE.0, GRAIN_RISE.1),
            rng.range(GRAIN_FALL.0, GRAIN_FALL.1),
        );
        out.push((t, gain, rise, fall, rng.range(-GRAIN_TILT, GRAIN_TILT)));
    }
}

fn peals(rng: &mut Rng, budget: &mut Budget) -> Result<Vec<(f32, f32, f32, f32)>, SourceError> {
    let mut out = budget.vector(budget.remaining_events())?;
    let mut t = PEAL_AT.0;
    loop {
        budget.event()?;
        t += rng.exp(1.0 / PEALS);
        if t > PEAL_AT.1 {
            return Ok(out);
        }
        out.push((
            t,
            rng.range(PEAL_DB.0, PEAL_DB.1),
            rng.range(PEAL_RISE.0, PEAL_RISE.1),
            rng.range(PEAL_FALL.0, PEAL_FALL.1),
        ));
    }
}

/// One clap of `secs`, at its level, the last 0.8 s faded out.
pub(super) fn clap(seed: u64, secs: f32, budget: &mut Budget) -> Result<Vec<f32>, SourceError> {
    let mut rng = Rng::new(seed);
    let n = (secs * RATE) as usize;
    let frames = (n as f32 / RATE * FPS) as usize + 2;
    let shared = Shared {
        stretch: rng.range(STRETCH.0, STRETCH.1),
        // smooth across bands: a new clap every seed
        off: dsp::gp(NB, 4.0, 1.0, &mut rng, budget)?,
        rough: dsp::gp(frames, 0.004, FPS, &mut rng, budget)?,
        tail: dsp::gp(frames, TAIL_TAU, FPS, &mut rng, budget)?,
        peals: peals(&mut rng, budget)?,
        grains: grains(secs, &mut rng, budget)?,
    };
    let mut out = budget.filled(n, 0.0)?;
    for b in 0..NB {
        let e = envelope(b, frames, &shared, &mut rng, budget)?;
        let c = carrier(n, b, &mut rng, budget)?;
        for (i, (o, c)) in out.iter_mut().zip(&c).enumerate() {
            // frames to samples, linear between them
            let x = i as f32 / RATE * FPS;
            let k = (x as usize).min(frames - 1);
            *o += c * (e[k] + (e[(k + 1).min(frames - 1)] - e[k]) * x.fract());
        }
    }
    Ok(dsp::finish(out, RMS_DB, 0.005, 0.8))
}
