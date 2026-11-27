//! Channel EQ and Multi-Band EQ: twelve bands, each with its own shape, slope and dynamics.
//!
//! Logic Pro equivalent: Channel EQ and the (Pro-Q class) Multi-Band EQ. Both effects are the
//! same engine here, because what a window calls a "channel" EQ and a "multi-band" EQ is only
//! how many bands the window invites you to place; the sound is a cascade of per-band filters.
//!
//! Every band carries:
//!
//! - **Shape**: bell, low shelf, high shelf, low cut, high cut, notch, band pass, tilt or all
//!   pass. Cuts and shelves come in slopes of 6, 12, 18, 24 or 48 dB/octave (a cascade of
//!   first- and second-order sections; the cuts use Butterworth sections, so an n-th order cut
//!   is 3 dB down at its corner and rolls off at n x 6 dB/octave).
//! - **Frequency**, **gain** and **Q**: the usual parameters, the gain spanning ±30 dB (Pro-Q
//!   4's range; formats before 4 had ±18 dB, and a saved gain automation lane is rescaled on
//!   load so it drives the same dB). A shelf uses Q for its corner shape as well; the cuts
//!   ignore gain (and use Butterworth Qs for their slope).
//! - **Dynamic range** (the Pro-Q way): how far the band's gain moves while the band's own part
//!   of the input is above the threshold. Negative range compresses (the gain goes down, as a
//!   de-esser or a resonance tamer does), positive range expands (the gain goes up on the
//!   hits). 0 is a static band. The threshold is **Auto** by default (its top value,
//!   [`AUTO_THRESHOLD`]): it follows the band's own running level, so the band reacts to what
//!   stands out of the material instead of to an absolute level. The detector is a band-pass
//!   filter at the band's frequency, followed by a peak follower; the gain is recomputed
//!   sample by sample, so the dynamics are sample accurate and the plugin adds no latency
//!   (zero samples: the filter cascade and the detector are IIR). Projects written before this
//!   (format version 2 and older) used the opposite sign and an upward-below-threshold mode;
//!   [`legacy::migrate_dynamics`] rewrites them.
//!
//! - **Spectral mode** (Pro-Q 4's spectral dynamics): a band can instead work per FFT bin. The
//!   EQ runs one shared STFT (see [`crate::spectral`]) before its filter cascade; inside each
//!   spectral band's range every bin compares its own level with the band's threshold and the
//!   band's [[`dynamic_change`]] curve moves that bin's gain alone, so a resonance can be ducked
//!   while the rest of the band passes. The band's static curve still applies (its filters stay
//!   in the cascade) and the spectral part is the move on top. The FFT resolution is one global
//!   appended parameter (Low 1024, Medium 2048, High 4096), the per-band mode flag is another;
//!   both are appended after [`BAND_PARAMS`] so saved projects keep their indices. While a
//!   spectral band is active the EQ reports the STFT's latency (size - 1 samples) so the
//!   mixer's delay compensation makes up for it; with no spectral band it reports 0.
//!
//! **Auto Gain** (Pro-Q and Pro-C's control, common to the stock mixing effects) is appended
//! after the spectral parameters as [`AUTO_GAIN`]; the engine's shared [`crate::fx::AutoGain`]
//! rides the make-up gain that keeps the EQ's loudness the same, so bypassing an EQ boost does
//! not change the level. Old projects stop before it and load with it off.
//!
//! Everything is allocated when the effect is made; [`EqState::process`] allocates nothing.
//!
//! Parameter layout: [`index(band, field)`](index) with [`field`] offsets; [`info`] gives the
//! [`ParamInfo`] of every one of the [`PARAMS`] entries. The layout was extended from the old
//! 3-band (Channel EQ) and 6-band (Multi-Band EQ) layouts; [`legacy`] maps saved projects and
//! automation lanes from those layouts onto this one.
use crate::analyzer::{MAX_HZ, MIN_HZ};
use crate::fx::{Biquad, FxKind, ParamInfo, Shape, Shape1, MAX_FX_PARAMS};
use crate::spectral::{BinGain, Frame, SpectralProcessor, DISPLAY_BINS, MAX_BINS};
use std::f32::consts::{PI, TAU};

/// Bands in the engine's EQ (both Channel EQ and Multi-Band EQ expose all of them).
pub const BANDS: usize = 12;
/// Parameters a band has.
pub const FIELDS: usize = 10;
/// The twelve bands' parameters, flat-indexed with [`index`]: the layout every project and
/// preset written before spectral dynamics uses.
pub const BAND_PARAMS: usize = BANDS * FIELDS;
/// The appended global **Spectral Resolution** parameter (0 Low, 1 Medium, 2 High); it only
/// matters while a band is a spectral band.
pub const SPECTRAL_RESOLUTION: usize = BAND_PARAMS;
/// The appended per-band **Spectral** mode parameters start here: band `b`'s is
/// `SPECTRAL_MODE + b` (0 = a normal band, 1 = spectral dynamics).
pub const SPECTRAL_MODE: usize = SPECTRAL_RESOLUTION + 1;
/// The appended **Auto Gain** switch (0 off, 1 on), after the spectral parameters. Appended
/// last so every saved index and automation lane keeps its control; a project saved before it
/// loads with auto gain off. Its meaning and behaviour are the engine's shared one, see
/// [`crate::fx::AUTO_GAIN_PARAM`] and [`crate::fx::AutoGain`].
pub const AUTO_GAIN: usize = SPECTRAL_MODE + BANDS;
/// Q27: the appended Input trim, after Auto Gain.
pub const INPUT: usize = AUTO_GAIN + 1;
/// Q27: the appended Output trim, after Input.
pub const OUTPUT: usize = INPUT + 1;
/// Q26: the appended **Linear Phase** switch (0 minimum phase, 1 linear phase), after the
/// trims. Appended last so every saved parameter index and automation lane keeps its control;
/// a project saved before it loads in minimum phase.
pub const LINEAR_PHASE: usize = OUTPUT + 1;
/// Parameters the EQ has in all: the twelve bands' fields, the appended spectral ones, Auto
/// Gain, the input and output trims, then the Linear Phase switch. Appending keeps every saved
/// parameter index and automation lane on the same control, and old projects (which stop at
/// 120) load with spectral, auto gain and the trims neutral.
pub const PARAMS: usize = LINEAR_PHASE + 1;

/// Where each band setting sits inside its band's [`FIELDS`] parameters.
pub mod field {
    /// The band is on (0/1).
    pub const ON: usize = 0;
    /// The shape (0 bell, 1 low shelf, 2 high shelf, 3 low cut, 4 high cut, 5 notch,
    /// 6 band pass, 7 tilt, 8 all pass).
    pub const TYPE: usize = 1;
    /// The band frequency, in Hz.
    pub const FREQ: usize = 2;
    /// The gain, in dB (bells, shelves and tilt).
    pub const GAIN: usize = 3;
    /// Q (0.1 to 40).
    pub const Q: usize = 4;
    /// Slope in dB/octave for cuts and shelves (6, 12, 18, 24 or 48).
    pub const SLOPE: usize = 5;
    /// Dynamic range in dB: 0 is a static band, negative compresses (the gain goes down while
    /// the band is loud), positive expands (the gain goes up while it is loud).
    pub const DYN_RANGE: usize = 6;
    /// Dynamic threshold, in dBFS; its top value ([`super::AUTO_THRESHOLD`]) is Auto.
    pub const DYN_THRESHOLD: usize = 7;
    /// Dynamic attack, in milliseconds.
    pub const DYN_ATTACK: usize = 8;
    /// Dynamic release, in milliseconds.
    pub const DYN_RELEASE: usize = 9;
    /// Settings in one band.
    pub const COUNT: usize = 10;
}

/// The Dyn Thresh value that means Auto (the top of its range, as in Pro-Q's threshold slider):
/// the threshold follows the band's own running level.
pub const AUTO_THRESHOLD: f32 = 0.0;

/// Whether a Dyn Thresh value is the Auto setting.
pub fn is_auto_threshold(value: f32) -> bool {
    value >= AUTO_THRESHOLD - 0.005
}

/// How far above the band's running level the Auto threshold sits, in dB: steady material
/// passes untouched and what stands out of it (a hit, a sibilant, a resonance) moves the band.
pub const AUTO_THRESHOLD_OFFSET_DB: f32 = 2.0;
/// The lowest running level the Auto threshold follows down to (dBFS), so the band does not
/// treat the first note after silence as a 100 dB overshoot.
pub const AUTO_THRESHOLD_FLOOR_DB: f32 = -70.0;
/// How fast the Auto threshold follows a rising level (ms) and a falling one.
const AUTO_RISE_MS: f32 = 300.0;
const AUTO_FALL_MS: f32 = 1_500.0;

/// The gain range of a band, as Pro-Q 4 has it: ±30 dB. Projects and presets from before
/// format 4 saved band gains up to ±18 dB, so old files keep their values (they were stored in
/// dB), and only their normalised gain automation points are rescaled
/// ([`legacy::migrate_gain_norm`]).
pub const GAIN_MIN_DB: f32 = -30.0;
pub const GAIN_MAX_DB: f32 = 30.0;

/// The flat parameter index of `field` of `band`.
pub const fn index(band: usize, field: usize) -> usize {
    band * FIELDS + field
}

/// The shapes a band can have, in the order of the Type parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandKind {
    Bell,
    LowShelf,
    HighShelf,
    LowCut,
    HighCut,
    Notch,
    BandPass,
    Tilt,
    AllPass,
}

/// The names of the shapes, in the order of the Type parameter.
pub const KIND_NAMES: [&str; 9] = [
    "Bell",
    "Low Shelf",
    "High Shelf",
    "Low Cut",
    "High Cut",
    "Notch",
    "Band Pass",
    "Tilt",
    "All Pass",
];

/// The slopes of the cuts and shelves, in dB/octave.
pub const SLOPES: [f32; 5] = [6.0, 12.0, 18.0, 24.0, 48.0];

/// The shape for a Type parameter value.
pub fn kind_of(value: f32) -> BandKind {
    let i = if value.is_finite() {
        value.round().clamp(0.0, 8.0) as usize
    } else {
        0
    };
    match i {
        1 => BandKind::LowShelf,
        2 => BandKind::HighShelf,
        3 => BandKind::LowCut,
        4 => BandKind::HighCut,
        5 => BandKind::Notch,
        6 => BandKind::BandPass,
        7 => BandKind::Tilt,
        8 => BandKind::AllPass,
        _ => BandKind::Bell,
    }
}

/// The name of a Type parameter value.
pub fn kind_name(value: f32) -> &'static str {
    KIND_NAMES[kind_of(value) as usize]
}

/// The slope (in dB/octave) nearest to a Slope parameter value.
pub fn slope_of(value: f32) -> f32 {
    let v = if value.is_finite() {
        value.clamp(6.0, 48.0)
    } else {
        12.0
    };
    SLOPES
        .iter()
        .copied()
        .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
        .unwrap_or(12.0)
}

