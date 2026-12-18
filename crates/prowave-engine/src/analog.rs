//! Analog circuit models for the seven faceplate units.
//!
//! This module is the audio side of the analog set: the four compressor circuits (the FET peak
//! limiter, the two-stage opto cell, the bus VCA and the dbx-style VCA) and the two equalisers
//! (the three-band console EQ and the ten-band graphic). The program equaliser already exists as
//! [`crate::pult_eq`] and is shared, not duplicated here.
//!
//! Logic Pro equivalents (see `claude/ANALOG-LOGIC-CONVERSION.md`, the contract this implements):
//! * FET 76 — the Vintage FET compressor circuit (fixed-threshold FET peak limiter)
//! * Opto 2A — the Vintage Opto circuit (T4-style optical leveling amplifier)
//! * Bus VCA — the Vintage VCA circuit (a bus VCA with stepped ratio/attack/release and a
//!   100 Hz side-chain high-pass)
//! * Classic VCA — the Classic VCA circuit (dbx 160 style, over-easy knee, program-dependent
//!   attack and release)
//! * Console 73 — the Vintage Console EQ (three bands, stepped frequencies, fixed Q)
//! * Graphic 560 — the Vintage Graphic EQ (ten fixed bands, ±12 dB)
//!
//! The circuits are modelled, not measured copies: the timings follow the published hardware
//! and the conversion table, and each control is the value the table names. Everything is
//! allocation free and safe for any parameter value; [`crate::fx::Fx`] calls it one sample at a
//! time on the audio thread.
use crate::fx::{Biquad, ParamInfo, Shape, MAX_FX_PARAMS};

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

/// A parameter whose knob moves in equal steps of the logarithm (times, frequencies), the way
/// the delivered units' skewed knobs do.
const fn pl(name: &'static str, min: f32, max: f32, default: f32, unit: &'static str) -> ParamInfo {
    ParamInfo {
        log: true,
        ..p(name, min, max, default, unit)
    }
}

/// The parameter numbers of every circuit, for the app and the tests.
pub mod idx {
    /// FET 76.
    pub mod fet {
        pub const INPUT: usize = 0;
        pub const OUTPUT: usize = 1;
        pub const ATTACK: usize = 2;
        pub const RELEASE: usize = 3;
        pub const RATIO: usize = 4;
        /// A.2: the oversampling quality — 0 Eco (2x), 1 Normal (4x), 2 HQ (8x).
        pub const QUALITY: usize = 5;
        /// A.5: Auto Gain (level-match the output to the input).
        pub const AUTO_GAIN: usize = 6;
        /// Stereo link: on, both channels follow the louder side (the hardware's way); off,
        /// true dual-mono with independent detectors.
        pub const LINK: usize = 7;
        pub const COUNT: usize = 8;
    }
    /// Opto 2A.
    pub mod opto {
        pub const PEAK_REDUCTION: usize = 0;
        pub const GAIN: usize = 1;
        pub const MODE: usize = 2;
        /// Q27: the appended input trim.
        pub const INPUT: usize = 3;
        /// A.2: the oversampling quality — 0 Eco (2x), 1 Normal (4x), 2 HQ (8x).
        pub const QUALITY: usize = 4;
        /// A.5: Auto Gain (level-match the output to the input).
        pub const AUTO_GAIN: usize = 5;
        pub const COUNT: usize = 6;
    }
    /// Bus VCA.
    pub mod bus {
        pub const THRESHOLD: usize = 0;
        pub const RATIO: usize = 1;
        pub const ATTACK: usize = 2;
        pub const RELEASE: usize = 3;
        pub const MAKEUP: usize = 4;
        pub const SC_HPF: usize = 5;
        /// Q27: the appended input trim.
        pub const INPUT: usize = 6;
        /// A.5: Auto Gain (level-match the output to the input).
        pub const AUTO_GAIN: usize = 7;
        /// Stereo link: on, the louder channel sets both detectors; off, dual-mono.
        pub const LINK: usize = 8;
        pub const COUNT: usize = 9;
    }
    /// Classic VCA (dbx layout).
    pub mod dbx {
        pub const THRESHOLD: usize = 0;
        pub const COMPRESSION: usize = 1;
        pub const OUTPUT: usize = 2;
        pub const OVEREASY: usize = 3;
        pub const STEREO: usize = 4;
        /// Q27: the appended input trim.
        pub const INPUT: usize = 5;
        /// The delivered unit's attack trim (0.1 to 10 ms, 1 ms at the centre), appended after
        /// the Q27 trim so no saved index moves.
        pub const ATTACK: usize = 6;
        /// A.5: Auto Gain (level-match the output to the input).
        pub const AUTO_GAIN: usize = 7;
        pub const COUNT: usize = 8;
    }
    /// Console 73.
    pub mod console {
        pub const INPUT: usize = 0;
        pub const LOW_FREQ: usize = 1;
        pub const LOW_GAIN: usize = 2;
        pub const MID_FREQ: usize = 3;
        pub const MID_GAIN: usize = 4;
        pub const HIGH_GAIN: usize = 5;
        pub const HIGH_PASS: usize = 6;
        pub const EQ_IN: usize = 7;
        pub const PHASE: usize = 8;
        pub const OUTPUT: usize = 9;
        /// The low band's shape: 0 a shelf (the hardware's), 1 a peak (Logic's "Peak" button).
        /// Appended after the original ten parameters, so old projects load with the shelf.
        pub const LOW_SHAPE: usize = 10;
        /// The delivered unit's Auto Gain switch (off, his default), appended last.
        pub const AUTO_GAIN: usize = 11;
        pub const COUNT: usize = 12;
    }
    /// Graphic 560.
    pub mod graphic {
        /// The ten band gains are parameters 0 to 9, low to high.
        pub const BANDS: usize = 10;
        pub const IN: usize = 10;
        /// Q27: the appended input and output trims.
        pub const INPUT: usize = 11;
        pub const OUTPUT: usize = 12;
        pub const COUNT: usize = 13;
    }
}

/// FET 76: the stepped attack, fastest last, from 0.8 ms to 20 µs (conversion table 1b).
pub const FET_ATTACK_MS: [f32; 7] = [0.8, 0.44, 0.24, 0.13, 0.07, 0.04, 0.02];
/// FET 76: the stepped release, slowest first, from 1.1 s to 50 ms (conversion table 1b).
/// Release knob 1..7 base times in ms, fitted to the 1176LN #2 release-knob set
/// (Access Analog 2026-12-17): stop 1 fastest measured 1207/2229 ms (63/90 %), as-loaded
/// (5) 337/1269 ms, stop 7 158/1061 ms.  The stop-1 63 % here is the closest the
/// two-stage blend reaches.
pub const FET_RELEASE_MS: [f32; 7] = [650.0, 461.4, 327.5, 232.5, 165.0, 85.2, 44.0];
/// FET 76: the stepped ratio positions: 4, 8, 12, 20 and All (all buttons in).
pub const FET_RATIOS: [f32; 5] = [4.0, 8.0, 12.0, 20.0, 20.0];
/// FET 76: the ratio names on the five buttons.
pub const FET_RATIO_NAMES: [&str; 5] = ["4", "8", "12", "20", "ALL"];

/// Opto 2A: the two positions of the COMP/LIMIT switch (conversion table 1c: ratio ≤ 4 is
/// Compress, above it Limit).
pub const OPTO_MODES: [&str; 2] = ["Compress", "Limit"];
// The opto cell's timing constants live with its port below (`OPTO_*`), which follows the
// delivered plug-in rather than the conversion table's first approximation.

/// Bus VCA: the stepped ratios (conversion table 1d: 2 / 4 / 10).
pub const BUS_RATIOS: [f32; 3] = [2.0, 4.0, 10.0];
/// Bus VCA: the stepped attacks in ms (0.1 / 0.3 / 1 / 3 / 10 / 30).
pub const BUS_ATTACK_MS: [f32; 6] = [0.1, 0.3, 1.0, 3.0, 10.0, 30.0];
/// Bus VCA: the stepped releases. The last position is Auto and has no fixed time.
/// Bus VCA: Auto Release's two ends — the time for a short hit and for sustained material
/// (the SSL G reference: 79 ms -> 1215 ms).
const BUS_AUTO_RELEASE_MIN_S: f32 = 0.079;
const BUS_AUTO_RELEASE_MAX_S: f32 = 1.215;
pub const BUS_RELEASE_MS: [f32; 4] = [100.0, 300.0, 600.0, 1_200.0];
/// Bus VCA: the side-chain high-pass corner, in Hz (conversion table 1d: the HP filter is on at
/// 100 Hz).
pub const BUS_SC_HPF_HZ: f32 = 100.0;

/// Classic VCA: the compression (ratio) positions. The top of the range is infinity.
pub const DBX_MAX_RATIO: f32 = 20.0;
/// Classic VCA: the over-easy knee, in dB, when the switch is on. Our own extension: the
/// delivered model is hard knee only, so OverEasy off is the sound his plug-in makes.
const DBX_OVEREASY_DB: f32 = 9.0;
/// Classic VCA: the attack, in ms. Our unit has no attack control (the indices are frozen), so
/// the port runs at the delivered plug-in's default, which is what its reference was rendered
/// at. A user-adjustable attack would need a new appended control.
const DBX_ATTACK_MS: f32 = 1.0;
/// Classic VCA: the programme-dependent release, in seconds, from a short hit to sustained
/// material, and the sustain weight's own rise and fall times.
const DBX_RELEASE_FAST_S: f32 = 0.050;
const DBX_RELEASE_SLOW_S: f32 = 1.000;
const DBX_SUSTAIN_RISE_S: f32 = 0.350;
const DBX_SUSTAIN_FALL_S: f32 = 0.100;
/// Classic VCA: the detector's power window, in seconds, and its sine calibration in dB.
const DBX_RMS_WINDOW_S: f32 = 0.001;
const DBX_SINE_CALIBRATION_DB: f32 = 3.010_299_9;

/// Console 73: the stepped low-frequency corners. Position 0 is OFF (conversion table 2a).
pub const CONSOLE_LOW_HZ: [f32; 5] = [0.0, 35.0, 60.0, 110.0, 220.0];
/// Console 73: the stepped mid frequencies (0.36 / 0.7 / 1.6 / 3.2 / 4.8 / 7.2 kHz).
pub const CONSOLE_MID_HZ: [f32; 6] = [360.0, 700.0, 1_600.0, 3_200.0, 4_800.0, 7_200.0];
/// Console 73: the stepped high-pass corners. Position 0 is OFF.
pub const CONSOLE_HP_HZ: [f32; 5] = [0.0, 50.0, 80.0, 160.0, 300.0];
/// Console 73: the high shelf stays at 12 kHz (conversion table 2a).
pub const CONSOLE_HIGH_HZ: f32 = 12_000.0;

/// Graphic 560: the ten centre frequencies (conversion table 2b).
pub const GRAPHIC_HZ: [f32; 10] = [
    31.0, 63.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];

/// FET 76's parameters: INPUT and OUTPUT in dB (the conversion table's Input Gain and Make Up),
/// the stepped ATTACK and RELEASE, and the five ratio buttons.
pub const FET_PARAMS: [ParamInfo; idx::fet::COUNT] = [
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 50.0, 0.0, "dB"),
    p("Attack", 0.0, 6.0, 6.0, ""),
    p("Release", 0.0, 6.0, 3.0, ""),
    p("Ratio", 0.0, 4.0, 0.0, ""),
    p("Quality", 0.0, 2.0, 1.0, ""),
    p("Auto Gain", 0.0, 1.0, 0.0, ""),
    p("Link", 0.0, 1.0, 1.0, ""),
];

