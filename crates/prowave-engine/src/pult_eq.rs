//! Pult EQ: the passive-program tube equaliser, ported from Traven's NullLab Tube EQ.
//!
//! Logic Pro equivalent: the Vintage EQ family (Vintage Console EQ, Vintage Graphic EQ…); the
//! controls follow the Pultec layout the board's Tube EQP faceplate prints.
//!
//! This is a port of the delivered plug-in's DSP (`audio/plugins/tube_eq/EqDsp.h` and
//! `PluginProcessor.cpp`), not a fresh model:
//!
//! - **Low band:** a selectable corner (20, 30, 60 or 100 Hz) with a boost shelf and an atten
//!   shelf. They are **not mirror images**: the cut shelf sits half an octave above the boost
//!   (√2 × the corner) and the boost's Q rises with the cut (`0.65 + 0.35·b + 0.90·b·c`), so a
//!   boost and a cut at the same frequency do not cancel: they make the hardware's bump below
//!   the corner and dip above it.
//! - **High band:** a bell at 3–16 kHz whose Q comes from Bandwidth (0 % broad at Q 0.45,
//!   100 % sharp at Q 7, log-mapped), and a separate high-cut shelf at 5, 10 or 20 kHz.
//! - **Input and output coupling capacitors**: one-pole 5 Hz high passes, so the response is
//!   intentionally −0.5 dB at 20 Hz.
//! - **Valve stage:** the delivered triode transfer — asymmetric tanh, drive 1.2, bias 0.08 —
//!   **always in the path**, so the unit is flat at unity settings but not linear (H3 ≈ −43 dB
//!   at 1 kHz −12 dBFS). It runs inside 4× oversampling. Input and Output are the faceplate
//!   trims at their frozen parameter indices.
//! - **Drive:** Pro Wave's own extra control (index 10, frozen), a pre-gain into the valve with
//!   level compensation; Drive 0 is exactly the delivered plug-in.
//!
//! The oversampler is a 4× polyphase-free multirate design of our own (an elliptic low pass at
//! 4× in each direction plus a small fractional delay); its measured latency is **6 samples at
//! the base rate**, the latency the delivered plug-in reports, so PDC aligns the unit the same
//! way. The filters' coefficients are double precision like the plug-in's (the low band runs to
//! 20 Hz). Everything is allocation free and safe for any parameter value.

use crate::fx::MAX_FX_PARAMS;

/// Parameter numbers. These are frozen: saved projects and automation lanes refer to them.
pub mod idx {
    pub const MODE: usize = 0;
    pub const INPUT: usize = 1;
    pub const LOW_FREQ: usize = 2;
    pub const LOW_BOOST: usize = 3;
    pub const LOW_ATTEN: usize = 4;
    pub const HIGH_BOOST: usize = 5;
    pub const HIGH_FREQ: usize = 6;
    pub const BANDWIDTH: usize = 7;
    pub const HIGH_ATTEN: usize = 8;
    pub const ATTEN_FREQ: usize = 9;
    pub const DRIVE: usize = 10;
    pub const OUTPUT: usize = 11;
    pub const COUNT: usize = 12;
}

/// The values of the Mode selector.
pub const MODES: [&str; 4] = ["Off", "Stereo", "Mid", "Side"];
/// The corner frequencies of the Low Freq selector, in Hz.
pub const LOW_FREQS: [f32; 4] = [20.0, 30.0, 60.0, 100.0];
/// The centre frequencies of the High Freq selector, in Hz: the delivered unit's six, in its
/// order (Traven's call, 2026-11-27: match his six). The port briefly offered a seventh
/// position, 4 kHz, which his plug-in does not have; [`migrate_high_freq`] moves projects saved
/// against that one onto these.
pub const HIGH_FREQS: [f32; 6] = [3_000.0, 5_000.0, 8_000.0, 10_000.0, 12_000.0, 16_000.0];

/// Where a High Freq position from the seven-position selector lands on the delivered unit's
/// six: old position 1 was 4 kHz, which it does not have, so it becomes the nearest (5 kHz).
pub fn migrate_high_freq(v: f32) -> f32 {
    const OLD_TO_NEW: [f32; 7] = [0.0, 1.0, 1.0, 2.0, 3.0, 4.0, 5.0];
    if !v.is_finite() {
        return 3.0;
    }
    let i = (v.round().max(0.0) as usize).min(OLD_TO_NEW.len() - 1);
    OLD_TO_NEW[i]
}
/// The start frequencies of the high-cut selector, in Hz.
pub const ATTEN_FREQS: [f32; 3] = [5_000.0, 10_000.0, 20_000.0];

/// The most boost or cut of either band, in dB (the dials run 0 to 10).
const MAX_DB: f64 = 15.0;
/// The boost and cut dial of a band, in dB.
fn band_db(dial: f32) -> f64 {
    f64::from(dial.clamp(0.0, 10.0)) * 0.1 * MAX_DB
}

fn pick(list: &[f32], v: f32) -> f32 {
    let i = if v.is_finite() {
        v.round().max(0.0) as usize
    } else {
        0
    };
    list[i.min(list.len() - 1)]
}

/// The corner of the low band for selector value `v`, in Hz.
pub fn low_freq_hz(v: f32) -> f32 {
    pick(&LOW_FREQS, v)
}

/// The centre of the high boost for selector value `v`, in Hz.
pub fn high_freq_hz(v: f32) -> f32 {
    pick(&HIGH_FREQS, v)
}

/// The start of the high attenuator for selector value `v`, in Hz.
pub fn atten_freq_hz(v: f32) -> f32 {
    pick(&ATTEN_FREQS, v)
}

/// The name of mode `v`.
pub fn mode_name(v: f32) -> &'static str {
    let i = if v.is_finite() {
        v.round().max(0.0) as usize
    } else {
        0
    };
    MODES[i.min(MODES.len() - 1)]
}