/// The frequency a new band starts at, in Hz.
pub fn default_freq(band: usize) -> f32 {
    const FREQS: [f32; BANDS] = [
        30.0, 60.0, 120.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 6_000.0, 8_000.0, 10_000.0,
        12_000.0,
    ];
    FREQS[band.min(BANDS - 1)]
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

const BAND_ON: [&str; BANDS] = [
    "Band 1 On",
    "Band 2 On",
    "Band 3 On",
    "Band 4 On",
    "Band 5 On",
    "Band 6 On",
    "Band 7 On",
    "Band 8 On",
    "Band 9 On",
    "Band 10 On",
    "Band 11 On",
    "Band 12 On",
];
const BAND_TYPE: [&str; BANDS] = [
    "Band 1 Type",
    "Band 2 Type",
    "Band 3 Type",
    "Band 4 Type",
    "Band 5 Type",
    "Band 6 Type",
    "Band 7 Type",
    "Band 8 Type",
    "Band 9 Type",
    "Band 10 Type",
    "Band 11 Type",
    "Band 12 Type",
];
const BAND_FREQ: [&str; BANDS] = [
    "Band 1 Freq (Hz)",
    "Band 2 Freq (Hz)",
    "Band 3 Freq (Hz)",
    "Band 4 Freq (Hz)",
    "Band 5 Freq (Hz)",
    "Band 6 Freq (Hz)",
    "Band 7 Freq (Hz)",
    "Band 8 Freq (Hz)",
    "Band 9 Freq (Hz)",
    "Band 10 Freq (Hz)",
    "Band 11 Freq (Hz)",
    "Band 12 Freq (Hz)",
];
const BAND_GAIN: [&str; BANDS] = [
    "Band 1 Gain (dB)",
    "Band 2 Gain (dB)",
    "Band 3 Gain (dB)",
    "Band 4 Gain (dB)",
    "Band 5 Gain (dB)",
    "Band 6 Gain (dB)",
    "Band 7 Gain (dB)",
    "Band 8 Gain (dB)",
    "Band 9 Gain (dB)",
    "Band 10 Gain (dB)",
    "Band 11 Gain (dB)",
    "Band 12 Gain (dB)",
];
const BAND_Q: [&str; BANDS] = [
    "Band 1 Q",
    "Band 2 Q",
    "Band 3 Q",
    "Band 4 Q",
    "Band 5 Q",
    "Band 6 Q",
    "Band 7 Q",
    "Band 8 Q",
    "Band 9 Q",
    "Band 10 Q",
    "Band 11 Q",
    "Band 12 Q",
];
const BAND_SLOPE: [&str; BANDS] = [
    "Band 1 Slope (dB/oct)",
    "Band 2 Slope (dB/oct)",
    "Band 3 Slope (dB/oct)",
    "Band 4 Slope (dB/oct)",
    "Band 5 Slope (dB/oct)",
    "Band 6 Slope (dB/oct)",
    "Band 7 Slope (dB/oct)",
    "Band 8 Slope (dB/oct)",
    "Band 9 Slope (dB/oct)",
    "Band 10 Slope (dB/oct)",
    "Band 11 Slope (dB/oct)",
    "Band 12 Slope (dB/oct)",
];
const BAND_RANGE: [&str; BANDS] = [
    "Band 1 Dyn Range (dB)",
    "Band 2 Dyn Range (dB)",
    "Band 3 Dyn Range (dB)",
    "Band 4 Dyn Range (dB)",
    "Band 5 Dyn Range (dB)",
    "Band 6 Dyn Range (dB)",
    "Band 7 Dyn Range (dB)",
    "Band 8 Dyn Range (dB)",
    "Band 9 Dyn Range (dB)",
    "Band 10 Dyn Range (dB)",
    "Band 11 Dyn Range (dB)",
    "Band 12 Dyn Range (dB)",
];
const BAND_THRESHOLD: [&str; BANDS] = [
    "Band 1 Dyn Thresh (dB)",
    "Band 2 Dyn Thresh (dB)",
    "Band 3 Dyn Thresh (dB)",
    "Band 4 Dyn Thresh (dB)",
    "Band 5 Dyn Thresh (dB)",
    "Band 6 Dyn Thresh (dB)",
    "Band 7 Dyn Thresh (dB)",
    "Band 8 Dyn Thresh (dB)",
    "Band 9 Dyn Thresh (dB)",
    "Band 10 Dyn Thresh (dB)",
    "Band 11 Dyn Thresh (dB)",
    "Band 12 Dyn Thresh (dB)",
];
const BAND_ATTACK: [&str; BANDS] = [
    "Band 1 Dyn Attack (ms)",
    "Band 2 Dyn Attack (ms)",
    "Band 3 Dyn Attack (ms)",
    "Band 4 Dyn Attack (ms)",
    "Band 5 Dyn Attack (ms)",
    "Band 6 Dyn Attack (ms)",
    "Band 7 Dyn Attack (ms)",
    "Band 8 Dyn Attack (ms)",
    "Band 9 Dyn Attack (ms)",
    "Band 10 Dyn Attack (ms)",
    "Band 11 Dyn Attack (ms)",
    "Band 12 Dyn Attack (ms)",
];
const BAND_RELEASE: [&str; BANDS] = [
    "Band 1 Dyn Release (ms)",
    "Band 2 Dyn Release (ms)",
    "Band 3 Dyn Release (ms)",
    "Band 4 Dyn Release (ms)",
    "Band 5 Dyn Release (ms)",
    "Band 6 Dyn Release (ms)",
    "Band 7 Dyn Release (ms)",
    "Band 8 Dyn Release (ms)",
    "Band 9 Dyn Release (ms)",
    "Band 10 Dyn Release (ms)",
    "Band 11 Dyn Release (ms)",
    "Band 12 Dyn Release (ms)",
];
const BAND_SPECTRAL: [&str; BANDS] = [
    "Band 1 Spectral",
    "Band 2 Spectral",
    "Band 3 Spectral",
    "Band 4 Spectral",
    "Band 5 Spectral",
    "Band 6 Spectral",
    "Band 7 Spectral",
    "Band 8 Spectral",
    "Band 9 Spectral",
    "Band 10 Spectral",
    "Band 11 Spectral",
    "Band 12 Spectral",
];

/// The names, ranges and defaults of all [`PARAMS`] parameters.
const INFO: [ParamInfo; PARAMS] = make_info();

const fn make_info() -> [ParamInfo; PARAMS] {
    let mut a = [ParamInfo {
        name: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        log: false,
    }; PARAMS];
    let mut b = 0;
    while b < BANDS {
        let base = b * FIELDS;
        a[base + field::ON] = p(BAND_ON[b], 0.0, 1.0, 1.0, "");
        a[base + field::TYPE] = p(
            BAND_TYPE[b],
            0.0,
            8.0,
            match b {
                0 => 1.0,  // low shelf
                11 => 2.0, // high shelf
                _ => 0.0,  // bell
            },
            "",
        );
        a[base + field::FREQ] = pl(
            BAND_FREQ[b],
            20.0,
            20_000.0,
            match b {
                0 => 30.0,
                1 => 60.0,
                2 => 120.0,
                3 => 250.0,
                4 => 500.0,
                5 => 1_000.0,
                6 => 2_000.0,
                7 => 4_000.0,
                8 => 6_000.0,
                9 => 8_000.0,
                10 => 10_000.0,
                _ => 12_000.0,
            },
            "Hz",
        );
        a[base + field::GAIN] = p(BAND_GAIN[b], GAIN_MIN_DB, GAIN_MAX_DB, 0.0, "dB");
        a[base + field::Q] = pl(BAND_Q[b], 0.1, 40.0, 1.0, "");
        a[base + field::SLOPE] = p(BAND_SLOPE[b], 6.0, 48.0, 12.0, "dB/oct");
        a[base + field::DYN_RANGE] = p(BAND_RANGE[b], -30.0, 30.0, 0.0, "dB");
        a[base + field::DYN_THRESHOLD] = p(
            BAND_THRESHOLD[b],
            -60.0,
            AUTO_THRESHOLD,
            AUTO_THRESHOLD,
            "dB",
        );
        a[base + field::DYN_ATTACK] = pl(BAND_ATTACK[b], 0.1, 500.0, 10.0, "ms");
        a[base + field::DYN_RELEASE] = pl(BAND_RELEASE[b], 5.0, 5_000.0, 150.0, "ms");
        b += 1;
    }
    // The appended spectral-dynamics parameters: the shared FFT resolution, then each band's
    // mode flag. Appended after the twelve bands so no saved index moves.
    a[SPECTRAL_RESOLUTION] = p("Spectral Resolution", 0.0, 2.0, 1.0, "");
    let mut b = 0;
    while b < BANDS {
        a[SPECTRAL_MODE + b] = p(BAND_SPECTRAL[b], 0.0, 1.0, 0.0, "");
        b += 1;
    }
    // The appended Auto Gain switch, last of all. Off by default: a project saved before it
    // existed is read literally up to the twelve bands and sounds exactly as it did.
    a[AUTO_GAIN] = crate::fx::AUTO_GAIN_PARAM;
    // Q27: the input and output trims, appended last (neutral by default).
    a[INPUT] = p("Input", -30.0, 30.0, 0.0, "dB");
    a[OUTPUT] = p("Output", -20.0, 20.0, 0.0, "dB");
    // Q26: the Linear Phase switch, appended last of all (minimum phase by default).
    a[LINEAR_PHASE] = p("Linear Phase", 0.0, 1.0, 0.0, "");
    a
}

/// The **Linear Phase** mode's engine: one symmetric FIR designed from the same magnitude
/// response as the minimum-phase band cascade, run as a direct convolution.
///
/// A symmetric FIR has a constant group delay and a purely linear phase, so all frequencies
/// arrive together; that is the point of a linear-phase EQ and it cannot be produced with the
/// cascaded biquads (an all-pass network would change the phase but not make it linear). The
/// design is frequency sampling: the biquad cascade's magnitude is evaluated on a
/// [`TAPS`]-point FFT grid, the zero-phase impulse response is the inverse transform of that
/// real, non-negative magnitude, and it is rotated by half and windowed with a Hann window.
/// The window is normalised at the target's strongest bin, so the pass band keeps the
/// minimum-phase gain instead of dropping by the window's mean.
///
/// Latency is [`LATENCY`] = [`TAPS`]/2 samples (42.7 ms at 48 kHz); the coefficient is symmetric
/// about that centre, so the group delay is exactly that integer. The switch is appended after
/// the Q27 trims ([`LINEAR_PHASE`](super::LINEAR_PHASE)), so no saved index moves.
///
/// Not modelled here: the time-varying spectral bands (their per-bin gains are not part of the
/// static magnitude the FIR is designed from; the switch runs the FIR alone and the spectral
/// section is bypassed). Auto Gain and the input/output trims stay outside, on the generic path,
/// as they are for the minimum-phase EQ.
/// The Graphic 560's parameter list with the Q26 **Linear Phase** switch appended. The ten
/// band gains, the IN switch and the Q27/Q34 Input/Output keep their frozen indices; the first
/// thirteen entries are `analog::GRAPHIC_PARAMS` itself (read by index, so the two cannot
/// drift), and index 13 is the new switch.
pub const GRAPHIC_LINEAR_PHASE: usize = 13;
pub(crate) const GRAPHIC_PARAMS: [crate::fx::ParamInfo; 14] = [
    crate::analog::GRAPHIC_PARAMS[0],
    crate::analog::GRAPHIC_PARAMS[1],
    crate::analog::GRAPHIC_PARAMS[2],
    crate::analog::GRAPHIC_PARAMS[3],
    crate::analog::GRAPHIC_PARAMS[4],
    crate::analog::GRAPHIC_PARAMS[5],
    crate::analog::GRAPHIC_PARAMS[6],
    crate::analog::GRAPHIC_PARAMS[7],
    crate::analog::GRAPHIC_PARAMS[8],
    crate::analog::GRAPHIC_PARAMS[9],
    crate::analog::GRAPHIC_PARAMS[10],
    crate::analog::GRAPHIC_PARAMS[11],
    crate::analog::GRAPHIC_PARAMS[12],
    crate::fx::ParamInfo {
        name: "Linear Phase",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        log: false,
    },
];

pub(crate) mod linear {
    use super::*;

    /// FIR taps. Even, so the rotation is by an integer half and the latency is an integer.
    pub const TAPS: usize = 4096;
    /// The group delay of the symmetric FIR, in samples (42.7 ms at 48 kHz).
    pub const LATENCY: usize = TAPS / 2;
    const FFT: usize = TAPS;

    /// A designed linear-phase FIR and its per-channel delay line.
    ///
    /// The delay line is stored twice over (`buf[w]` and `buf[w + TAPS]`) so the last [`TAPS`]
    /// samples are always one contiguous slice. With the coefficients reversed, one output is a
    /// plain dot product of two contiguous slices, which the compiler vectorises; a ring with a
    /// per-tap wrap branch does not. The cost is one extra copy of the delay line.
    #[derive(Clone, Debug)]
    pub(crate) struct Fir {
        /// The coefficients in reverse, for the contiguous dot product.
        taps_rev: [f32; TAPS],
        /// The doubled delay line, per channel.
        buf: [[f32; 2 * TAPS]; 2],
        /// The write position, `0..TAPS`.
        pos: usize,
    }

    impl Fir {
        pub(crate) fn new() -> Self {
            Self {
                taps_rev: [0.0; TAPS],
                buf: [[0.0; 2 * TAPS]; 2],
                pos: 0,
            }
        }

        /// The biquad cascade the FIR must copy the magnitude of, for the current parameters.
        /// Up to four sections per band (the 48 dB/oct cuts need four).
        pub(crate) fn cascade(
            params: &[f32; MAX_FX_PARAMS],
            sr: f32,
        ) -> ([Biquad; BANDS * 4], usize) {
            let params = super::clamp(params);
            let mut biquads = [Biquad::unity(); BANDS * 4];
            let mut count = 0;
            for band in 0..BANDS {
                let base = band * FIELDS;
                if params[base + field::ON] < 0.5 {
                    continue;
                }
                let proto = design(
                    kind_of(params[base + field::TYPE]),
                    params[base + field::FREQ],
                    params[base + field::Q],
                    params[base + field::SLOPE],
                    sr,
                );
                for section in proto.secs.iter().take(proto.sections) {
                    if count < biquads.len() {
                        biquads[count] = section.biquad(&proto, params[base + field::GAIN]);
                        count += 1;
                    }
                }
            }
            (biquads, count)
        }

        /// Rebuild the FIR from `biquads` at `sr`. No allocation: all scratch is on the stack.
        pub(crate) fn design(&mut self, biquads: &[Biquad], sr: f32) {
            let mut re = [0.0f32; FFT];
            let mut im = [0.0f32; FFT];
            for k in 0..=FFT / 2 {
                let f = ((k as f32) * sr / FFT as f32).min(sr * 0.499);
                let db: f32 = biquads.iter().map(|biquad| biquad.response_db(f, sr)).sum();
                let magnitude = 10f32.powf(db / 20.0);
                re[k] = magnitude;
                if k > 0 && k < FFT / 2 {
                    re[FFT - k] = magnitude;
                }
            }
            // The peak of the target magnitude is the normalisation point: it is a smooth,
            // well-conditioned spot even when the EQ cuts hard somewhere else.
            let peak_k = (1..FFT / 2)
                .max_by(|a, b| re[*a].total_cmp(&re[*b]))
                .unwrap_or(0);
            let peak_hz = (peak_k as f32) * sr / FFT as f32;
            let peak_magnitude = re[peak_k];
            inverse_fft(&mut re, &mut im);

            let half = TAPS / 2;
            let mut taps = [0.0f32; TAPS];
            for (i, tap) in taps.iter_mut().enumerate() {
                // h is even around n = 0, so h[(i - half) mod N] = h[(i + half) mod N].
                let index = (i + half) % TAPS;
                let window = 0.5 - 0.5 * (TAU * i as f32 / (TAPS - 1) as f32).cos();
                *tap = re[index] * window;
            }
            // The Hann window cuts the DC gain by about half; scale at the peak so the
            // designed response matches the target there and, because the window is smooth,
            // across the band.
            let w = TAU * peak_hz / sr;
            let (mut hr, mut hi) = (0.0f32, 0.0f32);
            for (n, tap) in taps.iter().enumerate() {
                let phase = w * n as f32;
                hr += tap * phase.cos();
                hi += tap * phase.sin();
            }
            let got = (hr * hr + hi * hi).sqrt().max(1e-12);
            let scale = peak_magnitude / got;
            for (i, slot) in self.taps_rev.iter_mut().enumerate() {
                *slot = taps[TAPS - 1 - i] * scale;
            }
            self.buf = [[0.0; 2 * TAPS]; 2];
            self.pos = 0;
        }

        /// One stereo sample through the FIR.
        #[inline]
        pub(crate) fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
            let w = self.pos;
            self.buf[0][w] = l;
            self.buf[0][w + TAPS] = l;
            self.buf[1][w] = r;
            self.buf[1][w + TAPS] = r;
            let start = w + 1;
            let mut out = [0.0f32; 2];
            for (channel, buf) in self.buf.iter().enumerate() {
                out[channel] = dot(&self.taps_rev, &buf[start..start + TAPS]);
            }
            self.pos = if start == TAPS { 0 } else { start };
            (out[0], out[1])
        }

        pub(crate) fn reset(&mut self) {
            self.buf = [[0.0; 2 * TAPS]; 2];
            self.pos = 0;
        }

        /// The logical taps (the reverse array read backwards), for the tests.
        #[cfg(test)]
        pub(crate) fn tap(&self, i: usize) -> f32 {
            self.taps_rev[TAPS - 1 - i]
        }
    }

    /// Four independent accumulators: the compiler cannot reassociate a float reduction (Rust
    /// has no fast-math), so the ILP has to be written out. The order of the sum differs from a
    /// serial dot product only in the last bits.
    #[inline]
    fn dot(taps: &[f32; TAPS], window: &[f32]) -> f32 {
        let (mut a0, mut a1, mut a2, mut a3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut i = 0;
        while i < TAPS {
            a0 += taps[i] * window[i];
            a1 += taps[i + 1] * window[i + 1];
            a2 += taps[i + 2] * window[i + 2];
            a3 += taps[i + 3] * window[i + 3];
            i += 4;
        }
        (a0 + a1) + (a2 + a3)
    }

    /// An in-place radix-2 complex FFT, inverse only (the design never needs the forward one).
    fn inverse_fft(re: &mut [f32; FFT], im: &mut [f32; FFT]) {
        let n = FFT;
        let mut j = 0usize;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let angle = TAU / len as f32; // + for the inverse, with the 1/N below
            let (wr, wi) = (angle.cos(), angle.sin());
            let mut start = 0;
            while start < n {
                let (mut cr, mut ci) = (1.0f32, 0.0f32);
                for k in 0..len / 2 {
                    let (ur, ui) = (re[start + k], im[start + k]);
                    let (xr, xi) = (re[start + k + len / 2], im[start + k + len / 2]);
                    let vr = xr * cr - xi * ci;
                    let vi = xr * ci + xi * cr;
                    re[start + k] = ur + vr;
                    im[start + k] = ui + vi;
                    re[start + k + len / 2] = ur - vr;
                    im[start + k + len / 2] = ui - vi;
                    let next = cr * wr - ci * wi;
                    ci = cr * wi + ci * wr;
                    cr = next;
                }
                start += len;
            }
            len <<= 1;
        }
        let scale = 1.0 / n as f32;
        for value in re.iter_mut() {
            *value *= scale;
        }
        for value in im.iter_mut() {
            *value *= scale;
        }
    }
}

/// The names, ranges and defaults of the EQ's parameters (flat-indexed with [`index`]).
pub const fn info() -> &'static [ParamInfo] {
    &INFO
}

/// The parameters of a new EQ: twelve flat bands with sensible frequencies, all on.
pub fn defaults() -> [f32; MAX_FX_PARAMS] {
    let mut v = [0.0; MAX_FX_PARAMS];
    for (slot, info) in v.iter_mut().zip(INFO.iter()) {
        *slot = info.default;
    }
    v
}

/// Whether the shape uses its gain parameter (and so can be dynamic).
fn uses_gain(kind: BandKind) -> bool {
    matches!(
        kind,
        BandKind::Bell | BandKind::LowShelf | BandKind::HighShelf | BandKind::Tilt
    )
}

/// Whether band `band` is a spectral band (Pro-Q 4's spectral dynamics mode).
pub fn is_spectral(params: &[f32; MAX_FX_PARAMS], band: usize) -> bool {
    band < BANDS && params[SPECTRAL_MODE + band] >= 0.5
}

/// The FFT resolution the spectral bands run at.
pub fn spectral_resolution(params: &[f32; MAX_FX_PARAMS]) -> crate::spectral::Resolution {
    crate::spectral::Resolution::from_value(params[SPECTRAL_RESOLUTION])
}

/// Whether `band` is a spectral band that is on and has a dynamic range: such a band makes the
/// EQ run the STFT. Only the shapes that use a gain can be dynamic (a cut has none).
pub fn spectral_band_active(params: &[f32; MAX_FX_PARAMS], band: usize) -> bool {
    band < BANDS
        && params[index(band, field::ON)] >= 0.5
        && is_spectral(params, band)
        && params[index(band, field::DYN_RANGE)].abs() > 0.01
        && uses_gain(kind_of(params[index(band, field::TYPE)]))
}

/// Whether any band is an active spectral band (the EQ then runs the STFT).
pub fn spectral_active(params: &[f32; MAX_FX_PARAMS]) -> bool {
    (0..BANDS).any(|band| spectral_band_active(params, band))
}

/// The delay the spectral dynamics adds, in samples: the STFT frame minus one sample while a
/// spectral band is active, nothing otherwise. The mixer's delay compensation makes it up.
pub fn spectral_latency(params: &[f32; MAX_FX_PARAMS]) -> usize {
    if spectral_active(params) {
        spectral_resolution(params).latency()
    } else {
        0
    }
}

/// The delay the EQ adds now, in samples: the linear-phase FIR's half-length while the switch
/// is on (a symmetric FIR is linear phase with that group delay), else the STFT's latency while
/// a spectral band is active, else nothing. The mixer's delay compensation reads this through
/// [`crate::fx::FxKind::latency_samples_with`], so turning the switch on moves the strip's PDC
/// by [`linear::LATENCY`] samples at once.
pub fn latency_for(params: &[f32; MAX_FX_PARAMS]) -> usize {
    if params[LINEAR_PHASE] >= 0.5 {
        linear::LATENCY
    } else {
        spectral_latency(params)
    }
}

/// The Qs of a Butterworth cascade of the given order, one per second-order section (a 6 or 18
/// dB/octave cascade also has a first-order section).
const BUTTERWORTH_Q2: [f32; 1] = [std::f32::consts::FRAC_1_SQRT_2];
const BUTTERWORTH_Q3: [f32; 1] = [1.0];
const BUTTERWORTH_Q4: [f32; 2] = [0.541_196_1, 1.306_563];
const BUTTERWORTH_Q8: [f32; 4] = [0.509_795_6, 0.601_344_9, 0.899_976_2, 2.562_915_4];

fn butterworth_qs(order: usize) -> &'static [f32] {
    match order {
        // A first-order Butterworth section is a plain one-pole (no Q).
        0 | 1 => &[],
        2 => &BUTTERWORTH_Q2,
        3 => &BUTTERWORTH_Q3,
        4 => &BUTTERWORTH_Q4,
        8 => &BUTTERWORTH_Q8,
        // Not reached (the slopes map to 1, 2, 3, 4 or 8), but a sensible fallback keeps the
        // filter stable for any value.
        _ => &BUTTERWORTH_Q2,
    }
}

/// The number of second-order sections a slope's cascade needs for a shape that just repeats
/// its section (bells, notches, band passes, all passes).
fn cascade_sections(slope: f32) -> usize {
    let s = slope_of(slope);
    if s < 15.0 {
        1
    } else if s < 30.0 {
        2
    } else {
        4
    }
}

const MAX_SECTIONS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SecKind {
    Peak,
    LowShelf,
    HighShelf,
    HighPass,
    LowPass,
    Notch,
    BandPass,
    AllPass,
    FirstLowPass,
    FirstHighPass,
    FirstLowShelf,
    FirstHighShelf,
}

/// One section of a band's cascade: what it is and the coefficients it shares.
#[derive(Clone, Copy, Debug)]
struct Sec {
    kind: SecKind,
    /// The Q of a second-order section (the cuts use Butterworth Qs, not the band's Q).
    q: f32,
    /// The alpha RBJ's recipes need, cached so a moving gain does not recompute it.
    alpha: f32,
    /// How much of the band's gain this section takes (1/n for a cascade).
    gain_scale: f32,
}

impl Sec {
    fn new(kind: SecKind, q: f32, alpha: f32, gain_scale: f32) -> Self {
        Self {
            kind,
            q,
            alpha,
            gain_scale,
        }
    }

    /// The section's coefficients for `gain_db`, designed with [`Biquad::make`] (the same
    /// recipes the old, fixed-shape EQ used, so migrated projects sound identical).
    fn biquad(&self, p: &Proto, gain_db: f32) -> Biquad {
        let g = gain_db * self.gain_scale;
        match self.kind {
            SecKind::Peak => Biquad::make(Shape::Peak, p.freq, self.q, g, p.sr),
            SecKind::LowShelf => Biquad::make(Shape::LowShelf, p.freq, self.q, g, p.sr),
            SecKind::HighShelf => Biquad::make(Shape::HighShelf, p.freq, self.q, g, p.sr),
            SecKind::HighPass => Biquad::make(Shape::High, p.freq, self.q, 0.0, p.sr),
            SecKind::LowPass => Biquad::make(Shape::Low, p.freq, self.q, 0.0, p.sr),
            SecKind::Notch => Biquad::make(Shape::Notch, p.freq, self.q, 0.0, p.sr),
            SecKind::BandPass => Biquad::make(Shape::Band, p.freq, self.q, 0.0, p.sr),
            SecKind::AllPass => Biquad::make(Shape::AllPass, p.freq, self.q, 0.0, p.sr),
            SecKind::FirstLowPass => Biquad::make_1st(Shape1::Low, p.freq, 0.0, p.sr),
            SecKind::FirstHighPass => Biquad::make_1st(Shape1::High, p.freq, 0.0, p.sr),
            SecKind::FirstLowShelf => Biquad::make_1st(Shape1::LowShelf, p.freq, g, p.sr),
            SecKind::FirstHighShelf => Biquad::make_1st(Shape1::HighShelf, p.freq, g, p.sr),
        }
    }

    /// The section's coefficients for `gain_db`, rebuilt from cached trigonometry so a dynamic
    /// band can move its gain every sample without recomputing sines or the filter design.
    fn biquad_cached(&self, p: &Proto, gain_db: f32) -> Biquad {
        let g = gain_db * self.gain_scale;
        let cos = p.cos;
        let alpha = self.alpha.max(1e-9);
        match self.kind {
            SecKind::Peak => {
                let a = 10f32.powf(g / 40.0);
                let a0 = 1.0 + alpha / a;
                Biquad::raw(
                    (1.0 + alpha * a) / a0,
                    -2.0 * cos / a0,
                    (1.0 - alpha * a) / a0,
                    -2.0 * cos / a0,
                    (1.0 - alpha / a) / a0,
                )
            }
            SecKind::LowShelf => {
                let a = 10f32.powf(g / 40.0);
                let s = 2.0 * a.sqrt() * alpha;
                let a0 = (a + 1.0) + (a - 1.0) * cos + s;
                Biquad::raw(
                    a * ((a + 1.0) - (a - 1.0) * cos + s) / a0,
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos) / a0,
                    a * ((a + 1.0) - (a - 1.0) * cos - s) / a0,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos) / a0,
                    ((a + 1.0) + (a - 1.0) * cos - s) / a0,
                )
            }
            SecKind::HighShelf => {
                let a = 10f32.powf(g / 40.0);
                let s = 2.0 * a.sqrt() * alpha;
                let a0 = (a + 1.0) - (a - 1.0) * cos + s;
                Biquad::raw(
                    a * ((a + 1.0) + (a - 1.0) * cos + s) / a0,
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos) / a0,
                    a * ((a + 1.0) + (a - 1.0) * cos - s) / a0,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos) / a0,
                    ((a + 1.0) - (a - 1.0) * cos - s) / a0,
                )
            }
            SecKind::HighPass => {
                let a0 = 1.0 + alpha;
                Biquad::raw(
                    (1.0 + cos) * 0.5 / a0,
                    -(1.0 + cos) / a0,
                    (1.0 + cos) * 0.5 / a0,
                    -2.0 * cos / a0,
                    (1.0 - alpha) / a0,
                )
            }
            SecKind::LowPass => {
                let a0 = 1.0 + alpha;
                Biquad::raw(
                    (1.0 - cos) * 0.5 / a0,
                    (1.0 - cos) / a0,
                    (1.0 - cos) * 0.5 / a0,
                    -2.0 * cos / a0,
                    (1.0 - alpha) / a0,
                )
            }
            SecKind::Notch => {
                let a0 = 1.0 + alpha;
                Biquad::raw(
                    1.0 / a0,
                    -2.0 * cos / a0,
                    1.0 / a0,
                    -2.0 * cos / a0,
                    (1.0 - alpha) / a0,
                )
            }
            SecKind::BandPass => {
                let a0 = 1.0 + alpha;
                Biquad::raw(
                    alpha / a0,
                    0.0,
                    -alpha / a0,
                    -2.0 * cos / a0,
                    (1.0 - alpha) / a0,
                )
            }
            SecKind::AllPass => {
                let a0 = 1.0 + alpha;
                Biquad::raw(
                    (1.0 - alpha) / a0,
                    -2.0 * cos / a0,
                    (1.0 + alpha) / a0,
                    -2.0 * cos / a0,
                    (1.0 - alpha) / a0,
                )
            }
            SecKind::FirstLowPass => {
                let k = p.k;
                let a0 = 1.0 + k;
                Biquad::raw(k / a0, k / a0, 0.0, (k - 1.0) / a0, 0.0)
            }
            SecKind::FirstHighPass => {
                let k = p.k;
                let a0 = 1.0 + k;
                Biquad::raw(1.0 / a0, -1.0 / a0, 0.0, (k - 1.0) / a0, 0.0)
            }
            SecKind::FirstLowShelf => {
                let a = 10f32.powf(g / 20.0);
                let k = p.k / a.sqrt();
                let a0 = 1.0 + k;
                Biquad::raw(
                    (1.0 + a * k) / a0,
                    (a * k - 1.0) / a0,
                    0.0,
                    (k - 1.0) / a0,
                    0.0,
                )
            }
            SecKind::FirstHighShelf => {
                let a = 10f32.powf(g / 20.0);
                let k = p.k * a.sqrt();
                let a0 = 1.0 + k;
                Biquad::raw((a + k) / a0, (k - a) / a0, 0.0, (k - 1.0) / a0, 0.0)
            }
        }
    }
}

