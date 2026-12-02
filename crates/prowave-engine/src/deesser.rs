//! De-esser: the split-band kind Logic's DeEsser 2 is.
//!
//! The signal is split at [`idx::FREQUENCY`] into a low band and a high band (two 12 dB/octave
//! Butterworth halves of a Linkwitz-Riley crossover). Only the high band is level-controlled:
//! its peak is followed (fast attack, short release), the amount it stands above
//! [`idx::THRESHOLD`] sets how far the band ducks, up to [`idx::DEPTH`], and the two bands are
//! summed again. That leaves the body of a vocal untouched while the sibilance is what moves.
//!
//! The band gain is smoothed at audio rate, so a fast syllable does not click, and the
//! reduction is published for the window's meter the way the compressors publish theirs.

use crate::fx::{Biquad, ParamInfo, Shape};
use crate::MAX_FX_PARAMS;

/// The controls, in the order the window shows them.
pub mod idx {
    /// Where the high band starts, in Hz.
    pub const FREQUENCY: usize = 0;
    /// The most the high band may be pulled down, in dB.
    pub const DEPTH: usize = 1;
    /// The high band's level (peak, dBFS) at which the ducking starts.
    pub const THRESHOLD: usize = 2;
    /// Listen: output the controlled high band alone (0 off, 1 on).
    pub const LISTEN: usize = 3;
    /// The output trim, for the level the split costs.
    pub const OUTPUT: usize = 4;
    /// How many parameters.
    pub const COUNT: usize = 5;
}

const fn p(name: &'static str, min: f32, max: f32, default: f32, unit: &'static str) -> ParamInfo {
    ParamInfo {
        name,
        min,
        max,
        default,
        unit,
        log: false,
    }
}

const fn pl(name: &'static str, min: f32, max: f32, default: f32, unit: &'static str) -> ParamInfo {
    ParamInfo {
        name,
        min,
        max,
        default,
        unit,
        log: true,
    }
}

/// The controls.
pub const PARAMS: [ParamInfo; idx::COUNT] = [
    pl("Frequency", 1_500.0, 12_000.0, 6_500.0, "Hz"),
    p("Depth", 0.0, 18.0, 9.0, "dB"),
    p("Threshold", -60.0, 0.0, -24.0, "dB"),
    p("Listen", 0.0, 1.0, 0.0, ""),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];

/// A parameter is "off" when its control cannot make it heard (Listen 0, no depth, no trim).
fn is_off(param: usize, value: f32) -> bool {
    match param {
        idx::LISTEN => value < 0.5,
        _ => value.abs() < 1e-6,
    }
}

/// The de-esser's running state.
#[derive(Clone, Debug)]
pub(crate) struct DeEsser {
    lp: [[Biquad; 2]; 2],
    hp: [[Biquad; 2]; 2],
    setup_freq: f32,
    sr: f32,
    /// The high band's peak, linear.
    env: f32,
    /// The gain the high band is at now, linear (smoothed).
    gain: f32,
    /// The last gain reduction published, in dB (negative).
    reduction_db: f32,
    /// Follow coefficients, per sample.
    attack: f32,
    release: f32,
    smooth: f32,
}

impl DeEsser {
    pub(crate) fn new(sr: f32) -> Self {
        let sr = if sr > 0.0 { sr } else { 48_000.0 };
        let mut d = Self {
            lp: [[Biquad::unity(); 2]; 2],
            hp: [[Biquad::unity(); 2]; 2],
            setup_freq: 0.0,
            sr,
            env: 0.0,
            gain: 1.0,
            reduction_db: 0.0,
            attack: (-1.0 / (0.001 * sr)).exp(),
            release: (-1.0 / (0.060 * sr)).exp(),
            smooth: (-1.0 / (0.002 * sr)).exp(),
        };
        d.setup(6_500.0);
        d
    }

    fn setup(&mut self, freq: f32) {
        let freq = freq.clamp(200.0, self.sr * 0.45);
        if (freq - self.setup_freq).abs() < 1e-3 {
            return;
        }
        self.setup_freq = freq;
        for ch in 0..2 {
            // Linkwitz-Riley 4th order: two cascaded Butterworth halves per band. That is flat
            // (all-pass) when nothing ducks, and steep enough that what is pulled down is the
            // sibilance, not half the vocal.
            for section in 0..2 {
                self.lp[ch][section] = Biquad::make(
                    Shape::Low,
                    freq,
                    std::f32::consts::FRAC_1_SQRT_2,
                    0.0,
                    self.sr,
                );
                self.hp[ch][section] = Biquad::make(
                    Shape::High,
                    freq,
                    std::f32::consts::FRAC_1_SQRT_2,
                    0.0,
                    self.sr,
                );
            }
        }
    }

