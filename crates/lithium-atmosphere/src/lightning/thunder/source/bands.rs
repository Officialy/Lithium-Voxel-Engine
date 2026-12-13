// SPDX-License-Identifier: Apache-2.0
// Derived from Thoralf-M/thunder-synth at 55f605981cdc27d81b5740acc9ada133715eaab5.
// Modified for Lithium: fixed filter-definition storage and explicit errors.
// See ORIGIN.md and LICENSE-APACHE-2.0 in this directory.

//! The clap's 32 bands: ERB-rate spaced 30 Hz to 10 kHz, each a 4-pole
//! Butterworth band-pass designed as scipy's `butter(2, band, 'band',
//! output='sos')` does, the filters the clap statistics were measured with.

use super::SourceError;
use super::dsp::RATE;
use std::f64::consts::PI;
use std::sync::OnceLock;

pub(super) const NB: usize = 32;

#[derive(Clone, Copy)]
pub(super) struct Band {
    /// Two biquad sections, b0 b1 b2 a0 a1 a2 (a0 = 1).
    pub(super) sos: [[f32; 6]; 2],
    /// The envelope follower's corner: half the bandwidth, Hz.
    pub(super) env_fc: f32,
    /// Centre on the ERB-rate scale, Hz.
    pub(super) centre: f32,
}

pub(super) fn bands() -> Result<&'static [Band; NB], SourceError> {
    static BANDS: OnceLock<Result<[Band; NB], SourceError>> = OnceLock::new();
    BANDS
        .get_or_init(|| {
            let erb = |f: f64| 21.4 * (1.0 + 0.00437 * f).log10();
            let ierb = |e: f64| (10f64.powf(e / 21.4) - 1.0) / 0.00437;
            let (a, b) = (erb(30.0), erb(10_000.0));
            let step = (b - a) / NB as f64;
            let mut out = [Band {
                sos: [[0.0; 6]; 2],
                env_fc: 0.0,
                centre: 0.0,
            }; NB];
            for (k, band) in out.iter_mut().enumerate() {
                let (lo, hi) = (ierb(a + k as f64 * step), ierb(a + (k + 1) as f64 * step));
                *band = Band {
                    sos: bandpass(lo, hi, f64::from(RATE))?.map(|s| s.map(|v| v as f32)),
                    env_fc: ((hi - lo) / 2.0) as f32,
                    centre: ierb(a + (k as f64 + 0.5) * step) as f32,
                };
            }
            Ok(out)
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Direct form II transposed, zero initial state.
pub(super) fn filter(sos: &[[f32; 6]; 2], s: &mut [f32]) {
    for q in sos {
        let (mut z1, mut z2) = (0.0f32, 0.0f32);
        for v in s.iter_mut() {
            let x = *v;
            let y = q[0] * x + z1;
            z1 = q[1] * x - q[4] * y + z2;
            z2 = q[2] * x - q[5] * y;
            *v = y;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Cx {
    re: f64,
    im: f64,
}

impl Cx {
    const fn new(re: f64, im: f64) -> Cx {
        Cx { re, im }
    }
    fn add(self, o: Cx) -> Cx {
        Cx::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: Cx) -> Cx {
        Cx::new(self.re - o.re, self.im - o.im)
    }
    fn mul(self, o: Cx) -> Cx {
        Cx::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
    /// numpy's (Smith's) division.
    fn div(self, o: Cx) -> Cx {
        if o.re.abs() >= o.im.abs() {
            let (rat, scl) = (o.im / o.re, 1.0 / (o.re + o.im * o.im / o.re));
            Cx::new(
                (self.re + self.im * rat) * scl,
                (self.im - self.re * rat) * scl,
            )
        } else {
            let (rat, scl) = (o.re / o.im, 1.0 / (o.im + o.re * o.re / o.im));
            Cx::new(
                (self.re * rat + self.im) * scl,
                (self.im * rat - self.re) * scl,
            )
        }
    }
    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    /// The principal square root.
    fn sqrt(self) -> Cx {
        let t = ((self.re.abs() + self.abs()) / 2.0).sqrt();
        if t == 0.0 {
            Cx::default()
        } else if self.re >= 0.0 {
            Cx::new(t, self.im / (2.0 * t))
        } else {
            Cx::new(self.im.abs() / (2.0 * t), t.copysign(self.im))
        }
    }
}

/// A 4-pole Butterworth band-pass `lo`..`hi` Hz: scipy's analog prototype,
/// band transform, bilinear transform and pole/zero pairing.
fn bandpass(lo: f64, hi: f64, fs: f64) -> Result<[[f64; 6]; 2], SourceError> {
    let warped = [lo, hi].map(|f| 2.0 * 2.0 * (PI * (f / (fs / 2.0)) / 2.0).tan());
    let bw = warped[1] - warped[0];
    let wo = (warped[0] * warped[1]).sqrt();
    // buttap(2): -exp(i pi m / 4), m = -1, 1
    let proto = [-1.0f64, 1.0].map(|m| {
        let (s, c) = (PI * m / 4.0).sin_cos();
        Cx::new(-c, -s)
    });
    let p_lp = proto.map(|p| Cx::new(p.re * bw / 2.0, p.im * bw / 2.0));
    let root = p_lp.map(|p| p.mul(p).sub(Cx::new(wo * wo, 0.0)).sqrt());
    let p_bp = [
        p_lp[0].add(root[0]),
        p_lp[1].add(root[1]),
        p_lp[0].sub(root[0]),
        p_lp[1].sub(root[1]),
    ];
    let four = Cx::new(4.0, 0.0);
    let p_z = p_bp.map(|p| four.add(p).div(four.sub(p)));
    let den = p_bp
        .iter()
        .fold(Cx::new(1.0, 0.0), |a, &p| a.mul(four.sub(p)));
    let k = bw * bw * Cx::new(16.0, 0.0).div(den).re;
    // one pole of each conjugate pair; the one nearest the unit circle goes
    // last, with the double zero nearest to it
    let mut up = [Cx::default(); 2];
    let mut count = 0;
    for p in p_z.into_iter().filter(|p| p.im > 0.0) {
        let Some(slot) = up.get_mut(count) else {
            return Err(SourceError::NonFinite);
        };
        *slot = p;
        count += 1;
    }
    if count != 2 {
        return Err(SourceError::NonFinite);
    }
    if up[0].re.total_cmp(&up[1].re).is_gt() {
        up.swap(0, 1);
    }
    let worst = |p: &Cx| (1.0 - p.abs()).abs();
    let last = usize::from(worst(&up[1]) < worst(&up[0]));
    let (p1, p0) = (up[last], up[1 - last]);
    let near_one = Cx::new(1.0, 0.0).sub(p1).abs() <= Cx::new(-1.0, 0.0).sub(p1).abs();
    // b1 of a double zero at +1 is -2, at -1 it is 2
    let b1 = if near_one { -2.0 } else { 2.0 };
    let section = |p: Cx, b1: f64| [1.0, b1, 1.0, 1.0, -(p.re + p.re), p.re * p.re + p.im * p.im];
    let mut s = [section(p0, -b1), section(p1, b1)];
    s[0][..3].iter_mut().for_each(|v| *v *= k);
    Ok(s)
}