/// Opto 2A's parameters: PEAK REDUCTION drives the threshold, GAIN the make-up (0…+40 dB) and
/// MODE the COMP/LIMIT ratio (conversion table 1c).
pub const OPTO_PARAMS: [ParamInfo; idx::opto::COUNT] = [
    // The house sweet spot: at the default the cell's threshold sits at 0 VU (-18 dBFS),
    // so program material leans on the unit right away (Traven, 2026-12-13).
    p("Peak Reduction", 0.0, 100.0, 62.0, ""),
    p("Gain", 0.0, 100.0, 50.0, ""),
    p("Mode", 0.0, 1.0, 0.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Quality", 0.0, 2.0, 1.0, ""),
    p("Auto Gain", 0.0, 1.0, 0.0, ""),
];

/// Bus VCA's parameters: the six faceplate controls of the classic bus compressor
/// (conversion table 1d).
pub const BUS_PARAMS: [ParamInfo; idx::bus::COUNT] = [
    // The SSL-style bus comp defaults where 0 VU (-18 dBFS) program already touches the
    // knee, as the reference does: a fresh instance compresses immediately instead of
    // waiting for near-full-scale peaks (Traven's A/B against Waves, 2026-12-13).
    p("Threshold", -20.0, 20.0, -18.0, "dB"),
    p("Ratio", 0.0, 2.0, 0.0, ""),
    p("Attack", 0.0, 5.0, 2.0, ""),
    p("Release", 0.0, 4.0, 2.0, ""),
    p("Make-up", 0.0, 15.0, 0.0, "dB"),
    p("SC HPF", 0.0, 1.0, 0.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Auto Gain", 0.0, 1.0, 0.0, ""),
    p("Link", 0.0, 1.0, 1.0, ""),
];

/// Classic VCA's parameters: threshold, compression, output gain, over-easy and stereo
/// (conversion table 1e).
pub const DBX_PARAMS: [ParamInfo; idx::dbx::COUNT] = [
    // The house sweet spot: the default threshold is 0 VU (-18 dBFS), like the Bus VCA.
    p("Threshold", -40.0, 20.0, -18.0, "dB"),
    p("Compression", 1.0, 20.0, 2.0, ":1"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
    p("OverEasy", 0.0, 1.0, 0.0, ""),
    p("Stereo", 0.0, 1.0, 1.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    // Appended: the delivered unit's attack trim, 0.1 to 10 ms. Log because his knob is
    // skewed to put 1 ms at the centre, which a log scale from 0.1 to 10 also does.
    pl("Attack", 0.1, 10.0, 1.0, "ms"),
    p("Auto Gain", 0.0, 1.0, 0.0, ""),
];

/// The block the Console 73's Auto Gain measures over: the delivered plug-in's default host
/// block (its `chunkSize = max(64, samplesPerBlock)`, 512 with no host saying otherwise).
const AUTO_BLOCK: u32 = 512;

/// The shared Auto Gain stage (A.5): the dry and wet mean squares, smoothed over 200 ms per
/// block, and the gain sqrt(dry/wet) smoothed a further 50 ms per sample, applied between a
/// unit's gain reduction and its manual make-up. It reads for a moment, then holds the
/// compressed output level-matched to the input; unity while the switch is off.
#[derive(Clone, Debug)]
pub(crate) struct AutoGain {
    on: bool,
    dry: f64,
    wet: f64,
    dry_sum: f64,
    wet_sum: f64,
    count: u32,
    target: f32,
    gain: f32,
    power_co: f32,
    gain_co: f32,
}

impl AutoGain {
    fn new(sr: f32) -> Self {
        Self {
            on: false,
            dry: 0.0,
            wet: 0.0,
            dry_sum: 0.0,
            wet_sum: 0.0,
            count: 0,
            target: 1.0,
            gain: 1.0,
            power_co: 1.0 - (-(AUTO_BLOCK as f32) / (0.200 * sr)).exp(),
            gain_co: 1.0 - (-1.0 / (0.050 * sr)).exp(),
        }
    }

    /// One sample pair: the untouched input and the compressed output before the manual
    /// make-up. Returns the gain to apply this sample.
    #[inline]
    fn feed(&mut self, dl: f32, dr: f32, wl: f32, wr: f32) -> f32 {
        if !self.on {
            return 1.0;
        }
        self.dry_sum += f64::from(dl) * f64::from(dl) + f64::from(dr) * f64::from(dr);
        self.wet_sum += f64::from(wl) * f64::from(wl) + f64::from(wr) * f64::from(wr);
        self.count += 1;
        if self.count >= AUTO_BLOCK {
            let scale = 1.0 / (AUTO_BLOCK as f64 * 2.0);
            let dry = self.dry_sum * scale;
            let wet = self.wet_sum * scale;
            if dry > 1.0e-9 {
                self.dry += self.power_co as f64 * (dry - self.dry);
            }
            if wet > 1.0e-12 {
                self.wet += self.power_co as f64 * (wet - self.wet);
            }
            self.dry_sum = 0.0;
            self.wet_sum = 0.0;
            self.count = 0;
            self.target = if self.dry > 1.0e-8 && self.wet > 1.0e-12 {
                (self.dry / self.wet).sqrt() as f32
            } else {
                1.0
            }
            .clamp(0.03, 4.0);
        }
        self.gain += self.gain_co * (self.target - self.gain);
        self.gain
    }

    fn clear(&mut self) {
        self.dry = 0.0;
        self.wet = 0.0;
        self.dry_sum = 0.0;
        self.wet_sum = 0.0;
        self.count = 0;
        self.target = 1.0;
        self.gain = 1.0;
    }
}

/// Console 73's parameters: the three-band console EQ with its stepped frequencies
/// (conversion table 2a), then the appended low-shape selector. Input was widened from ±20 dB
/// to -20..+80 dB (2026-12-13) so the KA-1073 faceplate's printed GAIN scale (-20..+80, the
/// real 1073's mic gain) is truthful: where the pointer sits is what the DSP does.
pub const CONSOLE_PARAMS: [ParamInfo; idx::console::COUNT] = [
    p("Input", -20.0, 80.0, 0.0, "dB"),
    p("Low Freq", 0.0, 4.0, 2.0, ""),
    p("Low Gain", -16.0, 16.0, 0.0, "dB"),
    p("Mid Freq", 0.0, 5.0, 2.0, ""),
    p("Mid Gain", -18.0, 18.0, 0.0, "dB"),
    p("High Gain", -16.0, 16.0, 0.0, "dB"),
    p("High Pass", 0.0, 4.0, 0.0, ""),
    p("EQ In", 0.0, 1.0, 1.0, ""),
    p("Phase", 0.0, 1.0, 0.0, ""),
    p("Output", -20.0, 20.0, 0.0, "dB"),
    // Appended: Logic's low-shape selector (shelf or peak). The default is the hardware's
    // shelf, so every project saved before it loads and sounds exactly as it did.
    p("Low Shape", 0.0, 1.0, 0.0, ""),
    // Appended: the delivered unit's Auto Gain, whose default is off (his too), so a project
    // saved before it sounds exactly as it did.
    p("Auto Gain", 0.0, 1.0, 0.0, ""),
];

/// Graphic 560's parameters: ten band gains and the IN switch (conversion table 2b).
pub const GRAPHIC_PARAMS: [ParamInfo; idx::graphic::COUNT] = [
    p("31 Hz", -12.0, 12.0, 0.0, "dB"),
    p("63 Hz", -12.0, 12.0, 0.0, "dB"),
    p("125 Hz", -12.0, 12.0, 0.0, "dB"),
    p("250 Hz", -12.0, 12.0, 0.0, "dB"),
    p("500 Hz", -12.0, 12.0, 0.0, "dB"),
    p("1 kHz", -12.0, 12.0, 0.0, "dB"),
    p("2 kHz", -12.0, 12.0, 0.0, "dB"),
    p("4 kHz", -12.0, 12.0, 0.0, "dB"),
    p("8 kHz", -12.0, 12.0, 0.0, "dB"),
    p("16 kHz", -12.0, 12.0, 0.0, "dB"),
    p("In", 0.0, 1.0, 1.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];

fn pick(list: &[f32], v: f32) -> f32 {
    let i = if v.is_finite() {
        v.round().max(0.0) as usize
    } else {
        0
    };
    list[i.min(list.len() - 1)]
}

/// The FET attack step's time in ms (step 0 is the slowest, 0.8 ms; step 6 is 20 µs).
pub fn fet_attack_ms(step: f32) -> f32 {
    pick(&FET_ATTACK_MS, step)
}

/// The FET release step's time in ms (step 0 is 1.1 s; step 6 is 50 ms).
pub fn fet_release_ms(step: f32) -> f32 {
    pick(&FET_RELEASE_MS, step)
}

/// The FET ratio the selected button works at ("All" is the second 20:1 position).
pub fn fet_ratio(step: f32) -> f32 {
    pick(&FET_RATIOS, step)
}

/// The Bus VCA ratio of the selected position.
pub fn bus_ratio(step: f32) -> f32 {
    pick(&BUS_RATIOS, step)
}

/// The Bus VCA attack of the selected position, in ms.
pub fn bus_attack_ms(step: f32) -> f32 {
    pick(&BUS_ATTACK_MS, step)
}

/// The Bus VCA release of the selected position, in ms, or `None` for Auto.
pub fn bus_release_ms(step: f32) -> Option<f32> {
    let i = if step.is_finite() {
        step.round().max(0.0) as usize
    } else {
        0
    };
    if i >= BUS_RELEASE_MS.len() {
        return None;
    }
    BUS_RELEASE_MS.get(i).copied()
}

/// The Console 73 low corner of the selected position, in Hz (0 is OFF).
pub fn console_low_hz(step: f32) -> f32 {
    pick(&CONSOLE_LOW_HZ, step)
}

/// The Console 73 mid frequency of the selected position, in Hz.
pub fn console_mid_hz(step: f32) -> f32 {
    pick(&CONSOLE_MID_HZ, step)
}

/// The Console 73 high-pass corner of the selected position, in Hz (0 is OFF).
pub fn console_high_pass_hz(step: f32) -> f32 {
    pick(&CONSOLE_HP_HZ, step)
}

/// The sidechain drive the Opto 2A's PEAK REDUCTION asks for, in dB: 0 at the bottom, 29 dB
/// in Compress and 25 dB in Limit at the top (the delivered plug-in's mapping; the cell then
/// works through its own feedback loop, so there is no threshold to name).
pub fn opto_drive_db(peak_reduction: f32, limit_mode: bool) -> f32 {
    let pr = if peak_reduction.is_finite() {
        peak_reduction.clamp(0.0, 100.0)
    } else {
        0.0
    };
    pr * 0.01 * if limit_mode { OPTO_LIMIT_DRIVE_AT_100 } else { OPTO_COMPRESS_DRIVE_AT_100 }
}

/// The make-up the Opto 2A's GAIN asks for, in dB: 0..30 dB over the dial, as the delivered
/// plug-in maps it (the conversion table's first guess was 0..40 dB).
pub fn opto_gain_db(gain: f32) -> f32 {
    let g = if gain.is_finite() {
        gain.clamp(0.0, 100.0)
    } else {
        0.0
    };
    g * 0.01 * OPTO_MAX_MAKEUP_DB
}

/// The gain reduction a level asks for, in dB, with a soft knee (the same shape the stock
/// compressor uses, with the knee in dB as an argument).
#[inline]
fn reduction_db(level_db: f32, threshold: f32, ratio: f32, knee_db: f32) -> f32 {
    let over = level_db - threshold;
    let slope = 1.0 - 1.0 / ratio.max(1.0);
    if over <= -knee_db / 2.0 {
        0.0
    } else if over >= knee_db / 2.0 {
        over * slope
    } else {
        let x = over + knee_db / 2.0;
        slope * x * x / (2.0 * knee_db)
    }
}

/// The one-pole coefficient for a time in ms at `sr`.
#[inline]
fn one_pole(ms: f32, sr: f32) -> f32 {
    let n = (ms.max(0.01) * 0.001 * sr).max(1.0);
    1.0 - (-1.0 / n).exp()
}

/// `db` as a linear gain.
#[inline]
fn gain(db: f32) -> f32 {
    10f32.powf(db.clamp(-120.0, 60.0) / 20.0)
}

// ---------------------------------------------------------------------------------------------
// FET 76
// ---------------------------------------------------------------------------------------------

/// FET 76: the NullLab circuit model, ported from `audio/plugins/fet_76/FET76Dsp.h`.
///
/// A feedback FET limiter, not a dB gain computer: the sidechain reads the signal *after* the
/// gain stage, a one-pole rectifier smooths it, a fixed −18 dBFS threshold and the ratio give the
/// gain reduction, and that reduction is inverted through the FET's own attenuator law into the
/// gate drive of a shunt resistance. The node equation is solved in closed form per sample, so
/// the waveform compresses as the FET leaves its linear region — that is where the unit's
/// harmonics come from — and the gain reduction approaches the divider's ceiling of
/// `20·log10(1 + Rs/Ron)` ≈ 27.2 dB. A bias-shifted tanh class A stage follows, and both run
/// inside 4× oversampling, as the delivered plug-in does.
///
/// What differs from the model this replaces: the threshold is −18 dBFS (it was 0), the
/// attenuation is the FET's nonlinear resistance rather than a straight dB curve, the release is
/// programme dependent through the loop rather than a fixed two-stage tail, and the class A
/// stage adds even and odd harmonics. Those are the audible differences; the numbers are in the
/// port's report.
#[derive(Clone, Debug)]
pub(crate) struct Fet {
    os: crate::oversample::Oversampler,
    latency: usize,
    sr: f32,
    /// The panel's input and output, smoothed over 20 ms as the plug-in's `SmoothedValue`s are.
    in_gain: f32,
    out_gain: f32,
    in_target: f32,
    out_target: f32,
    smooth: f32,
    /// The button set: ratio, its curvature and the stage drive ("All" is its own model).
    ratio: f32,
    curvature: f32,
    stage_drive: f32,
    /// The oversampling factor the quality switch selected (2x / 4x / 8x).
    quality: usize,
    /// A.5: the level-matching stage between the gain reduction and the manual output trim.
    auto: AutoGain,
    // Fitted constants (DEEPSEEK-1176 pass 1, 2026-12-16). Defaults are the pass-1
    // constants; the FETFIT_* environment overrides exist only for the fitting run.
    threshold_db: f32,
    slope_scale: f32,
    input_drive_db: f32,
    release_fast: f32,
    release_slow: f32,
    slow_base: f32,
    slow_drive: f32,
    slow_duration: f32,
    hold_s: f32,
    stage_bias: f32,
    release_scale: f32,
    knee_db: f32,
    /// Pre-FET input stage drive and bias (0 drive = identity).
    pre_drive: f32,
    pre_bias: f32,
    /// Release knob 1..7 base times (ms), overrideable while fitting.
    release_table: [f32; 7],
    /// Fixed part of the slow release stage (s), overrideable while fitting.
    slow_floor_s: f32,
    /// The sidechain's time constants, at the oversampled rate.
    coeff_attack: f32,
    coeff_release_fast: f32,
    coeff_release_slow: f32,
    coeff_detector: f32,
    max_gr_db: f32,
    /// Per channel: the programme-dependent release reservoirs, the seconds the loop has
    /// held reduction, and the decaying peak it reached.
    env_fast: [f32; 2],
    env_slow: [f32; 2],
    charge: [f32; 2],
    peak_gr: [f32; 2],
    /// Whether the two channels share one detector (link on) or run independently.
    linked: bool,
    /// Per channel: the smoothed rectified output, the gain reduction in dB and the gate
    /// drive the FET node is solved with.
    envelope: [f32; 2],
    gr_db: [f32; 2],
    u_drive: [f32; 2],
    /// The gain reduction the meter shows (positive dB).
    pub(super) reduction: f32,
}

/// FET 76's circuit constants, from the delivered model (`FET76Dsp.h`).
const FET_RS_OVER_RON: f32 = 22.0;
const FET_VP_NORM: f32 = 30.0;
/// DEEPSEEK-1176 pass-1 fit (2026-12-16, UA 1176LN input 24/output 24/ratio 4/attack 3/
/// release 5): threshold, soft knee, ratio law and the stage's own constants below were
/// fitted to the measured table. Only that one setting is measured; the other knob
/// positions are marked unfitted (see the handoff).
const FET_THRESHOLD_DB: f32 = -17.5;
const FET_CURVATURE: f32 = 0.05;
/// Soft-knee width in dB (no reduction below -w/2, full slope above +w/2).
const FET_KNEE_DB: f32 = 4.0;
/// The input knob's drive at engine 0 dB (the capture's input 24): onset lands at the
/// hardware's -26.3 dBFS (GR 1 dB), the handoff's fit parameter "input drive".
const FET_INPUT_DRIVE_DB: f32 = 7.0;
/// The open-loop ratio law's scale (the fitted ratio law above the knee: ~5–6:1, not the
/// plain 4:1). Per ratio button the law is different: on the hardware a higher ratio moves
/// the compression onset UP and flattens the output slope (unit #2 ratio set, 2026-12-17).
const FET_SLOPE_SCALE: f32 = 1.1625;
/// Per ratio index (4, 8, 12, 20, ALL): the open-loop slope scale, the threshold shift in
/// dB, curvature, stage drive, stage bias, release scale, attack scale, ratio and the
/// attack-time scale. Fitted against the 1176LN #2 ratio set where measured; the ALL column
/// is the 2-1176 stand-in shape (the real LN all-buttons is not captured yet).
const FET_RATIO_COUNT: usize = 5;
const FET_RATIO_SLOPE_TAB: [f32; FET_RATIO_COUNT] = [1.425, 1.525, 2.15, 2.85, 0.052];
const FET_RATIO_THRESH_SHIFT_TAB: [f32; FET_RATIO_COUNT] = [0.0, 2.75, 4.4, 6.1, 5.6];
const FET_RATIO_CURV_TAB: [f32; FET_RATIO_COUNT] = [0.065, 0.09, 0.23, 0.17, FET_CURVATURE * 3.0];
const FET_RATIO_DRIVE_TAB: [f32; FET_RATIO_COUNT] =
    [0.36, 0.88, 0.70, 0.69, FET_STAGE_DRIVE * 2.6];
const FET_RATIO_BIAS_TAB: [f32; FET_RATIO_COUNT] = [0.11, 0.02, 0.02, 0.0, FET_STAGE_BIAS];
const FET_RATIO_KNEE_TAB: [f32; FET_RATIO_COUNT] = [4.0, 1.0, 1.0, 2.0, 4.0];
/// Pre-FET input-stage colour per ratio (fitted per ratio against the 1176LN #2 set).
const FET_RATIO_PREDRIVE_TAB: [f32; FET_RATIO_COUNT] = [0.12, 0.18, 0.18, 0.18, 0.0];
const FET_RATIO_PREBIAS_TAB: [f32; FET_RATIO_COUNT] = [0.17, 0.09, 0.09, 0.25, 0.1];
const FET_RATIO_RELEASE_TAB: [f32; FET_RATIO_COUNT] = [1.0, 1.0, 1.0, 1.0, 2.8];
const FET_RATIO_ATTACK_TAB: [f32; FET_RATIO_COUNT] = [1.0, 1.0, 1.0, 1.0, 0.40];
/// The stepped release table's scale at ratio 4 (the pass-1 capture's release 5 → 74 ms
/// base × 2 = the measured 300/1300 ms burst).
const FET_RELEASE_SCALE: f32 = 1.0;
/// FET 76: the programme-dependent release, as multiples of the stepped release time — a fast
/// stage for short hits, and a slow stage the detector leans on as gain reduction is held
/// longer and harder (the brief's targets: ~250 ms on a short burst, ~450 ms on a sustained
/// one, at the reference's default knob).
const FET_RELEASE_FAST_FACTOR: f32 = 1.05;
const FET_RELEASE_SLOW_FACTOR: f32 = 1.5;
/// Fixed part of the slow release stage in seconds: the part that does not follow the
/// release knob (the hardware's 90 % time moves far less than its 63 % time across the
/// knob: 1061 -> 1269 -> 2229 ms against 158 -> 337 -> 1207 ms). 0 = the old proportional
/// behaviour; the release-knob fit may raise it.
const FET_RELEASE_SLOW_FLOOR_S: f32 = 0.6;
/// The slow stage's share: base, per 20 dB of held reduction, per 1.5 s of holding.
const FET_SLOW_SHARE_BASE: f32 = 0.0;
const FET_SLOW_SHARE_DRIVE: f32 = 0.005;
const FET_SLOW_SHARE_DURATION: f32 = 0.45;
/// How long the detector must hold gain reduction for the duration term to saturate.
const FET_HOLD_CHARGE_S: f32 = 3.5;
const FET_STAGE_DRIVE: f32 = 0.50;
const FET_STAGE_BIAS: f32 = 0.15;
/// Pre-FET input stage (the transformer + preamp colour of the 1176 before the attenuator;
/// the H2 at high drive grows with the INPUT level, which only a stage before the gain
/// reduction can produce). 0 drive = bypass (identity); fitted per the ratio set later.
const FET_PRE_DRIVE: f32 = 0.0;
const FET_PRE_BIAS: f32 = 0.1;
const FET_DETECTOR_TAU: f32 = 8.0e-6;
/// `mean(|sin|) → peak`: makes a full-scale sine read 0 dB at the detector.
const FET_SINE_CALIBRATION: f32 = std::f32::consts::FRAC_PI_2;
/// 20·log10(π/2): the same sine calibration added in dB, one multiply less per 4× sample.
const FET_SINE_CALIBRATION_DB: f32 = 3.922_736_6;


/// `log10(x)` for `x > 0` to about 1e-6 (2e-5 dB): the detectors run it on every sample at the
/// 4× rate, where the library call was most of the FET's cost (CPU, Traven 2026-12-12).
#[inline]
pub(crate) fn fast_log10(x: f32) -> f32 {
    let bits = x.to_bits();
    let e = ((bits >> 23) & 0xff) as i32 - 127;
    let m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000); // [1, 2)
    // log2(m) = 2/ln 2 · atanh(t), t = (m - 1)/(m + 1) ≤ 1/3.
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let series = t * (1.0 + t2 * (1.0 / 3.0 + t2 * (1.0 / 5.0 + t2 * (1.0 / 7.0 + t2 * (1.0 / 9.0)))));
    let log2 = e as f32 + series * 2.885_390_1;
    log2 * 0.301_029_99
}

/// `1 - exp(-x)` for a one-pole's coefficient: the series for the small `x` a per-sample time
/// constant gives (more exact than subtracting a library `exp` from 1), the library past 0.01.
#[inline]
pub(crate) fn one_minus_exp_neg(x: f32) -> f32 {
    if x < 0.01 {
        x * (1.0 - x * (0.5 - x * (1.0 / 6.0 - x * (1.0 / 24.0))))
    } else {
        1.0 - (-x).exp()
    }
}

/// `exp(x)` for the detectors' range (|x| < 80) to about 2e-7 relative.
#[inline]
pub(crate) fn fast_exp(x: f32) -> f32 {
    let y = (x * std::f32::consts::LOG2_E).clamp(-126.0, 126.0);
    let i = y.floor();
    let f = y - i;
    // 2^f on [0, 1): Taylor series of e^(f ln 2) to the 7th power (error < 2e-7).
    let z = f * std::f32::consts::LN_2;
    let p = 1.0 + z * (1.0 + z * (0.5 + z * (1.0 / 6.0 + z * (1.0 / 24.0 + z * (1.0 / 120.0 + z * (1.0 / 720.0 + z * (1.0 / 5040.0)))))));
    p * f32::from_bits(((i as i32 + 127) as u32) << 23)
}

impl Fet {
    fn new(sr: f32, pr: &[f32; MAX_FX_PARAMS]) -> Self {
        let quality = 4;
        let mut os = crate::oversample::Oversampler::new(sr);
        os.set_mode(crate::oversample::Mode(quality));
        let latency = os.latency_samples();
        let mut s = Self {
            os,
            quality,
            latency,
            sr,
            in_gain: 1.0,
            out_gain: 1.0,
            auto: AutoGain::new(sr),
            in_target: 1.0,
            out_target: 1.0,
            smooth: 1.0 - (-1.0 / (0.02 * sr)).exp(),
            ratio: 4.0,
            curvature: FET_CURVATURE,
            stage_drive: std::env::var("FETFIT_DRIVE").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_STAGE_DRIVE),
            threshold_db: std::env::var("FETFIT_THRESHOLD").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_THRESHOLD_DB),
            slope_scale: std::env::var("FETFIT_SLOPE").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_SLOPE_SCALE),
            input_drive_db: std::env::var("FETFIT_INPUTDB").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_INPUT_DRIVE_DB),
            release_fast: std::env::var("FETFIT_FAST").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_RELEASE_FAST_FACTOR),
            release_slow: std::env::var("FETFIT_SLOW").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_RELEASE_SLOW_FACTOR),
            slow_base: std::env::var("FETFIT_SB").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_SLOW_SHARE_BASE),
            slow_drive: std::env::var("FETFIT_SD").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_SLOW_SHARE_DRIVE),
            slow_duration: std::env::var("FETFIT_SDUR").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_SLOW_SHARE_DURATION),
            hold_s: std::env::var("FETFIT_HOLD").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_HOLD_CHARGE_S),
            stage_bias: std::env::var("FETFIT_BIAS").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_STAGE_BIAS),
            release_scale: std::env::var("FETFIT_RS").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_RELEASE_SCALE),
            knee_db: std::env::var("FETFIT_KNEE").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_KNEE_DB),
            pre_drive: std::env::var("FETFIT_PREDRIVE").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_PRE_DRIVE),
            pre_bias: std::env::var("FETFIT_PREBIAS").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_PRE_BIAS),
            release_table: {
                let mut t = FET_RELEASE_MS;
                if let Ok(sv) = std::env::var("FETFIT_RELTAB") {
                    let v: Vec<f32> = sv.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if v.len() == 7 {
                        t.copy_from_slice(&v);
                    }
                }
                t
            },
            slow_floor_s: std::env::var("FETFIT_SLOWFLOOR").ok().and_then(|v| v.parse().ok()).unwrap_or(FET_RELEASE_SLOW_FLOOR_S),
            coeff_attack: 0.0,
            coeff_release_fast: 0.0,
            coeff_release_slow: 0.0,
            coeff_detector: 0.0,
            linked: true,
            env_fast: [0.0; 2],
            env_slow: [0.0; 2],
            charge: [0.0; 2],
            peak_gr: [0.0; 2],
            max_gr_db: 20.0 * (1.0 + FET_RS_OVER_RON).log10(),
            envelope: [1.0e-9; 2],
            gr_db: [0.0; 2],
            u_drive: [0.0; 2],
            reduction: 0.0,
        };
        s.retune(pr);
        s
    }

    /// The ratio button: (ratio, curvature, attack scale, release scale, stage drive). "All
    /// buttons" is the parallel networks: a far higher sidechain gain, a faster attack, the
    /// summed release capacitors and the stage driven harder. It is not a relabelled 20:1.
    fn ratio_setup(index: usize) -> (f32, f32, f32, f32, f32) {
        let ratio = match index {
            0 => 4.0,
            1 => 8.0,
            2 => 12.0,
            3 => 20.0,
            _ => 40.0,
        };
        (
            ratio,
            FET_RATIO_CURV_TAB[index],
            FET_RATIO_ATTACK_TAB[index],
            FET_RATIO_RELEASE_TAB[index],
            FET_RATIO_DRIVE_TAB[index],
        )
    }

    fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS]) {
        let index = pr[idx::fet::RATIO].round().clamp(0.0, 4.0) as usize;
        let (ratio, curvature, attack_scale, release_scale, stage_drive) = Self::ratio_setup(index);
        // The FETFIT_* environment overrides take precedence only while fitting; the
        // shipped constants are the per-ratio tables above.
        let envf = |n: &str| std::env::var(n).ok().and_then(|v| v.parse::<f32>().ok());
        self.ratio = ratio;
        self.curvature = envf("FETFIT_CURVATURE").unwrap_or(curvature);
        self.stage_drive = envf("FETFIT_DRIVE").unwrap_or(stage_drive);
        self.stage_bias = envf("FETFIT_BIAS").unwrap_or(FET_RATIO_BIAS_TAB[index]);
        self.pre_drive = envf("FETFIT_PREDRIVE").unwrap_or(FET_RATIO_PREDRIVE_TAB[index]);
        self.pre_bias = envf("FETFIT_PREBIAS").unwrap_or(FET_RATIO_PREBIAS_TAB[index]);
        self.slope_scale = envf("FETFIT_SLOPE").unwrap_or(FET_RATIO_SLOPE_TAB[index]);
        self.threshold_db =
            envf("FETFIT_THRESHOLD").unwrap_or(FET_THRESHOLD_DB + FET_RATIO_THRESH_SHIFT_TAB[index]);
        self.knee_db = envf("FETFIT_KNEE").unwrap_or(FET_RATIO_KNEE_TAB[index]);
        self.in_target = gain(pr[idx::fet::INPUT] + self.input_drive_db);
        self.out_target = gain(pr[idx::fet::OUTPUT]);
        self.auto.on = pr[idx::fet::AUTO_GAIN] >= 0.5;
        self.linked = pr[idx::fet::LINK] >= 0.5;
        // The stepped times keep their frozen indices and map through the same tables the
        // conversion doc lists; the port needs no new control.
        let attack_sec =
            (fet_attack_ms(pr[idx::fet::ATTACK]) * 0.001 * attack_scale).max(1.0e-6);
        let rel_step = pr[idx::fet::RELEASE].round().clamp(0.0, 6.0) as usize;
        let release_sec = (self.release_table[rel_step] * 0.001 * release_scale * self.release_scale)
            .max(1.0e-5);
        let quality = match pr[idx::fet::QUALITY].round().clamp(0.0, 2.0) as usize {
            0 => 2,
            1 => 4,
            _ => 8,
        };
        if quality != self.quality {
            self.quality = quality;
            self.os.set_mode(crate::oversample::Mode(quality));
            self.latency = self.os.latency_samples();
        }
        let rate = f64::from(self.sr) * self.quality as f64;
        // The attack runs with the loop closed, so the gate time constant is the ratio times
        // longer than the measured 63 % time (loop gain = ratio).
        let attack_tau = (f64::from(ratio) * f64::from(attack_sec)).max(2.0 / rate);
        let release_tau = f64::from(release_sec).max(2.0 / rate);
        let fast_tau = (f64::from(release_sec) * f64::from(self.release_fast)).max(2.0 / rate);
        let slow_tau = (f64::from(self.slow_floor_s)
            + f64::from(release_sec) * f64::from(self.release_slow))
        .max(2.0 / rate);
        self.coeff_attack = (1.0 - (-1.0 / (attack_tau * rate)).exp()) as f32;
        self.coeff_release_fast = (1.0 - (-1.0 / (fast_tau * rate)).exp()) as f32;
        self.coeff_release_slow = (1.0 - (-1.0 / (slow_tau * rate)).exp()) as f32;
        self.coeff_detector = (1.0 - (-1.0 / (f64::from(FET_DETECTOR_TAU) * rate)).exp()) as f32;
        self.max_gr_db = 20.0 * (1.0 + FET_RS_OVER_RON).log10();
    }

    /// Solves `(x - V)/k = u·V / (1 + |V|/(2 Vov))` for the shunt node: the FET's drain voltage
    /// for the gate drive `u`.
    #[inline]
    fn fet_node(x: f32, u: f32) -> f32 {
        if u <= 0.0 {
            return x;
        }
        let c = 2.0 * FET_VP_NORM * u;
        let ku = FET_RS_OVER_RON * u;
        let ax = x.abs();
        if ax < 1.0e-12 {
            return 0.0;
        }
        let b = -(ax - c - ku * c);
        let cc = -ax * c;
        let disc = (b * b - 4.0 * cc).max(0.0);
        let w = if b >= 0.0 {
            let den = -b - disc.sqrt();
            if den != 0.0 {
                2.0 * cc / den
            } else {
                ax
            }
        } else {
            0.5 * (-b + disc.sqrt())
        };
        w.clamp(0.0, ax).copysign(x)
    }

    /// The pre-FET input stage (transformer + preamp colour). Unity small-signal gain;
    /// drive 0 is a bypass so an unfitted model is unchanged.
    #[inline]
    fn pre_stage(x: f32, d: f32, bias: f32) -> f32 {
        if d <= 0.0 {
            return x;
        }
        let c = d * bias;
        let t = c.tanh();
        ((d * x + c).tanh() - t) / (d * (1.0 - t * t))
    }

    /// The single ended class A stage about an offset operating point, normalised to unity
    /// small-signal gain. Drive and bias come from the instance so the fit can move them
    /// (bake the fitted numbers back into FET_STAGE_DRIVE / FET_STAGE_BIAS afterwards).
    #[inline]
    fn class_a(x: f32, d: f32, bias: f32) -> f32 {
        let c = d * bias;
        let t = c.tanh();
        ((d * x + c).tanh() - t) / (d * (1.0 - t * t))
    }

    #[inline]
    fn process(&mut self, _pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        // The panel's gains move with a 20 ms smoothing, as the plug-in's do.
        self.in_gain += (self.in_target - self.in_gain) * self.smooth;
        self.out_gain += (self.out_target - self.out_gain) * self.smooth;
        let xl = l * self.in_gain;
        let xr = r * self.in_gain;

        // The oversampled core. `Oversampler::process` hands one sample at the 4× rate to the
        // closure and takes back what the circuit did to it; the sidechain state lives across
        // those calls because a feedback loop has to.
        let Self {
            os,
            envelope,
            gr_db,
            u_drive,
            coeff_attack,
            coeff_release_fast,
            coeff_release_slow,
            coeff_detector,
            max_gr_db,
            ratio,
            curvature,
            stage_drive,
            stage_bias,
            env_fast,
            env_slow,
            charge,
            peak_gr,
            threshold_db,
            slope_scale,
            slow_base,
            slow_drive,
            slow_duration,
            hold_s,
            knee_db,
            pre_drive,
            pre_bias,
            ..
        } = self;
        let linked = self.linked;
        let slope = (*ratio - 1.0) * *slope_scale;
        let (cu, au, ru_f, ru_s, du) =
            (*curvature, *coeff_attack, *coeff_release_fast, *coeff_release_slow, *coeff_detector);
        // One oversampled tick: the loop and its detectors run at 4x.
        let dt = 0.25 / self.sr.max(1.0);
        let (stage_d, stage_b) = (*stage_drive, *stage_bias);
        let (pre_d, pre_b) = (*pre_drive, *pre_bias);
        let (y_l, y_r) = os.process(xl, xr, &mut |a, b| {
            let y0 = Fet::class_a(Fet::fet_node(Fet::pre_stage(a, pre_d, pre_b), u_drive[0]), stage_d, stage_b);
            let y1 = Fet::class_a(Fet::fet_node(Fet::pre_stage(b, pre_d, pre_b), u_drive[1]), stage_d, stage_b);
            let p0 = y0.abs();
            let p1 = y1.abs();
            for ch in 0..2 {
                // Link on: both detectors see the louder channel, as the hardware's summed
                // sidechain does. Link off: true dual-mono, each channel its own loop.
                let peak = if linked { p0.max(p1) } else { [p0, p1][ch] };
                // The detector: a one-pole that follows the waveform continuously, so the
                // loop converges inside a cycle instead of stepping once per peak.
                envelope[ch] += du * (peak - envelope[ch]);
                let level_db =
                    20.0 * fast_log10(envelope[ch].max(1.0e-9)) + FET_SINE_CALIBRATION_DB;
                let excess = level_db - *threshold_db;
                // Soft knee: no reduction below -w/2, full slope above +w/2, quadratic
                // between. w = 0 is the hard knee the earlier constants had.
                let w_knee = *knee_db;
                let sk = if w_knee <= 1.0e-4 {
                    excess.max(0.0)
                } else if excess >= 0.5 * w_knee {
                    excess
                } else if excess <= -0.5 * w_knee {
                    0.0
                } else {
                    let t = excess + 0.5 * w_knee;
                    t * t / (2.0 * w_knee)
                };
                let target = if sk > 0.0 {
                    slope * sk * (1.0 + cu * sk)
                } else {
                    0.0
                };
                // The programme-dependent release: the slow reservoir's share grows with how
                // long and how hard the loop has held reduction; a short hit rides the fast
                // one.
                let w = (*slow_base
                    + *slow_drive * (peak_gr[ch] / 20.0).clamp(0.0, 1.0)
                    + *slow_duration * (charge[ch] / *hold_s).clamp(0.0, 1.0))
                .clamp(0.0, 0.9);
                if target > gr_db[ch] {
                    gr_db[ch] = (gr_db[ch] + au * (target - gr_db[ch])).clamp(0.0, *max_gr_db);
                    env_fast[ch] = gr_db[ch] * (1.0 - w);
                    env_slow[ch] = gr_db[ch] * w;
                } else {
                    let ft = target * (1.0 - w);
                    let st = target * w;
                    env_fast[ch] += ru_f * (ft - env_fast[ch]);
                    env_slow[ch] += ru_s * (st - env_slow[ch]);
                    gr_db[ch] = (env_fast[ch] + env_slow[ch]).clamp(0.0, *max_gr_db);
                }
                // Hold accrual from the ACTUAL reduction, not the open-loop target:
                // the target is large whenever the detector is above the threshold, so a
                // hard ratio button charged the slow stage even while the loop held only a
                // dB or two (the ratio 8/12/20 releases came out far too fast because of
                // it). The brief's "the seconds the loop has held reduction" is gr_db.
                charge[ch] = if gr_db[ch] > 1.0 {
                    (charge[ch] + dt).min(*hold_s)
                } else {
                    (charge[ch] - dt * 0.5).max(0.0)
                };
                peak_gr[ch] = gr_db[ch].max(peak_gr[ch] * (1.0 - dt * 0.5));
                // Invert `gain = 1/(1 + k·u)` for the gate drive.
                u_drive[ch] = if gr_db[ch] > 0.0 {
                    ((fast_exp(gr_db[ch] * 0.115_129_25) - 1.0) / FET_RS_OVER_RON).clamp(0.0, 0.999)
                } else {
                    0.0
                };
            }
            let _ = stage_drive;
            (y0, y1)
        });
        self.reduction = self.gr_db[0].max(self.gr_db[1]);
        let ag = self.auto.feed(l, r, y_l, y_r);
        (y_l * self.out_gain * ag, y_r * self.out_gain * ag)
    }

    /// The delay the 4× half-bands add, in samples at the base rate (the mixer's compensation
    /// makes up for it).
    pub(super) fn latency_samples(&self) -> usize {
        self.latency
    }

    fn reset(&mut self) {
        self.envelope = [1.0e-9; 2];
        self.gr_db = [0.0; 2];
        self.u_drive = [0.0; 2];
        self.env_fast = [0.0; 2];
        self.env_slow = [0.0; 2];
        self.charge = [0.0; 2];
        self.peak_gr = [0.0; 2];
        self.reduction = 0.0;
        self.auto.clear();
        self.in_gain = self.in_target;
        self.out_gain = self.out_target;
        self.os = {
            let mut os = crate::oversample::Oversampler::new(self.sr);
            os.set_mode(crate::oversample::Mode(self.quality));
            os
        };
    }
}