/// A band's filter design: the cached trigonometry, the sections, and how many of them.
#[derive(Clone, Copy, Debug)]
struct Proto {
    freq: f32,
    sr: f32,
    cos: f32,
    /// tan(pi * f / sr), for the first-order sections.
    k: f32,
    sections: usize,
    secs: [Sec; MAX_SECTIONS],
}

impl Proto {
    /// A unity band (nothing to process), for a band that is off.
    fn unity(sr: f32) -> Self {
        let q = 1.0;
        let f = 1_000.0;
        let w = TAU * f / sr;
        let (sin, cos) = (w.sin(), w.cos());
        let alpha = sin / (2.0 * q);
        Self {
            freq: f,
            sr,
            cos,
            k: (PI * f / sr).tan(),
            sections: 1,
            secs: [
                Sec::new(SecKind::Peak, q, alpha, 1.0),
                Sec::new(SecKind::Peak, q, alpha, 1.0),
                Sec::new(SecKind::Peak, q, alpha, 1.0),
                Sec::new(SecKind::Peak, q, alpha, 1.0),
            ],
        }
    }
}

/// The design of one band for a shape, frequency, Q and slope.
fn design(kind: BandKind, freq: f32, q: f32, slope: f32, sr: f32) -> Proto {
    let f = freq.clamp(10.0, sr * 0.45);
    let w = TAU * f / sr;
    let (sin, cos) = (w.sin(), w.cos());
    let k = (PI * f / sr).tan();
    let q = q.clamp(0.1, 40.0);
    let alpha = sin / (2.0 * q);
    let mut secs = [
        Sec::new(SecKind::Peak, q, alpha, 1.0),
        Sec::new(SecKind::Peak, q, alpha, 1.0),
        Sec::new(SecKind::Peak, q, alpha, 1.0),
        Sec::new(SecKind::Peak, q, alpha, 1.0),
    ];
    let slope = slope_of(slope);
    let cascade = cascade_sections(slope);
    let mut n = match kind {
        BandKind::Tilt => 2,
        BandKind::LowCut | BandKind::HighCut | BandKind::LowShelf | BandKind::HighShelf => 1,
        _ => cascade,
    };
    match kind {
        BandKind::Bell => {
            for s in secs.iter_mut().take(n) {
                *s = Sec::new(SecKind::Peak, q, alpha, 1.0 / n as f32);
            }
        }
        BandKind::Notch => {
            for s in secs.iter_mut().take(n) {
                *s = Sec::new(SecKind::Notch, q, alpha, 0.0);
            }
        }
        BandKind::BandPass => {
            for s in secs.iter_mut().take(n) {
                *s = Sec::new(SecKind::BandPass, q, alpha, 0.0);
            }
        }
        BandKind::AllPass => {
            for s in secs.iter_mut().take(n) {
                *s = Sec::new(SecKind::AllPass, q, alpha, 0.0);
            }
        }
        BandKind::Tilt => {
            // A first-order tilt: down `g/2` below the frequency, up `g/2` above it.
            secs[0] = Sec::new(SecKind::FirstLowShelf, q, alpha, -0.5);
            secs[1] = Sec::new(SecKind::FirstHighShelf, q, alpha, 0.5);
        }
        BandKind::LowCut => {
            n = cut_sections(slope, &mut secs, SecKind::FirstHighPass, SecKind::HighPass);
        }
        BandKind::HighCut => {
            n = cut_sections(slope, &mut secs, SecKind::FirstLowPass, SecKind::LowPass);
        }
        BandKind::LowShelf | BandKind::HighShelf => {
            let shelf = if kind == BandKind::LowShelf {
                SecKind::LowShelf
            } else {
                SecKind::HighShelf
            };
            let first = if kind == BandKind::LowShelf {
                SecKind::FirstLowShelf
            } else {
                SecKind::FirstHighShelf
            };
            n = shelf_sections(slope, &mut secs, shelf, first, q, alpha);
        }
    }
    Proto {
        freq: f,
        sr,
        cos,
        k,
        sections: n,
        secs,
    }
}

/// Fills `secs` with the cascade for a cut of `slope` dB/octave and returns how many sections
/// it uses: Butterworth sections, with a first-order section for the 6 and 18 dB/octave
/// slopes.
fn cut_sections(
    slope: f32,
    secs: &mut [Sec; MAX_SECTIONS],
    first: SecKind,
    second: SecKind,
) -> usize {
    // The cuts use fixed Butterworth Qs; the cached alpha is only for gain shapes, so it stays
    // at zero here.
    let mut n = 0;
    let order = match slope as i32 {
        6 => 1,
        12 => 2,
        18 => 3,
        _ => {
            if slope <= 36.0 {
                4
            } else {
                8
            }
        }
    };
    if order % 2 == 1 {
        secs[n] = Sec::new(first, 0.0, 0.0, 0.0);
        n += 1;
    }
    let qs = butterworth_qs(order);
    {
        for &q in qs.iter().take(MAX_SECTIONS - n) {
            secs[n] = Sec::new(second, q, 0.0, 0.0);
            n += 1;
        }
    }
    n
}

/// Fills `secs` with the cascade for a shelf of `slope` dB/octave and returns how many sections
/// it uses. A 6 dB/octave shelf is first order, a 12 one second order, and steeper slopes stack
/// them with the gain split between them.
fn shelf_sections(
    slope: f32,
    secs: &mut [Sec; MAX_SECTIONS],
    second: SecKind,
    first: SecKind,
    q: f32,
    alpha: f32,
) -> usize {
    let s = slope as i32;
    match s {
        6 => {
            secs[0] = Sec::new(first, q, alpha, 1.0);
            1
        }
        12 => {
            secs[0] = Sec::new(second, q, alpha, 1.0);
            1
        }
        18 => {
            secs[0] = Sec::new(second, q, alpha, 0.5);
            secs[1] = Sec::new(first, q, alpha, 0.5);
            2
        }
        24 => {
            secs[0] = Sec::new(second, q, alpha, 0.5);
            secs[1] = Sec::new(second, q, alpha, 0.5);
            2
        }
        _ => {
            for s in secs.iter_mut() {
                *s = Sec::new(second, q, alpha, 0.25);
            }
            4
        }
    }
}

/// The gain change (dB) of a dynamic band for its level: how far the level is over the
/// threshold (through a 6 dB soft knee), capped at the range. Negative range is that change
/// downward (compression), positive upward (expansion).
fn dynamic_change(level_db: f32, threshold: f32, range: f32) -> f32 {
    let knee = 6.0;
    let over = level_db - threshold;
    let amount = if over <= -knee * 0.5 {
        0.0
    } else if over >= knee * 0.5 {
        over
    } else {
        let x = over + knee * 0.5;
        x * x / (2.0 * knee)
    };
    if range < 0.0 {
        -amount.min(-range)
    } else if range > 0.0 {
        amount.min(range)
    } else {
        0.0
    }
}

/// One band being played: its filters for both channels, its detector and its dynamics.
#[derive(Clone, Debug)]
struct BandDsp {
    on: bool,
    kind: BandKind,
    /// The band's static gain (dB).
    static_gain: f32,
    /// The gain being used now, static plus the dynamic change (dB).
    gain_db: f32,
    /// The dynamic range: 0 for a static band.
    dyn_range: f32,
    threshold: f32,
    /// The threshold follows the band's running level ([`AUTO_THRESHOLD`]).
    auto: bool,
    /// The running level the Auto threshold sits above (dBFS).
    avg_db: f32,
    auto_rise_k: f32,
    auto_fall_k: f32,
    attack_k: f32,
    release_k: f32,
    dyn_active: bool,
    proto: Proto,
    filters: [[Biquad; MAX_SECTIONS]; 2],
    /// The band-pass detector on the mono input (one per band, shared by the channels).
    det: Biquad,
    /// The detector's peak-follower level (linear).
    env: f32,
}

impl BandDsp {
    fn new(sr: f32) -> Self {
        Self {
            on: false,
            kind: BandKind::Bell,
            static_gain: 0.0,
            gain_db: 0.0,
            dyn_range: 0.0,
            threshold: -30.0,
            auto: false,
            avg_db: AUTO_THRESHOLD_FLOOR_DB,
            auto_rise_k: 0.0,
            auto_fall_k: 0.0,
            attack_k: 0.0,
            release_k: 0.0,
            dyn_active: false,
            proto: Proto::unity(sr),
            filters: [[Biquad::unity(); MAX_SECTIONS]; 2],
            det: Biquad::unity(),
            env: 0.0,
        }
    }

    /// Reads this band's parameters and rebuilds its filters, keeping their memory.
    fn set_params(&mut self, pr: &[f32; MAX_FX_PARAMS], band: usize, sr: f32) {
        let base = band * FIELDS;
        let on = pr[base + field::ON] >= 0.5;
        self.on = on;
        let kind = kind_of(pr[base + field::TYPE]);
        self.kind = kind;
        self.dyn_range = pr[base + field::DYN_RANGE].clamp(-30.0, 30.0);
        let threshold = pr[base + field::DYN_THRESHOLD];
        self.auto = is_auto_threshold(threshold);
        self.threshold = threshold.clamp(-60.0, AUTO_THRESHOLD);
        self.auto_rise_k = rate(AUTO_RISE_MS, sr);
        self.auto_fall_k = rate(AUTO_FALL_MS, sr);
        let attack_ms = pr[base + field::DYN_ATTACK].clamp(0.1, 500.0);
        let release_ms = pr[base + field::DYN_RELEASE].clamp(5.0, 5_000.0);
        self.attack_k = rate(attack_ms, sr);
        self.release_k = rate(release_ms, sr);
        if !on {
            self.dyn_active = false;
            return;
        }
        self.static_gain = pr[base + field::GAIN].clamp(GAIN_MIN_DB, GAIN_MAX_DB);
        self.gain_db = self.static_gain;
        let freq = pr[base + field::FREQ];
        let q = pr[base + field::Q];
        self.proto = design(kind, freq, q, pr[base + field::SLOPE], sr);
        // A spectral band's dynamic range is applied per FFT bin by the STFT, not broadband
        // here, so it must not also move the band's filter gain (that would double it).
        self.dyn_active = self.dyn_range.abs() > 0.01 && uses_gain(kind) && !is_spectral(pr, band);
        // The detector listens to the band's own part of the input. Shelves have no useful Q
        // for a band-pass, so they use a gentle one.
        let det_q = match kind {
            BandKind::LowShelf | BandKind::HighShelf | BandKind::Tilt => 0.707,
            _ => q.clamp(0.5, 4.0),
        };
        let det = Biquad::make(Shape::Band, freq, det_q, 0.0, sr);
        self.det = self.det.retuned(det);
        let p = self.proto;
        for filters in self.filters.iter_mut() {
            for (s, filter) in filters.iter_mut().enumerate() {
                let next = if s < p.sections {
                    p.secs[s].biquad(&p, self.static_gain)
                } else {
                    Biquad::unity()
                };
                *filter = filter.retuned(next);
            }
        }
    }

    /// One sample through the band, with the dynamics moving its gain first.
    #[inline]
    fn tick(&mut self, mono: f32, l: f32, r: f32) -> (f32, f32) {
        if !self.on {
            return (l, r);
        }
        if self.dyn_active {
            let level = self.det.tick(mono).abs();
            let k = if level > self.env {
                self.attack_k
            } else {
                self.release_k
            };
            self.env += (level - self.env) * k;
            let level_db = 20.0 * self.env.max(1e-6).log10();
            let threshold = if self.auto {
                // The running level, rising faster than it falls, floored so silence does not
                // drag it to -120 dB.
                let k = if level_db > self.avg_db {
                    self.auto_rise_k
                } else {
                    self.auto_fall_k
                };
                self.avg_db += (level_db.max(AUTO_THRESHOLD_FLOOR_DB) - self.avg_db) * k;
                self.avg_db + AUTO_THRESHOLD_OFFSET_DB
            } else {
                self.threshold
            };
            let target = self.static_gain + dynamic_change(level_db, threshold, self.dyn_range);
            if (target - self.gain_db).abs() > 0.001 {
                self.gain_db = target;
                let p = self.proto;
                let n = p.sections;
                for filters in self.filters.iter_mut() {
                    for (s, filter) in filters.iter_mut().take(n).enumerate() {
                        let next = p.secs[s].biquad_cached(&p, target);
                        *filter = filter.retuned(next);
                    }
                }
            }
        }
        let out = &mut self.filters;
        let n = self.proto.sections;
        let mut a = l;
        for f in out[0].iter_mut().take(n) {
            a = f.tick(a);
        }
        let mut b = r;
        for f in out[1].iter_mut().take(n) {
            b = f.tick(b);
        }
        (a, b)
    }
}

/// The one-pole coefficient of an attack or release time in milliseconds.
fn rate(ms: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (ms * 0.001 * sr).max(1e-9)).exp()
}

/// The gain a band's static curve is drawn with when its shape is measured for the spectral
/// band's per-bin range. Any positive reference works: the measured response is divided by it,
/// so the band's own static gain does not matter (a 0 dB band still has a range to work in).
const SHAPE_REFERENCE_GAIN_DB: f32 = 12.0;

/// A per-bin range narrower than this (in dB against the reference curve) is out of the band:
/// the tail of a bell at -40 dB of its centre is not usefully "inside" it.
const SPECTRAL_RANGE_FLOOR: f32 = 0.015;

/// The cosine and sine of one FFT bin's angle, and of its double, so the band's magnitude
/// response can be evaluated at that bin without trigonometry on the audio thread.
#[derive(Clone, Copy, Debug, Default)]
struct BinPhase {
    cos: f32,
    sin: f32,
    cos2: f32,
    sin2: f32,
}

/// One spectral band's settings for the per-bin gain loop.
#[derive(Clone, Copy, Debug)]
struct SpecBand {
    /// The band's bins in the current resolution: `lo..hi` (empty when `hi <= lo`).
    lo: usize,
    hi: usize,
    /// The threshold follows the band's own running level (Auto).
    auto: bool,
    /// The fixed threshold in dBFS (used when `auto` is false).
    threshold: f32,
    /// The attack and release one-pole coefficients, applied once per frame.
    attack_k: f32,
    release_k: f32,
    /// The running band level the Auto threshold sits above, in dBFS.
    avg_db: f32,
    /// The coefficients of the Auto threshold's own rise and fall, once per frame.
    auto_rise_k: f32,
    auto_fall_k: f32,
}

impl SpecBand {
    fn new() -> Self {
        Self {
            lo: 0,
            hi: 0,
            auto: false,
            threshold: AUTO_THRESHOLD,
            attack_k: 0.5,
            release_k: 0.1,
            avg_db: AUTO_THRESHOLD_FLOOR_DB,
            auto_rise_k: 0.0,
            auto_fall_k: 0.0,
        }
    }
}

/// A watched EQ's per-bin spectral dynamic gain, for the display. The bins are the moving part
/// of the curve (dB), logarithmically spaced from [`MIN_HZ`] to [`MAX_HZ`]; the static curve is
/// the effect's own `response_db`. `revision` changes once per STFT frame, so a display can
/// skip re-reading unchanged data, and `active` is false while no spectral band is running.
pub struct SpectralTrace<'a> {
    /// Bumped once per analysed frame.
    pub revision: u64,
    /// Whether a spectral band is currently running (the shown curve is live).
    pub active: bool,
    /// The dynamic gain at each display bin, in dB.
    pub bins: &'a [f32; DISPLAY_BINS],
}

impl SpectralTrace<'_> {
    /// Whether anything has been published yet.
    pub fn is_live(&self) -> bool {
        self.active && self.revision > 0
    }
}

/// The EQ's spectral dynamics: per-bin settings built from the parameters, the per-bin gain
/// state (smoothed with each band's attack and release), and the published display curve.
///
/// The STFT itself lives in [`EqState`] next to this (it is a separate field so the per-bin
/// gain policy can borrow this state mutably while the processor runs).
#[derive(Clone, Debug)]
struct SpecState {
    /// Whether the STFT is in the signal path.
    pub(crate) active: bool,
    /// The parameters the per-bin settings were built for, so a knob that does not touch the
    /// spectral settings costs nothing.
    built: [f32; PARAMS],
    /// The current FFT size and its bin count.
    size: usize,
    bins: usize,
    /// Per-bin dynamic range in dB, already shaped by the band's static curve (signed for a
    /// tilt, so a tilt's dynamic range flattens or steepens it).
    range: [f32; MAX_BINS],
    /// The band each bin belongs to plus one (0: no spectral band there).
    slot: [u8; MAX_BINS],
    /// The smoothed dynamic gain applied to each bin, dB.
    gain: [f32; MAX_BINS],
    /// The level of each bin in the newest frame, dBFS.
    level: [f32; MAX_BINS],
    /// Each bin's angle trigonometry, for the weight computation.
    phase: [BinPhase; MAX_BINS],
    /// Per-band bin range and threshold settings.
    bands: [SpecBand; BANDS],
    /// The newest per-bin gain on the display's log axis, dB.
    display: [f32; DISPLAY_BINS],
    /// Bumped once per frame.
    revision: u64,
}

impl SpecState {
    fn new() -> Self {
        Self {
            active: false,
            built: [f32::NAN; PARAMS],
            size: 0,
            bins: 0,
            range: [0.0; MAX_BINS],
            slot: [0; MAX_BINS],
            gain: [0.0; MAX_BINS],
            level: [-120.0; MAX_BINS],
            phase: [BinPhase::default(); MAX_BINS],
            bands: [SpecBand::new(); BANDS],
            display: [0.0; DISPLAY_BINS],
            revision: 0,
        }
    }

    /// Rebuilds the per-bin settings from the parameters, if any of them changed.
    fn set_params(
        &mut self,
        pr: &[f32; MAX_FX_PARAMS],
        bands: &[BandDsp; BANDS],
        sr: f32,
        size: usize,
        hop: usize,
    ) {
        self.active = spectral_active(pr);
        let mut built = [0.0f32; PARAMS];
        built.copy_from_slice(&pr[..PARAMS]);
        if self.built == built && self.size == size {
            return;
        }
        self.built = built;
        self.size = size;
        self.bins = size / 2 + 1;
        self.rebuild(pr, bands, sr, hop);
        self.revision = self.revision.wrapping_add(1);
    }

    /// Recomputes each bin's band, range, threshold and smoothing from the parameters.
    fn rebuild(
        &mut self,
        pr: &[f32; MAX_FX_PARAMS],
        bands: &[BandDsp; BANDS],
        sr: f32,
        hop: usize,
    ) {
        let bins = self.bins.min(MAX_BINS);
        for k in 0..bins {
            self.range[k] = 0.0;
            self.slot[k] = 0;
            self.gain[k] = 0.0;
            self.level[k] = -120.0;
            let w = TAU * k as f32 / self.size as f32;
            let (sin, cos) = w.sin_cos();
            self.phase[k] = BinPhase {
                cos,
                sin,
                cos2: (2.0 * w).cos(),
                sin2: (2.0 * w).sin(),
            };
        }
        self.bands = [SpecBand::new(); BANDS];
        self.display = [0.0; DISPLAY_BINS];
        if !self.active {
            return;
        }
        // The spectral settings move once per frame (one hop), so the one-pole coefficients use
        // the frame rate instead of the sample rate.
        let frame_rate = sr / hop.max(1) as f32;
        for band in 0..BANDS {
            if !spectral_band_active(pr, band) {
                continue;
            }
            let proto = bands[band].proto;
            let signed = bands[band].kind == BandKind::Tilt;
            let dyn_range = pr[index(band, field::DYN_RANGE)].clamp(-30.0, 30.0);
            // The band's static shape at a fixed reference gain: how much of the band's range
            // reaches each bin. For a tilt the sign matters (lows move one way, highs the
            // other); for the symmetric shapes only the magnitude does, so a 0 dB band still
            // works as a dynamic band.
            let mut coeffs = [Biquad::unity(); MAX_SECTIONS];
            for (section, sec) in proto.secs.iter().take(proto.sections).enumerate() {
                coeffs[section] = sec.biquad_cached(&proto, SHAPE_REFERENCE_GAIN_DB);
            }
            let (mut lo, mut hi) = (usize::MAX, 0usize);
            for k in 1..bins {
                let phase = self.phase[k];
                let mut db = 0.0;
                for c in coeffs.iter().take(proto.sections) {
                    db += c.response_db_with(phase.cos, phase.sin, phase.cos2, phase.sin2);
                }
                let mut weight = db / SHAPE_REFERENCE_GAIN_DB;
                if !signed {
                    weight = weight.abs();
                }
                let weight = weight.clamp(-1.0, 1.0);
                if weight.abs() < SPECTRAL_RANGE_FLOOR {
                    continue;
                }
                self.range[k] = dyn_range * weight;
                self.slot[k] = (band + 1) as u8;
                lo = lo.min(k);
                hi = k + 1;
            }
            let threshold = pr[index(band, field::DYN_THRESHOLD)];
            let spec = &mut self.bands[band];
            spec.lo = if lo == usize::MAX { 0 } else { lo };
            spec.hi = hi;
            spec.auto = is_auto_threshold(threshold);
            spec.threshold = threshold.clamp(-60.0, AUTO_THRESHOLD);
            spec.attack_k = rate(
                pr[index(band, field::DYN_ATTACK)].clamp(0.1, 500.0),
                frame_rate,
            );
            spec.release_k = rate(
                pr[index(band, field::DYN_RELEASE)].clamp(5.0, 5_000.0),
                frame_rate,
            );
            spec.auto_rise_k = rate(AUTO_RISE_MS, frame_rate);
            spec.auto_fall_k = rate(AUTO_FALL_MS, frame_rate);
        }
    }