/// The Bell Q the Bandwidth dial selects: 0 (broad) → 0.45, 100 % (sharp) → 7, log-mapped as
/// the plug-in does it (`0.45 · (7/0.45)^t`).
fn bandwidth_q(v: f32) -> f64 {
    let t = f64::from(v.clamp(0.0, 10.0)) * 0.1;
    0.45 * (7.0f64 / 0.45).powf(t)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    LowShelf,
    HighShelf,
    Peak,
}

/// A normalised biquad (`a0 == 1`), transposed direct form II. Coefficients and state are
/// `f64`: the delivered plug-in keeps them double because the 20 Hz band needs it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EqBiquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Default for EqBiquad {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }
}

impl EqBiquad {
    pub(crate) fn identity() -> Self {
        Self::default()
    }

    fn make(shape: Shape, sr: f64, f0: f64, gain_db: f64, q: f64) -> Self {
        if gain_db.abs() < 1.0e-6 {
            return Self::identity();
        }
        let sr = if sr.is_finite() {
            sr.max(8_000.0)
        } else {
            48_000.0
        };
        let f0 = f0.clamp(5.0, 0.45 * sr);
        let q = if q.is_finite() {
            q.clamp(0.05, 20.0)
        } else {
            0.72
        };
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f64::consts::PI * f0 / sr;
        let cw = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let (b0, b1, b2, a0, a1, a2) = match shape {
            Shape::Peak => (
                1.0 + alpha * a,
                -2.0 * cw,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cw,
                1.0 - alpha / a,
            ),
            Shape::LowShelf => (
                a * ((a + 1.0) - (a - 1.0) * cw + two_sqrt_a_alpha),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cw),
                a * ((a + 1.0) - (a - 1.0) * cw - two_sqrt_a_alpha),
                (a + 1.0) + (a - 1.0) * cw + two_sqrt_a_alpha,
                -2.0 * ((a - 1.0) + (a + 1.0) * cw),
                (a + 1.0) + (a - 1.0) * cw - two_sqrt_a_alpha,
            ),
            Shape::HighShelf => (
                a * ((a + 1.0) + (a - 1.0) * cw + two_sqrt_a_alpha),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cw),
                a * ((a + 1.0) + (a - 1.0) * cw - two_sqrt_a_alpha),
                (a + 1.0) - (a - 1.0) * cw + two_sqrt_a_alpha,
                2.0 * ((a - 1.0) - (a + 1.0) * cw),
                (a + 1.0) - (a - 1.0) * cw - two_sqrt_a_alpha,
            ),
        };
        let inv = 1.0 / a0;
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// The same filter with the old one's memory, so a dial that turns does not click.
    fn retuned(self, new: Self) -> Self {
        Self {
            z1: self.z1,
            z2: self.z2,
            ..new
        }
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y as f32
    }

    /// Gain in dB at `freq`.
    pub(crate) fn response_db(&self, freq: f32, sr: f32) -> f32 {
        let sr = f64::from(sr.max(8_000.0));
        let w = 2.0 * std::f64::consts::PI * f64::from(freq.clamp(1.0, sr as f32 * 0.5)) / sr;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = -(self.b1 * s1 + self.b2 * s2);
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = -(self.a1 * s1 + self.a2 * s2);
        let num = nr * nr + ni * ni;
        let den = (dr * dr + di * di).max(1e-20);
        (10.0 * (num / den).max(1e-20).log10()) as f32
    }
}

/// The four filters for `pr` at `sr`: low boost shelf, low cut shelf, high boost bell, high cut
/// shelf. The mapping is the delivered plug-in's (`updateFilterCoefficients`).
pub(crate) fn filters(pr: &[f32; MAX_FX_PARAMS], sr: f32) -> [EqBiquad; 4] {
    let sr = f64::from(sr);
    let low_hz = f64::from(low_freq_hz(pr[idx::LOW_FREQ]));
    let boost_db = band_db(pr[idx::LOW_BOOST]);
    let cut_db = -band_db(pr[idx::LOW_ATTEN]);
    let b = (boost_db / MAX_DB).clamp(0.0, 1.0);
    let c = (-cut_db / MAX_DB).clamp(0.0, 1.0);
    // The cut pot loads the boost network, so the boost shelf is more underdamped with both up.
    let q_boost = 0.65 + 0.35 * b + 0.90 * b * c;
    let high_hz = f64::from(high_freq_hz(pr[idx::HIGH_FREQ]));
    let high_q = bandwidth_q(pr[idx::BANDWIDTH]);
    let high_boost = band_db(pr[idx::HIGH_BOOST]);
    let high_cut = -band_db(pr[idx::HIGH_ATTEN]);
    let cut_hz = f64::from(atten_freq_hz(pr[idx::ATTEN_FREQ]));
    [
        EqBiquad::make(Shape::LowShelf, sr, low_hz, boost_db, q_boost),
        // The attenuation turn-over sits half an octave above the boost: the two never cancel.
        EqBiquad::make(
            Shape::LowShelf,
            sr,
            low_hz * std::f64::consts::SQRT_2,
            cut_db,
            0.72,
        ),
        EqBiquad::make(Shape::Peak, sr, high_hz, high_boost, high_q),
        EqBiquad::make(Shape::HighShelf, sr, cut_hz, high_cut, 0.72),
    ]
}

// ---------------------------------------------------------------------------------------------
// The valve stage (the delivered plug-in's triode transfer).

/// The valve's drive and bias: the fixed operating point the delivered unit uses.
const TUBE_DRIVE: f64 = 1.2;
const TUBE_BIAS: f64 = 0.08;

/// `tanh` bias term and the small-signal normalisation, as `TubeStage` computes them.
fn valve_constants() -> (f64, f64) {
    let tanh_bias = (TUBE_DRIVE * TUBE_BIAS).tanh();
    let norm = 1.0 / (TUBE_DRIVE * (1.0 - tanh_bias * tanh_bias));
    (tanh_bias, norm)
}

#[inline]
fn valve_sample(x: f64, tanh_bias: f64, norm: f64) -> f64 {
    ((TUBE_DRIVE * x + TUBE_DRIVE * TUBE_BIAS).tanh() - tanh_bias) * norm
}