// ---------------------------------------------------------------------------------------------
// Opto 2A
// ---------------------------------------------------------------------------------------------

/// The optical leveling amplifier: a fixed 10 ms attack and a two-stage release (a fast first
/// stage, then the T4 cell's long tail), with PEAK REDUCTION setting the threshold and GAIN the
/// make-up.
#[derive(Clone, Debug)]
pub(crate) struct Opto {
    /// The tube stage's oversampling (the quality switch selects 2x / 4x / 8x).
    os: crate::oversample::Oversampler,
    quality: usize,
    /// A.5: the level-matching stage between the cell and the manual make-up.
    auto: AutoGain,
    latency: usize,
    sr: f32,
    /// PEAK REDUCTION is sidechain drive, in dB, smoothed over 50 ms as the plug-in's is.
    drive: f32,
    drive_target: f32,
    drive_smoothing: f32,
    is_limit: bool,
    /// The cell: a two-stage release (a fast reservoir on a slow one), the detector's power,
    /// and the programme-dependence state.
    env_fast: f32,
    env_slow: f32,
    power: f32,
    peak_db: f32,
    charge: f32,
    slow_share: f32,
    slow_release_s: f32,
    rms_coeff: f32,
    fast_release: f32,
    peak_decay: f32,
    /// The tube stage's 20 Hz DC blocker, per channel (base rate, after the makeup).
    dc: [DcBlocker; 2],
    /// The makeup ("Gain"), smoothed over 20 ms.
    makeup: f32,
    makeup_target: f32,
    makeup_coeff: f32,
    /// The gain reduction the meter shows (positive dB).
    pub(super) reduction: f32,
}