    /// Forgets the signal memory (the processor was reset).
    fn reset(&mut self) {
        self.gain = [0.0; MAX_BINS];
        self.level = [-120.0; MAX_BINS];
        for band in &mut self.bands {
            band.avg_db = AUTO_THRESHOLD_FLOOR_DB;
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// The published display curve.
    fn trace(&self) -> SpectralTrace<'_> {
        SpectralTrace {
            revision: self.revision,
            active: self.active,
            bins: &self.display,
        }
    }
}

impl BinGain for SpecState {
    fn gains_db(&mut self, frame: &Frame, out: &mut [f32]) {
        let bins = frame.bins.min(MAX_BINS);
        if bins == 0 {
            return;
        }
        // 1. Each bin's own level, from the analysis of the EQ's input.
        for (k, level) in self.level[..bins].iter_mut().enumerate() {
            *level = frame.bin_db(k);
        }
        // 2. The Auto thresholds follow their bands' own running level.
        for band in 0..BANDS {
            let (lo, hi, auto) = {
                let spec = &self.bands[band];
                (spec.lo, spec.hi, spec.auto)
            };
            if hi <= lo {
                continue;
            }
            let mut power = 0.0;
            for level in &self.level[lo..hi] {
                power += 10f32.powf(level * 0.1);
            }
            let level = 10.0 * (power / (hi - lo) as f32).max(1e-12).log10();
            let spec = &mut self.bands[band];
            if auto {
                let k = if level > spec.avg_db {
                    spec.auto_rise_k
                } else {
                    spec.auto_fall_k
                };
                spec.avg_db += (level.max(AUTO_THRESHOLD_FLOOR_DB) - spec.avg_db) * k;
            }
        }
        // 3. Each bin's gain: the band's curve against its own level, smoothed per frame.
        for k in 0..bins {
            let slot = self.slot[k];
            if slot == 0 {
                self.gain[k] = 0.0;
                out[k] = 0.0;
                continue;
            }
            let (threshold, attack, release) = {
                let spec = &self.bands[(slot - 1) as usize];
                let threshold = if spec.auto {
                    spec.avg_db + AUTO_THRESHOLD_OFFSET_DB
                } else {
                    spec.threshold
                };
                (threshold, spec.attack_k, spec.release_k)
            };
            let target = dynamic_change(self.level[k], threshold, self.range[k]);
            let gain = &mut self.gain[k];
            let k_frame = if target < *gain { attack } else { release };
            *gain += (target - *gain) * k_frame;
            out[k] = *gain;
        }
        // 4. The display curve: resample onto its log axis. A display bin covers a range of
        //    FFT bins (more of them at the top, fewer at the bottom); it shows the strongest
        //    move in that range, so a narrow duck cannot fall between two display points.
        let sr = frame.sample_rate;
        let top = MAX_HZ.min(sr * 0.5).max(MIN_HZ);
        let scale = self.size as f32 / sr;
        let hz_of = |d: usize| MIN_HZ * (top / MIN_HZ).powf(d as f32 / DISPLAY_BINS as f32);
        for bin in 0..DISPLAY_BINS {
            let lo = (hz_of(bin) * scale).floor().max(0.0) as usize;
            let hi = ((hz_of(bin + 1) * scale).ceil() as usize).min(bins);
            let end = hi.max(lo + 1).min(bins);
            self.display[bin] = self.gain[lo..end].iter().copied().fold(0.0f32, f32::min);
        }
        self.revision = self.revision.wrapping_add(1);
    }
}

/// The state of one EQ: twelve bands of filters and dynamics, plus the shared STFT the
/// spectral bands run in.
#[derive(Clone, Debug)]
pub(crate) struct EqState {
    sr: f32,
    bands: [BandDsp; BANDS],
    /// The STFT. It sits before the filter cascade and is in the signal path only while
    /// [`SpecState::active`] is set (any spectral band with a dynamic range).
    spectral: SpectralProcessor,
    /// The spectral bands' per-bin settings and the published display curve.
    spec: SpecState,
    /// Q26: the symmetric FIR behind the Linear Phase switch, and the switch's bookkeeping.
    /// The FIR is designed on the audio thread from fixed arrays (no allocation) at most once
    /// every 50 ms, so a dragged band cannot turn a knob move into a per-sample FFT.
    fir: linear::Fir,
    linear_on: bool,
    linear_dirty: bool,
    linear_cooldown: usize,
    linear_params: [f32; MAX_FX_PARAMS],
}

impl EqState {
    pub(crate) fn new(sr: f32) -> Self {
        Self {
            sr,
            bands: std::array::from_fn(|_| BandDsp::new(sr)),
            spectral: SpectralProcessor::new(sr),
            spec: SpecState::new(),
            fir: linear::Fir::new(),
            linear_on: false,
            linear_dirty: false,
            linear_cooldown: 0,
            linear_params: [0.0; MAX_FX_PARAMS],
        }
    }

    /// Rebuilds every band from `pr`, keeping each filter's memory so a moving knob does not
    /// click.
    pub(crate) fn set_params(&mut self, pr: &[f32; MAX_FX_PARAMS]) {
        let sr = self.sr;
        for (band, dsp) in self.bands.iter_mut().enumerate() {
            dsp.set_params(pr, band, sr);
        }
        // A resolution change restarts the STFT (silence, not a click), and so does turning
        // the first spectral band on: the buffers may hold another arrangement's history.
        let resolution = spectral_resolution(pr);
        if self.spectral.resolution() != resolution {
            self.spectral.set_resolution(resolution);
        }
        let active = spectral_active(pr);
        if active && !self.spec.active {
            self.spectral.reset();
        }
        self.spec.set_params(
            pr,
            &self.bands,
            sr,
            self.spectral.size(),
            self.spectral.hop(),
        );
        // Q26: the linear-phase FIR follows the static band response. The switch only marks
        // it dirty; `process` does the design when its 50 ms cooldown allows.
        self.linear_params = *pr;
        self.linear_on = pr[LINEAR_PHASE] >= 0.5;
        self.linear_dirty = self.linear_on;
    }

    /// One stereo sample through all the bands, in series, or through the linear-phase FIR
    /// while the switch is on.
    #[inline]
    pub(crate) fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.linear_on {
            if self.linear_dirty && self.linear_cooldown == 0 {
                let (biquads, count) = linear::Fir::cascade(&self.linear_params, self.sr);
                self.fir.design(&biquads[..count], self.sr);
                self.linear_dirty = false;
                self.linear_cooldown = ((self.sr * 0.05) as usize).max(1);
            } else if self.linear_cooldown > 0 {
                self.linear_cooldown -= 1;
            }
            return self.fir.process(l, r);
        }
        let mut out = (l, r);
        if self.spec.active {
            // The spectral gain is applied to the EQ's input, per FFT bin; the bands' filters
            // then shape the result, so the static curve and the moving spectral part add up.
            let Self { spectral, spec, .. } = self;
            out = spectral.process(out.0, out.1, spec);
        }
        let mono = 0.5 * (out.0 + out.1);
        for band in &mut self.bands {
            out = band.tick(mono, out.0, out.1);
        }
        out
    }

    pub(crate) fn reset(&mut self) {
        for band in &mut self.bands {
            for f in band.filters.iter_mut().flatten() {
                *f = f.cleared();
            }
            band.det = band.det.cleared();
            band.env = 0.0;
            band.avg_db = AUTO_THRESHOLD_FLOOR_DB;
            band.gain_db = band.static_gain;
        }
        self.spectral.reset();
        self.spec.reset();
        self.fir.reset();
    }

    /// The delay this EQ adds now, in samples: the shared STFT's frame minus one sample while
    /// a spectral band is active, nothing otherwise.
    pub(crate) fn latency_samples(&self) -> usize {
        if self.linear_on {
            linear::LATENCY
        } else if self.spec.active {
            self.spectral.latency()
        } else {
            0
        }
    }

    /// The per-bin spectral gain for the display (all zeros, inactive, while no spectral band
    /// runs).
    pub(crate) fn spectral_trace(&self) -> SpectralTrace<'_> {
        self.spec.trace()
    }

    /// The band's gain reduction (dB, 0 or more) reported for the Dynamic Range meter: the
    /// largest reduction any dynamic band is applying now.
    pub(crate) fn dynamic_reduction_db(&self) -> f32 {
        self.bands
            .iter()
            .filter(|b| b.on && b.dyn_active)
            .map(|b| (b.static_gain - b.gain_db).max(0.0))
            .fold(0.0, f32::max)
    }

    /// Each band's dynamic gain change now (dB; negative while compressing, positive while
    /// expanding, 0 for a static or off band), for the display's moving range.
    pub(crate) fn band_dynamics(&self) -> [f32; BANDS] {
        std::array::from_fn(|i| {
            let b = &self.bands[i];
            if b.on && b.dyn_active {
                b.gain_db - b.static_gain
            } else {
                0.0
            }
        })
    }
}

/// The gain in dB of the EQ at each of `freqs` (the static response: the dynamic bands' gain
/// at rest), for drawing its curve.
pub fn response_db(params: &[f32; MAX_FX_PARAMS], freqs: &[f32], sr: f32) -> Vec<f32> {
    // A damaged parameter list must not break the drawing.
    let params = clamp(params);
    let mut filters: Vec<Biquad> = Vec::new();
    for band in 0..BANDS {
        let base = band * FIELDS;
        if params[base + field::ON] < 0.5 {
            continue;
        }
        let p = design(
            kind_of(params[base + field::TYPE]),
            params[base + field::FREQ],
            params[base + field::Q],
            params[base + field::SLOPE],
            sr,
        );
        for s in p.secs.iter().take(p.sections) {
            filters.push(s.biquad(&p, params[base + field::GAIN]));
        }
    }
    freqs
        .iter()
        .map(|f| filters.iter().map(|b| b.response_db(*f, sr)).sum())
        .collect()
}

/// The EQ's parameters put into their ranges (the same as the effect's own clamping).
fn clamp(values: &[f32; MAX_FX_PARAMS]) -> [f32; MAX_FX_PARAMS] {
    let mut v = [0.0; MAX_FX_PARAMS];
    for ((slot, info), x) in v.iter_mut().zip(INFO.iter()).zip(values) {
        *slot = if x.is_finite() {
            x.clamp(info.min, info.max)
        } else {
            info.default
        };
    }
    v
}

/// The old parameter layout of one of the two EQ effects, for loading projects and presets
/// written before the twelve-band engine.
pub mod legacy {
    use super::*;

    /// Which of the two old EQs a saved parameter list belongs to.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Layout {
        Channel,
        Multi,
    }

    const fn p(
        name: &'static str,
        min: f32,
        max: f32,
        default: f32,
        unit: &'static str,
    ) -> ParamInfo {
        ParamInfo {
            name,
            min,
            max,
            default,
            unit,
            log: false,
        }
    }

    const fn pl(
        name: &'static str,
        min: f32,
        max: f32,
        default: f32,
        unit: &'static str,
    ) -> ParamInfo {
        ParamInfo {
            name,
            min,
            max,
            default,
            unit,
            log: true,
        }
    }

    /// The old Channel EQ: Low, Mid, Mid Freq, Mid Q, High.
    const CHANNEL: [ParamInfo; 5] = [
        p("Low", -18.0, 18.0, 0.0, "dB"),
        p("Mid", -18.0, 18.0, 0.0, "dB"),
        pl("Mid Freq", 100.0, 8_000.0, 1_000.0, "Hz"),
        pl("Mid Q", 0.3, 8.0, 1.0, ""),
        p("High", -18.0, 18.0, 0.0, "dB"),
    ];

    /// The old Multi-Band EQ: a low shelf, four bells and a high shelf.
    const MULTI: [ParamInfo; 16] = [
        pl("Low Freq", 30.0, 400.0, 80.0, "Hz"),
        p("Low Gain", -18.0, 18.0, 0.0, "dB"),
        pl("Band 2 Freq", 60.0, 1_200.0, 250.0, "Hz"),
        p("Band 2 Gain", -18.0, 18.0, 0.0, "dB"),
        pl("Band 2 Q", 0.3, 8.0, 1.0, ""),
        pl("Band 3 Freq", 200.0, 4_000.0, 800.0, "Hz"),
        p("Band 3 Gain", -18.0, 18.0, 0.0, "dB"),
        pl("Band 3 Q", 0.3, 8.0, 1.0, ""),
        pl("Band 4 Freq", 500.0, 8_000.0, 2_500.0, "Hz"),
        p("Band 4 Gain", -18.0, 18.0, 0.0, "dB"),
        pl("Band 4 Q", 0.3, 8.0, 1.0, ""),
        pl("Band 5 Freq", 1_000.0, 16_000.0, 6_000.0, "Hz"),
        p("Band 5 Gain", -18.0, 18.0, 0.0, "dB"),
        pl("Band 5 Q", 0.3, 8.0, 1.0, ""),
        pl("High Freq", 2_000.0, 18_000.0, 10_000.0, "Hz"),
        p("High Gain", -18.0, 18.0, 0.0, "dB"),
    ];

    /// The normalised corner (Q) the old fixed shelves used.
    const SHELF_Q: f32 = 0.7;

    impl Layout {
        /// The layout a kind uses, if it is one of the EQs.
        pub fn of(kind: FxKind) -> Option<Layout> {
            match kind {
                FxKind::ChannelEq => Some(Layout::Channel),
                FxKind::MultiEq => Some(Layout::Multi),
                _ => None,
            }
        }

        /// The number of parameters the old layout had.
        pub fn param_count(self) -> usize {
            match self {
                Layout::Channel => CHANNEL.len(),
                Layout::Multi => MULTI.len(),
            }
        }

        fn info(self) -> &'static [ParamInfo] {
            match self {
                Layout::Channel => &CHANNEL,
                Layout::Multi => &MULTI,
            }
        }
    }

    /// Whether `saved_len` parameter values were written by the old layout (the new layout
    /// always saves all [`PARAMS`]).
    pub fn is_legacy(_layout: Layout, saved_len: usize) -> bool {
        // The old 3-band and 6-band layouts, not the twelve-band one and not its appended
        // spectral parameters: a project from before spectral dynamics has `BAND_PARAMS` values
        // and is read literally (the appended parameters keep their defaults).
        saved_len > 0 && saved_len < BAND_PARAMS
    }

    /// The new flat parameter index and old [`ParamInfo`] an old parameter maps onto.
    fn band_field(layout: Layout, old: usize) -> Option<(usize, usize)> {
        match layout {
            Layout::Channel => match old {
                0 => Some((0, field::GAIN)), // Low shelf gain
                1 => Some((1, field::GAIN)), // bell gain
                2 => Some((1, field::FREQ)), // bell frequency
                3 => Some((1, field::Q)),    // bell Q
                4 => Some((2, field::GAIN)), // high shelf gain
                _ => None,
            },
            Layout::Multi => match old {
                0 => Some((0, field::FREQ)), // low shelf frequency
                1 => Some((0, field::GAIN)),
                2 => Some((1, field::FREQ)),
                3 => Some((1, field::GAIN)),
                4 => Some((1, field::Q)),
                5 => Some((2, field::FREQ)),
                6 => Some((2, field::GAIN)),
                7 => Some((2, field::Q)),
                8 => Some((3, field::FREQ)),
                9 => Some((3, field::GAIN)),
                10 => Some((3, field::Q)),
                11 => Some((4, field::FREQ)),
                12 => Some((4, field::GAIN)),
                13 => Some((4, field::Q)),
                14 => Some((5, field::FREQ)),
                15 => Some((5, field::GAIN)),
                _ => None,
            },
        }
    }

    /// The new flat index of an old parameter.
    pub fn param_index(layout: Layout, old: usize) -> Option<usize> {
        band_field(layout, old).map(|(band, field)| index(band, field))
    }

    /// An old parameter's [`ParamInfo`] (its range, needed to convert automation values).
    pub fn param_info(layout: Layout, old: usize) -> Option<ParamInfo> {
        band_field(layout, old)?;
        layout.info().get(old).copied()
    }

    /// Maps the old natural value of a parameter onto its new normalised value.
    pub fn migrate_normalized(layout: Layout, old: usize, norm: f32) -> Option<(usize, f32)> {
        let (band, field) = band_field(layout, old)?;
        let new = index(band, field);
        let old_info = param_info(layout, old)?;
        let new_info = INFO.get(new)?;
        Some((new, new_info.to_norm(old_info.from_norm(norm))))
    }

    /// The new parameter list for a saved old parameter list.
    pub fn migrate(layout: Layout, values: &[f32]) -> [f32; MAX_FX_PARAMS] {
        let mut p = defaults();
        if !is_legacy(layout, values.len()) {
            for (slot, v) in p.iter_mut().zip(values) {
                *slot = *v;
            }
            return clamp(&p);
        }
        let v = |i: usize| values.get(i).copied().unwrap_or(0.0);
        // Bands the old effect did not have are off.
        for band in 0..BANDS {
            p[index(band, field::ON)] = 0.0;
        }
        match layout {
            Layout::Channel => {
                p[index(0, field::ON)] = 1.0;
                p[index(0, field::TYPE)] = 1.0; // low shelf
                p[index(0, field::FREQ)] = 120.0; // the old fixed corner
                p[index(0, field::Q)] = SHELF_Q;
                p[index(0, field::GAIN)] = v(0);
                p[index(1, field::ON)] = 1.0;
                p[index(1, field::TYPE)] = 0.0; // bell
                p[index(1, field::FREQ)] = v(2);
                p[index(1, field::GAIN)] = v(1);
                p[index(1, field::Q)] = v(3);
                p[index(2, field::ON)] = 1.0;
                p[index(2, field::TYPE)] = 2.0; // high shelf
                p[index(2, field::FREQ)] = 8_000.0; // the old fixed corner
                p[index(2, field::Q)] = SHELF_Q;
                p[index(2, field::GAIN)] = v(4);
            }
            Layout::Multi => {
                let bells = [(1, 2, 3, 4), (2, 5, 6, 7), (3, 8, 9, 10), (4, 11, 12, 13)];
                p[index(0, field::ON)] = 1.0;
                p[index(0, field::TYPE)] = 1.0; // low shelf
                p[index(0, field::FREQ)] = v(0);
                p[index(0, field::Q)] = SHELF_Q;
                p[index(0, field::GAIN)] = v(1);
                for (band, f, g, q) in bells {
                    p[index(band, field::ON)] = 1.0;
                    p[index(band, field::TYPE)] = 0.0; // bell
                    p[index(band, field::FREQ)] = v(f);
                    p[index(band, field::GAIN)] = v(g);
                    p[index(band, field::Q)] = v(q);
                }
                p[index(5, field::ON)] = 1.0;
                p[index(5, field::TYPE)] = 2.0; // high shelf
                p[index(5, field::FREQ)] = v(14);
                p[index(5, field::Q)] = SHELF_Q;
                p[index(5, field::GAIN)] = v(15);
            }
        }
        clamp(&p)
    }

    /// The highest fixed threshold an old project's band is given: an old 0 dBFS threshold
    /// was a real level, and 0 now means Auto.
    pub const OLD_TOP_THRESHOLD: f32 = -0.01;

    /// Rewrites the dynamics of an EQ parameter list saved before the Pro-Q dynamics (project
    /// format 2 and older, and presets from then), so it sounds the same:
    ///
    /// - An old positive range compressed the band while it was above the threshold: that is
    ///   the new negative range, with exactly the same curve.
    /// - An old negative range lifted the band while it was *below* the threshold. That is the
    ///   same as a band lifted by the range at rest that is compressed back by the range above a
    ///   threshold lower by the range: the static gain goes up by the range, the threshold down
    ///   by it, and the range becomes negative. The two only differ inside the 6 dB knees
    ///   (at most 0.75 dB, where the old soft knee and hard corner swap ends).
    /// - A dynamic band's old threshold of 0 dBFS (now the Auto setting) becomes
    ///   [`OLD_TOP_THRESHOLD`].
    pub fn migrate_dynamics(p: &mut [f32; MAX_FX_PARAMS]) {
        for band in 0..BANDS {
            let ri = index(band, field::DYN_RANGE);
            let ti = index(band, field::DYN_THRESHOLD);
            let gi = index(band, field::GAIN);
            let r = p[ri];
            // A static band's threshold made no sound, so it is left alone (an old 0 dBFS one
            // turns into Auto the day the band is made dynamic, like a new band's).
            if !r.is_finite() || r == 0.0 {
                continue;
            }
            if p[ti].is_finite() && is_auto_threshold(p[ti]) {
                p[ti] = OLD_TOP_THRESHOLD;
            }
            if r > 0.0 {
                p[ri] = -r;
            } else if uses_gain(kind_of(p[index(band, field::TYPE)])) {
                let lift = -r;
                let gain = &INFO[gi];
                let thr = &INFO[ti];
                p[gi] = (p[gi] + lift).clamp(gain.min, gain.max);
                p[ti] = (p[ti] - lift).clamp(thr.min, OLD_TOP_THRESHOLD);
            }
        }
    }

    /// For an automation lane written before the Pro-Q dynamics: the new normalised value of
    /// an old Dyn Range or Dyn Thresh point (see [`migrate_dynamics`]); `None` for every other
    /// parameter, which keeps its value.
    pub fn migrate_dynamics_norm(param: usize, norm: f32) -> Option<f32> {
        let info = INFO.get(param)?;
        match param % FIELDS {
            field::DYN_RANGE => Some(info.to_norm(-info.from_norm(norm).abs())),
            field::DYN_THRESHOLD => {
                let v = info.from_norm(norm);
                Some(info.to_norm(if is_auto_threshold(v) {
                    OLD_TOP_THRESHOLD
                } else {
                    v
                }))
            }
            _ => None,
        }
    }

    /// The band gain range before format 4: ±18 dB.
    pub const OLD_GAIN_MIN_DB: f32 = -18.0;
    pub const OLD_GAIN_MAX_DB: f32 = 18.0;

    /// For an automation lane written before the gain range became ±30 dB (project format 3
    /// and older): the new normalised value that drives the same band gain. The lane stored a
    /// position along the old ±18 dB range, so it is converted to its old dB value first and
    /// then to the new range; `None` for every parameter that is not a band gain, which keeps
    /// its value.
    pub fn migrate_gain_norm(param: usize, norm: f32) -> Option<f32> {
        let info = INFO.get(param)?;
        if param % FIELDS != field::GAIN {
            return None;
        }
        let old_db = OLD_GAIN_MIN_DB + norm.clamp(0.0, 1.0) * (OLD_GAIN_MAX_DB - OLD_GAIN_MIN_DB);
        Some(info.to_norm(old_db))
    }
}