    /// One frame: `params` are the five controls.
    pub(crate) fn process(&mut self, params: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        self.setup(params[idx::FREQUENCY]);
        let lo_l = {
            let x = self.lp[0][0].tick(l);
            self.lp[0][1].tick(x)
        };
        let lo_r = {
            let x = self.lp[1][0].tick(r);
            self.lp[1][1].tick(x)
        };
        // Each band is two cascaded Butterworth sections; their sum is an all-pass at unity
        // magnitude (checked in `crossover_probe`), so the unit is flat when nothing ducks.
        let hi_l = {
            let x = self.hp[0][0].tick(l);
            self.hp[0][1].tick(x)
        };
        let hi_r = {
            let x = self.hp[1][0].tick(r);
            self.hp[1][1].tick(x)
        };
        // The peak of the high band, with a release that lets a syllable end: attack is nearly
        // instant, release 60 ms.
        let peak = hi_l.abs().max(hi_r.abs());
        self.env = if peak > self.env {
            peak + (self.env - peak) * self.attack
        } else {
            peak + (self.env - peak) * self.release
        };
        let env_db = 20.0 * (self.env.max(1e-9)).log10();
        let over = (env_db - params[idx::THRESHOLD]).max(0.0);
        // Full depth once the band stands 12 dB over the threshold; a little under it ducks
        // part of the way, so a quiet syllable is not treated like a loud one.
        let wanted_db = -(params[idx::DEPTH] * (over / 12.0).min(1.0));
        let wanted = 10f32.powf(wanted_db / 20.0);
        self.gain = wanted + (self.gain - wanted) * self.smooth;
        self.reduction_db = 20.0 * self.gain.max(1e-9).log10();
        let (hi_l, hi_r) = (hi_l * self.gain, hi_r * self.gain);
        let trim = 10f32.powf(params[idx::OUTPUT] / 20.0);
        if params[idx::LISTEN] >= 0.5 {
            (hi_l * trim, hi_r * trim)
        } else {
            ((lo_l + hi_l) * trim, (lo_r + hi_r) * trim)
        }
    }

    /// The last gain reduction in dB (negative; 0 when nothing ducked).
    pub(crate) fn reduction_db(&self) -> f32 {
        self.reduction_db.min(0.0)
    }

    /// A control that cannot be heard (see [`is_off`]).
    pub(crate) fn is_neutral(param: usize, value: f32) -> bool {
        is_off(param, value)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// RMS of `v` after `skip` frames: a magnitude that does not depend on where the samples
    /// happened to land, unlike a peak over a handful of periods.
    fn rms(v: &[f32], skip: usize) -> f32 {
        let tail = &v[skip..];
        (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt()
    }

    fn params(freq: f32, depth: f32, threshold: f32) -> [f32; MAX_FX_PARAMS] {
        let mut p = [0.0; MAX_FX_PARAMS];
        p[idx::FREQUENCY] = freq;
        p[idx::DEPTH] = depth;
        p[idx::THRESHOLD] = threshold;
        p
    }

    /// Runs `hz` through a fresh unit and returns (input RMS, output RMS) of the settled half.
    fn run(hz: f32, params: [f32; MAX_FX_PARAMS], sr: f32) -> (f32, f32) {
        let mut d = DeEsser::new(sr);
        let frames = 24_000;
        let mut input = Vec::with_capacity(frames);
        for i in 0..frames {
            let t = i as f32 / sr;
            input.push(0.7 * (std::f32::consts::TAU * hz * t).sin());
        }
        let mut out = Vec::with_capacity(frames);
        for &x in &input {
            out.push(d.process(&params, x, x).0);
        }
        let skip = frames / 2;
        (rms(&input, skip), rms(&out, skip))
    }

    /// A sibilant band is pulled down by a useful amount; the body of the sound (well below
    /// the split) is not touched.
    #[test]
    fn a_loud_high_band_is_pulled_down_and_low_frequencies_pass() {
        let (sib_in, sib) = run(9_000.0, params(6_500.0, 12.0, -24.0), 48_000.0);
        let drop_db = 20.0 * (sib / sib_in).log10();
        assert!(
            drop_db < -5.0,
            "the sibilance is pulled down ({drop_db:.1} dB)"
        );
        let (body_in, body) = run(300.0, params(6_500.0, 12.0, -24.0), 48_000.0);
        let body_db = 20.0 * (body / body_in).log10();
        assert!(body_db.abs() < 0.3, "the body passes ({body_db:+.2} dB)");
    }

    /// Below the threshold nothing ducks, and Listen outputs the high band alone.
    #[test]
    fn nothing_ducks_below_the_threshold_and_listen_solos_the_band() {
        let (quiet_in, quiet) = run(9_000.0, params(6_500.0, 12.0, -1.0), 48_000.0);
        assert!(
            (20.0 * (quiet / quiet_in).log10()).abs() < 0.3,
            "under the threshold the band is left alone"
        );
        let mut listen = params(6_500.0, 6.0, -24.0);
        listen[idx::LISTEN] = 1.0;
        let (body_in, hi_only_body) = run(300.0, listen, 48_000.0);
        assert!(
            20.0 * (hi_only_body / body_in).log10() < -30.0,
            "Listen removes the body: {hi_only_body}"
        );
    }
}

#[cfg(test)]
mod probe {
    #[test]
    fn crossover_probe() {
        use super::DeEsser;
        let sr = 48_000.0f32;
        let mut d = DeEsser::new(sr);
        let mut p = [0.0f32; crate::MAX_FX_PARAMS];
        p[super::idx::FREQUENCY] = 6_500.0;
        p[super::idx::DEPTH] = 0.0;
        p[super::idx::THRESHOLD] = -80.0;
        let mut worst = 0f32;
        for hz in [100.0f32, 300.0, 1000.0, 3000.0, 6500.0, 8000.0, 12000.0] {
            let mut sums = (0f32, 0f32);
            for i in 0..9600 {
                let x = 0.5 * (std::f32::consts::TAU * hz * i as f32 / sr).sin();
                let y = d.process(&p, x, x).0;
                if i > 4800 {
                    sums = (sums.0 + x * x, sums.1 + y * y);
                }
            }
            let db = 10.0 * (sums.1 / sums.0).log10();
            worst = worst.max(db.abs());
        }
        assert!(worst < 0.2, "the split is flat: worst {worst:+.2} dB");
    }
}