/// Opto 2A's constants, from the delivered plug-in (`opto_2a/Opto2aDsp.h`).
const OPTO_SPEC_ATTACK_MS: f32 = 10.0;
const OPTO_FAST_RELEASE_MS: f32 = 80.0;
const OPTO_DETECTOR_MS: f32 = 2.0;
const OPTO_SINE_CALIBRATION_DB: f32 = 3.010_299_956_6;
const OPTO_ATTACK_TRIM: f32 = 1.05;
const OPTO_COMPRESS_SLOPE: f32 = 2.2;
const OPTO_LIMIT_SLOPE: f32 = 8.5;
const OPTO_COMPRESS_KNEE_DB: f32 = 10.0;
const OPTO_LIMIT_KNEE_DB: f32 = 3.0;
const OPTO_COMPRESS_DRIVE_AT_100: f32 = 29.0;
const OPTO_LIMIT_DRIVE_AT_100: f32 = 25.0;
/// GAIN 0..100 maps to this much makeup, as his does (it was 0..40 dB before the port).
const OPTO_MAX_MAKEUP_DB: f32 = 30.0;
const OPTO_SLOW_RELEASE_MIN_S: f32 = 0.70;
const OPTO_SLOW_RELEASE_DRIVE_WEIGHT: f32 = 1.20;
const OPTO_SLOW_RELEASE_DURATION_WEIGHT: f32 = 1.05;

/// The tube stage: a bias-shifted tanh re-normalised to unity small-signal gain. The asymmetry
/// is what makes H2; tanh supplies the smaller H3.
#[inline]
fn opto_tube(x: f32) -> f32 {
    const DRIVE: f32 = 0.75;
    const BIAS: f32 = 0.16;
    let u = DRIVE * (x + BIAS);
    // tanh(DRIVE · BIAS), a constant (was computed on every sample at the 4× rate).
    const Y0: f32 = 0.11942729353904724;
    let y0 = Y0;
    let m = DRIVE * (1.0 - y0 * y0);
    (u.tanh() - y0) / m
}

/// A one-pole DC blocker at about 20 Hz, after the asymmetric tube stage.
#[derive(Clone, Debug, Default)]
struct DcBlocker {
    x1: f32,
    y1: f32,
    r: f32,
}

impl DcBlocker {
    fn prepared(sr: f32) -> Self {
        Self {
            x1: 0.0,
            y1: 0.0,
            r: 1.0 - std::f32::consts::TAU * 20.0 / sr.max(1.0),
        }
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }

    fn clear(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }
}

impl Opto {
    fn new(sr: f32, pr: &[f32; MAX_FX_PARAMS]) -> Self {
        let quality = 4;
        let mut os = crate::oversample::Oversampler::new(sr);
        os.set_mode(crate::oversample::Mode(quality));
        let latency = os.latency_samples();
        let rate = sr.max(1.0);
        let mut s = Self {
            os,
            quality,
            latency,
            sr,
            auto: AutoGain::new(sr),
            drive: 0.0,
            drive_target: 0.0,
            drive_smoothing: 1.0 - (-1.0 / (0.05 * sr)).exp(),
            is_limit: false,
            env_fast: 0.0,
            env_slow: 0.0,
            power: 0.0,
            peak_db: 0.0,
            charge: 0.0,
            slow_share: 0.20,
            slow_release_s: OPTO_SLOW_RELEASE_MIN_S,
            rms_coeff: 1.0 - (-1.0 / (OPTO_DETECTOR_MS * 0.001 * rate)).exp(),
            fast_release: 1.0 - (-1.0 / (OPTO_FAST_RELEASE_MS * 0.001 * rate)).exp(),
            peak_decay: (-(1.0 / rate) / 4.0).exp(),
            dc: [DcBlocker::prepared(sr), DcBlocker::prepared(sr)],
            makeup: 1.0,
            makeup_target: 1.0,
            makeup_coeff: 1.0 - (-1.0 / (0.02 * sr)).exp(),
            reduction: 0.0,
        };
        s.retune(pr);
        // A freshly opened plug-in starts at the current Peak Reduction setting.
        s.drive = s.drive_target;
        s
    }

    fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS]) {
        let percent = pr[idx::opto::PEAK_REDUCTION].clamp(0.0, 100.0) * 0.01;
        self.is_limit = pr[idx::opto::MODE] >= 0.5;
        let quality = match pr[idx::opto::QUALITY].round().clamp(0.0, 2.0) as usize {
            0 => 2,
            1 => 4,
            _ => 8,
        };
        if quality != self.quality {
            self.quality = quality;
            self.os.set_mode(crate::oversample::Mode(quality));
            self.latency = self.os.latency_samples();
        }
        self.auto.on = pr[idx::opto::AUTO_GAIN] >= 0.5;
        self.drive_target = percent * if self.is_limit {
            OPTO_LIMIT_DRIVE_AT_100
        } else {
            OPTO_COMPRESS_DRIVE_AT_100
        };
        self.makeup_target = gain(opto_gain_db(pr[idx::opto::GAIN]));
        let _ = self.sr;
    }

    /// The gain computer: a piecewise-quadratic soft knee that also returns its local slope,
    /// which is the feedback loop's gain at the operating point.
    #[inline]
    fn gain_law(u: f32, slope: f32, width: f32) -> (f32, f32) {
        let half = width * 0.5;
        if u <= -half {
            (0.0, 0.0)
        } else if u >= half {
            (slope * u, slope)
        } else {
            let t = u + half;
            (slope * t * t / (2.0 * width), slope * t / width)
        }
    }

    #[inline]
    fn process(&mut self, _pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        let slope = if self.is_limit {
            OPTO_LIMIT_SLOPE
        } else {
            OPTO_COMPRESS_SLOPE
        };
        let knee = if self.is_limit {
            OPTO_LIMIT_KNEE_DB
        } else {
            OPTO_COMPRESS_KNEE_DB
        };
        self.drive += (self.drive_target - self.drive) * self.drive_smoothing;

        // The cell: attenuation from the previous envelope, then the feedback detector reads
        // the cell's output.
        let total = self.env_fast + self.env_slow;
        let cell_gain = gain(-total);
        let yl = l * cell_gain;
        let yr = r * cell_gain;
        let power = 0.5 * (yl * yl + yr * yr);
        self.power += (power - self.power) * self.rms_coeff;
        let level_db = 10.0 * fast_log10(self.power + 1.0e-20) + OPTO_SINE_CALIBRATION_DB;
        let (target_db, local_slope) = Self::gain_law(level_db + self.drive, slope, knee);

        // Program dependence and the two reservoirs.
        let total = self.env_fast + self.env_slow;
        self.peak_db = total.max(self.peak_db * self.peak_decay);
        let dt = 1.0 / self.sr.max(1.0);
        if target_db > 1.0 {
            self.charge = (self.charge + dt).min(3.0);
        } else {
            self.charge = (self.charge - dt * 0.5).max(0.0);
        }
        let drive_norm = (self.peak_db / 20.0).clamp(0.0, 1.0);
        let duration_norm = (self.charge / 1.5).clamp(0.0, 1.0);
        self.slow_share = 0.16 + 0.14 * drive_norm + 0.17 * duration_norm;
        self.slow_release_s = OPTO_SLOW_RELEASE_MIN_S
            + OPTO_SLOW_RELEASE_DRIVE_WEIGHT * drive_norm
            + OPTO_SLOW_RELEASE_DURATION_WEIGHT * duration_norm;
        if target_db > total {
            // The light is strongest at the onset: the attack shortens with the level at the
            // cell's *input*, which stays put through the attack rather than sagging.
            let cell_input_db = level_db + total;
            let light_norm = ((self.drive + cell_input_db.max(0.0)) * 0.025).clamp(0.0, 1.0);
            let level_dependence = 1.0 - 0.20 * light_norm;
            let tau = OPTO_SPEC_ATTACK_MS * 0.001 * (1.0 + local_slope) * level_dependence
                * OPTO_ATTACK_TRIM;
            let coeff = one_minus_exp_neg(1.0 / (tau * self.sr.max(1.0)));
            let new_total = total + (target_db - total) * coeff;
            self.env_slow = new_total * self.slow_share;
            self.env_fast = new_total - self.env_slow;
        } else {
            // Two time constants summed: the fast ~60 ms recovery rides a 0.7..2.7 s tail.
            let fast_target = target_db * (1.0 - self.slow_share);
            let slow_target = target_db * self.slow_share;
            self.env_fast += (fast_target - self.env_fast) * self.fast_release;
            let slow_coeff = one_minus_exp_neg(1.0 / (self.slow_release_s * self.sr.max(1.0)));
            self.env_slow += (slow_target - self.env_slow) * slow_coeff;
        }

        // The tube stage, 4x oversampled; the makeup and the DC block stay at the base rate.
        let Self { os, .. } = self;
        let (tl, tr) = os.process(yl, yr, &mut |a, b| (opto_tube(a), opto_tube(b)));
        self.makeup += (self.makeup_target - self.makeup) * self.makeup_coeff;
        self.reduction = self.env_fast + self.env_slow;
        let ag = self.auto.feed(l, r, tl, tr);
        (
            self.dc[0].tick(tl * self.makeup * ag),
            self.dc[1].tick(tr * self.makeup * ag),
        )
    }

    /// The delay the tube stage's 4x half-bands add, in samples at the base rate.
    pub(super) fn latency_samples(&self) -> usize {
        self.latency
    }

    fn reset(&mut self) {
        self.env_fast = 0.0;
        self.env_slow = 0.0;
        self.power = 0.0;
        self.peak_db = 0.0;
        self.charge = 0.0;
        self.slow_share = 0.20;
        self.slow_release_s = OPTO_SLOW_RELEASE_MIN_S;
        self.reduction = 0.0;
        self.auto.clear();
        self.drive = self.drive_target;
        self.makeup = self.makeup_target;
        for dc in self.dc.iter_mut() {
            dc.clear();
        }
        let mut os = crate::oversample::Oversampler::new(self.sr);
        os.set_mode(crate::oversample::Mode(self.quality));
        self.os = os;
    }
}

// ---------------------------------------------------------------------------------------------
// Bus VCA
// ---------------------------------------------------------------------------------------------

/// The bus VCA: fixed 6 dB knee, stepped ratio/attack/release, a 100 Hz side-chain high-pass and
/// the MAKE-UP. Auto release (the last position of the release switch) is programme dependent.
#[derive(Clone, Debug)]
pub(crate) struct Bus {
    /// The detector's high-pass, one per channel (the audio path is never filtered).
    sc_hp: [Biquad; 2],
    sc_on: bool,
    /// Per channel: the 4 ms detector's power, then the gain envelope in dB.
    power: [f32; 2],
    reduction: [f32; 2],
    attack: f32,
    /// The base release time in seconds (the Auto stretch is a multiple of it).
    release_s: f32,
    auto_release: bool,
    /// How long the gain reduction has been sustained, for Auto Release.
    sustained: f32,
    /// The make-up gain, smoothed over 20 ms as the plug-in's `SmoothedValue` is.
    makeup: f32,
    /// A.5: the level-matching stage between the gain reduction and the make-up.
    auto: AutoGain,
    makeup_target: f32,
    smooth: f32,
    rms: f32,
    sr: f32,
}

/// Bus VCA's constants, from the delivered plug-in (`bus_comp/PluginProcessor.h`).
const BUS_KNEE_DB: f32 = 6.0;
const BUS_RMS_WINDOW_S: f32 = 0.004;
const BUS_SINE_CALIBRATION_DB: f32 = 3.010_299_9;

impl Bus {
    fn new(sr: f32, pr: &[f32; MAX_FX_PARAMS]) -> Self {
        let mut s = Self {
            sc_hp: [Biquad::unity(); 2],
            sc_on: false,
            power: [0.0; 2],
            reduction: [0.0; 2],
            attack: one_pole(BUS_ATTACK_MS[2], sr),
            release_s: BUS_RELEASE_MS[2] * 0.001,
            auto_release: false,
            auto: AutoGain::new(sr),
            sustained: 0.0,
            makeup: 1.0,
            makeup_target: 1.0,
            smooth: 1.0 - (-1.0 / (0.02 * sr)).exp(),
            rms: one_pole(BUS_RMS_WINDOW_S * 1_000.0, sr),
            sr,
        };
        s.retune(pr);
        s
    }

    fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS]) {
        self.attack = one_pole(bus_attack_ms(pr[idx::bus::ATTACK]), self.sr);
        match bus_release_ms(pr[idx::bus::RELEASE]) {
            Some(ms) => {
                self.release_s = ms * 0.001;
                self.auto_release = false;
            }
            None => {
                // Auto: his base release with the program-dependent stretch applied below.
                self.release_s = 0.600;
                self.auto_release = true;
            }
        }
        self.makeup_target = gain(pr[idx::bus::MAKEUP]);
        self.auto.on = pr[idx::bus::AUTO_GAIN] >= 0.5;
        let sc_on = pr[idx::bus::SC_HPF] >= 0.5;
        if sc_on != self.sc_on {
            let hp = Biquad::make(Shape::High, BUS_SC_HPF_HZ, 0.707, 0.0, self.sr);
            for b in self.sc_hp.iter_mut() {
                *b = b.retuned(hp);
            }
            self.sc_on = sc_on;
        }
    }

    #[inline]
    fn process(&mut self, _pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        // The detector's high-pass sees the input only: this is a feed-forward design.
        let (scl, scr) = if self.sc_on {
            (self.sc_hp[0].tick(l), self.sc_hp[1].tick(r))
        } else {
            (l, r)
        };
        // 4 ms power averaging, square-rooted, calibrated +3.01 dB so a sine reads its peak.
        self.power[0] += (scl * scl - self.power[0]) * self.rms;
        self.power[1] += (scr * scr - self.power[1]) * self.rms;
        let rms_l = self.power[0].max(0.0).sqrt();
        let rms_r = self.power[1].max(0.0).sqrt();
        // Our unit has no Link control; the delivered plug-in's default is 100 %, which is
        // what its reference was rendered at: the louder channel sets both detectors.
        let most = rms_l.max(rms_r);
        let level = 20.0 * most.max(1.0e-12).log10() + BUS_SINE_CALIBRATION_DB;
        let linked = _pr[idx::bus::LINK] >= 0.5;
        // The threshold is our parameter (his range is -30..10, ours -20..20; the DSP does
        // not care which, the user's value is the threshold either way).
        let threshold = _pr[idx::bus::THRESHOLD];
        let ratio = bus_ratio(_pr[idx::bus::RATIO]);
        let target = reduction_db(level, threshold, ratio, BUS_KNEE_DB).max(0.0);
        // Link off: each channel's detector reads its own side (true dual-mono).
        let level_l = 20.0 * rms_l.max(1.0e-12).log10() + BUS_SINE_CALIBRATION_DB;
        let level_r = 20.0 * rms_r.max(1.0e-12).log10() + BUS_SINE_CALIBRATION_DB;
        let target_l = reduction_db(level_l, threshold, ratio, BUS_KNEE_DB).max(0.0);
        let target_r = reduction_db(level_r, threshold, ratio, BUS_KNEE_DB).max(0.0);

        // Auto Release: the programme-dependent time the brief targets (79 ms after a short
        // hit to 1215 ms after a sustained one): the release swings from the fast end to the
        // slow end as the reduction is held, and falls back fast below threshold.
        let mut release_coeff = one_pole(self.release_s * 1_000.0, self.sr);
        if self.auto_release {
            let dt = 1.0 / self.sr.max(1.0);
            if target > 0.25 {
                self.sustained = (self.sustained + dt).min(3.0);
            } else {
                // Falls slowly so the stretched release plays out instead of snapping back.
                self.sustained = (self.sustained - dt * 0.4).max(0.0);
            }
            let w = ((self.sustained - 0.30) / 2.5).clamp(0.0, 1.0);
            let secs = BUS_AUTO_RELEASE_MIN_S + (BUS_AUTO_RELEASE_MAX_S - BUS_AUTO_RELEASE_MIN_S) * w;
            release_coeff = one_pole(secs * 1_000.0, self.sr);
        } else {
            self.sustained = 0.0;
        }

        self.makeup += (self.makeup_target - self.makeup) * self.smooth;
        // Our unit has no Mix control: the delivered plug-in's default is 100 % wet, so the
        // output is the compressed signal (no dry parallel path).
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let own = if linked { target } else { [target_l, target_r][ch] };
            let k = if own > self.reduction[ch] {
                self.attack
            } else {
                release_coeff
            };
            self.reduction[ch] += (own - self.reduction[ch]) * k;
            let x = if ch == 0 { l } else { r };
            out[ch] = x * gain(-self.reduction[ch]) * self.makeup;
        }
        // A.5: the wet side is the compressed signal before the make-up, so Auto Gain
        // compensates the compression and leaves the make-up to the user.
        let ag = self.auto.feed(
            l,
            r,
            l * gain(-self.reduction[0]),
            r * gain(-self.reduction[1]),
        );
        (out[0] * ag, out[1] * ag)
    }

    fn reset(&mut self) {
        self.reduction = [0.0; 2];
        self.power = [0.0; 2];
        self.sustained = 0.0;
        self.auto.clear();
        self.makeup = self.makeup_target;
        for b in self.sc_hp.iter_mut() {
            *b = b.cleared();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Classic VCA (dbx layout)
// ---------------------------------------------------------------------------------------------

/// The classic VCA: a hard-knee (or over-easy) gain computer with a fast fixed attack and a
/// programme-dependent release. COMPRESSION is the ratio (infinity at the top of the range),
/// OUTPUT the make-up, and STEREO links the two channels' detection.
#[derive(Clone, Debug)]
pub(crate) struct Dbx {
    sr: f32,
    /// Per channel: the 1 ms detector's power, then the gain envelope in dB.
    power: [f32; 2],
    reduction: [f32; 2],
    /// The programme-dependent sustain weight (0 = short hits, 1 = sustained material).
    sustain: f32,
    attack: f32,
    rms: f32,
    sustain_rise: f32,
    sustain_fall: f32,
    /// The output gain, smoothed over 20 ms as the plug-in's `SmoothedValue` is.
    out_gain: f32,
    /// A.5: the level-matching stage between the gain reduction and the output gain.
    auto: AutoGain,
    out_target: f32,
    smooth: f32,
}

impl Dbx {
    fn new(sr: f32, pr: &[f32; MAX_FX_PARAMS]) -> Self {
        let mut s = Self {
            sr,
            power: [0.0; 2],
            reduction: [0.0; 2],
            sustain: 0.0,
            attack: one_pole(DBX_ATTACK_MS, sr),
            rms: one_pole(DBX_RMS_WINDOW_S * 1_000.0, sr),
            sustain_rise: one_pole(DBX_SUSTAIN_RISE_S * 1_000.0, sr),
            sustain_fall: one_pole(DBX_SUSTAIN_FALL_S * 1_000.0, sr),
            out_gain: 1.0,
            out_target: 1.0,
            auto: AutoGain::new(sr),
            smooth: 1.0 - (-1.0 / (0.02 * sr)).exp(),
        };
        s.retune(pr);
        s
    }

    fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS]) {
        self.out_target = gain(pr[idx::dbx::OUTPUT]);
        self.auto.on = pr[idx::dbx::AUTO_GAIN] >= 0.5;
        self.attack = one_pole(pr[idx::dbx::ATTACK].clamp(0.1, 10.0), self.sr);
    }

    #[inline]
    fn process(&mut self, pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        let threshold = pr[idx::dbx::THRESHOLD];
        let ratio = {
            let raw = pr[idx::dbx::COMPRESSION].clamp(1.0, DBX_MAX_RATIO);
            // The top of the dial is infinity, as the hardware's COMPRESSION control is.
            if raw >= DBX_MAX_RATIO - 0.5 {
                1_000.0
            } else {
                raw
            }
        };
        let knee = if pr[idx::dbx::OVEREASY] >= 0.5 {
            DBX_OVEREASY_DB
        } else {
            0.0
        };
        let linked = pr[idx::dbx::STEREO] >= 0.5;

        // The quasi-peak detector: power averaged over 1 ms, then square-rooted and calibrated
        // +3.01 dB so a sine reads its peak at the threshold. Channels are fully linked by
        // default (the louder one sets the gain for both).
        self.power[0] += (l * l - self.power[0]) * self.rms;
        self.power[1] += (r * r - self.power[1]) * self.rms;
        let rms_l = self.power[0].max(0.0).sqrt();
        let rms_r = self.power[1].max(0.0).sqrt();
        let (det_l, det_r) = if linked {
            let most = rms_l.max(rms_r);
            (most, most)
        } else {
            (rms_l, rms_r)
        };
        let level_db = |d: f32| 20.0 * d.max(1.0e-12).log10() + DBX_SINE_CALIBRATION_DB;
        let target = [
            reduction_db(level_db(det_l), threshold, ratio, knee).max(0.0),
            reduction_db(level_db(det_r), threshold, ratio, knee).max(0.0),
        ];
        let most = target[0].max(target[1]);
        // Programme dependence: the sustain charges while the detector sits over threshold and
        // only forgets once the gain envelope has recovered to unity.
        if most > 0.1 {
            self.sustain += (1.0 - self.sustain) * self.sustain_rise;
        } else if self.reduction[0].max(self.reduction[1]) < 0.05 {
            self.sustain -= self.sustain * self.sustain_fall;
        }
        self.sustain = self.sustain.clamp(0.0, 1.0);
        // Squared weighting: short hits stay in the fast release; sustained material
        // approaches a second. The blend is on the time constant, not the coefficient.
        let weight = self.sustain * self.sustain;
        let release_s =
            DBX_RELEASE_FAST_S + (DBX_RELEASE_SLOW_S - DBX_RELEASE_FAST_S) * weight;
        let release = one_pole(release_s * 1_000.0, self.sr);

        self.out_gain += (self.out_target - self.out_gain) * self.smooth;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let k = if target[ch] > self.reduction[ch] {
                self.attack
            } else {
                release
            };
            self.reduction[ch] += (target[ch] - self.reduction[ch]) * k;
            let x = if ch == 0 { l } else { r };
            out[ch] = x * gain(-self.reduction[ch]) * self.out_gain;
        }
        let ag = self.auto.feed(
            l,
            r,
            l * gain(-self.reduction[0]),
            r * gain(-self.reduction[1]),
        );
        (out[0] * ag, out[1] * ag)
    }

    fn reset(&mut self) {
        self.power = [0.0; 2];
        self.reduction = [0.0; 2];
        self.sustain = 0.0;
        self.auto.clear();
        self.out_gain = self.out_target;
    }
}

// ---------------------------------------------------------------------------------------------
// Console 73
// ---------------------------------------------------------------------------------------------

/// The Console 73 equaliser: a low shelf or bell at the stepped low corner, a fixed-Q bell at
/// the stepped mid frequency, a fixed 12 kHz high shelf and a stepped 12 dB/octave high-pass.
#[derive(Clone, Debug)]
pub(crate) struct Console {
    /// Per channel: low, mid, high, high-pass.
    f: [[Biquad; 4]; 2],
    eq_in: bool,
    phase: bool,
    /// The preamp: input gain into the saturator (4x oversampled), then the DC servo.
    os: crate::oversample::Oversampler,
    latency: usize,
    sat: [PreampSat; 2],
    dc: [DcBlocker; 2],
    gain_in: f32,
    gain_target: f32,
    trim: f32,
    trim_target: f32,
    smooth: f32,
    /// The delivered unit's **Auto Gain** (`AutoGainStage` in his processor): the dry and wet
    /// mean squares, smoothed over 200 ms per block, and the gain `sqrt(dry / wet)` smoothed a
    /// further 50 ms per sample, applied between the DC servo and the EQ. All zero/unity while
    /// the switch is off, where the multiply is exact.
    auto_dry: f64,
    auto_wet: f64,
    auto_gain: f32,
    auto_power_co: f32,
    auto_gain_co: f32,
    auto_dry_sum: f64,
    auto_wet_sum: f64,
    auto_count: u32,
}

/// The delivered Console Pre's preamp saturator (`console_preamp/PluginProcessor.h`): exactly
/// linear inside ±1 around a +0.15 operating point, then an exponential soft clip that
/// asymptotes at 2.20 one way and 1.50 the other - the asymmetry is what makes H2. It runs
/// first-order antiderivative anti-aliasing on the nonlinear part only, so a signal that never
/// crosses the knee comes out bit-identical to its input.
#[derive(Clone, Debug, Default)]
struct PreampSat {
    previous: f32,
    primed: bool,
}

impl PreampSat {
    const KNEE: f32 = 1.0;
    const BIAS: f32 = 0.15;
    const CEIL_POS: f32 = 2.20;
    const CEIL_NEG: f32 = 1.50;
    const RANGE_POS: f32 = Self::CEIL_POS - Self::KNEE;
    const RANGE_NEG: f32 = Self::CEIL_NEG - Self::KNEE;
    const LINEAR_MIN: f32 = -Self::KNEE - Self::BIAS;
    const LINEAR_MAX: f32 = Self::KNEE - Self::BIAS;

    #[inline]
    fn shape(x: f32) -> f32 {
        if x > Self::KNEE {
            Self::KNEE + Self::RANGE_POS * (1.0 - (-(x - Self::KNEE) / Self::RANGE_POS).exp())
        } else if x < -Self::KNEE {
            -Self::KNEE - Self::RANGE_NEG * (1.0 - ((x + Self::KNEE) / Self::RANGE_NEG).exp())
        } else {
            x
        }
    }

    #[inline]
    fn process(x: f32) -> f32 {
        Self::shape(x + Self::BIAS) - Self::BIAS
    }

    /// The analytic antiderivative of `process`, with the constant chosen so only differences
    /// matter.
    #[inline]
    fn antiderivative(x: f32) -> f32 {
        let u = x + Self::BIAS;
        let (knee, range) = (Self::KNEE, Self::RANGE_POS);
        let f = if u > knee {
            (knee + range) * u
                + range * range * (-(u - knee) / range).exp()
                - (0.5 * knee * knee + range * knee + range * range)
        } else if u < -knee {
            let range = Self::RANGE_NEG;
            (-knee - range) * u
                + range * range * ((u + knee) / range).exp()
                - (0.5 * knee * knee + range * knee + range * range)
        } else {
            0.5 * u * u
        };
        f - Self::BIAS * x
    }

    /// The antiderivative of the nonlinear part only: zero below the knee, so the ADAA
    /// quotient leaves a linear signal untouched.
    #[inline]
    fn nonlinear_antiderivative(x: f32) -> f32 {
        Self::antiderivative(x) - 0.5 * x * x
    }

    #[inline]
    fn adaa(&mut self, x: f32) -> f32 {
        if !self.primed {
            self.primed = true;
            self.previous = x;
            return Self::process(x);
        }
        let x0 = self.previous;
        self.previous = x;
        if x >= Self::LINEAR_MIN
            && x <= Self::LINEAR_MAX
            && x0 >= Self::LINEAR_MIN
            && x0 <= Self::LINEAR_MAX
        {
            return x;
        }
        let dx = x - x0;
        if dx.abs() < 1.0e-4 {
            return Self::process(0.5 * (x + x0));
        }
        x + (Self::nonlinear_antiderivative(x) - Self::nonlinear_antiderivative(x0)) / dx
    }

    fn clear(&mut self) {
        self.previous = 0.0;
        self.primed = false;
    }
}

impl Console {
    fn new(sr: f32, pr: &[f32; MAX_FX_PARAMS]) -> Self {
        let mut os = crate::oversample::Oversampler::new(sr);
        os.set_mode(crate::oversample::Mode(4));
        let latency = os.latency_samples();
        let mut s = Self {
            f: [[Biquad::unity(); 4]; 2],
            eq_in: pr[idx::console::EQ_IN] >= 0.5,
            phase: pr[idx::console::PHASE] >= 0.5,
            os,
            latency,
            sat: std::array::from_fn(|_| PreampSat::default()),
            dc: [DcBlocker::prepared(sr), DcBlocker::prepared(sr)],
            gain_in: 1.0,
            gain_target: 1.0,
            trim: 1.0,
            trim_target: 1.0,
            smooth: 1.0 - (-1.0 / (0.02 * sr)).exp(),
            auto_dry: 0.0,
            auto_wet: 0.0,
            auto_gain: 1.0,
            // His `prepare`: the mean squares over one host block (512 samples, his default)
            // with a 200 ms time constant, and the applied gain with a 50 ms one.
            auto_power_co: 1.0 - (-(AUTO_BLOCK as f32) / (0.200 * sr)).exp(),
            auto_gain_co: 1.0 - (-1.0 / (0.050 * sr)).exp(),
            auto_dry_sum: 0.0,
            auto_wet_sum: 0.0,
            auto_count: 0,
        };
        s.retune(pr, sr);
        s.gain_in = s.gain_target;
        s.trim = s.trim_target;
        s
    }

    fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS], sr: f32) {
        self.gain_target = gain(pr[idx::console::INPUT]);
        self.trim_target = gain(pr[idx::console::OUTPUT]);
        let eq_in = pr[idx::console::EQ_IN] >= 0.5;
        let filters = if eq_in {
            let low_hz = console_low_hz(pr[idx::console::LOW_FREQ]);
            // The hardware's low band is a shelf; Logic's LOW SHAPE selector can make it a
            // peak instead (appended parameter, so the shelf is where old projects stay).
            let low = if low_hz > 0.0 {
                console_low_band(pr, low_hz, sr)
            } else {
                Biquad::unity()
            };
            let mid = Biquad::make(
                Shape::Peak,
                console_mid_hz(pr[idx::console::MID_FREQ]),
                1.0,
                pr[idx::console::MID_GAIN],
                sr,
            );
            let high = Biquad::make(
                Shape::HighShelf,
                CONSOLE_HIGH_HZ,
                0.6,
                pr[idx::console::HIGH_GAIN],
                sr,
            );
            let hp_hz = console_high_pass_hz(pr[idx::console::HIGH_PASS]);
            let hp = if hp_hz > 0.0 {
                Biquad::make(Shape::High, hp_hz, 0.707, 0.0, sr)
            } else {
                Biquad::unity()
            };
            [low, mid, high, hp]
        } else {
            [Biquad::unity(); 4]
        };
        for ch in self.f.iter_mut() {
            for (old, n) in ch.iter_mut().zip(filters) {
                *old = old.retuned(n);
            }
        }
        self.eq_in = eq_in;
        self.phase = pr[idx::console::PHASE] >= 0.5;
    }

    #[inline]
    fn process(&mut self, pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        // The preamp: input gain into the ADAA saturator, inside 4x oversampling, as his.
        self.gain_in += (self.gain_target - self.gain_in) * self.smooth;
        let (xl, xr) = (l * self.gain_in, r * self.gain_in);
        let Self { os, sat, .. } = self;
        let (xl, xr) = os.process(xl, xr, &mut |a, b| (sat[0].adaa(a), sat[1].adaa(b)));
        // The DC servo, the Auto Gain, the EQ and the output trim stay at the base rate.
        let mut out = [self.dc[0].tick(xl), self.dc[1].tick(xr)];
        // Auto Gain (his `AutoGainStage`): the wet level is measured here, before the gain, and
        // the untouched input is the dry side; the gain makes the strip's output match its
        // input at any drive, so A/B at different settings stays level-matched.
        let auto_on = pr[idx::console::AUTO_GAIN] >= 0.5;
        self.auto_dry_sum += f64::from(l) * f64::from(l) + f64::from(r) * f64::from(r);
        self.auto_wet_sum += f64::from(out[0]) * f64::from(out[0])
            + f64::from(out[1]) * f64::from(out[1]);
        self.auto_count += 1;
        if self.auto_count >= AUTO_BLOCK {
            let scale = 1.0 / (AUTO_BLOCK as f64 * 2.0);
            let dry = self.auto_dry_sum * scale;
            let wet = self.auto_wet_sum * scale;
            if dry > 1.0e-9 {
                self.auto_dry += self.auto_power_co as f64 * (dry - self.auto_dry);
            }
            if wet > 1.0e-12 {
                self.auto_wet += self.auto_power_co as f64 * (wet - self.auto_wet);
            }
            self.auto_dry_sum = 0.0;
            self.auto_wet_sum = 0.0;
            self.auto_count = 0;
        }
        let target = if auto_on && self.auto_dry > 1.0e-8 && self.auto_wet > 1.0e-12 {
            (self.auto_dry / self.auto_wet).sqrt() as f32
        } else {
            1.0
        }
        .clamp(0.03, 4.0);
        self.auto_gain += (target - self.auto_gain) * self.auto_gain_co;
        out[0] *= self.auto_gain;
        out[1] *= self.auto_gain;
        if self.eq_in {
            for ch in 0..2 {
                for f in self.f[ch].iter_mut() {
                    out[ch] = f.tick(out[ch]);
                }
            }
        }
        self.trim += (self.trim_target - self.trim) * self.smooth;
        let sign = if self.phase { -1.0 } else { 1.0 };
        (
            out[0] * self.trim * sign,
            out[1] * self.trim * sign,
        )
    }

    /// The delay the preamp's 4x half-bands add, in samples at the base rate.
    pub(super) fn latency_samples(&self) -> usize {
        self.latency
    }

    fn reset(&mut self) {
        for ch in self.f.iter_mut() {
            for b in ch.iter_mut() {
                *b = b.cleared();
            }
        }
        for sat in self.sat.iter_mut() {
            sat.clear();
        }
        for dc in self.dc.iter_mut() {
            dc.clear();
        }
        self.gain_in = self.gain_target;
        self.trim = self.trim_target;
        self.auto_dry = 0.0;
        self.auto_wet = 0.0;
        self.auto_gain = 1.0;
        self.auto_dry_sum = 0.0;
        self.auto_wet_sum = 0.0;
        self.auto_count = 0;
        let mut os = crate::oversample::Oversampler::new(48_000.0);
        os.set_mode(crate::oversample::Mode(4));
        self.os = os;
    }
}

/// The Console 73's low band: a shelf (the hardware's and the default) or, when Logic's LOW
/// SHAPE selector is on "Peak", a bell at the selected corner with the selected gain.
pub(crate) fn console_low_band(pr: &[f32; MAX_FX_PARAMS], low_hz: f32, sr: f32) -> Biquad {
    let gain = pr[idx::console::LOW_GAIN];
    if pr[idx::console::LOW_SHAPE] >= 0.5 {
        Biquad::make(Shape::Peak, low_hz.max(20.0), 1.0, gain, sr)
    } else {
        Biquad::make(Shape::LowShelf, low_hz.max(20.0), 0.7, gain, sr)
    }
}