/// The **Graphic 560**'s DSP, ported from Traven's NullLab Graphic EQ
/// (`audio/plugins/graphic_eq/GraphicEQDSP.h`, `PluginProcessor.cpp`).
///
/// Logic's Graphic EQ / the Graphic 560's faceplate keeps its ten fixed ISO-octave bands and
/// the appended Input/Output trims; this module is the sound behind them. It is deliberately a
/// near-straight port of his engine, with two interface adaptations forced by this crate:
///
/// - **Per-sample, not per-block.** [`crate::fx::Fx`] processes one stereo sample at a time, so
///   the reference's 8-sample chunk is reproduced with an internal sample counter: every eighth
///   sample the 25 ms dB smoothers advance by eight and a band's coefficients are rebuilt only
///   when its smoothed gain actually moved. The biquad state carries across the update, which is
///   what keeps a fader move click-free.
/// - **The output trim is not here.** Q27 appended Input and Output after the ten bands, and
///   [`crate::fx::Fx::process`] applies them around the unit for every effect. Applying his
///   output gain here as well would double it. The ten band gains and the IN switch are all this
///   module reads.
///
/// The audio path itself is the reference's: RBJ peaking sections at Q = 1.4 and ±12 dB, all
/// coefficients and filter state in `f64`, centre frequencies clamped to 0.45 × sample rate, a
/// 1e-4 dB zero snap so a 0 dB parameter is exactly unity, and no oversampling. Latency is 0 and
/// nothing in [`GraphicEq::process`] allocates, locks or calls out.
///
/// What is *not* ported: his block-level all-flat fade (a 20 ms crossfade to a dry copy of the
/// block, after which the buffer is left untouched). This crate has no block buffer in an
/// effect's `process`, and the engine's own slot bypass already gives bit-exact pass-through. At
/// exactly 0 dB the `f64` cascade is mathematically the identity with zero initial state, and
/// [`tests::graphic_eq_is_bit_identical_at_flat_settings`] pins that; a flattening move still
/// rings the low bands down naturally instead of crossfading.
pub(crate) mod graphic {
    use crate::analog::idx::graphic as idx;
    use crate::fx::{Biquad, Shape, MAX_FX_PARAMS};
    use std::f64::consts::TAU;

    /// The ten ISO-octave centre frequencies, low to high (his `bandFrequencies`).
    pub(crate) const BANDS: usize = 10;
    pub(crate) const HZ: [f64; BANDS] = [
        31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
    ];
    /// One fixed Q for every band (his `bandQ`).
    pub(crate) const Q: f64 = 1.4;
    const MIN_DB: f64 = -12.0;
    const MAX_DB: f64 = 12.0;
    /// His block is cut into this many samples between smoother advances.
    const CHUNK: usize = 8;
    const SMOOTH_MS: f64 = 25.0;
    /// A parameter this close to 0 dB is treated as exact unity (his `zeroSnapDb`).
    const ZERO_SNAP_DB: f64 = 1.0e-4;

    fn ramp_samples(sr: f64) -> i32 {
        ((sr * SMOOTH_MS / 1000.0).round() as i32).max(1)
    }

    fn clamp_db(value: f32) -> f64 {
        let db = f64::from(value).clamp(MIN_DB, MAX_DB);
        if db.abs() < ZERO_SNAP_DB {
            0.0
        } else {
            db
        }
    }

    /// One second-order peaking section in transposed direct form II, `f64` as in his engine.
    #[derive(Clone, Copy, Debug)]
    struct Biquad64 {
        b0: f64,
        b1: f64,
        b2: f64,
        a1: f64,
        a2: f64,
        z1: f64,
        z2: f64,
    }

    impl Biquad64 {
        fn unity() -> Self {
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

        fn reset(&mut self) {
            self.z1 = 0.0;
            self.z2 = 0.0;
        }

        /// RBJ audio-EQ-cookbook peaking filter, normalised by a0. The state is *not* cleared:
        /// a moving gain keeps the filter's memory, as his `setPeaking` does.
        fn set_peaking(&mut self, sr: f64, centre_hz: f64, q: f64, gain_db: f64) {
            if !(sr > 0.0) || !(q > 0.0) {
                return;
            }
            // Stay clear of Nyquist: at 32 kHz the 16 kHz band lands here; at normal rates the
            // clamp is inactive.
            let f0 = centre_hz.clamp(1.0, 0.45 * sr);
            let w0 = TAU * f0 / sr;
            let (sin, cos) = (w0.sin(), w0.cos());
            let alpha = sin / (2.0 * q);
            let a = 10f64.powf(gain_db / 40.0);
            let a0 = 1.0 + alpha / a;
            self.b0 = (1.0 + alpha * a) / a0;
            self.b1 = (-2.0 * cos) / a0;
            self.b2 = (1.0 - alpha * a) / a0;
            self.a1 = (-2.0 * cos) / a0;
            self.a2 = (1.0 - alpha / a) / a0;
        }

        #[inline]
        fn tick(&mut self, x: f64) -> f64 {
            let y = self.b0 * x + self.z1;
            self.z1 = self.b1 * x - self.a1 * y + self.z2;
            self.z2 = self.b2 * x - self.a2 * y;
            y
        }
    }

    /// A linear-ramp dB smoother, exact at the ends of the ramp (his `DbSmoother`).
    #[derive(Clone, Copy, Debug)]
    struct Smoother {
        current: f64,
        target: f64,
        step: f64,
        remaining: i32,
        ramp: i32,
    }

    impl Smoother {
        fn new(ramp: i32) -> Self {
            Self {
                current: 0.0,
                target: 0.0,
                step: 0.0,
                remaining: 0,
                ramp: ramp.max(1),
            }
        }

        fn set_ramp(&mut self, ramp: i32) {
            self.ramp = ramp.max(1);
        }

        /// Jump to `db` with no ramp: what `prepare` does for a restored session.
        fn snap_to(&mut self, db: f64) {
            self.current = db;
            self.target = db;
            self.step = 0.0;
            self.remaining = 0;
        }

        fn set_target(&mut self, db: f64) {
            if db == self.target {
                return;
            }
            self.target = db;
            if db == self.current {
                self.step = 0.0;
                self.remaining = 0;
            } else {
                let ramp = self.ramp.max(1);
                self.step = (db - self.current) / f64::from(ramp);
                self.remaining = ramp;
            }
        }

        fn advance(&mut self, n: i32) {
            if self.remaining <= 0 {
                return;
            }
            if n >= self.remaining {
                self.current = self.target;
                self.step = 0.0;
                self.remaining = 0;
            } else {
                self.current += self.step * f64::from(n);
                self.remaining -= n;
            }
        }

        fn current(&self) -> f64 {
            self.current
        }
    }

    /// The ten-band graphic equaliser's audio state.
    #[derive(Clone, Debug)]
    pub(crate) struct GraphicEq {
        sr: f64,
        bands: [Smoother; BANDS],
        filters: [[Biquad64; BANDS]; 2],
        last_gain: [f64; BANDS],
        chunk: usize,
        on: bool,
        /// Q26: the Linear Phase FIR, designed from these ten bands.
        fir: crate::eq::linear::Fir,
        linear_on: bool,
        linear_dirty: bool,
        linear_cooldown: usize,
        linear_params: [f32; MAX_FX_PARAMS],
    }

    impl GraphicEq {
        /// A new graphic EQ for `pr` at `sr`, snapped to the saved settings so a restored
        /// session does not sweep from flat on its first block.
        pub(crate) fn new(sr: f32, pr: &[f32; MAX_FX_PARAMS]) -> Self {
            let sr = if sr.is_finite() && sr > 0.0 {
                f64::from(sr)
            } else {
                48_000.0
            };
            let ramp = ramp_samples(sr);
            let mut bands = [Smoother::new(ramp); BANDS];
            for (smoother, value) in bands.iter_mut().zip(pr.iter()) {
                smoother.snap_to(clamp_db(*value));
            }
            let mut eq = Self {
                sr,
                bands,
                filters: [[Biquad64::unity(); BANDS]; 2],
                last_gain: [f64::NAN; BANDS],
                chunk: 0,
                on: pr[idx::IN] >= 0.5,
                fir: crate::eq::linear::Fir::new(),
                linear_on: pr[crate::eq::GRAPHIC_LINEAR_PHASE] >= 0.5,
                linear_dirty: true,
                linear_cooldown: 0,
                linear_params: *pr,
            };
            eq.update_coefficients();
            eq
        }

        /// New parameters: the band gains ramp, the IN switch follows at once.
        pub(crate) fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS], sr: f32) {
            let sr = if sr.is_finite() && sr > 0.0 {
                f64::from(sr)
            } else {
                self.sr
            };
            if (sr - self.sr).abs() > 0.001 {
                // A sample-rate change re-prepares the engine: snap to the current targets.
                self.sr = sr;
                let ramp = ramp_samples(sr);
                for (smoother, value) in self.bands.iter_mut().zip(pr.iter()) {
                    smoother.set_ramp(ramp);
                    smoother.snap_to(clamp_db(*value));
                }
                self.last_gain = [f64::NAN; BANDS];
            } else {
                for (smoother, value) in self.bands.iter_mut().zip(pr.iter()) {
                    smoother.set_target(clamp_db(*value));
                }
            }
            self.on = pr[idx::IN] >= 0.5;
            self.linear_params = *pr;
            self.linear_on = pr[crate::eq::GRAPHIC_LINEAR_PHASE] >= 0.5;
            self.linear_dirty = self.linear_on;
        }

        /// The delay this unit adds: the linear-phase FIR's half while its switch and the IN
        /// switch are on, else none.
        pub(crate) fn latency_samples(&self) -> usize {
            if self.linear_on && self.on {
                crate::eq::linear::LATENCY
            } else {
                0
            }
        }

        /// One stereo sample. Allocation free, lock free, no syscall.
        #[inline]
        pub(crate) fn process(&mut self, _pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
            if self.linear_on {
                if self.linear_dirty && self.linear_cooldown == 0 {
                    let mut biquads = [Biquad::unity(); BANDS];
                    if self.on {
                        for band in 0..BANDS {
                            biquads[band] = Biquad::make(
                                Shape::Peak,
                                HZ[band] as f32,
                                Q as f32,
                                self.linear_params[band],
                                self.sr as f32,
                            );
                        }
                    }
                    self.fir.design(&biquads, self.sr as f32);
                    self.linear_dirty = false;
                    self.linear_cooldown = ((self.sr * 0.05) as usize).max(1);
                } else if self.linear_cooldown > 0 {
                    self.linear_cooldown -= 1;
                }
                if !self.on {
                    return (l, r);
                }
                return self.fir.process(l, r);
            }
            if !self.on {
                return (l, r);
            }
            if self.chunk == 0 {
                for smoother in &mut self.bands {
                    smoother.advance(CHUNK as i32);
                }
                self.update_coefficients();
            }
            let mut out = [f64::from(l), f64::from(r)];
            for (sample, filters) in out.iter_mut().zip(self.filters.iter_mut()) {
                for filter in filters.iter_mut() {
                    *sample = filter.tick(*sample);
                }
            }
            self.chunk += 1;
            if self.chunk == CHUNK {
                self.chunk = 0;
            }
            (out[0] as f32, out[1] as f32)
        }

        /// Clears the filter memory; the smoothers keep their place.
        pub(crate) fn reset(&mut self) {
            for channel in &mut self.filters {
                for filter in channel {
                    filter.reset();
                }
            }
            self.fir.reset();
            self.chunk = 0;
        }

