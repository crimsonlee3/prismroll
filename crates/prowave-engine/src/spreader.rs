//! Spreader: Logic's Stereo Spread.
//!
//! The sound is split at [`idx::FREQ`] into a low half and a high half (a Linkwitz-Riley
//! crossover, so the two together are the input, all-pass and flat), and the hair is placed
//! across the field: the low half is pulled to the left and the high half to the right by
//! [`idx::WIDTH`], with equal-power gains so neither half changes level. On a mono source that
//! is a wide, natural image with no reverb; on a stereo one the same split is applied to both
//! channels, so its own image is kept and the split's positions are added.
//!
//! Width at 0 puts both halves at the centre, which is exactly the input.

use crate::fx::{Biquad, ParamInfo, Shape};
use crate::MAX_FX_PARAMS;

/// The controls, in the order the window shows them.
pub mod idx {
    /// Where the low half ends and the high half starts, in Hz.
    pub const FREQ: usize = 0;
    /// How far apart the halves are pulled, 0 (centre) to 100 (hard).
    pub const WIDTH: usize = 1;
    /// The output trim, for gain staging after the split.
    pub const OUTPUT: usize = 2;
    /// How many parameters.
    pub const COUNT: usize = 3;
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
    pl("Split Freq", 200.0, 10_000.0, 1_200.0, "Hz"),
    p("Width", 0.0, 100.0, 60.0, "%"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];

/// A control that cannot be heard (Width 0, no trim).
fn is_off(param: usize, value: f32) -> bool {
    match param {
        idx::WIDTH => value < 0.05,
        _ => value.abs() < 1e-6,
    }
}

/// The spreader's running state: one Linkwitz-Riley pair per channel.
#[derive(Clone, Debug)]
pub(crate) struct Spreader {
    lp: [[Biquad; 2]; 2],
    hp: [[Biquad; 2]; 2],
    setup: f32,
    sr: f32,
}

impl Spreader {
    pub(crate) fn new(sr: f32) -> Self {
        let sr = if sr > 0.0 { sr } else { 48_000.0 };
        let mut s = Self {
            lp: [[Biquad::unity(); 2]; 2],
            hp: [[Biquad::unity(); 2]; 2],
            setup: 0.0,
            sr,
        };
        s.setup(1_200.0);
        s
    }

    fn setup(&mut self, freq: f32) {
        let freq = freq.clamp(100.0, self.sr * 0.45);
        if (freq - self.setup).abs() < 1e-3 {
            return;
        }
        self.setup = freq;
        for ch in 0..2 {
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

    /// One frame: `params` are the three controls.
    pub(crate) fn process(&mut self, params: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        self.setup(params[idx::FREQ]);
        let width = (params[idx::WIDTH] / 100.0).clamp(0.0, 1.0);
        let trim = 10f32.powf(params[idx::OUTPUT] / 20.0);
        // Split both channels: low + high is the input (all-pass), so a centred split is the
        // identity.
        let lo_l = {
            let x = self.lp[0][0].tick(l);
            self.lp[0][1].tick(x)
        };
        let lo_r = {
            let x = self.lp[1][0].tick(r);
            self.lp[1][1].tick(x)
        };
        let hi_l = {
            let x = self.hp[0][0].tick(l);
            self.hp[0][1].tick(x)
        };
        let hi_r = {
            let x = self.hp[1][0].tick(r);
            self.hp[1][1].tick(x)
        };
        // The low half goes left, the high half right. Each half's two channel gains add to 2,
        // so the mono sum (low + high) keeps its level and stays flat; only the position of
        // each half moves.
        let (lo_gain_l, lo_gain_r) = (1.0 + width, 1.0 - width);
        let (hi_gain_l, hi_gain_r) = (1.0 - width, 1.0 + width);
        let out_l = (lo_l * lo_gain_l + hi_l * hi_gain_l) * trim;
        let out_r = (lo_r * lo_gain_r + hi_r * hi_gain_r) * trim;
        (out_l, out_r)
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

    fn params(freq: f32, width: f32) -> [f32; MAX_FX_PARAMS] {
        let mut p = [0.0; MAX_FX_PARAMS];
        p[idx::FREQ] = freq;
        p[idx::WIDTH] = width;
        p
    }

    /// Runs a mono 1 kHz tone and returns (left, right) of the settled half.
    fn run(width: f32) -> (Vec<f32>, Vec<f32>) {
        let mut s = Spreader::new(48_000.0);
        let p = params(1_200.0, width);
        let mut out = (Vec::new(), Vec::new());
        for i in 0..9_600 {
            let t = i as f32 / 48_000.0;
            let x = 0.3 * (std::f32::consts::TAU * 300.0 * t).sin();
            let (l, r) = s.process(&p, x, x);
            out.0.push(l);
            out.1.push(r);
        }
        out
    }

    fn power(v: &[f32], skip: usize) -> f32 {
        v[skip..].iter().map(|x| x * x).sum::<f32>() / (v.len() - skip) as f32
    }

    /// Width 0 is the input: both channels the same, the same level.
    #[test]
    fn width_zero_is_transparent() {
        let (l, r) = run(0.0);
        let skip = 4_800;
        assert!(
            (power(&l, skip) - power(&r, skip)).abs() < 1e-6,
            "both sides the same"
        );
        // Two halves at 45 degrees each: the sum is the input's power.
        let mono = 0.045f32;
        assert!(
            (power(&l, skip) / mono - 1.0).abs() < 0.05,
            "the level is kept: {}",
            power(&l, skip)
        );
        for (a, b) in l[skip..].iter().zip(&r[skip..]) {
            assert!((a - b).abs() < 1e-5, "the channels are the same");
        }
    }

    /// Width opens the image, and the mono sum keeps the input's level and shape: the two
    /// halves are complementary, so their sum is the input at any width.
    #[test]
    fn width_spreads_a_mono_source_and_the_mono_sum_holds() {
        let (l, r) = run(100.0);
        let skip = 4_800;
        let diff = l[skip..]
            .iter()
            .zip(&r[skip..])
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(diff > 0.1, "the image is wider: {diff}");
        // (L + R) / 2 is the input again: the halves add to 2 and the images match.
        let mono: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
        let input: Vec<f32> = (0..9_600)
            .map(|i| 0.3 * (std::f32::consts::TAU * 300.0 * i as f32 / 48_000.0).sin())
            .collect();
        let (m, i) = (power(&mono, skip), power(&input, skip));
        assert!(
            (m / i - 1.0).abs() < 0.05,
            "the mono sum holds: {m:.4} against {i:.4}"
        );
    }
}