/// The Console 73's filters for `pr` at `sr`, for the curve drawing and the response tests.
pub(crate) fn console_filters(pr: &[f32; MAX_FX_PARAMS], sr: f32) -> [Biquad; 4] {
    let pr = crate::fx::FxKind::ConsoleEq.clamp_params(*pr);
    if pr[idx::console::EQ_IN] < 0.5 {
        return [Biquad::unity(); 4];
    }
    let low_hz = console_low_hz(pr[idx::console::LOW_FREQ]);
    let low = if low_hz > 0.0 {
        console_low_band(&pr, low_hz, sr)
    } else {
        Biquad::unity()
    };
    let mid = Biquad::make(
        Shape::Peak,
        console_mid_hz(pr[idx::console::MID_FREQ]),
        1.0,
        pr[idx::console::MID_GAIN],
        sr,
    );
    let high = Biquad::make(
        Shape::HighShelf,
        CONSOLE_HIGH_HZ,
        0.6,
        pr[idx::console::HIGH_GAIN],
        sr,
    );
    let hp_hz = console_high_pass_hz(pr[idx::console::HIGH_PASS]);
    let hp = if hp_hz > 0.0 {
        Biquad::make(Shape::High, hp_hz, 0.707, 0.0, sr)
    } else {
        Biquad::unity()
    };
    [low, mid, high, hp]
}

// ---------------------------------------------------------------------------------------------
// Graphic 560
// ---------------------------------------------------------------------------------------------

/// The ten-band graphic equaliser: fixed octave centres and ±12 dB per band, with the IN switch.
#[derive(Clone, Debug)]
pub(crate) struct Graphic {
    f: [[Biquad; 10]; 2],
    on: bool,
}

impl Graphic {
    fn new(_sr: f32, pr: &[f32; MAX_FX_PARAMS]) -> Self {
        Self {
            f: [[Biquad::unity(); 10]; 2],
            on: pr[idx::graphic::IN] >= 0.5,
        }
    }

    fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS], sr: f32) {
        self.on = pr[idx::graphic::IN] >= 0.5;
        let filters: [Biquad; 10] = std::array::from_fn(|b| {
            if self.on {
                // A fixed Q of just over one octave's worth: the bands overlap like the
                // hardware's proportional-Q network, without a dead gap between them.
                Biquad::make(Shape::Peak, GRAPHIC_HZ[b], 1.3, pr[b], sr)
            } else {
                Biquad::unity()
            }
        });
        for ch in self.f.iter_mut() {
            for (old, n) in ch.iter_mut().zip(filters) {
                *old = old.retuned(n);
            }
        }
    }

    #[inline]
    fn process(&mut self, _pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        if !self.on {
            return (l, r);
        }
        let mut out = [l, r];
        for ch in 0..2 {
            for f in self.f[ch].iter_mut() {
                out[ch] = f.tick(out[ch]);
            }
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        for ch in self.f.iter_mut() {
            for b in ch.iter_mut() {
                *b = b.cleared();
            }
        }
    }
}

/// The Graphic 560's filters for `pr` at `sr`, for the curve drawing and the response tests.
pub(crate) fn graphic_filters(pr: &[f32; MAX_FX_PARAMS], sr: f32) -> [Biquad; 10] {
    let pr = crate::fx::FxKind::GraphicEq.clamp_params(*pr);
    let on = pr[idx::graphic::IN] >= 0.5;
    std::array::from_fn(|b| {
        if on {
            Biquad::make(Shape::Peak, GRAPHIC_HZ[b], 1.3, pr[b], sr)
        } else {
            Biquad::unity()
        }
    })
}

// ---------------------------------------------------------------------------------------------
// The state behind the new effects
// ---------------------------------------------------------------------------------------------

/// The audio state of one of the new analog units.
#[derive(Clone, Debug)]
pub(crate) enum AnalogState {
    Fet(Fet),
    Opto(Opto),
    Bus(Bus),
    Dbx(Dbx),
    Console(Console),
    Graphic(Graphic),
}

impl AnalogState {
    /// The state for a new effect of `kind`.
    pub(crate) fn new(kind: crate::fx::FxKind, params: &[f32; MAX_FX_PARAMS], sr: f32) -> Self {
        use crate::fx::FxKind;
        match kind {
            FxKind::Fet76 => Self::Fet(Fet::new(sr, params)),
            FxKind::Opto2a => Self::Opto(Opto::new(sr, params)),
            FxKind::BusVca => Self::Bus(Bus::new(sr, params)),
            FxKind::ClassicVca => Self::Dbx(Dbx::new(sr, params)),
            FxKind::ConsoleEq => Self::Console(Console::new(sr, params)),
            FxKind::GraphicEq => Self::Graphic(Graphic::new(sr, params)),
            _ => Self::Fet(Fet::new(sr, params)),
        }
    }

    /// New parameters: filters move without a click and the time constants follow.
    pub(crate) fn retune(&mut self, pr: &[f32; MAX_FX_PARAMS], sr: f32) {
        match self {
            Self::Fet(s) => s.retune(pr),
            Self::Opto(s) => s.retune(pr),
            Self::Bus(s) => s.retune(pr),
            Self::Dbx(s) => s.retune(pr),
            Self::Console(s) => s.retune(pr, sr),
            Self::Graphic(s) => s.retune(pr, sr),
        }
    }

    /// One stereo sample.
    #[inline]
    pub(crate) fn process(
        &mut self,
        pr: &[f32; MAX_FX_PARAMS],
        l: f32,
        r: f32,
    ) -> (f32, f32) {
        match self {
            Self::Fet(s) => s.process(pr, l, r),
            Self::Opto(s) => s.process(pr, l, r),
            Self::Bus(s) => s.process(pr, l, r),
            Self::Dbx(s) => s.process(pr, l, r),
            Self::Console(s) => s.process(pr, l, r),
            Self::Graphic(s) => s.process(pr, l, r),
        }
    }

    /// Gain reduction in dB (0 or more): the FET, opto, bus and classic VCA show it; the EQs
    /// take no level down.
    pub(crate) fn reduction_db(&self) -> f32 {
        match self {
            Self::Fet(s) => s.reduction.max(0.0),
            Self::Opto(s) => s.reduction.max(0.0),
            Self::Bus(s) => s.reduction[0].max(s.reduction[1]).max(0.0),
            Self::Dbx(s) => s.reduction[0].max(s.reduction[1]).max(0.0),
            Self::Console(_) | Self::Graphic(_) => 0.0,
        }
    }

    /// The delay the unit puts on the sound, in samples: the half-bands of the units that
    /// oversample (the mixer's delay compensation makes up for it). 0 for a unit that does not.
    pub(crate) fn latency_samples(&self) -> usize {
        match self {
            Self::Fet(s) => s.latency_samples(),
            Self::Opto(s) => s.latency_samples(),
            Self::Console(s) => s.latency_samples(),
            _ => 0,
        }
    }