        fn update_coefficients(&mut self) {
            for band in 0..BANDS {
                let gain = self.bands[band].current();
                // Bit-exact comparison: his engine only rebuilds when the smoothed gain moved,
                // and this is what bounds the coefficient step to a fraction of a dB.
                if gain == self.last_gain[band] {
                    continue;
                }
                self.last_gain[band] = gain;
                for channel in &mut self.filters {
                    channel[band].set_peaking(self.sr, HZ[band], Q, gain);
                }
            }
        }
    }

    /// The current static response as the crate's `f32` biquads, for the curve drawing and the
    /// response tests. The audio path itself runs in `f64`; the coefficient difference is far
    /// below the 0.01 dB a display can show.
    pub(crate) fn filters_f32(pr: &[f32; MAX_FX_PARAMS], sr: f32) -> [Biquad; BANDS] {
        let pr = crate::fx::FxKind::GraphicEq.clamp_params(*pr);
        if pr[idx::IN] < 0.5 {
            // IN off: the response is flat. The analog module's existing f32 builder already
            // returns ten unity sections for this case, so reuse it instead of duplicating.
            return crate::analog::graphic_filters(&pr, sr);
        }
        let sr = if sr.is_finite() && sr > 0.0 {
            sr
        } else {
            48_000.0
        };
        std::array::from_fn(|band| {
            Biquad::make(Shape::Peak, HZ[band] as f32, Q as f32, pr[band], sr)
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::fx::{Fx, FxKind};

        const SR: f32 = 48_000.0;

        fn gain_db(kind: FxKind, set: &[(usize, f32)], hz: f64) -> f64 {
            let mut params = kind.defaults();
            for (index, value) in set {
                params[*index] = *value;
            }
            let mut fx = Fx::new(kind, params, false, SR);
            let n = (SR as f64 * 1.0) as usize;
            let mut energy_in = 0.0f64;
            let mut energy_out = 0.0f64;
            for i in 0..n {
                let x = 0.05 * (std::f64::consts::TAU * hz * i as f64 / f64::from(SR)).sin();
                let (l, _r) = fx.process(x as f32, 0.0);
                if i > n / 2 {
                    energy_in += x * x;
                    energy_out += f64::from(l) * f64::from(l);
                }
            }
            10.0 * (energy_out / energy_in.max(1e-30)).log10()
        }

        /// Every band, at ±12 dB, is exactly that gain at its own centre (his engine and this
        /// port are the same RBJ peaking section).
        #[test]
        fn graphic_eq_ten_bands_hit_their_centres_at_plus_and_minus_12_db() {
            for band in 0..BANDS {
                for db in [12.0f32, -12.0] {
                    let measured = gain_db(FxKind::GraphicEq, &[(band, db)], HZ[band]);
                    assert!(
                        (measured - f64::from(db)).abs() < 0.02,
                        "band {band} at {} Hz, {db:+.0} dB: measured {measured:+.3}",
                        HZ[band]
                    );
                }
            }
        }

        /// The -3 dB bandwidth of a +12 dB 1 kHz boost is the Q = 1.4 shape, and it matches the
        /// installed plug-in's measured 876.7 Hz (audio/stock/analog-ref/graphic_eq).
        #[test]
        fn graphic_eq_boost_bandwidth_matches_the_reference() {
            let at = |hz: f64| gain_db(FxKind::GraphicEq, &[(5, 12.0)], hz);
            // Bisect each side of the peak for the +9 dB crossing (peak - 3 dB).
            let mut lo_hi = 1000.0;
            let mut lo_lo = 300.0;
            for _ in 0..40 {
                let mid = 0.5 * (lo_lo + lo_hi);
                if at(mid) > 9.0 {
                    lo_hi = mid;
                } else {
                    lo_lo = mid;
                }
            }
            let mut hi_lo = 1000.0;
            let mut hi_hi = 3000.0;
            for _ in 0..40 {
                let mid = 0.5 * (hi_lo + hi_hi);
                if at(mid) > 9.0 {
                    hi_lo = mid;
                } else {
                    hi_hi = mid;
                }
            }
            let bandwidth = hi_lo - lo_lo;
            // The installed plug-in measures 380.9 Hz on the same 20 Hz-20 kHz probe
            // (audio/stock/analog-ref/graphic_eq/band6_1000hz_up); the two must agree to a
            // few Hz, which is the Q shape matching, not just the centre gain.
            assert!(
                (bandwidth - 380.9).abs() < 4.0,
                "-3 dB bandwidth {bandwidth:.1} Hz, reference 380.9 Hz"
            );
        }

        /// At exactly 0 dB the f64 cascade is the identity, so a flat unit is bit-transparent
        /// even though the reference's block-level dry fade is not ported.
        #[test]
        fn graphic_eq_is_bit_identical_at_flat_settings() {
            let mut fx = Fx::new(FxKind::GraphicEq, FxKind::GraphicEq.defaults(), false, SR);
            for i in 0..10_000 {
                // A non-zero sample: -0.0 would come out as +0.0 through the identity
                // (`-0.0 + 0.0`), which is numerically equal but not the same bit pattern.
                let x = ((i as f32) * 0.37 + 0.1).sin() * 0.4;
                let (l, r) = fx.process(x, -x);
                assert_eq!(l.to_bits(), x.to_bits(), "sample {i}");
                assert_eq!(r.to_bits(), (-x).to_bits(), "sample {i}");
            }
        }

        /// Latency 0, as his manifest reports, and as a linear EQ must be.
        #[test]
        fn graphic_eq_reports_zero_latency() {
            let fx = Fx::new(FxKind::GraphicEq, FxKind::GraphicEq.defaults(), false, SR);
            assert_eq!(fx.latency_samples(), 0);
            assert_eq!(FxKind::GraphicEq.latency_samples(SR), 0);
        }

        /// The port keeps the frozen Q27/Q34 parameter map: ten bands, IN, then Input, Output.
        #[test]
        fn graphic_eq_parameter_indices_are_frozen() {
            assert_eq!(idx::BANDS, 10);
            assert_eq!(idx::IN, 10);
            assert_eq!(idx::INPUT, 11);
            assert_eq!(idx::OUTPUT, 12);
            assert_eq!(idx::COUNT, 13);
            // Q26 appends the Linear Phase switch after the trims; nothing moves.
            assert_eq!(crate::eq::GRAPHIC_LINEAR_PHASE, 13);
            assert_eq!(FxKind::GraphicEq.params().len(), 14);
            assert_eq!(FxKind::GraphicEq.params()[13].name, "Linear Phase");
            assert_eq!(FxKind::GraphicEq.params()[13].default, 0.0);
        }

        /// The Graphic EQ's own linear-phase switch: latency, and a +12 dB 1 kHz band whose
        /// magnitude the FIR keeps within the contract.
        #[test]
        fn graphic_linear_phase_switch_reports_latency_and_keeps_the_curve() {
            let mut p = FxKind::GraphicEq.defaults();
            p[5] = 12.0;
            assert_eq!(FxKind::GraphicEq.latency_samples_with(&p, SR), 0);
            p[crate::eq::GRAPHIC_LINEAR_PHASE] = 1.0;
            assert_eq!(
                FxKind::GraphicEq.latency_samples_with(&p, SR),
                crate::eq::linear::LATENCY
            );
            let fx = Fx::new(FxKind::GraphicEq, p, false, SR);
            assert_eq!(fx.latency_samples(), crate::eq::linear::LATENCY);
            let at = |params: [f32; MAX_FX_PARAMS], hz: f64| {
                let mut fx = Fx::new(FxKind::GraphicEq, params, false, SR);
                let n = (SR as f64 * 0.6) as usize;
                let (mut in_e, mut out_e) = (0.0f64, 0.0f64);
                for i in 0..n {
                    let x = 0.05 * (std::f64::consts::TAU * hz * i as f64 / f64::from(SR)).sin();
                    let (l, _) = fx.process(x as f32, x as f32);
                    if i > n / 2 {
                        in_e += x * x;
                        out_e += f64::from(l) * f64::from(l);
                    }
                }
                10.0 * (out_e / in_e.max(1e-30)).log10()
            };
            for hz in [500.0, 1000.0, 2000.0, 4000.0] {
                let linear = at(p, hz);
                let mut q = p;
                q[crate::eq::GRAPHIC_LINEAR_PHASE] = 0.0;
                let minimum = at(q, hz);
                assert!(
                    (linear - minimum).abs() < 0.5,
                    "{hz} Hz: linear {linear:+.2} dB vs minimum {minimum:+.2} dB"
                );
            }
        }

        /// A 25 ms dB ramp, not a coefficient jump: after a +12 dB change a 1 kHz sine's
        /// envelope climbs smoothly, and the filters are settled by the end of the ramp.
        #[test]
        fn graphic_eq_ramps_a_band_gain_instead_of_stepping_it() {
            let mut params = FxKind::GraphicEq.defaults();
            let mut fx = Fx::new(FxKind::GraphicEq, params, false, SR);
            for i in 0..2_000 {
                let x = 0.1 * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
            // A full +12 dB move: the first sample after it must not jump by 4x.
            params[5] = 12.0;
            fx.set(params, false);
            let x = 0.1 * (std::f32::consts::TAU * 1_000.0 * 0.0 / SR).sin();
            let (l, _r) = fx.process(x, x);
            assert!(l.abs() < 1e-3, "the gain jumped to {l} on the first sample");
            for i in 0..(SR as usize) {
                let x = 0.1 * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
            let settled = gain_db(FxKind::GraphicEq, &[(5, 12.0)], 1_000.0);
            assert!((settled - 12.0).abs() < 0.02);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind};
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn defaults_with(set: &[(usize, f32)]) -> [f32; MAX_FX_PARAMS] {
        let mut p = defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        p
    }

    fn one_band(kind: BandKind, freq: f32, gain: f32, q: f32, slope: f32) -> [f32; MAX_FX_PARAMS] {
        let mut p = defaults();
        for band in 0..BANDS {
            p[index(band, field::ON)] = 0.0;
        }
        p[index(0, field::ON)] = 1.0;
        p[index(0, field::TYPE)] = kind_of_value(kind);
        p[index(0, field::FREQ)] = freq;
        p[index(0, field::GAIN)] = gain;
        p[index(0, field::Q)] = q;
        p[index(0, field::SLOPE)] = slope;
        p
    }

    fn kind_of_value(kind: BandKind) -> f32 {
        // BandKind's variants are in the same order as KIND_NAMES (and the Type parameter).
        kind as usize as f32
    }

    fn curve(params: &[f32; MAX_FX_PARAMS], hz: f32, sr: f32) -> f32 {
        response_db(params, &[hz], sr)[0]
    }

    fn tone_gain_db(params: &[f32; MAX_FX_PARAMS], hz: f32, sr: f32, amp: f32) -> f32 {
        let mut fx = Fx::new(FxKind::ChannelEq, *params, false, sr);
        let n = (0.5 * sr) as usize;
        let (mut e_in, mut e_out) = (0f64, 0f64);
        for i in 0..n {
            let x = amp * (TAU * hz * i as f32 / sr).sin();
            let (y, _) = fx.process(x, x);
            if i > n / 2 {
                e_in += f64::from(x * x);
                e_out += f64::from(y * y);
            }
        }
        (10.0 * (e_out / e_in.max(1e-20)).log10()) as f32
    }

    #[test]
    fn the_layout_is_twelve_bands_of_ten_fields_then_the_spectral_parameters() {
        // The twelve bands keep their indices (120 parameters); spectral dynamics appends the
        // resolution and one mode flag per band after them, then Auto Gain last, so no saved
        // index moves.
        assert_eq!(BAND_PARAMS, 120);
        // Q27 appends the Input and Output trims after Auto Gain; Q26 appends Linear Phase.
        assert_eq!(PARAMS, 137);
        assert_eq!(LINEAR_PHASE, 136);
        assert_eq!(SPECTRAL_RESOLUTION, 120);
        assert_eq!(SPECTRAL_MODE, 121);
        assert_eq!(AUTO_GAIN, 133);
        assert_eq!(info()[AUTO_GAIN].name, "Auto Gain");
        assert_eq!(info()[AUTO_GAIN].default, 0.0, "off by default");
        assert_eq!(INPUT, 134);
        assert_eq!(OUTPUT, 135);
        assert_eq!(info()[INPUT].name, "Input");
        assert_eq!(info()[OUTPUT].name, "Output");
        assert_eq!(info()[OUTPUT].default, 0.0);
        assert_eq!(info()[LINEAR_PHASE].name, "Linear Phase");
        assert_eq!(
            info()[LINEAR_PHASE].default,
            0.0,
            "minimum phase by default"
        );
        assert_eq!(info().len(), PARAMS);
        assert_eq!(
            info()[SPECTRAL_RESOLUTION].default,
            1.0,
            "Medium by default"
        );
        for band in 0..BANDS {
            for f in 0..FIELDS {
                let i = index(band, f);
                assert_eq!(i, band * FIELDS + f);
                let info = info()[i];
                assert!(info.min <= info.default && info.default <= info.max);
                assert!(!info.name.is_empty());
            }
            assert_eq!(info()[SPECTRAL_MODE + band].default, 0.0);
            assert!(!info()[SPECTRAL_MODE + band].name.is_empty());
        }
        // A new EQ is flat and every band is on.
        let p = defaults();
        assert_eq!(p[index(0, field::DYN_RELEASE)], 150.0);
        for band in 0..BANDS {
            assert_eq!(p[index(band, field::ON)], 1.0);
            assert_eq!(p[index(band, field::GAIN)], 0.0);
        }
        for hz in [20.0, 100.0, 1_000.0, 10_000.0, 20_000.0] {
            assert!(curve(&p, hz, SR).abs() < 1e-3, "{hz} Hz is not flat");
        }
        assert_eq!(kind_of(0.0), BandKind::Bell);
        assert_eq!(kind_name(2.0), "High Shelf");
        assert_eq!(slope_of(11.0), 12.0);
        assert_eq!(slope_of(47.0), 48.0);
        assert_eq!(default_freq(0), 30.0);
        assert_eq!(default_freq(20), 12_000.0);
    }

    /// The magnitude each shape should have, from the analog prototype it is designed from.
    /// Returned as (frequency, expected dB) pairs; `None` skips the test at that frequency.
    fn analytic(kind: BandKind, fc: f32, gain: f32) -> Vec<(f32, f32)> {
        let far_low = 20.0;
        let far_high = 20_000.0;
        match kind {
            BandKind::Bell => vec![(far_low, 0.0), (fc, gain), (far_high, 0.0)],
            BandKind::LowShelf => vec![(far_low, gain), (fc, gain / 2.0), (far_high, 0.0)],
            BandKind::HighShelf => vec![(far_low, 0.0), (fc, gain / 2.0), (far_high, gain)],
            // A cut is 3 dB down at its corner for every Butterworth slope, and passes the
            // far side untouched; the roll-off itself is checked by its own test.
            BandKind::LowCut => vec![(fc, -3.010_3), (far_high, 0.0)],
            BandKind::HighCut => vec![(fc, -3.010_3), (far_low, 0.0)],
            BandKind::Notch => vec![(fc, -120.0), (far_low, 0.0), (far_high, 0.0)],
            BandKind::BandPass => vec![(fc, 0.0)],
            BandKind::Tilt => vec![(far_low, -gain / 2.0), (far_high, gain / 2.0)],
            BandKind::AllPass => vec![(far_low, 0.0), (fc, 0.0), (far_high, 0.0)],
        }
    }

    #[test]
    fn every_shape_matches_its_analytic_response_at_every_rate() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for kind in [
                BandKind::Bell,
                BandKind::LowShelf,
                BandKind::HighShelf,
                BandKind::LowCut,
                BandKind::HighCut,
                BandKind::Notch,
                BandKind::BandPass,
                BandKind::Tilt,
                BandKind::AllPass,
            ] {
                for slope in SLOPES {
                    // Cuts and shelves are the ones the slope shapes; the rest ignore it.
                    let gain = if matches!(kind, BandKind::LowCut | BandKind::HighCut) {
                        0.0
                    } else {
                        9.0
                    };
                    let p = one_band(kind, 1_000.0, gain, 1.0, slope);
                    for (hz, expected) in analytic(kind, 1_000.0, gain) {
                        // A notch's and a cut's analytic value at their corner or far away can
                        // be a limit; compare only where the analytic value is finite enough.
                        let got = curve(&p, hz, sr);
                        if expected < -100.0 {
                            assert!(got < -40.0, "{kind:?} {slope} {sr}: {hz} Hz {got}");
                            continue;
                        }
                        assert!(
                            (got - expected).abs() < 0.1,
                            "{kind:?} slope {slope} sr {sr}: at {hz} Hz expected {expected} got {got}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cuts_roll_off_at_the_slope_they_are_set_to() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            let at = |kind: BandKind, slope: f32, hz: f32| {
                curve(&one_band(kind, 1_000.0, 0.0, 0.7, slope), hz, sr)
            };
            // Below a 1 kHz cut the response falls away; measure an octave below the corner
            // (500 Hz) and another octave below that (250 Hz), where the asymptotic rate has
            // settled.
            for (slope, expected) in [(12.0, 12.0), (18.0, 18.0), (24.0, 24.0), (48.0, 48.0)] {
                let measured =
                    at(BandKind::LowCut, slope, 500.0) - at(BandKind::LowCut, slope, 250.0);
                assert!(
                    (measured - expected).abs() < expected * 0.08 + 1.0,
                    "{slope} dB/oct cut rolls off {measured} dB/oct at {sr} Hz"
                );
            }
            // A 24 dB/octave low cut is 48 dB down two octaves below the corner (250 Hz), and
            // another 24 dB down one octave lower again.
            let two = at(BandKind::LowCut, 24.0, 250.0);
            let four = at(BandKind::LowCut, 24.0, 125.0);
            assert!(two < -40.0 && two > -56.0, "{two}");
            assert!((two - four - 24.0).abs() < 2.0, "{two} -> {four}");
            // A high cut is the mirror image.
            let hc = |slope: f32, hz: f32| {
                curve(
                    &one_band(BandKind::HighCut, 1_000.0, 0.0, 0.7, slope),
                    hz,
                    sr,
                )
            };
            // The digital frequency axis warps towards Nyquist, so compare against the
            // slope measured on the warped axis, not the analog one.
            let warped = 24.0 * ((PI * 4_000.0 / sr).tan() / (PI * 2_000.0 / sr).tan()).log2();
            let measured = hc(24.0, 2_000.0) - hc(24.0, 4_000.0);
            assert!((measured - warped).abs() < 1.5, "{measured} vs {warped}");
        }
    }

    #[test]
    fn every_band_shape_is_stable_at_every_rate() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for kind in [
                BandKind::Bell,
                BandKind::LowShelf,
                BandKind::HighShelf,
                BandKind::LowCut,
                BandKind::HighCut,
                BandKind::Notch,
                BandKind::BandPass,
                BandKind::Tilt,
                BandKind::AllPass,
            ] {
                for hz in [20.0, 40.0, 1_000.0, 15_000.0, 20_000.0] {
                    for slope in SLOPES {
                        for gain in [-18.0, 18.0] {
                            let p = one_band(kind, hz, gain, 8.0, slope);
                            let mut fx = Fx::new(FxKind::ChannelEq, p, false, sr);
                            let mut peak = 0f32;
                            for i in 0..(0.25 * sr) as usize {
                                let x = if i % 137 == 0 { 0.8 } else { 0.0 };
                                let (l, _) = fx.process(x, x);
                                assert!(l.is_finite(), "{kind:?} {hz} {slope} {sr}");
                                peak = peak.max(l.abs());
                            }
                            assert!(peak < 200.0, "{kind:?} {hz} {slope} {sr}: {peak}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn bands_switch_off_and_shapes_change_without_a_panic() {
        // A +18 dB bell that is switched off is flat.
        let mut p = one_band(BandKind::Bell, 1_000.0, 18.0, 1.0, 12.0);
        assert!(curve(&p, 1_000.0, SR) > 17.0);
        p[index(0, field::ON)] = 0.0;
        assert!(curve(&p, 1_000.0, SR).abs() < 1e-6);
        // The extreme ends of every parameter stay finite: one hostile band (the rest off),
        // then all twelve bands pushed hard at their own frequencies.
        let mut wild = defaults();
        for band in 1..BANDS {
            wild[index(band, field::ON)] = 0.0;
        }
        for f in 0..FIELDS {
            wild[index(0, f)] = [f32::NAN, f32::INFINITY, -1e30, 1e30, 7.0][f % 5];
        }
        let mut fx = Fx::new(FxKind::ChannelEq, wild, false, SR);
        for i in 0..20_000 {
            let (l, r) = fx.process((i as f32 * 0.01).sin(), -(i as f32 * 0.02).sin());
            assert!(
                l.is_finite() && r.is_finite() && l.abs() < 100.0 && r.abs() < 100.0,
                "not finite or too loud at {i}: {l} {r}"
            );
        }
        let mut loud = defaults();
        for band in 0..BANDS {
            loud[index(band, field::GAIN)] = 12.0;
        }
        let mut fx = Fx::new(FxKind::ChannelEq, loud, false, SR);
        let mut peak = 0f32;
        for i in 0..20_000 {
            let (l, r) = fx.process((i as f32 * 0.01).sin(), -(i as f32 * 0.02).sin());
            assert!(l.is_finite() && r.is_finite());
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak < 1e4, "peak {peak}");
    }

    #[test]
    fn a_dynamic_band_turns_down_by_its_range_and_recovers() {
        // Static gain 0: the bell's gain is entirely the dynamic change.
        let mut p = one_band(BandKind::Bell, 1_000.0, 0.0, 1.0, 12.0);
        p[index(0, field::DYN_RANGE)] = -12.0;
        p[index(0, field::DYN_THRESHOLD)] = -30.0;
        p[index(0, field::DYN_ATTACK)] = 1.0;
        p[index(0, field::DYN_RELEASE)] = 50.0;
        // A loud 1 kHz tone (peak -6 dB) is 24 dB over the threshold, so the reduction is the
        // whole range, 12 dB.
        let loud = tone_gain_db(&p, 1_000.0, SR, 0.5);
        assert!((loud + 12.0).abs() < 0.6, "{loud}");
        // A quiet one (-46 dB) is below the threshold: no reduction.
        let quiet = tone_gain_db(&p, 1_000.0, SR, 0.005);
        assert!(quiet.abs() < 0.3, "{quiet}");
        // It recovers: loud tone, then quiet, and the reduction goes away.
        let mut fx = Fx::new(FxKind::ChannelEq, p, false, SR);
        let n = 24_000usize;
        let mut last = 0f32;
        for i in 0..n * 2 {
            let amp = if i < n { 0.5 } else { 0.005 };
            let x = amp * (TAU * 1_000.0 * i as f32 / SR).sin();
            let (y, _) = fx.process(x, x);
            if i >= n + 12_000 {
                last = last.max(y.abs());
            }
        }
        // Quiet tone at -46 dB and no reduction: under -40 dB.
        assert!(last < 0.01, "does not recover: {last}");
    }

    #[test]
    fn a_positive_range_expands_the_band_on_loud_sound() {
        let mut p = one_band(BandKind::Bell, 1_000.0, 0.0, 1.0, 12.0);
        p[index(0, field::DYN_RANGE)] = 12.0;
        p[index(0, field::DYN_THRESHOLD)] = -30.0;
        p[index(0, field::DYN_ATTACK)] = 1.0;
        p[index(0, field::DYN_RELEASE)] = 50.0;
        // -6 dB is 24 dB over the threshold, so the band goes up by the whole range.
        let loud = tone_gain_db(&p, 1_000.0, SR, 0.5);
        assert!((loud - 12.0).abs() < 0.8, "{loud}");
        // Below the threshold the band stays where its static gain is.
        let quiet = tone_gain_db(&p, 1_000.0, SR, 0.005);
        assert!(quiet.abs() < 0.3, "{quiet}");
    }

    /// The output level (dB) of a 1 kHz tone through `p` over `[from, to)` seconds, with the
    /// tone's amplitude given by `amp(seconds)`.
    fn level_over(p: &[f32; MAX_FX_PARAMS], amp: &dyn Fn(f32) -> f32, from: f32, to: f32) -> f32 {
        let mut fx = Fx::new(FxKind::ChannelEq, *p, false, SR);
        let (mut e_in, mut e_out) = (0f64, 0f64);
        for i in 0..(to * SR) as usize {
            let t = i as f32 / SR;
            let x = amp(t) * (TAU * 1_000.0 * t).sin();
            let (y, _) = fx.process(x, x);
            if t >= from {
                e_in += f64::from(x * x);
                e_out += f64::from(y * y);
            }
        }
        (10.0 * (e_out / e_in.max(1e-20)).log10()) as f32
    }

    #[test]
    fn the_auto_threshold_leaves_steady_sound_and_catches_what_stands_out() {
        // A new band's threshold is Auto.
        assert!(is_auto_threshold(
            defaults()[index(3, field::DYN_THRESHOLD)]
        ));
        let mut p = one_band(BandKind::Bell, 1_000.0, 0.0, 1.0, 12.0);
        p[index(0, field::DYN_RANGE)] = -12.0;
        assert!(is_auto_threshold(p[index(0, field::DYN_THRESHOLD)]));
        // A steady tone, at any level, settles back to (nearly) the static gain: the threshold
        // has followed it.
        for amp in [0.5, 0.05, 0.005] {
            let steady = level_over(&p, &|_| amp, 2.5, 3.0);
            assert!(steady > -1.0, "steady {amp}: {steady} dB");
        }
        // A burst 12 dB over a steady bed is turned down while it lasts.
        let burst = |t: f32| if (2.0..2.15).contains(&t) { 0.4 } else { 0.1 };
        let hit = level_over(&p, &burst, 2.03, 2.15);
        assert!(hit < -6.0, "burst only {hit} dB");
        // And the expansion mirror image lifts it.
        p[index(0, field::DYN_RANGE)] = 12.0;
        let lifted = level_over(&p, &burst, 2.03, 2.15);
        assert!(lifted > 6.0, "burst only {lifted} dB");
        // The first note after silence is not treated as a 100 dB overshoot for long.
        p[index(0, field::DYN_RANGE)] = -12.0;
        let after_silence = level_over(&p, &|t| if t < 1.0 { 0.0 } else { 0.1 }, 3.0, 3.5);
        assert!(after_silence > -1.0, "{after_silence}");
    }

    /// The dynamics curve of the engine before the Pro-Q dynamics: positive range compressed
    /// above the threshold, negative range lifted below it.
    fn old_dynamic_change(level_db: f32, threshold: f32, range: f32) -> f32 {
        let knee = 6.0;
        if range > 0.0 {
            let over = level_db - threshold;
            if over <= -knee * 0.5 {
                0.0
            } else if over >= knee * 0.5 {
                -over.min(range)
            } else {
                let x = over + knee * 0.5;
                -(x * x / (2.0 * knee)).min(range)
            }
        } else if range < 0.0 {
            let under = threshold - level_db;
            if under <= -knee * 0.5 {
                0.0
            } else if under >= knee * 0.5 {
                under.min(-range)
            } else {
                let x = under + knee * 0.5;
                (x * x / (2.0 * knee)).min(-range)
            }
        } else {
            0.0
        }
    }

    #[test]
    fn old_dynamic_bands_migrate_to_the_same_gain() {
        for (gain, range, threshold) in [
            (0.0, 12.0, -30.0),
            (-4.0, 6.0, -20.0),
            (3.0, -9.0, -25.0),
            (0.0, -12.0, -20.0),
        ] {
            let mut old = one_band(BandKind::Bell, 1_000.0, gain, 1.0, 12.0);
            old[index(0, field::DYN_RANGE)] = range;
            old[index(0, field::DYN_THRESHOLD)] = threshold;
            let mut new = old;
            legacy::migrate_dynamics(&mut new);
            let ng = new[index(0, field::GAIN)];
            let nr = new[index(0, field::DYN_RANGE)];
            let nt = new[index(0, field::DYN_THRESHOLD)];
            assert!(nr < 0.0, "every old band is a compressing band now");
            let mut worst = 0f32;
            for step in 0..=1_200 {
                let level = -80.0 + step as f32 * 0.1;
                let before = gain + old_dynamic_change(level, threshold, range);
                let after = ng + dynamic_change(level, nt, nr);
                let d = (before - after).abs();
                worst = worst.max(d);
                // Outside the knees the gains are identical.
                let near = |at: f32| (level - at).abs() < 3.01;
                if !near(threshold) && !near(threshold - range.abs()) {
                    assert!(d < 1e-4, "{gain} {range} {threshold} at {level}: {d}");
                }
            }
            if range > 0.0 {
                assert!(worst < 1e-4, "a compressing band is exact: {worst}");
            } else {
                assert!(worst <= 0.751, "a lift differs only in its knees: {worst}");
            }
        }
        // An old 0 dBFS threshold stays a fixed threshold, not Auto; the automation points
        // move the same way.
        let mut old = defaults();
        old[index(2, field::DYN_THRESHOLD)] = 0.0;
        old[index(2, field::DYN_RANGE)] = 6.0;
        legacy::migrate_dynamics(&mut old);
        assert!(!is_auto_threshold(old[index(2, field::DYN_THRESHOLD)]));
        assert_eq!(old[index(2, field::DYN_RANGE)], -6.0);
        let ri = index(2, field::DYN_RANGE);
        let rinfo = &info()[ri];
        let n = legacy::migrate_dynamics_norm(ri, rinfo.to_norm(6.0)).unwrap();
        assert!((rinfo.from_norm(n) + 6.0).abs() < 1e-4);
        let ti = index(2, field::DYN_THRESHOLD);
        let tinfo = &info()[ti];
        let n = legacy::migrate_dynamics_norm(ti, 1.0).unwrap();
        assert!(!is_auto_threshold(tinfo.from_norm(n)));
        assert_eq!(
            legacy::migrate_dynamics_norm(index(2, field::GAIN), 0.3),
            None
        );
    }

    #[test]
    fn the_gain_range_is_thirty_db_and_old_gain_lanes_keep_their_db() {
        let gi = index(0, field::GAIN);
        let info = &INFO[gi];
        assert_eq!((info.min, info.max), (GAIN_MIN_DB, GAIN_MAX_DB));
        assert_eq!((info.min, info.max), (-30.0, 30.0), "Pro-Q 4's gain range");
        // A band really reaches ±30 dB.
        let up = one_band(BandKind::Bell, 1_000.0, GAIN_MAX_DB, 1.0, 12.0);
        let at = curve(&up, 1_000.0, SR);
        assert!((at - 30.0).abs() < 0.5, "a +30 dB bell is {at}");
        let down = one_band(BandKind::Bell, 1_000.0, GAIN_MIN_DB, 1.0, 12.0);
        let at = curve(&down, 1_000.0, SR);
        assert!((at + 30.0).abs() < 0.5, "a -30 dB bell is {at}");
        // A gain lane stored on the old ±18 dB range drives the same dB now.
        for db in [-18.0, -9.0, -2.5, 0.0, 6.5, 18.0] {
            let old_norm = (db - legacy::OLD_GAIN_MIN_DB)
                / (legacy::OLD_GAIN_MAX_DB - legacy::OLD_GAIN_MIN_DB);
            let new_norm = legacy::migrate_gain_norm(gi, old_norm).unwrap();
            let moved = info.from_norm(new_norm);
            assert!((moved - db).abs() < 1e-4, "{db} became {moved}");
        }
        // The middle of the range stays the middle.
        assert!((legacy::migrate_gain_norm(gi, 0.5).unwrap() - 0.5).abs() < 1e-6);
        // Every other parameter keeps its value.
        assert_eq!(legacy::migrate_gain_norm(index(0, field::FREQ), 0.5), None);
    }

    #[test]
    fn the_band_dynamics_report_the_moving_gain() {
        let mut p = one_band(BandKind::Bell, 1_000.0, 0.0, 1.0, 12.0);
        p[index(0, field::DYN_RANGE)] = -10.0;
        p[index(0, field::DYN_THRESHOLD)] = -40.0;
        let mut fx = Fx::new(FxKind::ChannelEq, p, false, SR);
        assert_eq!(fx.band_dynamics(), Some([0.0; BANDS]));
        for i in 0..24_000 {
            let x = 0.5 * (TAU * 1_000.0 * i as f32 / SR).sin();
            fx.process(x, x);
        }
        let moved = fx.band_dynamics().unwrap();
        assert!((moved[0] + 10.0).abs() < 0.5, "{moved:?}");
        assert!(moved[1..].iter().all(|m| *m == 0.0));
        let other = Fx::new(FxKind::Compressor, FxKind::Compressor.defaults(), false, SR);
        assert_eq!(other.band_dynamics(), None);
    }

    #[test]
    fn a_zero_range_band_is_static_and_the_eq_has_no_latency() {
        let p = one_band(BandKind::Bell, 1_000.0, 6.0, 1.0, 12.0);
        assert_eq!(FxKind::ChannelEq.latency_samples(SR), 0);
        let mut fx = Fx::new(FxKind::ChannelEq, p, false, SR);
        assert_eq!(fx.latency_samples(), 0);
        let out: f32 = fx.process(0.5, 0.5).0;
        assert!(out.is_finite());
        // With a range set, the detector is fed but the filters stay static while the level is
        // under the threshold.
        let mut p = one_band(BandKind::Bell, 1_000.0, 6.0, 1.0, 12.0);
        p[index(0, field::DYN_RANGE)] = -10.0;
        p[index(0, field::DYN_THRESHOLD)] = -0.01;
        assert!((tone_gain_db(&p, 1_000.0, SR, 0.05) - 6.0).abs() < 0.5);
    }

    /// The old engine's Channel EQ filters, kept here so a migrated project can be checked
    /// against exactly what it used to sound like.
    fn legacy_channel_filters(p: &[f32; MAX_FX_PARAMS], sr: f32) -> [Biquad; 3] {
        [
            Biquad::make(Shape::LowShelf, 120.0, 0.7, p[0], sr),
            Biquad::make(Shape::Peak, p[2], p[3], p[1], sr),
            Biquad::make(Shape::HighShelf, 8_000.0, 0.7, p[4], sr),
        ]
    }

    /// The old engine's Multi-Band EQ filters.
    fn legacy_multi_filters(p: &[f32; 16], sr: f32) -> [Biquad; 6] {
        [
            Biquad::make(Shape::LowShelf, p[0], 0.7, p[1], sr),
            Biquad::make(Shape::Peak, p[2], p[4], p[3], sr),
            Biquad::make(Shape::Peak, p[5], p[7], p[6], sr),
            Biquad::make(Shape::Peak, p[8], p[10], p[9], sr),
            Biquad::make(Shape::Peak, p[11], p[13], p[12], sr),
            Biquad::make(Shape::HighShelf, p[14], 0.7, p[15], sr),
        ]
    }

    fn input(i: usize) -> f32 {
        0.4 * (std::f32::consts::TAU * 220.0 * i as f32 / SR).sin()
            + 0.2 * (std::f32::consts::TAU * 1234.0 * i as f32 / SR).sin()
            + 0.1 * (std::f32::consts::TAU * 7_700.0 * i as f32 / SR).sin()
    }

    /// The largest response difference between a migrated EQ and the old filter chain.
    fn legacy_difference(kind: FxKind, new: &[f32; MAX_FX_PARAMS], old: &[f32]) -> f32 {
        let mut worst = 0f32;
        for hz in [
            20.0, 50.0, 120.0, 400.0, 1_000.0, 3_000.0, 8_000.0, 16_000.0, 20_000.0,
        ] {
            let want: f32 = match kind {
                FxKind::ChannelEq => {
                    let mut p = [0.0; MAX_FX_PARAMS];
                    p[..old.len()].copy_from_slice(old);
                    legacy_channel_filters(&p, SR)
                        .iter()
                        .map(|f| f.response_db(hz, SR))
                        .sum()
                }
                FxKind::MultiEq => {
                    let mut p = [0.0f32; 16];
                    p.copy_from_slice(&old[..16]);
                    legacy_multi_filters(&p, SR)
                        .iter()
                        .map(|f| f.response_db(hz, SR))
                        .sum()
                }
                _ => unreachable!(),
            };
            let got = response_db(new, &[hz], SR)[0];
            worst = worst.max((want - got).abs());
        }
        worst
    }

    #[test]
    fn an_old_channel_eq_project_maps_onto_the_bands_and_sounds_identical() {
        let old = [3.0f32, 6.0, 1_000.0, 1.5, -2.0];
        let new = legacy::migrate(legacy::Layout::Channel, &old);
        // The same three bands at the same frequencies and gains.
        assert_eq!(new[index(0, field::ON)], 1.0);
        assert_eq!(new[index(0, field::TYPE)], 1.0);
        assert_eq!(new[index(0, field::FREQ)], 120.0);
        assert_eq!(new[index(0, field::Q)], 0.7);
        assert_eq!(new[index(0, field::GAIN)], 3.0);
        assert_eq!(new[index(1, field::ON)], 1.0);
        assert_eq!(new[index(1, field::TYPE)], 0.0);
        assert_eq!(new[index(1, field::FREQ)], 1_000.0);
        assert_eq!(new[index(1, field::GAIN)], 6.0);
        assert_eq!(new[index(1, field::Q)], 1.5);
        assert_eq!(new[index(2, field::ON)], 1.0);
        assert_eq!(new[index(2, field::TYPE)], 2.0);
        assert_eq!(new[index(2, field::FREQ)], 8_000.0);
        assert_eq!(new[index(2, field::GAIN)], -2.0);
        for band in 3..BANDS {
            assert_eq!(
                new[index(band, field::ON)],
                0.0,
                "band {band} came from nowhere"
            );
        }
        // The response is the old chain's response: the same recipes with the same numbers.
        let worst = legacy_difference(FxKind::ChannelEq, &new, &old);
        assert!(worst < 1e-6, "worst response difference {worst} dB");
        // And the sound: every sample of the old chain.
        let mut fx = Fx::new(FxKind::ChannelEq, new, false, SR);
        let mut p = [0.0; MAX_FX_PARAMS];
        p[..5].copy_from_slice(&old);
        let mut filters = legacy_channel_filters(&p, SR);
        let mut worst_sample = 0f32;
        for i in 0..9_600 {
            let x = input(i);
            let mut want = x;
            for f in filters.iter_mut() {
                want = f.tick(want);
            }
            let got = fx.process(x, x).0;
            worst_sample = worst_sample.max((want - got).abs());
        }
        assert!(
            worst_sample < 1e-6,
            "worst sample difference {worst_sample}"
        );
    }

    #[test]
    fn an_old_multi_band_eq_project_maps_onto_the_bands_and_sounds_identical() {
        let old = [
            80.0f32, 4.0, 250.0, -3.0, 1.2, 800.0, 2.0, 2.0, 2_500.0, -5.0, 4.0, 6_000.0, 1.0, 1.5,
            10_000.0, 6.0,
        ];
        let new = legacy::migrate(legacy::Layout::Multi, &old);
        let expect = [
            (0, 1.0, 80.0, 4.0, 0.7),
            (1, 0.0, 250.0, -3.0, 1.2),
            (2, 0.0, 800.0, 2.0, 2.0),
            (3, 0.0, 2_500.0, -5.0, 4.0),
            (4, 0.0, 6_000.0, 1.0, 1.5),
            (5, 2.0, 10_000.0, 6.0, 0.7),
        ];
        for (band, kind, hz, gain, q) in expect {
            assert_eq!(new[index(band, field::ON)], 1.0);
            assert_eq!(new[index(band, field::TYPE)], kind);
            assert!(
                (new[index(band, field::FREQ)] - hz).abs() < 1e-3,
                "band {band}"
            );
            assert!((new[index(band, field::GAIN)] - gain).abs() < 1e-6);
            assert!((new[index(band, field::Q)] - q).abs() < 1e-6);
        }
        for band in 6..BANDS {
            assert_eq!(new[index(band, field::ON)], 0.0);
        }
        let worst = legacy_difference(FxKind::MultiEq, &new, &old);
        assert!(worst < 1e-6, "worst response difference {worst} dB");
        let mut fx = Fx::new(FxKind::MultiEq, new, false, SR);
        let mut old16 = [0.0f32; 16];
        old16.copy_from_slice(&old);
        let mut filters = legacy_multi_filters(&old16, SR);
        let mut worst_sample = 0f32;
        for i in 0..9_600 {
            let x = input(i);
            let mut want = x;
            for f in filters.iter_mut() {
                want = f.tick(want);
            }
            let got = fx.process(x, x).0;
            worst_sample = worst_sample.max((want - got).abs());
        }
        assert!(
            worst_sample < 1e-6,
            "worst sample difference {worst_sample}"
        );
    }

    #[test]
    fn old_automation_values_keep_their_meaning_after_the_migration() {
        // Old Multi-Band EQ "band 1 gain" is parameter 1 (the low shelf, gain range -18..18).
        // A lane at 75% of its range must still move the new band 0 gain, at the same dB.
        let Some((new_param, new_norm)) =
            legacy::migrate_normalized(legacy::Layout::Multi, 1, 0.75)
        else {
            panic!("the old Multi-Band EQ gain did not migrate");
        };
        assert_eq!(new_param, index(0, field::GAIN));
        let new_info = info()[new_param];
        assert!((new_info.from_norm(new_norm) - 9.0).abs() < 1e-4);
        // Old Channel EQ "Mid Freq" is parameter 2 (100..8000 Hz, log); halfway is not 4096.
        let Some((new_param, new_norm)) =
            legacy::migrate_normalized(legacy::Layout::Channel, 2, 0.5)
        else {
            panic!("the old Channel EQ frequency did not migrate");
        };
        assert_eq!(new_param, index(1, field::FREQ));
        let old_hz = 100.0 * (8_000.0f32 / 100.0).powf(0.5);
        assert!((info()[new_param].from_norm(new_norm) - old_hz).abs() < 1e-2);
        // Every old parameter maps to a distinct new one.
        let mut seen = std::collections::BTreeSet::new();
        for old in 0..legacy::Layout::Multi.param_count() {
            let Some(i) = legacy::param_index(legacy::Layout::Multi, old) else {
                panic!("old parameter {old} has no new index");
            };
            assert!(seen.insert(i), "two old parameters share index {i}");
        }
        assert!(legacy::param_index(legacy::Layout::Multi, 16).is_none());
    }

    #[test]
    fn a_new_parameter_list_loads_as_itself() {
        let p = defaults_with(&[(index(3, field::GAIN), 4.5)]);
        let migrated = legacy::migrate(legacy::Layout::Channel, &p[..PARAMS]);
        assert_eq!(migrated, p);
    }

    // -------------------------------------------------------------------------------------
    // Spectral dynamics (Pro-Q 4's spectral mode)
    // -------------------------------------------------------------------------------------

    /// One bell band (band 0, static gain `gain`) in spectral mode with a dynamic range.
    fn spectral_band(
        freq: f32,
        q: f32,
        gain: f32,
        dyn_range: f32,
        threshold: f32,
        resolution: f32,
    ) -> [f32; MAX_FX_PARAMS] {
        let mut p = one_band(BandKind::Bell, freq, gain, q, 12.0);
        p[index(0, field::DYN_RANGE)] = dyn_range;
        p[index(0, field::DYN_THRESHOLD)] = threshold;
        p[index(0, field::DYN_ATTACK)] = 1.0;
        p[index(0, field::DYN_RELEASE)] = 30.0;
        p[SPECTRAL_RESOLUTION] = resolution;
        p[SPECTRAL_MODE] = 1.0;
        p
    }

    /// Runs `n` samples of a sine at `hz` and `amp` through a fresh EQ and returns the output.
    fn run_tone(params: &[f32; MAX_FX_PARAMS], hz: f32, amp: f32, n: usize) -> Vec<f32> {
        let mut fx = Fx::new(FxKind::ChannelEq, *params, false, SR);
        (0..n)
            .map(|i| fx.process(amp * (TAU * hz * i as f32 / SR).sin(), 0.0).0)
            .collect()
    }

    /// RMS of `samples`, in dBFS.
    fn rms_db(samples: &[f32]) -> f32 {
        let power = samples
            .iter()
            .map(|x| f64::from(*x) * f64::from(*x))
            .sum::<f64>()
            / samples.len().max(1) as f64;
        (10.0 * power.max(1e-24).log10()) as f32
    }

    #[test]
    fn an_old_project_without_the_spectral_parameters_loads_with_spectral_off() {
        // A project or preset written before spectral dynamics has 120 EQ values (the twelve
        // bands). The appended parameters must default (spectral off, Medium resolution) and
        // the EQ must sound exactly as it did: same parameters, sample-exact output.
        let mut old = defaults();
        old[index(0, field::FREQ)] = 80.0;
        old[index(0, field::GAIN)] = 3.0;
        old[index(2, field::FREQ)] = 640.0;
        old[index(2, field::GAIN)] = -2.5;
        old[index(2, field::Q)] = 2.0;
        let migrated = FxKind::ChannelEq.migrate_params(&old[..BAND_PARAMS]);
        for band in 0..BANDS {
            assert_eq!(
                migrated[SPECTRAL_MODE + band],
                0.0,
                "spectral must default off"
            );
        }
        assert_eq!(migrated[SPECTRAL_RESOLUTION], 1.0, "Medium by default");
        assert_eq!(migrated, old, "the band parameters are read literally");
        assert!(!spectral_active(&migrated));
        assert_eq!(spectral_latency(&migrated), 0);
        let mut before = Fx::new(FxKind::ChannelEq, old, false, SR);
        let mut after = Fx::new(FxKind::ChannelEq, migrated, false, SR);
        for i in 0..20_000 {
            let x = 0.4 * (TAU * 220.0 * i as f32 / SR).sin()
                + 0.1 * (TAU * 3_000.0 * i as f32 / SR).sin();
            assert_eq!(before.process(x, x), after.process(x, x), "sample {i}");
        }
    }

    #[test]
    fn a_spectral_band_ducks_a_tone_inside_it_by_its_range() {
        let p = spectral_band(1_000.0, 1.5, 0.0, -12.0, -30.0, 1.0);
        // The tone reads -6 dBFS at the detector, 24 dB over the threshold: the full 12 dB
        // range, and the bell's centre weight is 1.
        let out = run_tone(&p, 1_000.0, 0.5, SR as usize);
        let latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
        let start = latency + 4_096;
        let before = rms_db(
            &(0..(SR as usize - start))
                .map(|i| 0.5 * (TAU * 1_000.0 * (i + start - latency) as f32 / SR).sin())
                .collect::<Vec<_>>(),
        );
        let after = rms_db(&out[start..]);
        let reduction = after - before;
        assert!(
            (reduction + 12.0).abs() < 0.7,
            "expected about -12 dB, got {reduction:.2} dB"
        );
    }

    #[test]
    fn the_static_curve_still_applies_on_top_of_the_spectral_move() {
        // A +6 dB bell with a -12 dB spectral range: the tone comes out 6 dB down, not 12.
        let p = spectral_band(1_000.0, 1.5, 6.0, -12.0, -30.0, 1.0);
        let out = run_tone(&p, 1_000.0, 0.5, SR as usize);
        let latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
        let start = latency + 4_096;
        let after = rms_db(&out[start..]);
        let before = rms_db(
            &(0..(SR as usize - start))
                .map(|i| 0.5 * (TAU * 1_000.0 * (i + start - latency) as f32 / SR).sin())
                .collect::<Vec<_>>(),
        );
        assert!(
            ((after - before) + 6.0).abs() < 0.8,
            "+6 dB static with -12 dB spectral should be about -6 dB, got {:.2} dB",
            after - before
        );
    }

    #[test]
    fn a_spectral_band_leaves_frequencies_outside_its_range_untouched() {
        let p = spectral_band(6_000.0, 2.0, 0.0, -18.0, -30.0, 1.0);
        assert!(spectral_active(&p));
        let plain = defaults_with(&[
            (index(0, field::ON), 1.0),
            (index(0, field::TYPE), 0.0),
            (index(0, field::FREQ), 6_000.0),
            (index(0, field::Q), 2.0),
        ]);
        let n = SR as usize;
        let out = run_tone(&p, 1_000.0, 0.5, n);
        let reference = run_tone(&plain, 1_000.0, 0.5, n);
        let latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
        assert!(latency > 0);
        let mut worst = 0.0f32;
        for i in (latency + 4_096)..n {
            worst = worst.max((out[i] - reference[i - latency]).abs());
        }
        let null_db = 20.0 * (worst / 0.5).max(1e-12).log10();
        assert!(
            null_db < -100.0,
            "1 kHz is outside the 6 kHz band: null is {null_db:.1} dB, want below -100 dB"
        );
    }

    #[test]
    fn a_spectral_band_below_its_threshold_nulls_against_the_static_eq() {
        // The tone is -20 dBFS and the fixed threshold is 0 dB below it: no bin is triggered,
        // so the STFT must be a clean delay and the EQ must sound exactly static.
        let p = spectral_band(1_000.0, 1.5, 0.0, -12.0, -6.0, 1.0);
        let plain = {
            let mut q = p;
            q[SPECTRAL_MODE] = 0.0;
            q
        };
        let n = SR as usize / 2;
        let out = run_tone(&p, 1_000.0, 0.1, n);
        let reference = run_tone(&plain, 1_000.0, 0.1, n);
        let latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
        assert_eq!(latency, crate::spectral::Resolution::Medium.latency());
        let mut worst = 0.0f32;
        for i in (latency + 4_096)..n {
            worst = worst.max((out[i] - reference[i - latency]).abs());
        }
        let null_db = 20.0 * (worst / 0.1).max(1e-12).log10();
        assert!(
            null_db < -100.0,
            "below-threshold spectral band null is {null_db:.1} dB, want below -100 dB"
        );
    }

    #[test]
    fn a_spectral_band_with_no_dynamics_is_bit_identical_to_a_static_band() {
        // Range 0 means the STFT is not in the signal path at all: the latency is 0 and the
        // output is sample-exact against the same EQ with spectral mode off.
        let p = spectral_band(1_000.0, 1.5, 3.0, 0.0, -30.0, 1.0);
        assert!(!spectral_active(&p));
        assert_eq!(spectral_latency(&p), 0);
        assert_eq!(FxKind::ChannelEq.latency_samples_with(&p, SR), 0);
        let mut plain = p;
        plain[SPECTRAL_MODE] = 0.0;
        let n = 20_000;
        let spectral = run_tone(&p, 1_000.0, 0.5, n);
        let static_eq = run_tone(&plain, 1_000.0, 0.5, n);
        assert_eq!(
            spectral, static_eq,
            "a zero-range spectral band changed the sound"
        );
    }

    #[test]
    fn every_resolution_ducks_the_tone_and_reports_its_latency() {
        for resolution in crate::spectral::Resolution::ALL {
            let p = spectral_band(1_000.0, 1.5, 0.0, -12.0, -30.0, resolution.value());
            assert_eq!(spectral_latency(&p), resolution.latency());
            assert_eq!(
                FxKind::ChannelEq.latency_samples_with(&p, SR),
                resolution.size() - 1
            );
            let fx = Fx::new(FxKind::ChannelEq, p, false, SR);
            assert_eq!(fx.latency_samples(), resolution.size() - 1);
            let out = run_tone(&p, 1_000.0, 0.5, SR as usize);
            let start = resolution.latency() + 4_096;
            let after = rms_db(&out[start..]);
            let before = rms_db(
                &(0..(SR as usize - start))
                    .map(|i| {
                        0.5 * (TAU * 1_000.0 * (i + start - resolution.latency()) as f32 / SR).sin()
                    })
                    .collect::<Vec<_>>(),
            );
            assert!(
                ((after - before) + 12.0).abs() < 0.9,
                "{:?}: reduction {:.2} dB, want -12 dB",
                resolution,
                after - before
            );
        }
    }

    #[test]
    fn the_spectral_latency_is_the_delay_it_adds_and_is_compensable() {
        for resolution in crate::spectral::Resolution::ALL {
            let p = spectral_band(1_000.0, 1.5, 0.0, -12.0, -30.0, resolution.value());
            let latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
            let mut fx = Fx::new(FxKind::ChannelEq, p, false, SR);
            assert_eq!(fx.latency_samples(), latency);
            let mut output = Vec::with_capacity(8_000);
            for i in 0..8_000 {
                let x = if i == 500 { 1.0 } else { 0.0 };
                output.push(fx.process(x, x).0);
            }
            let peak = output
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                .map(|(i, _)| i)
                .unwrap_or(0);
            assert_eq!(
                peak,
                500 + latency,
                "{:?}: the impulse came out at {peak}, latency says {latency}",
                resolution
            );
        }
        // Bypassed, and with no spectral band, it adds nothing.
        let p = spectral_band(1_000.0, 1.5, 0.0, -12.0, -30.0, 2.0);
        assert_eq!(Fx::new(FxKind::ChannelEq, p, true, SR).latency_samples(), 0);
        let mut plain = p;
        plain[SPECTRAL_MODE] = 0.0;
        assert_eq!(
            Fx::new(FxKind::ChannelEq, plain, false, SR).latency_samples(),
            0
        );
        assert_eq!(FxKind::ChannelEq.latency_samples_with(&plain, SR), 0);
    }

    /// The numbers for the report: reduction accuracy of every band, the null it leaves when it
    /// is not triggered, the latency and the CPU cost per resolution. Printed, not asserted on
    /// tightly (there are proper assertions in the tests above).
    #[test]
    #[ignore = "prints the measured numbers for the report; run with --ignored --nocapture"]
    fn the_spectral_numbers_for_the_report() {
        let n = SR as usize;
        let rms_db_of = |samples: &[f32]| -> f32 {
            let power = samples
                .iter()
                .map(|x| f64::from(*x) * f64::from(*x))
                .sum::<f64>()
                / samples.len().max(1) as f64;
            (10.0 * power.max(1e-24).log10()) as f32
        };
        for resolution in crate::spectral::Resolution::ALL {
            println!(
                "\n== {:?} ({} samples latency, hop {})",
                resolution,
                resolution.latency(),
                resolution.size() / 4
            );
            let mut worst_band = 0.0f32;
            let mut worst_at = 0.0f32;
            for band in 0..BANDS {
                let mut p = defaults();
                for b in 0..BANDS {
                    p[index(b, field::ON)] = if b == band { 1.0 } else { 0.0 };
                }
                p[index(band, field::TYPE)] = 0.0; // bell
                p[index(band, field::FREQ)] = default_freq(band);
                p[index(band, field::Q)] = 1.5;
                p[index(band, field::DYN_RANGE)] = -12.0;
                p[index(band, field::DYN_THRESHOLD)] = -30.0;
                p[SPECTRAL_MODE + band] = 1.0;
                p[SPECTRAL_RESOLUTION] = resolution.value();
                let hz = default_freq(band);
                let latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
                let mut fx = Fx::new(FxKind::ChannelEq, p, false, SR);
                let mut out = Vec::with_capacity(n);
                let mut input = Vec::with_capacity(n);
                for i in 0..n {
                    let x = 0.5 * (TAU * hz * i as f32 / SR).sin();
                    input.push(x);
                    out.push(fx.process(x, x).0);
                }
                let start = (latency + 4_096).min(n - 1);
                let reduction = rms_db_of(&out[start..]) - rms_db_of(&input[start - latency..]);
                let error = (reduction + 12.0).abs();
                if error > worst_band {
                    worst_band = error;
                    worst_at = hz;
                }
                println!(
                    "   band {band:2} {:7.0} Hz: {reduction:7.2} dB (want -12.00)",
                    hz
                );
            }
            println!("   worst band error {worst_band:.2} dB at {worst_at:.0} Hz");

            // Below-threshold null against the same EQ with spectral mode off, delayed by the
            // reported latency.
            let p = spectral_band(1_000.0, 1.5, 0.0, -12.0, -6.0, resolution.value());
            let mut quiet = p;
            quiet[SPECTRAL_MODE] = 0.0;
            let latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
            let n_half = n / 2;
            let mut spectra = Fx::new(FxKind::ChannelEq, p, false, SR);
            let mut plain = Fx::new(FxKind::ChannelEq, quiet, false, SR);
            let mut worst = 0.0f32;
            let mut plain_out = Vec::with_capacity(n_half);
            for i in 0..n_half {
                let x = 0.1 * (TAU * 1_000.0 * i as f32 / SR).sin();
                plain_out.push(plain.process(x, x).0);
                let y = spectra.process(x, x).0;
                if i >= latency + 4_096 {
                    worst = worst.max((y - plain_out[i - latency]).abs());
                }
            }
            println!(
                "   below-threshold null {:.1} dB, latency {latency} samples",
                20.0 * (worst / 0.1).max(1e-12).log10()
            );

            // CPU: one second of audio through one spectral band.
            let mut fx = Fx::new(
                FxKind::ChannelEq,
                spectral_band(1_000.0, 1.5, 0.0, -12.0, -30.0, resolution.value()),
                false,
                SR,
            );
            let started = std::time::Instant::now();
            for i in 0..n {
                let x = 0.5 * (TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
            let us = started.elapsed().as_secs_f64() * 1e6;
            println!(
                "   CPU: {us:.1} us for 1 s of audio ({:.2}% of one core), {:.2} us per 64-frame block",
                us / 1e6 * 100.0,
                us / (n as f64 / 64.0)
            );
        }
    }

    #[test]
    fn a_spectral_band_follows_a_swept_tone() {
        // A slow sweep from 200 Hz to 5 kHz: the 1 kHz band ducks the tone while it is inside
        // the bell and leaves it alone while it is outside.
        let p = spectral_band(1_000.0, 2.0, 0.0, -18.0, -30.0, 1.0);
        let n = 2 * SR as usize;
        let mut fx = Fx::new(FxKind::ChannelEq, p, false, SR);
        let mut input = Vec::with_capacity(n);
        let mut output = Vec::with_capacity(n);
        let mut phase = 0.0f64;
        for i in 0..n {
            let t = i as f32 / n as f32;
            let hz = 200.0 * (5_000.0f32 / 200.0).powf(t);
            phase += f64::from(hz) * f64::from(TAU) / f64::from(SR);
            let x = 0.5 * (phase as f32).sin();
            input.push(x);
            output.push(fx.process(x, x).0);
        }
        let latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
        // Compare short windows: the swept frequency is known from the sample index.
        let window = 2_048;
        let reduction_at = |hz: f32| -> f32 {
            // The window whose tone is at `hz`: t = log(hz/200) / log(25).
            let t = (hz / 200.0).ln() / 25.0f32.ln();
            let at = (t * n as f32) as usize;
            let start = (at + latency).min(n - window - 1);
            let in_db = rms_db(&input[(start - latency)..(start - latency + window)]);
            let out_db = rms_db(&output[start..(start + window)]);
            out_db - in_db
        };
        let inside = reduction_at(1_000.0);
        let below = reduction_at(260.0);
        let above = reduction_at(4_000.0);
        assert!(
            (inside + 18.0).abs() < 1.5,
            "inside the band the sweep should be ducked about 18 dB, got {inside:.2} dB"
        );
        assert!(
            below.abs() < 1.0,
            "below the band the sweep must pass, got {below:.2} dB"
        );
        assert!(
            above.abs() < 1.0,
            "above the band the sweep must pass, got {above:.2} dB"
        );
    }
    /// The settle time of the audible magnitude at the new frequency after a band's frequency
    /// jumps from 200 Hz to 2 kHz: the EQ must be heard at the new frequency in ~10–20 ms, not
    /// a hundred. A hard jump of the coefficients (with the filters' memory kept) settles at
    /// once; a slow "catch up" would be a parameter- or coefficient-glide time constant in the
    /// way, which this measurement would show as a long ramp.
    #[test]
    fn a_frequency_jump_settles_at_the_new_frequency_within_twenty_ms() {
        let mut params = one_band(BandKind::Bell, 200.0, 12.0, 1.0, 12.0);
        let mut eq = EqState::new(SR);
        eq.set_params(&params);
        // A +12 dB bell is swept from 200 Hz to 2 kHz, where the boost lands: the level at
        // 2 kHz must jump from about 0 dB to +12 dB.
        params[index(0, field::FREQ)] = 2_000.0;
        let hz = 2_000.0f32;
        let n = SR as usize / 2;
        let jump = SR as usize / 10;
        let mut out = Vec::with_capacity(n);
        let mut phase = 0.0f64;
        for i in 0..n {
            if i == jump {
                eq.set_params(&params);
            }
            phase += f64::from(hz) * f64::from(TAU) / f64::from(SR);
            let x = 0.5 * (phase as f32).sin();
            out.push(eq.process(x, x).0);
        }
        // The magnitude at 2 kHz, in dB, from short RMS windows (64 samples = 1.3 ms): fine
        // enough to see a settle inside the 10–20 ms the report asks for.
        const WINDOW: usize = 64;
        let gain_db = |start: usize| -> f32 {
            let sum: f64 = out[start..start + WINDOW]
                .iter()
                .map(|s| f64::from(*s) * f64::from(*s))
                .sum();
            let amp = (sum / WINDOW as f64).sqrt() * std::f64::consts::SQRT_2;
            (20.0 * (amp / 0.5).max(1e-12).log10()) as f32
        };
        let final_db = gain_db(n - WINDOW - 1);
        let before_db = gain_db(jump - WINDOW);
        let mut settle = None;
        let mut start = jump;
        while start + WINDOW < n {
            if (gain_db(start) - final_db).abs() < 1.0 {
                settle = Some(start);
                break;
            }
            start += 8;
        }
        let settle_ms = settle.map_or(f32::INFINITY, |s| (s - jump) as f32 * 1000.0 / SR);
        println!(
            "EQ frequency jump 200 Hz -> 2 kHz: {before_db:.2} dB before, {final_db:.2} dB after, settles within 1 dB in {settle_ms:.1} ms"
        );
        assert!(
            final_db > before_db + 10.0,
            "the jump must move the level at the new frequency (before {before_db:.2} dB, after {final_db:.2} dB)"
        );
        assert!(
            settle_ms <= 20.0,
            "the filter must be heard at the new frequency within 20 ms, measured {settle_ms:.1} ms"
        );
    }

    // ---------------------------------------------------------------------------------------
    // Q26: the Linear Phase switch
    // ---------------------------------------------------------------------------------------

    /// Design the FIR the way the EQ does, for a parameter set.
    fn linear_taps(set: &[(usize, f32)]) -> [f32; linear::TAPS] {
        let mut p = defaults();
        for (index, value) in set {
            p[*index] = *value;
        }
        let (biquads, count) = linear::Fir::cascade(&p, SR);
        let mut fir = linear::Fir::new();
        fir.design(&biquads[..count], SR);
        std::array::from_fn(|i| fir.tap(i))
    }

    /// The magnitude of a tap set at `hz`, in dB (the FIR's own response).
    fn fir_magnitude_db(taps: &[f32], hz: f64, sr: f32) -> f64 {
        let w = std::f64::consts::TAU * hz / f64::from(sr);
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (n, tap) in taps.iter().enumerate() {
            re += f64::from(*tap) * (w * n as f64).cos();
            im -= f64::from(*tap) * (w * n as f64).sin();
        }
        20.0 * (re * re + im * im).sqrt().log10()
    }

    /// The switch is appended after the trims and is off by default; turning it on reports the
    /// FIR's half-length through the latency the mixer's PDC reads.
    #[test]
    fn linear_phase_is_an_appended_switch_and_reports_its_latency() {
        assert_eq!(LINEAR_PHASE, OUTPUT + 1);
        assert_eq!(PARAMS, LINEAR_PHASE + 1);
        let mut p = defaults();
        assert_eq!(p[LINEAR_PHASE], 0.0, "minimum phase by default");
        assert_eq!(latency_for(&p), 0);
        assert_eq!(FxKind::ChannelEq.latency_samples_with(&p, SR), 0);
        p[LINEAR_PHASE] = 1.0;
        assert_eq!(latency_for(&p), linear::LATENCY);
        assert_eq!(
            FxKind::ChannelEq.latency_samples_with(&p, SR),
            linear::LATENCY
        );
        // The instance reports the same delay it is designed for.
        let fx = Fx::new(FxKind::ChannelEq, p, false, SR);
        assert_eq!(fx.latency_samples(), linear::LATENCY);
    }

    /// A symmetric FIR has a constant group delay: the taps mirror around the centre, which is
    /// what makes the phase linear (an all-pass network would not produce this).
    #[test]
    fn linear_phase_fir_is_symmetric_about_its_latency() {
        let taps = linear_taps(&[(5, 6.0), (1, 4.0)]);
        let centre = linear::LATENCY;
        for j in 1..centre {
            assert!(
                (taps[centre + j] - taps[centre - j]).abs() < 1e-6,
                "taps {j} from the centre differ: {} vs {}",
                taps[centre + j],
                taps[centre - j]
            );
        }
        assert!(taps.iter().any(|t| t.abs() > 1e-3), "an empty FIR");
    }

    /// The whole point: the linear-phase path's magnitude is the minimum-phase path's magnitude
    /// within the contract's 0.5 dB, on a setting with a low shelf, a bell and a high shelf.
    #[test]
    fn linear_phase_magnitude_matches_the_minimum_phase_eq() {
        let set = [(1, 4.0), (5, 6.0), (8, -4.0)];
        let mut p = defaults();
        for (index, value) in set {
            p[index] = value;
        }
        let taps = linear_taps(&set);
        let freqs: Vec<f32> = (0..160)
            .map(|i| 25.0 * (19_000.0f32 / 25.0).powf(i as f32 / 159.0))
            .collect();
        let minimum = response_db(&p, &freqs, SR);
        let mut worst = 0.0f64;
        let mut at = 0.0f32;
        for (hz, min) in freqs.iter().zip(minimum) {
            let delta = (fir_magnitude_db(&taps, f64::from(*hz), SR) - f64::from(min)).abs();
            if delta > worst {
                worst = delta;
                at = *hz;
            }
        }
        println!("linear-phase magnitude: worst {worst:.3} dB at {at:.0} Hz");
        assert!(
            worst < 0.5,
            "worst magnitude delta {worst:.3} dB at {at:.0} Hz"
        );
    }

    /// A flat setting is a pure delay by the reported latency (the FIR is a unit impulse at the
    /// centre), so the switch cannot change the sound except by moving it in time.
    #[test]
    fn linear_phase_flat_is_a_pure_delay() {
        let mut p = defaults();
        p[LINEAR_PHASE] = 1.0;
        let mut fx = Fx::new(FxKind::ChannelEq, p, false, SR);
        let mut peak = 0usize;
        let mut peak_abs = 0.0f32;
        for n in 0..(2 * linear::LATENCY) {
            let x = if n == 0 { 1.0 } else { 0.0 };
            let (l, _) = fx.process(x, x);
            if l.abs() > peak_abs {
                peak_abs = l.abs();
                peak = n;
            }
            if n > 0 && n < linear::LATENCY / 2 {
                assert!(l.abs() < 1e-6, "energy before the latency at {n}: {l}");
            }
        }
        assert_eq!(peak, linear::LATENCY, "the impulse arrived at {peak}");
        assert!(peak_abs > 0.99, "the impulse lost level: {peak_abs}");
    }
}