// ---------------------------------------------------------------------------------------------
// The 4× oversampler: an elliptic low pass at 4× in each direction, then a fractional delay so
// the pair's measured latency is exactly 6 samples at the base rate (the delivered plug-in's).

/// One second-order section of the 4× anti-image / anti-alias filter (`a0 == 1`).
#[derive(Clone, Copy, Debug, Default)]
struct Sos {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Sos {
    #[inline]
    fn tick(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// The 12th-order elliptic low pass, designed for a passband to 0.45·fs and a stopband from
/// 0.5·fs at the 4× rate (80 dB down, 0.05 dB ripple), as second-order sections. The design is
/// normalised, so the audio band it passes scales with the sample rate exactly as the delivered
/// plug-in's JUCE oversampler does.
const OS_SECTIONS: [[f64; 5]; 6] = [
    [
        5.483_525_722_385e-4,
        7.321_290_353_071e-4,
        5.483_525_722_385e-4,
        -1.357_571_975_584,
        4.749_908_518_866e-1,
    ],
    [
        1.0,
        -4.222_049_022_353e-1,
        1.0,
        -1.382_039_361_098,
        5.869_570_765_408e-1,
    ],
    [
        1.0,
        -1.061_219_693_554,
        1.0,
        -1.414_439_543_158,
        7.323_290_945_178e-1,
    ],
    [
        1.0,
        -1.287_904_963_513,
        1.0,
        -1.442_283_238_968,
        8.495_436_601_643e-1,
    ],
    [
        1.0,
        -1.377_706_237_180,
        1.0,
        -1.464_550_865_023,
        9.270_872_229_644e-1,
    ],
    [
        1.0,
        -1.410_600_665_253,
        1.0,
        -1.487_083_355_731,
        9.784_098_566_749e-1,
    ],
];

/// The upsample filter's group delay at DC, in samples at 4×: measured from the section
/// coefficients. Both directions cost `GD / 4` samples at the base rate.
const OS_GROUP_DELAY_4X: f64 = 7.8999;

/// Whole base-rate samples of delay after the down filter; the fractional all pass adds the
/// rest of the 6.
const PAD_INT: f64 = 2.0;

/// The fractional-delay coefficient that finishes the latency at exactly 6 samples: the pair
/// costs `OS_GROUP_DELAY_4X / 2`, a one-sample delay follows, and this all pass adds the rest.
fn pad_coefficient() -> f64 {
    let tau = 6.0 - OS_GROUP_DELAY_4X / 2.0 - PAD_INT;
    (1.0 - tau) / (1.0 + tau)
}

/// One 4× stage, one per channel: the up filter, the down filter, a one-sample delay and the
/// fractional all pass that makes the pair 6 samples.
#[derive(Clone, Debug)]
struct Os4 {
    up: [[Sos; 6]; 2],
    down: [[Sos; 6]; 2],
    /// The whole-sample delay after the down filter (two taps, [0] newest).
    delay: [[f32; 2]; 2],
    /// The fractional all pass's history.
    frac_x: [f32; 2],
    frac_y: [f32; 2],
    frac_a: f64,
}

impl Os4 {
    fn new() -> Self {
        let mut os = Self {
            up: [[Sos::default(); 6]; 2],
            down: [[Sos::default(); 6]; 2],
            delay: [[0.0; 2]; 2],
            frac_x: [0.0; 2],
            frac_y: [0.0; 2],
            frac_a: pad_coefficient(),
        };
        for ch in 0..2 {
            for (s, c) in os.up[ch].iter_mut().zip(OS_SECTIONS) {
                *s = Sos {
                    b0: c[0],
                    b1: c[1],
                    b2: c[2],
                    a1: c[3],
                    a2: c[4],
                    z1: 0.0,
                    z2: 0.0,
                };
            }
            for (s, c) in os.down[ch].iter_mut().zip(OS_SECTIONS) {
                *s = Sos {
                    b0: c[0],
                    b1: c[1],
                    b2: c[2],
                    a1: c[3],
                    a2: c[4],
                    z1: 0.0,
                    z2: 0.0,
                };
            }
        }
        os
    }

    fn clear(&mut self) {
        for s in self
            .up
            .iter_mut()
            .flatten()
            .chain(self.down.iter_mut().flatten())
        {
            s.z1 = 0.0;
            s.z2 = 0.0;
        }
        self.delay = [[0.0; 2]; 2];
        self.frac_x = [0.0; 2];
        self.frac_y = [0.0; 2];
    }

    /// One base-rate sample through the valve at 4×: up, the valve on each of the four samples,
    /// down, then the small delay that makes the pair report 6 samples.
    #[inline]
    fn process(&mut self, ch: usize, x: f32, mut valve: impl FnMut(f32) -> f32) -> f32 {
        let ch = ch & 1;
        let mut up = [0.0f64; 4];
        let mut v = 4.0 * f64::from(x);
        for slot in up.iter_mut() {
            for s in &mut self.up[ch] {
                v = s.tick(v);
            }
            *slot = f64::from(valve(v as f32));
            v = 0.0;
        }
        // The down filter runs on all four samples; the first one of each group is kept.
        let mut first = 0.0f64;
        for (k, &sample) in up.iter().enumerate() {
            let mut y = sample;
            for s in &mut self.down[ch] {
                y = s.tick(y);
            }
            if k == 0 {
                first = y;
            }
        }
        // PAD_INT whole samples: the oldest tap is what leaves the delay.
        let delayed = self.delay[ch][1];
        self.delay[ch][1] = self.delay[ch][0];
        self.delay[ch][0] = first as f32;
        let a = self.frac_a;
        let y =
            a * f64::from(delayed) + f64::from(self.frac_x[ch]) - a * f64::from(self.frac_y[ch]);
        self.frac_x[ch] = delayed;
        self.frac_y[ch] = y as f32;
        y as f32
    }
}

// ---------------------------------------------------------------------------------------------
// The delivery-match correction.
//
// Measured (2026-11-30, impulse at 0.002 into the delivered VST3 and into this port, flat
// settings, 48 kHz): the two units differ only in their oversampler's *phase* — magnitude is
// within 0.01 dB from 20 Hz to 20 kHz, and the difference is an all-pass whose group delay runs
// from 0 at 1 kHz to +7.4 samples at 20 kHz (this port's elliptic pair is later than the
// delivered polyphase IIR half-band above ~8 kHz). A base-rate all-pass cascade cannot *remove*
// delay without a lead, so the correction also adds a known, reported delay: with 15 samples of
// latency added, six second-order all-pass sections (fitted to the measured ratio) plus one
// first-order section make our linear response equal the delivered plug-in's.
//
// The prediction from the measured responses is a −40 dB broadband null (20 Hz–20 kHz), against
// −1 dB today; the alignment it is computed at is the new reported latency (21 samples against
// the delivered 6). The coefficients are our own, fitted to measurements of the plug-in's
// behaviour, not taken from it.
//
// `[b0, b1, b2, a1, a2]` of `y = b0 x + b1 x⁻¹ + b2 x⁻² − a1 y⁻¹ − a2 y⁻²`, each an all-pass.
const CORR_SECTIONS: [[f64; 5]; 6] = [
    [0.473561519886, -0.411220959020, 1.0, -0.411220959020, 0.473561519886],
    [0.466876179405, 0.204261382325, 1.0, 0.204261382325, 0.466876179405],
    [0.474804609905, 0.795231857530, 1.0, 0.795231857530, 0.474804609905],
    [0.458089931487, -1.246942666959, 1.0, -1.246942666959, 0.458089931487],
    [0.203709515998, 0.902683811749, 1.0, 0.902683811749, 0.203709515998],
    [0.468756435001, -0.931049805801, 1.0, -0.931049805801, 0.468756435001],
];
/// The fitted first-order all-pass that finishes the phase (`(a + z⁻¹)/(1 + a z⁻¹)`).
const CORR_FRAC: f64 = -0.671287821933;
/// The correction's group delay at DC, in samples: the latency it adds.
const CORR_DELAY: usize = 15;
/// The unit's latency with the correction (the 4× pair's 6 plus [`CORR_DELAY`]).
pub(crate) const LATENCY_SAMPLES: usize = 6 + CORR_DELAY;

/// The delivery-match correction, one per channel: six all-pass biquads and one first-order
/// all-pass, run at the base rate on the unit's output.
#[derive(Clone, Copy, Debug)]
struct Correction {
    sections: [Sos; 6],
    frac: f64,
    frac_x: f64,
    frac_y: f64,
}

impl Correction {
    fn new() -> Self {
        let mut sections = [Sos::default(); 6];
        for (s, c) in sections.iter_mut().zip(CORR_SECTIONS) {
            *s = Sos {
                b0: c[0],
                b1: c[1],
                b2: c[2],
                a1: c[3],
                a2: c[4],
                z1: 0.0,
                z2: 0.0,
            };
        }
        Self {
            sections,
            frac: CORR_FRAC,
            frac_x: 0.0,
            frac_y: 0.0,
        }
    }

    fn clear(&mut self) {
        for s in &mut self.sections {
            s.z1 = 0.0;
            s.z2 = 0.0;
        }
        self.frac_x = 0.0;
        self.frac_y = 0.0;
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let mut y = f64::from(x);
        for s in &mut self.sections {
            y = s.tick(y);
        }
        let a = self.frac;
        let out = a * y + self.frac_x - a * self.frac_y;
        self.frac_x = y;
        self.frac_y = out;
        out as f32
    }
}

// ---------------------------------------------------------------------------------------------
// The coupling capacitors.

/// A one-pole DC blocker: the valve stage's coupling capacitor, at the plug-in's 5 Hz.
#[derive(Clone, Copy, Debug)]
struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    fn new() -> Self {
        Self {
            r: 0.999,
            x1: 0.0,
            y1: 0.0,
        }
    }

    fn prepare(&mut self, sr: f32, cut_hz: f32) {
        let sr = if sr.is_finite() {
            sr.max(8_000.0)
        } else {
            48_000.0
        };
        self.r = (-2.0 * std::f32::consts::PI * cut_hz / sr).exp();
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// The state of one Pult EQ: the four EQ filters per channel, the coupling capacitors, the 4×
/// valve stage, the trims and the mode.
#[derive(Clone, Debug)]
pub(crate) struct PultState {
    f: [[EqBiquad; 4]; 2],
    in_dc: [DcBlocker; 2],
    out_dc: [DcBlocker; 2],
    os: Os4,
    /// The delivery-match all-pass, one per channel, on the unit's output.
    corr: [Correction; 2],
    tanh_bias: f64,
    valve_norm: f64,
    /// The Drive control's pre-gain and its level compensation (1 and 1 at Drive 0).
    drive_gain: f64,
    drive_comp: f64,
    input_gain: f32,
    output_gain: f32,
    mode: i32,
    sr: f32,
}

impl PultState {
    pub(crate) fn new() -> Self {
        let (tanh_bias, valve_norm) = valve_constants();
        let mut s = Self {
            f: [[EqBiquad::identity(); 4]; 2],
            in_dc: [DcBlocker::new(); 2],
            out_dc: [DcBlocker::new(); 2],
            os: Os4::new(),
            corr: [Correction::new(); 2],
            tanh_bias,
            valve_norm,
            drive_gain: 1.0,
            drive_comp: 1.0,
            input_gain: 1.0,
            output_gain: 1.0,
            mode: 1,
            sr: 48_000.0,
        };
        s.prepare(48_000.0);
        s
    }

    fn prepare(&mut self, sr: f32) {
        let sr = if sr.is_finite() {
            sr.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        self.sr = sr;
        for dc in self.in_dc.iter_mut().chain(self.out_dc.iter_mut()) {
            dc.prepare(sr, 5.0);
        }
    }

    pub(crate) fn reset(&mut self) {
        for b in self.f.iter_mut().flatten() {
            *b = EqBiquad {
                z1: 0.0,
                z2: 0.0,
                ..*b
            };
        }
        for dc in self.in_dc.iter_mut().chain(self.out_dc.iter_mut()) {
            *dc = DcBlocker::new();
            dc.prepare(self.sr, 5.0);
        }
        self.os.clear();
        for corr in &mut self.corr {
            corr.clear();
        }
    }

    /// The delay the oversampler and the delivery-match correction add, in samples at the base
    /// rate: 21 (the 4× pair's 6 plus the correction's 15). Off (Mode 0) runs neither, so it
    /// adds nothing.
    pub(crate) fn latency_samples(&self) -> usize {
        if self.mode == 0 {
            0
        } else {
            LATENCY_SAMPLES
        }
    }

    /// The extra Drive control: a pre-gain into the always-on valve, compensated so Drive
    /// changes the colour and not the level. Drive 0 is exactly the delivered plug-in's valve.
    fn set_drive(&mut self, drive: f32) {
        let drive = if drive.is_finite() {
            f64::from(drive.clamp(0.0, 10.0))
        } else {
            0.0
        };
        if drive <= 0.0 {
            self.drive_gain = 1.0;
            self.drive_comp = 1.0;
            return;
        }
        let gain = 1.0 + 1.3 * drive;
        // The RMS of the valve at the default gain for a 0.25 sine: the level Drive keeps.
        let amp = 0.25f64;
        let n = 64;
        let (mut level_0, mut level_g) = (0.0f64, 0.0f64);
        for i in 0..n {
            let x = amp * (std::f64::consts::TAU * f64::from(i) / f64::from(n)).sin();
            let y0 = valve_sample(x, self.tanh_bias, self.valve_norm);
            let yg = valve_sample(gain * x, self.tanh_bias, self.valve_norm);
            level_0 += y0 * y0;
            level_g += yg * yg;
        }
        let rms_0 = (level_0 / f64::from(n)).sqrt().max(1e-6);
        let rms_g = (level_g / f64::from(n)).sqrt().max(1e-6);
        self.drive_gain = gain;
        self.drive_comp = rms_0 / rms_g;
    }

    /// Moves the filters, trims and Drive to `pr`, keeping the filters' memory so a dial that
    /// turns does not click.
    pub(crate) fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS], sr: f32) {
        let sr = if sr.is_finite() {
            sr.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        if (sr - self.sr).abs() > 0.5 {
            self.prepare(sr);
            self.os.clear();
        }
        let new = filters(pr, sr);
        for ch in self.f.iter_mut() {
            for (old, n) in ch.iter_mut().zip(new) {
                *old = old.retuned(n);
            }
        }
        self.mode = if pr[idx::MODE].is_finite() {
            pr[idx::MODE].round().clamp(0.0, 3.0) as i32
        } else {
            1
        };
        self.input_gain = 10f32.powf(pr[idx::INPUT].clamp(-12.0, 12.0) / 20.0);
        self.output_gain = 10f32.powf(pr[idx::OUTPUT].clamp(-12.0, 12.0) / 20.0);
        self.set_drive(pr[idx::DRIVE]);
    }

    /// One channel's filters and the 4× valve, for the modes that process a signal.
    #[inline]
    fn chain(&mut self, ch: usize, x: f32) -> f32 {
        let mut y = x;
        for f in &mut self.f[ch] {
            y = f.tick(y);
        }
        let (bias, norm) = (self.tanh_bias, self.valve_norm);
        let (gain, comp) = (self.drive_gain, self.drive_comp);
        self.os.process(ch, y, |v| {
            (valve_sample(gain * f64::from(v), bias, norm) * comp) as f32
        })
    }

    /// One stereo sample through the whole effect.
    #[inline]
    pub(crate) fn process(&mut self, _pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        let (mut l, mut r) = (l * self.input_gain, r * self.input_gain);
        if self.mode != 0 {
            l = self.in_dc[0].tick(l);
            r = self.in_dc[1].tick(r);
            match self.mode {
                2 => {
                    // Mid only.
                    let (m, s) = (0.5 * (l + r), 0.5 * (l - r));
                    let m = self.chain(0, m);
                    (l, r) = (m + s, m - s);
                }
                3 => {
                    // Side only.
                    let (m, s) = (0.5 * (l + r), 0.5 * (l - r));
                    let s = self.chain(0, s);
                    (l, r) = (m + s, m - s);
                }
                _ => {
                    l = self.chain(0, l);
                    r = self.chain(1, r);
                }
            }
            l = self.out_dc[0].tick(l);
            r = self.out_dc[1].tick(r);
            // The delivery-match all-pass: makes the linear response equal the delivered
            // plug-in's (see `CORR_SECTIONS`). It is part of the oversampled path, so bypass
            // (Mode 0) passes the sound exactly and adds no latency.
            l = self.corr[0].tick(l);
            r = self.corr[1].tick(r);
        }
        (l * self.output_gain, r * self.output_gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind};

    const SR: f32 = 48_000.0;

    fn params(set: &[(usize, f32)]) -> [f32; MAX_FX_PARAMS] {
        let mut p = FxKind::PultEq.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        p
    }

    /// The gain of the EQ's filters at `hz`, in dB (the linear curve, without the valve).
    fn gain_db(set: &[(usize, f32)], hz: f32) -> f32 {
        filters(&params(set), SR)
            .iter()
            .map(|b| b.response_db(hz, SR))
            .sum()
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / x.len() as f64).sqrt()
    }

    fn db(x: f64) -> f64 {
        20.0 * x.max(1e-12).log10()
    }

    /// A sine through the effect, after settling; returns the output.
    fn render(set: &[(usize, f32)], hz: f64, amp: f64, secs: f64) -> Vec<f32> {
        let mut fx = Fx::new(FxKind::PultEq, params(set), false, SR);
        let n = (secs * f64::from(SR)) as usize;
        (0..n)
            .map(|i| {
                let x =
                    (amp * (std::f64::consts::TAU * hz * i as f64 / f64::from(SR)).sin()) as f32;
                let (y, _) = fx.process(x, x);
                y
            })
            .collect()
    }

    /// Harmonics 1..5 of `y` for a 1 kHz sine, relative to the fundamental, in dB (the same
    /// Hann-window estimate the reference measurement uses).
    fn harmonics(y: &[f32], hz: f64) -> [f64; 5] {
        let n = y.len();
        let sr = f64::from(SR);
        let mut out = [0.0; 5];
        let mut fundamental = 0.0;
        for (k, slot) in out.iter_mut().enumerate() {
            let target = hz * (k + 1) as f64;
            // Hann-windowed Goertzel at the target.
            let w = std::f64::consts::TAU * target / sr;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, v) in y.iter().enumerate() {
                let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
                let phase = w * i as f64;
                re += f64::from(*v) * hann * phase.cos();
                im += f64::from(*v) * hann * phase.sin();
            }
            *slot = (re * re + im * im).sqrt();
            if k == 0 {
                fundamental = *slot;
            }
        }
        let mut rel = [0.0; 5];
        for k in 0..5 {
            rel[k] = 20.0 * (out[k] / fundamental.max(1e-20)).log10();
        }
        rel
    }

    #[test]
    fn the_latency_is_the_oversampler_plus_the_delivery_match() {
        let fx = Fx::new(FxKind::PultEq, FxKind::PultEq.defaults(), false, SR);
        assert_eq!(fx.latency_samples(), LATENCY_SAMPLES);
        assert_eq!(LATENCY_SAMPLES, 21, "6 for the 4x pair, 15 for the correction");
        assert_eq!(
            FxKind::PultEq.latency_samples_with(&FxKind::PultEq.defaults(), SR),
            LATENCY_SAMPLES
        );
        // Off does not run the oversampler.
        let off = params(&[(idx::MODE, 0.0)]);
        assert_eq!(FxKind::PultEq.latency_samples_with(&off, SR), 0);
        let fx = Fx::new(FxKind::PultEq, off, false, SR);
        assert_eq!(fx.latency_samples(), 0);
        // And the delay is real: a 1 kHz tone comes out `LATENCY_SAMPLES` late.
        let mut fx = Fx::new(FxKind::PultEq, params(&[(idx::MODE, 1.0)]), false, SR);
        let n = 48_000usize;
        let mut out = Vec::new();
        for i in 0..n {
            let x =
                (1e-3 * (std::f64::consts::TAU * 1_000.0 * i as f64 / f64::from(SR)).sin()) as f32;
            out.push(fx.process(x, x).0);
        }
        let seg = &out[24_000..];
        let w = std::f64::consts::TAU * 1_000.0 / f64::from(SR);
        let (mut s, mut c) = (0.0f64, 0.0f64);
        for (k, v) in seg.iter().enumerate() {
            let phase = w * (24_000 + k) as f64;
            s += f64::from(*v) * phase.sin();
            c += f64::from(*v) * phase.cos();
        }
        let phase = c.atan2(s);
        let delay = -phase / w;
        assert!(
            (delay - LATENCY_SAMPLES as f64).abs() < 0.25,
            "delay {delay}"
        );
    }

    #[test]
    fn the_defaults_are_flat_but_not_linear() {
        let p = FxKind::PultEq.defaults();
        assert_eq!(p[idx::MODE], 1.0);
        assert_eq!(p[idx::LOW_BOOST], 0.0);
        assert_eq!(p[idx::DRIVE], 0.0);
        // The coupling capacitors make 20 Hz -0.5 dB, intentionally; the rest of the band is
        // flat (the valve is the only nonlinearity, and at this small level it is unity).
        let level = |hz: f64| {
            let y = render(&[], hz, 0.05, 1.0);
            let x_rms = 0.05 / 2f64.sqrt();
            db(rms(&y[24_000..]) / x_rms)
        };
        assert!((level(20.0) + 0.5).abs() < 0.15, "{}", level(20.0));
        for hz in [100.0, 1_000.0, 5_000.0, 12_000.0] {
            assert!(level(hz).abs() < 0.3, "flat at {hz} Hz: {}", level(hz));
        }
        // The valve is always in: the delivered unit's own numbers.
        for (level, h3, h5, out_db) in [
            (-12.0, -42.84, -84.18, -0.186),
            (-3.0, -26.02, -50.32, -1.313),
        ] {
            let y = render(&[], 1_000.0, 10f64.powf(level / 20.0), 2.0);
            let settled = &y[24_000..];
            let h = harmonics(settled, 1_000.0);
            assert!(
                (h[2] - h3).abs() < 0.5,
                "{level} dBFS: H3 {} want {h3}",
                h[2]
            );
            assert!(
                (h[4] - h5).abs() < 3.0,
                "{level} dBFS: H5 {} want {h5}",
                h[4]
            );
            let amp = 10f64.powf(level / 20.0);
            let in_rms = amp / 2f64.sqrt();
            let gain = db(rms(settled) / in_rms);
            assert!(
                (gain - out_db).abs() < 0.15,
                "{level} dBFS: gain {gain} want {out_db}"
            );
        }
    }

    #[test]
    fn the_low_boost_lifts_the_lows_by_up_to_its_maximum_and_leaves_the_highs() {
        let at = |v| gain_db(&[(idx::LOW_FREQ, 2.0), (idx::LOW_BOOST, v)], 20.0);
        assert!(at(5.0) > 4.0 && at(5.0) < at(10.0));
        assert!(at(10.0) > 13.0 && at(10.0) < 16.0, "{}", at(10.0));
        assert!(gain_db(&[(idx::LOW_BOOST, 10.0)], 5_000.0).abs() < 0.5);
    }

    #[test]
    fn the_low_selector_moves_the_corner() {
        let half_way = |sel: f32| {
            let set = [(idx::LOW_FREQ, sel), (idx::LOW_BOOST, 8.0)];
            let top = (10..=400)
                .map(|h| gain_db(&set, h as f32))
                .fold(f32::MIN, f32::max);
            (10..=400)
                .map(|h| h as f32)
                .find(|h| gain_db(&set, *h) < top / 2.0)
                .unwrap_or(0.0)
        };
        let corners: Vec<f32> = (0..4).map(|i| half_way(i as f32)).collect();
        assert!(corners.windows(2).all(|w| w[0] < w[1]), "{corners:?}");
    }

    /// The reciprocal interaction: a boost and a cut at the same corner do not cancel. The cut
    /// shelf sits half an octave above the boost and both are underdamped, so the sum has the
    /// hardware's bump below the corner and dip above it.
    #[test]
    fn a_boost_and_a_cut_at_the_same_frequency_do_not_cancel() {
        let set = [
            (idx::LOW_FREQ, 3.0),
            (idx::LOW_BOOST, 10.0),
            (idx::LOW_ATTEN, 10.0),
        ];
        let curve: Vec<(f32, f32)> = [10.0, 20.0, 40.0, 60.0, 100.0, 150.0, 200.0, 400.0]
            .iter()
            .map(|h| (*h, gain_db(&set, *h)))
            .collect();
        let bump = curve
            .iter()
            .filter(|(h, _)| *h <= 100.0)
            .map(|(_, g)| *g)
            .fold(f32::MIN, f32::max);
        let dip = curve
            .iter()
            .filter(|(h, _)| (100.0..=400.0).contains(h))
            .map(|(_, g)| *g)
            .fold(f32::MAX, f32::min);
        assert!(bump > 2.0, "the lows swell: {curve:?}");
        assert!(dip < -3.0, "the area above them is tightened: {curve:?}");
        // At the very bottom the two shelves meet near 0 dB (they are not mirror images, but
        // both asymptotes are reached).
        assert!(gain_db(&set, 10.0).abs() < 2.0, "{curve:?}");
        // The boost alone does not dip above the corner the way the pair does.
        let only_boost = [(idx::LOW_FREQ, 3.0), (idx::LOW_BOOST, 10.0)];
        let boost_dip = (100..=400)
            .map(|h| gain_db(&only_boost, h as f32))
            .fold(f32::MAX, f32::min);
        assert!(boost_dip > dip + 3.0, "{boost_dip} vs {dip}");
    }

    #[test]
    fn the_high_boost_peaks_at_its_frequency_and_bandwidth_sets_the_width() {
        let width = |bw| {
            let set = [
                (idx::HIGH_BOOST, 10.0),
                (idx::HIGH_FREQ, 2.0),
                (idx::BANDWIDTH, bw),
            ];
            let peak = gain_db(&set, 8_000.0);
            let hz_within = (2_000..16_000)
                .step_by(100)
                .filter(|h| gain_db(&set, *h as f32) > peak - 3.0)
                .count();
            (peak, hz_within)
        };
        // Bandwidth 0 is the broad bell (Q 0.45), 10 the sharp one (Q 7): the delivered
        // plug-in's mapping.
        let (narrow_peak, narrow) = width(10.0);
        let (broad_peak, broad) = width(0.0);
        assert!(
            broad_peak > 12.0 && narrow_peak > 12.0,
            "{broad_peak} {narrow_peak}"
        );
        assert!(
            broad > narrow,
            "a broad bell is wider ({broad} vs {narrow})"
        );
        assert!(gain_db(&[(idx::HIGH_BOOST, 10.0), (idx::HIGH_FREQ, 2.0)], 500.0).abs() < 1.0);
    }

    #[test]
    fn the_high_cut_cuts_at_its_selector_and_leaves_the_lows() {
        // The shelf's corner is the selector; it reaches its full depth above the corner.
        // The shelf's corner is the selector. At 20 kHz, the 5 and 10 kHz shelves are already
        // at full depth; the 20 kHz one is at its half-way point.
        let cut_at_20k =
            |sel| gain_db(&[(idx::HIGH_ATTEN, 10.0), (idx::ATTEN_FREQ, sel)], 20_000.0);
        assert!(
            cut_at_20k(0.0) < -12.0 && cut_at_20k(1.0) < -12.0 && cut_at_20k(2.0) > -10.0,
            "{} {} {}",
            cut_at_20k(0.0),
            cut_at_20k(1.0),
            cut_at_20k(2.0)
        );
        // At the selector's own corner the shelf is half way down.
        let cut_at_10k = gain_db(&[(idx::HIGH_ATTEN, 10.0), (idx::ATTEN_FREQ, 1.0)], 10_000.0);
        assert!((cut_at_10k + 7.5).abs() < 0.5, "{cut_at_10k}");
        assert!(gain_db(&[(idx::HIGH_ATTEN, 10.0)], 200.0).abs() < 0.5);
        // A high boost and the high cut at the same 10 kHz do not cancel either.
        let both = gain_db(
            &[
                (idx::HIGH_BOOST, 10.0),
                (idx::HIGH_ATTEN, 10.0),
                (idx::HIGH_FREQ, 3.0),
                (idx::ATTEN_FREQ, 1.0),
            ],
            10_000.0,
        );
        assert!(both > -2.0, "the bell wins at its centre ({both})");
    }

    #[test]
    fn mid_mode_changes_only_the_mid_and_side_mode_only_the_side() {
        // A small low boost: at +15 dB the always-on valve would saturate and the peak would
        // not show the mode change.
        let eq = [(idx::LOW_BOOST, 2.0), (idx::LOW_FREQ, 3.0)];
        let run = |mode: f32, l: f32, r: f32| {
            let mut set = eq.to_vec();
            set.push((idx::MODE, mode));
            let mut fx = Fx::new(FxKind::PultEq, params(&set), false, SR);
            for i in 0..SR as usize {
                let t = std::f32::consts::TAU * 40.0 * i as f32 / SR;
                let _ = fx.process(l * t.sin(), r * t.sin());
            }
            let mut peak = 0f32;
            for i in 0..2000 {
                let t = std::f32::consts::TAU * 40.0 * (SR + i as f32) / SR;
                let (a, b) = fx.process(l * t.sin(), r * t.sin());
                peak = peak.max(a.abs()).max(b.abs());
            }
            peak
        };
        // A tone only in the side signal (l = -r) is untouched by Mid mode and boosted by Side.
        let side_in_mid = run(2.0, 0.5, -0.5);
        let side_in_side = run(3.0, 0.5, -0.5);
        assert!(
            (side_in_mid - 0.5).abs() < 0.02,
            "Mid leaves the side alone ({side_in_mid})"
        );
        assert!(
            side_in_side > side_in_mid + 0.03,
            "Side boosts it ({side_in_side} vs {side_in_mid})"
        );
        // A tone only in the mid signal (l = r) is the other way round.
        let mid_in_mid = run(2.0, 0.5, 0.5);
        let mid_in_side = run(3.0, 0.5, 0.5);
        assert!(
            mid_in_mid > mid_in_side + 0.03 && (mid_in_side - 0.5).abs() < 0.02,
            "{mid_in_mid} vs {mid_in_side}"
        );
        // Off passes everything unchanged (the trims are the only stages).
        assert!((run(0.0, 0.5, 0.5) - 0.5).abs() < 0.001);
    }

    #[test]
    fn drive_adds_harmonics_on_top_of_the_valve_and_keeps_the_level() {
        let h3 = |d: f32| {
            let y = render(&[(idx::DRIVE, d)], 1_000.0, 0.25, 2.0);
            harmonics(&y[24_000..], 1_000.0)[2]
        };
        // Drive 0 is the delivered plug-in: H3 around -42.8 dB at -12 dBFS.
        assert!((h3(0.0) + 42.84).abs() < 0.5, "{}", h3(0.0));
        assert!(h3(5.0) > h3(0.0) + 6.0, "{} vs {}", h3(5.0), h3(0.0));
        assert!(h3(10.0) > h3(5.0), "{} vs {}", h3(10.0), h3(5.0));
        for d in [2.0, 5.0, 10.0] {
            let level = db(rms(
                &render(&[(idx::DRIVE, d)], 1_000.0, 0.25, 2.0)[24_000..]
            ));
            let base = db(rms(&render(&[], 1_000.0, 0.25, 2.0)[24_000..]));
            assert!(
                (level - base).abs() < 0.5,
                "drive {d} changes the level by {}",
                level - base
            );
        }
    }

    #[test]
    fn the_valve_makes_even_harmonics_too_and_leaves_no_dc() {
        let y = render(&[], 500.0, 0.4, 2.0);
        let settled = &y[48_000..];
        let mean = settled.iter().map(|v| f64::from(*v)).sum::<f64>() / settled.len() as f64;
        assert!(mean.abs() < 0.002, "DC {mean}");
        let h = harmonics(settled, 500.0);
        assert!(h[1] > -60.0, "H2 {}", h[1]);
    }

    #[test]
    fn extreme_and_hostile_parameters_never_make_nan_or_blow_up() {
        let wild: [[f32; 12]; 4] = [
            [f32::NAN; 12],
            [1e30; 12],
            [-1e30; 12],
            [
                3.0, 99.0, 99.0, 99.0, 99.0, 99.0, 99.0, 99.0, 99.0, 99.0, 99.0, 99.0,
            ],
        ];
        for w in wild {
            let mut p = [0.0; MAX_FX_PARAMS];
            p[..12].copy_from_slice(&w);
            let mut fx = Fx::new(FxKind::PultEq, p, false, SR);
            for i in 0..20_000 {
                let x = if i % 97 == 0 { 1.0 } else { -0.3 };
                let (l, r) = fx.process(x, -x);
                assert!(l.is_finite() && r.is_finite() && l.abs() < 100.0, "{l}");
            }
        }
        // Loud input at full drive stays finite and bounded.
        let mut fx = Fx::new(
            FxKind::PultEq,
            params(&[(idx::DRIVE, 10.0), (idx::LOW_BOOST, 10.0)]),
            false,
            SR,
        );
        for i in 0..20_000 {
            let (l, _) = fx.process(8.0 * (i as f32 * 0.05).sin(), 0.0);
            assert!(l.is_finite() && l.abs() < 20.0);
        }
    }

    #[test]
    fn a_bypassed_pult_eq_passes_the_sound_and_has_no_latency() {
        let mut fx = Fx::new(
            FxKind::PultEq,
            params(&[(idx::LOW_BOOST, 10.0), (idx::DRIVE, 9.0)]),
            true,
            SR,
        );
        assert_eq!(fx.process(0.3, -0.2), (0.3, -0.2));
        assert_eq!(fx.latency_samples(), 0);
    }

    #[test]
    fn turning_a_dial_while_playing_does_not_click() {
        let mut fx = Fx::new(FxKind::PultEq, params(&[]), false, SR);
        let mut prev = 0.0f32;
        let mut worst = 0f32;
        for i in 0..48_000usize {
            if i == 24_000 {
                fx.set(
                    params(&[
                        (idx::LOW_BOOST, 10.0),
                        (idx::HIGH_BOOST, 10.0),
                        (idx::LOW_FREQ, 3.0),
                    ]),
                    false,
                );
            }
            let x = 0.3 * (std::f32::consts::TAU * 220.0 * i as f32 / SR).sin();
            let (y, _) = fx.process(x, x);
            worst = worst.max((y - prev).abs());
            prev = y;
        }
        // A 220 Hz tone of this size steps at most ~0.01 per sample, even with +15 dB.
        assert!(worst < 0.2, "{worst}");
    }

    #[test]
    fn a_second_of_silence_stays_silent() {
        let mut fx = Fx::new(
            FxKind::PultEq,
            params(&[(idx::DRIVE, 10.0), (idx::LOW_BOOST, 10.0)]),
            false,
            SR,
        );
        for _ in 0..48_000 {
            let (l, r) = fx.process(0.0, 0.0);
            assert!(l.abs() < 1e-4 && r.abs() < 1e-4);
        }
    }

    #[test]
    fn selector_helpers_clamp_and_name() {
        assert_eq!(low_freq_hz(0.4), 20.0);
        assert_eq!(low_freq_hz(99.0), 100.0);
        assert_eq!(low_freq_hz(f32::NAN), 20.0);
        assert_eq!(high_freq_hz(2.0), 8_000.0);
        assert_eq!(high_freq_hz(3.0), 10_000.0);
        assert_eq!(high_freq_hz(5.0), 16_000.0);
        assert_eq!(atten_freq_hz(-5.0), 5_000.0);
        assert_eq!(mode_name(2.2), "Mid");
        assert_eq!(mode_name(f32::NAN), "Off");
    }
}