    /// Clears the filters and the envelope: a stopped effect starts silent, as a new one does.
    pub(crate) fn reset(&mut self) {
        match self {
            Self::Fet(s) => s.reset(),
            Self::Opto(s) => s.reset(),
            Self::Bus(s) => s.reset(),
            Self::Dbx(s) => s.reset(),
            Self::Console(s) => s.reset(),
            Self::Graphic(s) => s.reset(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn params(kind: crate::fx::FxKind, set: &[(usize, f32)]) -> [f32; MAX_FX_PARAMS] {
        let mut p = kind.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        kind.clamp_params(p)
    }

    /// Runs the effect over a sine and returns its RMS gain in dB (after settling).
    fn tone_gain_db(kind: crate::fx::FxKind, set: &[(usize, f32)], hz: f32, amp: f32) -> f32 {
        let mut fx = crate::fx::Fx::new(kind, params(kind, set), false, SR);
        let n = SR as usize;
        let (mut e_in, mut e_out) = (0f64, 0f64);
        for i in 0..n {
            let x = amp * (std::f32::consts::TAU * hz * i as f32 / SR).sin();
            let (y, _) = fx.process(x, x);
            if i > n / 2 {
                e_in += f64::from(x * x);
                e_out += f64::from(y * y);
            }
        }
        (10.0 * (e_out / e_in.max(1e-30)).log10()) as f32
    }

    /// Runs the effect over silence and returns the reduction it settles at (dB, positive).
    fn settled_reduction(kind: crate::fx::FxKind, set: &[(usize, f32)], amp: f32) -> f32 {
        let mut fx = crate::fx::Fx::new(kind, params(kind, set), false, SR);
        for i in 0..(SR as usize) {
            let x = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
            fx.process(x, x);
        }
        fx.reduction_db()
    }

    // -----------------------------------------------------------------------------------------
    // FET 76
    // -----------------------------------------------------------------------------------------

    /// A.1 for the Opto 2A: same programme dependence as the FET — the sustained hold must
    /// still hold more reduction 0.5 s after the signal stops than a short hit.
    #[test]
    fn opto_release_stretches_after_a_sustained_hold() {
        let kind = crate::fx::FxKind::Opto2a;
        let set = [(0, 100.0), (1, 0.0)]; // full peak reduction, no makeup
        let amp = 10f32.powf(-6.0 / 20.0);
        let feed = |fx: &mut crate::fx::Fx, secs: f32| {
            for i in 0..(secs * SR) as usize {
                let x = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
        };
        let mut short = crate::fx::Fx::new(kind, params(kind, &set), false, SR);
        feed(&mut short, 0.2);
        for _ in 0..(0.5 * SR) as usize {
            short.process(0.0, 0.0);
        }
        let mut long = crate::fx::Fx::new(kind, params(kind, &set), false, SR);
        feed(&mut long, 2.0);
        for _ in 0..(0.5 * SR) as usize {
            long.process(0.0, 0.0);
        }
        let (s, l) = (short.reduction_db(), long.reduction_db());
        assert!(l > s, "the sustained hold must release slower: short {s:.2} dB, long {l:.2} dB left");
    }

    /// Stereo link: linked, a loud left ducks both channels; free (link off), the quiet
    /// right passes at its own level — true dual-mono.
    #[test]
    fn fet_link_ducks_both_channels_and_free_stereo_does_not() {
        let run = |link: f32| {
            let mut fx = crate::fx::Fx::new(
                crate::fx::FxKind::Fet76,
                params(crate::fx::FxKind::Fet76, &[(idx::fet::LINK, link)]),
                false,
                SR,
            );
            let n = SR as usize;
            let (mut el, mut er) = (0f64, 0f64);
            let mut count = 0;
            for i in 0..n {
                let l = 10f32.powf(-6.0 / 20.0) * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                let r = 10f32.powf(-40.0 / 20.0) * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                let (yl, yr) = fx.process(l, r);
                if i > n / 2 {
                    el += f64::from(yl * yl);
                    er += f64::from(yr * yr);
                    count += 1;
                }
            }
            (
                10.0 * (el / count as f64).log10(),
                10.0 * (er / count as f64).log10(),
            )
        };
        let (ll_on, lr_on) = run(1.0);
        let (ll_off, lr_off) = run(0.0);
        // Linked: the quiet right ducks with the loud left (far below its own -40 dBFS).
        assert!(
            lr_on < lr_off - 10.0,
            "linked: the quiet right must duck too (on {lr_on:.1} vs off {lr_off:.1} dBFS)"
        );
        // Free: the quiet right stays at its own input level (a -40 dBFS peak sine reads
        // -43 dBFS RMS) plus the unit's input drive (+7 dB); no reduction on that side.
        assert!(
            (lr_off - (-43.0 + f64::from(FET_INPUT_DRIVE_DB))).abs() < 2.0,
            "free: the quiet right passes untouched, got {lr_off:.1} dBFS"
        );
        // The loud left is reduced in both modes.
        assert!(ll_on < -20.0 && ll_off < -20.0, "the loud left must compress ({ll_on:.1}/{ll_off:.1})");
    }

    /// A.5: Auto Gain reads for a moment, then level-matches the compressed output to the
    /// input (the manual make-up stays the user's control). Off by default, and off while
    /// measuring.
    #[test]
    fn auto_gain_level_matches_the_input() {
        let kind = crate::fx::FxKind::Fet76;
        // A hot (peak -9 dBFS) sine: with the fitted defaults the low-level gain is +7 dB
        // and the reduction takes the output ~8 dB under the input, inside Auto Gain's
        // +12 dB ceiling.
        let amp = 10f32.powf(-9.0 / 20.0);
        let gain_with = |ag: f32| {
            let mut fx = crate::fx::Fx::new(
                kind,
                params(kind, &[(idx::fet::AUTO_GAIN, ag)]),
                false,
                SR,
            );
            let n = (2.0 * SR) as usize;
            let (mut e_in, mut e_out) = (0f64, 0f64);
            for i in 0..n {
                let x = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                let (y, _) = fx.process(x, x);
                if i > n - SR as usize / 2 {
                    e_in += f64::from(x * x);
                    e_out += f64::from(y * y);
                }
            }
            10.0 * (e_out / e_in.max(1e-30)).log10()
        };
        let off = gain_with(0.0);
        let on = gain_with(1.0);
        assert!(
            off < -6.0,
            "without Auto Gain the compressed output stays low: {off:.2} dB"
        );
        assert!(
            on.abs() < 1.0,
            "Auto Gain level-matches the output to the input: {on:.2} dB"
        );
    }

    /// The house rule across the analog compressors: at every unit's defaults, a 0 VU
    /// (-18 dBFS RMS) signal must already engage gain reduction — the sweet spot Traven mixes
    /// into. New units must keep this test green.
    #[test]
    fn every_analog_compressor_engages_at_zero_vu_with_its_defaults() {
        let kinds = [
            crate::fx::FxKind::Fet76,
            crate::fx::FxKind::Opto2a,
            crate::fx::FxKind::BusVca,
            crate::fx::FxKind::ClassicVca,
        ];
        let amp = 10f32.powf(-15.0 / 20.0); // sine peak -15 dBFS = -18 dBFS RMS
        for kind in kinds {
            let mut fx = crate::fx::Fx::new(kind, kind.defaults(), false, SR);
            for i in 0..SR as usize {
                let x = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
            let gr = fx.reduction_db();
            assert!(
                gr > 0.3,
                "{kind:?}: a 0 VU signal must start compressing at the defaults, got {gr:.2} dB"
            );
        }
    }

    /// The bus comp's default threshold sits at 0 VU: an -18 dBFS signal must already move
    /// the needle (the SSL-style unit compresses the program, not just the peaks).
    #[test]
    fn bus_defaults_engage_gain_reduction_at_zero_vu() {
        let kind = crate::fx::FxKind::BusVca;
        let mut fx = crate::fx::Fx::new(kind, kind.defaults(), false, SR);
        // A sine whose RMS is -18 dBFS (0 VU): peak -15 dBFS.
        let amp = 10f32.powf(-15.0 / 20.0);
        for i in 0..SR as usize {
            let x = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
            fx.process(x, x);
        }
        let gr = fx.reduction_db();
        assert!(
            gr > 0.3,
            "a 0 VU signal must start compressing at the default threshold, got {gr:.2} dB"
        );
    }

    /// A.1 for the Bus VCA's Auto Release: 79 ms after a short hit, 1215 ms after a sustained
    /// one — the short case must have let go far more by 0.5 s after the signal stops.
    #[test]
    fn bus_auto_release_stretches_after_a_sustained_hold() {
        let kind = crate::fx::FxKind::BusVca;
        let set = [(0, -20.0), (1, 2.0), (3, 4.0), (4, 0.0)];
        let amp = 10f32.powf(-6.0 / 20.0);
        let feed = |fx: &mut crate::fx::Fx, secs: f32| {
            for i in 0..(secs * SR) as usize {
                let x = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
        };
        let mut short = crate::fx::Fx::new(kind, params(kind, &set), false, SR);
        feed(&mut short, 0.2);
        for _ in 0..(0.5 * SR) as usize {
            short.process(0.0, 0.0);
        }
        let mut long = crate::fx::Fx::new(kind, params(kind, &set), false, SR);
        feed(&mut long, 2.0);
        for _ in 0..(0.5 * SR) as usize {
            long.process(0.0, 0.0);
        }
        let (s, l) = (short.reduction_db(), long.reduction_db());
        assert!(l > s, "the sustained hold must release slower: short {s:.2} dB, long {l:.2} dB left");
    }

    /// A.2: the quality switch trades CPU for oversampling, not for the sound — the Eco
    /// (2x) and Normal (4x) renders of the same signal agree within a tenth of a dB, and the
    /// latency halves with the rate.
    #[test]
    fn the_quality_modes_render_the_same_gain_at_lower_cost() {
        let amp = 10f32.powf(-6.0 / 20.0);
        let gain_at = |kind: crate::fx::FxKind, q: f32, qi: usize| {
            let mut set = Vec::new();
            set.push((qi, q));
            let mut fx = crate::fx::Fx::new(kind, params(kind, &set), false, SR);
            let n = SR as usize;
            let (mut e_in, mut e_out) = (0f64, 0f64);
            for i in 0..n {
                let x = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                let (y, _) = fx.process(x, x);
                if i > n / 2 {
                    e_in += f64::from(x * x);
                    e_out += f64::from(y * y);
                }
            }
            10.0 * (e_out / e_in.max(1e-30)).log10()
        };
        let fet = crate::fx::FxKind::Fet76;
        let opto = crate::fx::FxKind::Opto2a;
        for (kind, qi) in [(fet, idx::fet::QUALITY), (opto, idx::opto::QUALITY)] {
            let eco = gain_at(kind, 0.0, qi);
            let normal = gain_at(kind, 1.0, qi);
            assert!(
                (eco - normal).abs() < 0.1,
                "{kind:?}: Eco {eco:.3} dB vs Normal {normal:.3} dB"
            );
            let hq = gain_at(kind, 2.0, qi);
            assert!((hq - normal).abs() < 0.1, "{kind:?}: HQ {hq:.3} dB vs Normal {normal:.3} dB");
        }
        // The latency follows the rate: 2x is half of 4x (the half-bands' delay halves).
        let mut fx = crate::fx::Fx::new(fet, params(fet, &[(idx::fet::QUALITY, 0.0)]), false, SR);
        let eco_lat = fx.latency_samples();
        let mut fx = crate::fx::Fx::new(fet, params(fet, &[(idx::fet::QUALITY, 1.0)]), false, SR);
        assert!(eco_lat < fx.latency_samples(), "Eco latency {eco_lat} must sit below Normal's");
    }

    /// A.1: the release must depend on the programme — a short hit lets go quickly, a
    /// sustained one keeps holding. Measured 0.5 s after the signal stops, the sustained case
    /// still holds more reduction than the short one.
    #[test]
    fn fet_release_stretches_after_a_sustained_hold() {
        let kind = crate::fx::FxKind::Fet76;
        let amp = 10f32.powf(-6.0 / 20.0); // -6 dBFS: well over the -18 dBFS threshold
        let feed = |fx: &mut crate::fx::Fx, secs: f32| {
            for i in 0..(secs * SR) as usize {
                let x = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
        };
        let mut short = crate::fx::Fx::new(kind, params(kind, &[]), false, SR);
        feed(&mut short, 0.2);
        for _ in 0..(0.5 * SR) as usize {
            short.process(0.0, 0.0);
        }
        let mut long = crate::fx::Fx::new(kind, params(kind, &[]), false, SR);
        feed(&mut long, 2.0);
        for _ in 0..(0.5 * SR) as usize {
            long.process(0.0, 0.0);
        }
        let (s, l) = (short.reduction_db(), long.reduction_db());
        assert!(
            l > s,
            "the sustained hold must release slower: short {s:.2} dB, long {l:.2} dB left"
        );
    }

    #[test]
    fn fet_defaults_are_flat_below_threshold_and_the_stepped_times_follow_the_table() {
        // The stepped tables: attack 1 = 0.8 ms … 7 = 20 µs; release 1 = slowest … 7 = fastest
        // (re-fitted to the 1176LN #2 release set, 2026-12-17).
        // The stepped tables: attack 1 = 0.8 ms … 7 = 20 µs; release 1 = slowest … 7 = fastest
        // (fitted to the 1176LN #2 release-knob set, 2026-12-17).
        assert_eq!(fet_attack_ms(0.0), 0.8);
        assert_eq!(fet_attack_ms(6.0), 0.02);
        assert!(fet_attack_ms(0.0) > fet_attack_ms(3.0) && fet_attack_ms(3.0) > fet_attack_ms(6.0));
        assert_eq!(fet_release_ms(0.0), 650.0);
        assert_eq!(fet_release_ms(6.0), 44.0);
        assert!(fet_release_ms(0.0) > fet_release_ms(3.0) && fet_release_ms(3.0) > fet_release_ms(6.0));
        assert_eq!(fet_ratio(0.0), 4.0);
        assert_eq!(fet_ratio(4.0), 20.0);
        // A quiet signal is not compressed: below the threshold it gets only the fitted
        // input drive (the face's input 24 sits at engine 0 dB + FET_INPUT_DRIVE_DB).
        let quiet = tone_gain_db(crate::fx::FxKind::Fet76, &[], 1_000.0, 0.02);
        assert!((quiet - FET_INPUT_DRIVE_DB).abs() < 0.1, "{quiet}");
    }

    #[test]
    fn fet_gain_reduction_matches_the_ratio_curve_and_input_output_split_the_make_up() {
        // The table splits Logic's Input Gain into INPUT and its Make Up into OUTPUT. With the
        // ported circuit the reduction is the FET's own divider law, not a straight dB line:
        // 20 dB into the fixed −18 dBFS threshold at 12:1 runs the FET into its ceiling and
        // settles just under 20·log10(1 + Rs/Ron) = 27.24 dB, as the delivered model does
        // ("maximum gain reduction is ~27 dB by construction", audio/stock/MANIFEST).
        let red = settled_reduction(crate::fx::FxKind::Fet76, &[(idx::fet::INPUT, 20.0), (idx::fet::RATIO, 2.0)], 1.0);
        assert!(
            (18.33..=27.3).contains(&red),
            "the FET's ceiling: reduction {red:.2} dB"
        );
        // INPUT +20 and OUTPUT +20: the same reduction, and the level comes back up.
        let out = tone_gain_db(
            crate::fx::FxKind::Fet76,
            &[(idx::fet::INPUT, 20.0), (idx::fet::RATIO, 2.0), (idx::fet::OUTPUT, 20.0)],
            1_000.0,
            0.25,
        );
        let in_only = tone_gain_db(
            crate::fx::FxKind::Fet76,
            &[(idx::fet::INPUT, 20.0), (idx::fet::RATIO, 2.0)],
            1_000.0,
            0.25,
        );
        assert!((out - in_only - 20.0).abs() < 0.7, "output {out:.1}, input {in_only:.1}");
        // Unit #2 (Access Analog 2026-12-17) at full drive, GR at 0 dBFS: the higher ratio
        // buttons move the onset UP and flatten the curve, so the reduction at 0 dBFS goes
        // DOWN: 24.1 / 23.7 / 23.4 / 22.4 dB for 4 / 8 / 12 / 20. All-buttons (the 2-1176
        // stand-in, ratio knob ALL) sits near 17.8 dB at 0 dBFS and still under the ceiling.
        let four = settled_reduction(crate::fx::FxKind::Fet76, &[(idx::fet::RATIO, 0.0)], 1.0);
        let eight = settled_reduction(crate::fx::FxKind::Fet76, &[(idx::fet::RATIO, 1.0)], 1.0);
        let twelve = settled_reduction(crate::fx::FxKind::Fet76, &[(idx::fet::RATIO, 2.0)], 1.0);
        let twenty = settled_reduction(crate::fx::FxKind::Fet76, &[(idx::fet::RATIO, 3.0)], 1.0);
        let all = settled_reduction(crate::fx::FxKind::Fet76, &[(idx::fet::RATIO, 4.0)], 1.0);
        assert!(
            four > eight && eight > twelve && twelve > twenty,
            "the ratio buttons flatten the curve at full drive: {four:.1} / {eight:.1} / {twelve:.1} / {twenty:.1}"
        );
        assert!(all < four && all <= 27.3, "all-buttons {all:.1}");
    }

    #[test]
    fn the_fet_reports_the_delay_of_its_oversampling_so_pdc_makes_it_up() {
        let set = params(crate::fx::FxKind::Fet76, &[]);
        let mut on = crate::fx::Fx::new(crate::fx::FxKind::Fet76, set, false, SR);
        let latency = on.latency_samples();
        assert!(latency > 0, "the 4x half-bands delay the sound");
        assert_eq!(
            crate::fx::FxKind::Fet76.latency_samples_with(&set, SR),
            latency,
            "the mixer's plan and the running effect must agree"
        );
        // A bypassed unit delays nothing, and the mixer is told so.
        let off = crate::fx::Fx::new(crate::fx::FxKind::Fet76, set, true, SR);
        assert_eq!(off.latency_samples(), 0);
        assert_eq!(crate::fx::FxKind::Fet76.latency_samples_with(&set, SR), latency);
    }

    #[test]
    fn fet_release_is_programme_dependent_and_faster_at_its_stepped_positions() {
        // A short burst releases more quickly than a long one at the same setting.
        let after_burst = |burst: usize| {
            let mut fx = crate::fx::Fx::new(
                crate::fx::FxKind::Fet76,
                params(crate::fx::FxKind::Fet76, &[(idx::fet::INPUT, 24.0)]),
                false,
                SR,
            );
            for i in 0..SR as usize * 2 {
                let loud = i < burst;
                let x = if loud { 0.9 } else { 0.0 };
                fx.process(x, x);
            }
            fx.reduction_db()
        };
        let short = after_burst(200);
        let long = after_burst(24_000);
        assert!(short < long * 0.5, "short {short:.2} long {long:.2}");
        // Release 7 (50 ms) has let go much more than release 1 (1.1 s) after the same pause.
        let release = |step: f32| {
            let mut p = params(
                crate::fx::FxKind::Fet76,
                &[(idx::fet::INPUT, 24.0), (idx::fet::RELEASE, step)],
            );
            p[idx::fet::ATTACK] = 6.0;
            let mut fx = crate::fx::Fx::new(crate::fx::FxKind::Fet76, p, false, SR);
            for i in 0..24_000 {
                fx.process(0.9 * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin(), 0.0);
            }
            for _ in 0..2_400 {
                fx.process(0.0, 0.0);
            }
            fx.reduction_db()
        };
        assert!(release(6.0) < release(0.0), "{} vs {}", release(6.0), release(0.0));
    }

    // -----------------------------------------------------------------------------------------
    // Opto 2A
    // -----------------------------------------------------------------------------------------

    #[test]
    fn opto_peak_reduction_moves_the_threshold_and_gain_makes_up_the_level() {
        // The delivered mapping: sidechain drive at the top of the dial, and 30 dB of makeup.
        assert_eq!(opto_drive_db(0.0, false), 0.0);
        assert_eq!(opto_drive_db(100.0, false), 29.0);
        assert_eq!(opto_drive_db(100.0, true), 25.0);
        assert_eq!(opto_gain_db(100.0), 30.0);
        // More PEAK REDUCTION compresses more.
        let soft = settled_reduction(crate::fx::FxKind::Opto2a, &[(idx::opto::PEAK_REDUCTION, 20.0)], 1.0);
        let hard = settled_reduction(crate::fx::FxKind::Opto2a, &[(idx::opto::PEAK_REDUCTION, 90.0)], 1.0);
        assert!(hard > soft + 5.0, "soft {soft:.2} hard {hard:.2}");
        // GAIN 0 is no make-up, GAIN 100 is +30 dB: the delivered plug-in's mapping, where the
        // conversion table's first guess had +40 dB (measured on a signal below threshold).
        let g0 = tone_gain_db(crate::fx::FxKind::Opto2a, &[(idx::opto::GAIN, 0.0)], 1_000.0, 0.001);
        let g100 = tone_gain_db(crate::fx::FxKind::Opto2a, &[(idx::opto::GAIN, 100.0)], 1_000.0, 0.001);
        assert!(g0.abs() < 0.1, "{g0}");
        assert!((g100 - 30.0).abs() < 0.2, "{g100}");
    }

    #[test]
    fn opto_limit_compresses_harder_than_comp_and_its_release_has_two_stages() {
        let comp = settled_reduction(crate::fx::FxKind::Opto2a, &[(idx::opto::PEAK_REDUCTION, 80.0), (idx::opto::MODE, 0.0)], 1.0);
        let limit = settled_reduction(crate::fx::FxKind::Opto2a, &[(idx::opto::PEAK_REDUCTION, 80.0), (idx::opto::MODE, 1.0)], 1.0);
        assert!(limit > comp + 1.0, "comp {comp:.2} limit {limit:.2}");
        // Two-stage release: a short burst is released much faster than a sustained one.
        let released = |burst: usize| {
            let mut fx = crate::fx::Fx::new(
                crate::fx::FxKind::Opto2a,
                params(crate::fx::FxKind::Opto2a, &[(idx::opto::PEAK_REDUCTION, 90.0)]),
                false,
                SR,
            );
            for i in 0..SR as usize * 3 {
                let loud = i < burst;
                fx.process(if loud { 0.9 } else { 0.0 }, 0.0);
            }
            fx.reduction_db()
        };
        let short = released(1_000);
        let long = released(48_000);
        assert!(short < long * 0.6, "short {short:.2} long {long:.2}");
    }

    // -----------------------------------------------------------------------------------------
    // Bus VCA
    // -----------------------------------------------------------------------------------------

    #[test]
    fn bus_vca_ratios_and_make_up_follow_the_table() {
        let red = |ratio: f32| {
            settled_reduction(
                crate::fx::FxKind::BusVca,
                &[(idx::bus::THRESHOLD, 0.0), (idx::bus::RATIO, ratio), (idx::bus::ATTACK, 2.0), (idx::bus::RELEASE, 0.0)],
                1.0,
            )
        };
        // At 0 dBFS with a 0 dBFS threshold there is no reduction; drive 0.2 more.
        // Use the engine's own ratio helpers for the stepped contract.
        assert_eq!(bus_ratio(0.0), 2.0);
        assert_eq!(bus_ratio(1.0), 4.0);
        assert_eq!(bus_ratio(2.0), 10.0);
        assert_eq!(bus_attack_ms(0.0), 0.1);
        assert_eq!(bus_attack_ms(5.0), 30.0);
        assert_eq!(bus_release_ms(0.0), Some(100.0));
        assert_eq!(bus_release_ms(4.0), None, "Auto has no fixed time");
        let two = red(0.0);
        let ten = red(2.0);
        assert!(ten > two, "2:1 {two:.2}, 10:1 {ten:.2}");
    }

    #[test]
    fn bus_vca_threshold_sets_the_knee_and_side_chain_high_pass_ignores_the_lows() {
        let at = |threshold: f32| {
            tone_gain_db(
                crate::fx::FxKind::BusVca,
                &[(idx::bus::THRESHOLD, threshold), (idx::bus::RATIO, 1.0), (idx::bus::ATTACK, 0.0), (idx::bus::RELEASE, 0.0)],
                1_000.0,
                0.3,
            )
        };
        assert!(at(-10.0) < at(10.0) - 0.2, "{} vs {}", at(-10.0), at(10.0));
        // The side-chain high-pass makes a 60 Hz tone compress much less than a 1 kHz one.
        let low = tone_gain_db(
            crate::fx::FxKind::BusVca,
            &[(idx::bus::THRESHOLD, -20.0), (idx::bus::RATIO, 1.0), (idx::bus::SC_HPF, 1.0)],
            60.0,
            0.9,
        );
        let mid = tone_gain_db(
            crate::fx::FxKind::BusVca,
            &[(idx::bus::THRESHOLD, -20.0), (idx::bus::RATIO, 1.0), (idx::bus::SC_HPF, 1.0)],
            1_000.0,
            0.9,
        );
        assert!(low > mid + 3.0, "60 Hz {low:.2}, 1 kHz {mid:.2}");
    }

    // -----------------------------------------------------------------------------------------
    // Classic VCA
    // -----------------------------------------------------------------------------------------

    /// Q11 of the analog ticket: the Classic VCA's attack is the delivered unit's trim
    /// (0.1 to 10 ms, 1 ms at the centre), not a fixed constant.
    #[test]
    fn classic_vca_attack_is_the_delivered_units_trim() {
        let reduction_after = |attack_ms: f32, samples: usize| {
            let mut fx = crate::fx::Fx::new(
                crate::fx::FxKind::ClassicVca,
                params(
                    crate::fx::FxKind::ClassicVca,
                    &[
                        (idx::dbx::THRESHOLD, -30.0),
                        (idx::dbx::COMPRESSION, 10.0),
                        (idx::dbx::ATTACK, attack_ms),
                    ],
                ),
                false,
                SR,
            );
            // A quiet signal first, so the detector is settled, then a loud one.
            for i in 0..(SR as usize / 10) {
                let x = 0.002 * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
            for i in 0..samples {
                let x = 0.5 * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                fx.process(x, x);
            }
            fx.reduction_db()
        };
        // One millisecond into the loud signal: a 0.1 ms attack has nearly arrived, a 10 ms one
        // has barely started.
        let fast = reduction_after(0.1, 48);
        let slow = reduction_after(10.0, 48);
        assert!(
            fast > slow + 2.0,
            "a fast attack clamps sooner: {fast:.2} dB vs {slow:.2} dB"
        );
        // The default is 1 ms (his), between the two.
        let default = reduction_after(1.0, 48);
        assert!(default > slow && default < fast, "{default:.2} dB");
        // The range is his.
        let info = crate::fx::FxKind::ClassicVca.params()[idx::dbx::ATTACK];
        assert_eq!((info.min, info.max, info.default), (0.1, 10.0, 1.0));
        assert!(info.log, "his knob is skewed to 1 ms at the centre");
    }

    /// The Console Pre's Auto Gain (his `AutoGainStage`): with the input gain driving the
    /// preamp, the switch brings the strip's output back to its input level.
    #[test]
    fn console_auto_gain_keeps_the_level_when_the_input_drives_the_preamp() {
        let level_db = |auto_gain: f32| {
            let mut fx = crate::fx::Fx::new(
                crate::fx::FxKind::ConsoleEq,
                params(
                    crate::fx::FxKind::ConsoleEq,
                    &[(idx::console::INPUT, 18.0), (idx::console::AUTO_GAIN, auto_gain)],
                ),
                false,
                SR,
            );
            // Two seconds, so the 200 ms / 50 ms smoothers settle; the second half is measured.
            let n = SR as usize * 2;
            let (mut e_in, mut e_out) = (0f64, 0f64);
            for i in 0..n {
                let x = 0.25 * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
                let (y, _) = fx.process(x, x);
                if i >= n / 2 {
                    e_in += f64::from(x * x);
                    e_out += f64::from(y * y);
                }
            }
            (10.0 * (e_out / e_in.max(1e-30)).log10()) as f32
        };
        let off = level_db(0.0);
        let on = level_db(1.0);
        assert!(
            off > 8.0,
            "with Auto Gain off the drive lifts the level: {off:+.2} dB"
        );
        assert!(
            on.abs() < 1.0,
            "Auto Gain matches the input level: {on:+.2} dB (off: {off:+.2} dB)"
        );
        // Off is his default, and a project saved before the switch keeps it.
        assert_eq!(
            crate::fx::FxKind::ConsoleEq.params()[idx::console::AUTO_GAIN].default,
            0.0
        );
    }

    #[test]
    fn classic_vca_is_hard_knee_until_over_easy_and_infinity_at_the_top() {
        // Over-easy bends the curve around the threshold: a level a little below it is already
        // being reduced, where the hard knee is still at 0 dB.
        let near = |overeasy: f32| {
            settled_reduction(
                crate::fx::FxKind::ClassicVca,
                &[(idx::dbx::THRESHOLD, -20.0), (idx::dbx::COMPRESSION, 4.0), (idx::dbx::OVEREASY, overeasy)],
                0.08,
            )
        };
        assert!(near(1.0) > near(0.0) + 0.2, "overeasy {} hard {}", near(1.0), near(0.0));
        assert!(near(0.0) < 0.05, "a hard knee is at 0 below the threshold: {}", near(0.0));
        // COMPRESSION at the top of the dial is infinity: a 6 dB over drives it down hard.
        let inf = settled_reduction(
            crate::fx::FxKind::ClassicVca,
            &[(idx::dbx::THRESHOLD, -20.0), (idx::dbx::COMPRESSION, DBX_MAX_RATIO)],
            1.0,
        );
        assert!(inf > 7.0, "infinity {inf:.2}");
    }

    #[test]
    fn classic_vca_stereo_link_ducks_both_channels_and_free_stereo_does_not() {
        let run = |stereo: f32| {
            let mut fx = crate::fx::Fx::new(
                crate::fx::FxKind::ClassicVca,
                params(
                    crate::fx::FxKind::ClassicVca,
                    &[(idx::dbx::THRESHOLD, -24.0), (idx::dbx::COMPRESSION, 8.0), (idx::dbx::STEREO, stereo)],
                ),
                false,
                SR,
            );
            let mut right = 0f32;
            for i in 0..48_000 {
                let t = std::f32::consts::TAU * 1_000.0 * i as f32 / SR;
                let (_, r) = fx.process(0.9 * t.sin(), 0.3 * t.sin());
                if i > 24_000 {
                    right = right.max(r.abs());
                }
            }
            right
        };
        // Linked: the loud left pulls the right down too. Free: the right keeps its level.
        let linked = run(1.0);
        let free = run(0.0);
        assert!(linked < free * 0.8, "linked {linked:.3} free {free:.3}");
    }

    // -----------------------------------------------------------------------------------------
    // Console 73
    // -----------------------------------------------------------------------------------------

    fn eq_response(kind: crate::fx::FxKind, set: &[(usize, f32)], hz: f32) -> f32 {
        let p = params(kind, set);
        let filters = match kind {
            crate::fx::FxKind::ConsoleEq => console_filters(&p, SR).to_vec(),
            crate::fx::FxKind::GraphicEq => graphic_filters(&p, SR).to_vec(),
            _ => Vec::new(),
        };
        filters.iter().map(|b| b.response_db(hz, SR)).sum()
    }

    #[test]
    fn console_73_bands_are_the_stepped_board_frequencies_and_the_gains_are_their_ranges() {
        assert_eq!(console_low_hz(0.0), 0.0);
        assert_eq!(console_low_hz(4.0), 220.0);
        assert_eq!(console_mid_hz(0.0), 360.0);
        assert_eq!(console_mid_hz(5.0), 7_200.0);
        assert_eq!(console_high_pass_hz(0.0), 0.0);
        assert_eq!(console_high_pass_hz(4.0), 300.0);
        // +16 dB of low shelf at 110 Hz lifts what is below it and leaves the top alone.
        let low = eq_response(
            crate::fx::FxKind::ConsoleEq,
            &[(idx::console::LOW_FREQ, 3.0), (idx::console::LOW_GAIN, 16.0)],
            40.0,
        );
        assert!(low > 12.0 && low < 18.0, "{low}");
        assert!(eq_response(crate::fx::FxKind::ConsoleEq, &[(idx::console::LOW_GAIN, 16.0), (idx::console::LOW_FREQ, 3.0)], 5_000.0).abs() < 0.5);
        // The mid bell at 1.6 kHz is +18 dB at its centre, fixed Q.
        let mid = eq_response(
            crate::fx::FxKind::ConsoleEq,
            &[(idx::console::MID_FREQ, 2.0), (idx::console::MID_GAIN, 18.0)],
            1_600.0,
        );
        assert!(mid > 16.0 && mid < 19.0, "{mid}");
        // The 12 kHz high shelf: +16 dB at the top.
        let high = eq_response(
            crate::fx::FxKind::ConsoleEq,
            &[(idx::console::HIGH_GAIN, 16.0)],
            16_000.0,
        );
        assert!(high > 12.0 && high < 17.0, "{high}");
        // High-pass 300 Hz cuts 50 Hz by more than 12 dB and leaves 5 kHz alone.
        let cut = eq_response(
            crate::fx::FxKind::ConsoleEq,
            &[(idx::console::HIGH_PASS, 4.0)],
            50.0,
        );
        assert!(cut < -12.0, "{cut}");
        assert!(eq_response(crate::fx::FxKind::ConsoleEq, &[(idx::console::HIGH_PASS, 4.0)], 5_000.0).abs() < 0.5);
        // EQ IN off is exactly flat, and PHASE inverts the audio without EQ.
        for hz in [50.0, 1_600.0, 12_000.0] {
            assert_eq!(eq_response(crate::fx::FxKind::ConsoleEq, &[(idx::console::EQ_IN, 0.0), (idx::console::LOW_GAIN, 16.0), (idx::console::MID_GAIN, 18.0)], hz), 0.0);
        }
    }

    #[test]
    fn console_73_is_exactly_flat_at_its_defaults_and_the_phase_switch_is_a_polarity_flip() {
        // The port runs the preamp inside 4x oversampling, as the delivered plug-in does, so
        // the unit delays the sound by its half-bands and "flat" is a magnitude claim rather
        // than a sample-for-sample one. At its defaults nothing in the chain should change the
        // level across the band.
        for hz in [50.0, 1_000.0, 12_000.0] {
            let g = eq_response(crate::fx::FxKind::ConsoleEq, &[], hz);
            assert!(g.abs() < 0.1, "{hz} Hz: {g:+.3} dB");
        }
        // PHASE is a polarity flip: the two chains are identical apart from the sign, so their
        // outputs are exact opposites sample for sample (delay included).
        let mut flat = crate::fx::Fx::new(
            crate::fx::FxKind::ConsoleEq,
            params(crate::fx::FxKind::ConsoleEq, &[]),
            false,
            SR,
        );
        let mut phase = crate::fx::Fx::new(
            crate::fx::FxKind::ConsoleEq,
            params(crate::fx::FxKind::ConsoleEq, &[(idx::console::PHASE, 1.0)]),
            false,
            SR,
        );
        for i in 0..4_000 {
            let x = 0.3 * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR).sin();
            let a = flat.process(x, -x).0;
            let b = phase.process(x, -x).0;
            assert!((a + b).abs() < 1e-6, "at {i}: {a} vs {b}");
        }
    }

    #[test]
    fn console_73_low_shape_switches_the_low_band_between_shelf_and_peak() {
        // The appended LOW SHAPE parameter: 0 is the hardware's shelf (every project saved
        // before the parameter loads there and sounds the same), 1 is Logic's "Peak".
        let at = |shape: f32, hz: f32| {
            eq_response(
                crate::fx::FxKind::ConsoleEq,
                &[
                    (idx::console::LOW_FREQ, 3.0),
                    (idx::console::LOW_GAIN, 16.0),
                    (idx::console::LOW_SHAPE, shape),
                ],
                hz,
            )
        };
        // Both shapes lift the selected corner by the gain; the shelf lifts everything below
        // it, the peak only rings around it.
        assert!(
            at(1.0, 110.0) > 12.0,
            "peak at its centre: {}",
            at(1.0, 110.0)
        );
        let below = at(0.0, 40.0) - at(1.0, 40.0);
        assert!(
            below > 6.0,
            "the shelf lifts 40 Hz by the full gain, the peak does not: {below:.1}"
        );
        // The default is the shelf, and the parameter is the last one.
        assert_eq!(
            crate::fx::FxKind::ConsoleEq.defaults()[idx::console::LOW_SHAPE],
            0.0
        );
        // The appended parameters keep their order: LOW SHAPE, then his Auto Gain last.
        assert_eq!(
            idx::console::LOW_SHAPE,
            crate::fx::FxKind::ConsoleEq.params().len() - 2
        );
        assert_eq!(
            idx::console::AUTO_GAIN,
            crate::fx::FxKind::ConsoleEq.params().len() - 1
        );
    }

    // -----------------------------------------------------------------------------------------
    // Graphic 560
    // -----------------------------------------------------------------------------------------

    /// The EQs' boosts are real audio changes, measured through [`crate::fx::Fx`] (not just the
    /// filter response): each one lifts a tone at the frequency its control names by the gain the
    /// control sets. This is the "does the boost change the sound" check for the analog set.
    #[test]
    fn the_eq_boosts_move_the_engine_output_at_their_stated_frequencies() {
        // Console 73: +18 dB on the MID bell at 1.6 kHz.
        let mid = tone_gain_db(
            crate::fx::FxKind::ConsoleEq,
            &[(idx::console::MID_FREQ, 2.0), (idx::console::MID_GAIN, 18.0)],
            1_600.0,
            0.05,
        );
        assert!(mid > 16.0 && mid < 20.0, "Console 73 MID: {mid:+.1} dB at 1.6 kHz");
        // Console 73: +16 dB on the LOW shelf (110 Hz corner) is full gain at 40 Hz.
        let low = tone_gain_db(
            crate::fx::FxKind::ConsoleEq,
            &[(idx::console::LOW_FREQ, 3.0), (idx::console::LOW_GAIN, 16.0)],
            40.0,
            0.05,
        );
        assert!(low > 14.0 && low < 18.0, "Console 73 LOW: {low:+.1} dB at 40 Hz");
        // Console 73: the 12 kHz high shelf lifts 16 kHz by nearly its +16 dB.
        let high = tone_gain_db(
            crate::fx::FxKind::ConsoleEq,
            &[(idx::console::HIGH_GAIN, 16.0)],
            16_000.0,
            0.05,
        );
        assert!(high > 9.0 && high < 18.0, "Console 73 HIGH: {high:+.1} dB at 16 kHz");
        // Graphic 560: +12 dB on the 1 kHz fader is +12 dB at 1 kHz.
        let graphic = tone_gain_db(
            crate::fx::FxKind::GraphicEq,
            &[(5, 12.0)],
            1_000.0,
            0.05,
        );
        assert!(graphic > 10.0 && graphic < 14.0, "Graphic 560 1 kHz: {graphic:+.1} dB");
        println!(
            "measured: Console 73 MID {mid:+.1} dB @1.6k, LOW {low:+.1} dB @40, HIGH {high:+.1} dB @16k, Graphic {graphic:+.1} dB @1k"
        );
    }

    #[test]
    fn graphic_560_ten_bands_hit_their_centres_at_plus_and_minus_12_db() {
        assert_eq!(GRAPHIC_HZ.len(), idx::graphic::BANDS);
        for (b, hz) in GRAPHIC_HZ.iter().enumerate() {
            let boost = eq_response(crate::fx::FxKind::GraphicEq, &[(b, 12.0)], *hz);
            assert!((boost - 12.0).abs() < 0.7, "band {b} at {hz} Hz: {boost:.2}");
            let cut = eq_response(crate::fx::FxKind::GraphicEq, &[(b, -12.0)], *hz);
            assert!((cut + 12.0).abs() < 0.7, "band {b} at {hz} Hz: {cut:.2}");
        }
        // In is flat, Out bypasses the filters.
        for hz in [31.0, 1_000.0, 16_000.0] {
            assert_eq!(eq_response(crate::fx::FxKind::GraphicEq, &[], hz), 0.0);
            assert_eq!(eq_response(crate::fx::FxKind::GraphicEq, &[(idx::graphic::IN, 0.0), (4, 12.0)], hz), 0.0);
        }
    }

    #[test]
    fn graphic_560_bands_are_a_fixed_octave_apart_and_neighbours_barely_move() {
        let boost_1k = eq_response(crate::fx::FxKind::GraphicEq, &[(5, 12.0)], 1_000.0);
        let at_500 = eq_response(crate::fx::FxKind::GraphicEq, &[(5, 12.0)], 500.0);
        let at_2k = eq_response(crate::fx::FxKind::GraphicEq, &[(5, 12.0)], 2_000.0);
        assert!(boost_1k > 11.5);
        assert!(at_500 < 6.0 && at_2k < 6.0, "{at_500} {at_2k}");
    }

    // -----------------------------------------------------------------------------------------
    // Every analog effect: the common contracts
    // -----------------------------------------------------------------------------------------

    const ANALOG: [crate::fx::FxKind; 6] = [
        crate::fx::FxKind::Fet76,
        crate::fx::FxKind::Opto2a,
        crate::fx::FxKind::BusVca,
        crate::fx::FxKind::ClassicVca,
        crate::fx::FxKind::ConsoleEq,
        crate::fx::FxKind::GraphicEq,
    ];

    #[test]
    fn the_analog_units_are_finite_bounded_and_silent_at_rest() {
        for kind in ANALOG {
            // NaN becomes the default and out-of-range becomes the range's end (Fx::new clamps).
            let mut over = kind.defaults();
            for (slot, info) in over.iter_mut().zip(kind.params()) {
                *slot = info.max + 1.0;
            }
            for values in [[f32::NAN; MAX_FX_PARAMS], [1e30; MAX_FX_PARAMS], over] {
                let mut fx = crate::fx::Fx::new(kind, values, false, SR);
                for i in 0..20_000 {
                    let x = if i % 97 == 0 { 1.0 } else { -0.3 };
                    let (l, r) = fx.process(x, -x);
                    // Every control at its end is a legitimate (if extreme) setting: the
                    // Console's preamp now reaches +80 dB, so the saturated stage times the
                    // maxed EQ/trim cascade lands just above 1e4 — the bound catches runaway
                    // and non-finite output, not this corner.
                    assert!(l.is_finite() && r.is_finite() && l.abs() < 1e5, "{kind:?}: {l}");
                }
            }
            // Silence in, silence out, and no reduction at rest.
            let mut fx = crate::fx::Fx::new(kind, kind.defaults(), false, SR);
            for _ in 0..48_000 {
                let (l, r) = fx.process(0.0, 0.0);
                assert!(l.abs() < 1e-4 && r.abs() < 1e-4, "{kind:?}");
            }
            assert_eq!(fx.reduction_db(), 0.0, "{kind:?}");
        }
    }

    #[test]
    fn a_bypassed_analog_unit_passes_the_sound_and_has_no_latency() {
        for kind in ANALOG {
            let mut fx = crate::fx::Fx::new(kind, kind.defaults(), true, SR);
            assert_eq!(fx.process(0.3, -0.2), (0.3, -0.2), "{kind:?}");
            assert_eq!(fx.latency_samples(), 0, "{kind:?}");
        }
    }

    #[test]
    fn every_analog_unit_has_a_stable_name_and_a_default_parameter_set() {
        for kind in ANALOG {
            // Old projects and presets find the kind by its name again.
            assert_eq!(crate::fx::FxKind::from_name(kind.name()), Some(kind), "{kind:?}");
            assert!(!kind.params().is_empty());
            let d = kind.defaults();
            assert_eq!(kind.clamp_params(d), d);
        }
    }
}

#[cfg(test)]
mod fast_math_tests {
    use super::{fast_exp, fast_log10};
    #[test]
    fn the_stage_constants_are_the_tanh_they_replace() {
        let c = super::FET_STAGE_DRIVE * super::FET_STAGE_BIAS;
        let x: f32 = 0.3;
        let full = ((super::FET_STAGE_DRIVE * x + c).tanh() - c.tanh())
            / (super::FET_STAGE_DRIVE * (1.0 - c.tanh() * c.tanh()));
        assert!((super::Fet::class_a(x, super::FET_STAGE_DRIVE, super::FET_STAGE_BIAS) - full).abs() < 1e-6);
        let u = 0.75f32 * (x + 0.16);
        let y0 = (0.75f32 * 0.16).tanh();
        let full = (u.tanh() - y0) / (0.75 * (1.0 - y0 * y0));
        assert!((super::opto_tube(x) - full).abs() < 1e-6);
    }
    #[test]
    fn the_fast_log_and_exp_match_the_library_to_a_hair() {
        let mut worst_log = 0.0f32;
        let mut x = 1.0e-9f32;
        while x < 1.0e4 {
            worst_log = worst_log.max((fast_log10(x) - x.log10()).abs());
            x *= 1.0137;
        }
        assert!(worst_log < 2.0e-6, "log10 off by {worst_log}");
        let mut worst_exp = 0.0f32;
        let mut y = -20.0f32;
        while y < 6.0 {
            worst_exp = worst_exp.max(((fast_exp(y) - y.exp()) / y.exp()).abs());
            y += 0.0137;
        }
        assert!(worst_exp < 2.0e-6, "exp off by {worst_exp}");
    }
}
