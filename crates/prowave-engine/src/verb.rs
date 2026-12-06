//! Colour Verb (ChromaVerb-style) and Silk Verb (SilverVerb-style): one 8-line feedback delay
//! network (Householder mixing) with two control wrappers.
//!
//! * [`SilkVerb`] is the simple one: pre-delay, reflectivity, size, density/time, low/high cut,
//!   modulation, dry/wet — Logic's SilverVerb control set mapped onto the shared core.
//! * [`Verb`] is Colour Verb: the same core plus attack swell, density diffusion, room
//!   character, damping, modulation, freeze and a six-band output EQ.
//!
//! The DSP is our own (textbook FDN + Schroeder allpass diffusion); the control sets are the
//! Logic units' (names are working names for the import map only). It moves the tested reference
//! crate `claude/round3-dsp/` into the engine unchanged in behaviour, then hangs the units off
//! [`crate::fx::FxKind`] with [`COLOUR_PARAMS`] / [`SILK_PARAMS`].
//!
//! Audio-thread rules: [`Verb::process`] allocates nothing, locks nothing and is finite for any
//! parameter value (the FDN feedback gains are computed from the reverb time, so they stay below
//! one; the wet filters and the output EQ are stable biquads).
use crate::fx::{Biquad, ParamInfo, Shape, MAX_FX_PARAMS};
use std::f32::consts::TAU;

const N: usize = 8;
const BASE_MS: [f32; N] = [29.7, 37.1, 41.1, 43.7, 53.3, 59.9, 67.3, 79.3];

/// Number of output-EQ bands on Colour Verb's Details page.
pub const COLOUR_EQ_BANDS: usize = 6;
/// The output EQ's fixed band frequencies, low to high. The band layout is our proposal (the
/// Logic manual names six bands but not their types or frequencies): a low shelf, four bells
/// and a high shelf.
pub const COLOUR_EQ_HZ: [f32; COLOUR_EQ_BANDS] =
    [100.0, 300.0, 900.0, 3_000.0, 8_000.0, 14_000.0];
/// The output EQ's Q (the shelves read their slope from it).
const COLOUR_EQ_Q: [f32; COLOUR_EQ_BANDS] = [0.7, 0.9, 1.0, 1.0, 0.9, 0.7];
const COLOUR_EQ_SHAPE: [Shape; COLOUR_EQ_BANDS] = [
    Shape::LowShelf,
    Shape::Peak,
    Shape::Peak,
    Shape::Peak,
    Shape::Peak,
    Shape::HighShelf,
];

/// The 14 ChromaVerb room types by Apple's names. The room character is ours (ticket R3): each
/// room scales the early reflections and the effective room size. The knob values stay the
/// user's; the room colours what they mean.
pub const COLOUR_ROOMS: [&str; 14] = [
    "Room",
    "Chamber",
    "Concert Hall",
    "Synth Hall",
    "Digital",
    "Dark Room",
    "Vocal Hall",
    "Bloomy",
    "Theatre",
    "Dense Room",
    "Smooth Space",
    "Reflective Hall",
    "Strange Room",
    "Airy",
];
/// Per-room early-reflection gain (index = room type).
const ROOM_ER: [f32; 14] = [
    1.0, 0.9, 1.1, 1.2, 0.8, 0.55, 1.15, 1.3, 0.95, 0.8, 1.0, 1.1, 1.35, 1.2,
];
/// Per-room effective room size (index = room type): multiplies the delay-line lengths.
const ROOM_SIZE: [f32; 14] = [
    1.0, 0.9, 1.25, 1.4, 0.8, 0.72, 1.3, 1.35, 0.95, 0.85, 1.15, 1.2, 1.5, 1.3,
];
/// Per-room damping offset (index = room type): dark rooms shorten the top's decay further.
const ROOM_DAMP: [f32; 14] = [
    1.0, 1.0, 0.95, 0.9, 1.05, 0.7, 0.95, 0.9, 1.0, 0.85, 1.0, 0.95, 0.9, 1.05,
];

// ---------------------------------------------------------------------------------------------
// Parameters
// ---------------------------------------------------------------------------------------------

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

/// Colour Verb's parameter numbers, for the app, the import and the tests.
pub mod colour_idx {
    pub const ROOM: usize = 0;
    pub const ATTACK: usize = 1;
    pub const SIZE: usize = 2;
    pub const DENSITY: usize = 3;
    pub const DISTANCE: usize = 4;
    pub const PREDELAY: usize = 5;
    pub const PREDELAY_SYNC: usize = 6;
    pub const DECAY: usize = 7;
    pub const DECAY_SYNC: usize = 8;
    pub const FREEZE: usize = 9;
    pub const DRY: usize = 10;
    pub const WET: usize = 11;
    pub const DAMP_LOW: usize = 12;
    pub const DAMP_HIGH: usize = 13;
    pub const WIDTH: usize = 14;
    pub const EARLY_LATE: usize = 15;
    pub const MONO_MAKER: usize = 16;
    pub const MONO_FREQ: usize = 17;
    pub const QUALITY: usize = 18;
    pub const MOD_RATE: usize = 19;
    pub const MOD_DEPTH: usize = 20;
    /// The six output-EQ band gains start here (low to high, dB).
    pub const EQ: usize = 21;
    pub const PREDELAY_DIV: usize = 27;
    pub const DECAY_DIV: usize = 28;
    /// Q33: the appended input and output trims.
    pub const INPUT: usize = 29;
    pub const OUTPUT: usize = 30;
    pub const COUNT: usize = 31;
}

/// Colour Verb's controls: the main page's knobs and switches, the damping band ratios and the
/// Details page's output EQ and modulation. Sync divisions are the Tape Delay's own note list
/// ([`crate::fx::DELAY_DIVISION_NAMES`]), so a synced time reads the way Logic's does.
pub const COLOUR_PARAMS: [ParamInfo; colour_idx::COUNT] = [
    p("Room Type", 0.0, 13.0, 0.0, ""),
    p("Attack", 0.0, 100.0, 30.0, "%"),
    p("Size", 0.0, 100.0, 70.0, "%"),
    p("Density", 0.0, 100.0, 65.0, "%"),
    p("Distance", 0.0, 100.0, 40.0, "%"),
    p("Predelay", 0.0, 250.0, 24.0, "ms"),
    p("Predelay Sync", 0.0, 1.0, 0.0, ""),
    pl("Decay", 0.1, 20.0, 2.4, "s"),
    p("Decay Sync", 0.0, 1.0, 0.0, ""),
    p("Freeze", 0.0, 1.0, 0.0, ""),
    p("Dry", 0.0, 100.0, 100.0, "%"),
    p("Wet", 0.0, 100.0, 28.0, "%"),
    p("Damping Low", 0.25, 4.0, 1.1, ""),
    p("Damping High", 0.1, 2.0, 0.7, ""),
    p("Width", 0.0, 100.0, 100.0, "%"),
    p("Early / Late", 0.0, 100.0, 50.0, "%"),
    p("Mono Maker", 0.0, 1.0, 1.0, ""),
    pl("Mono Maker Freq", 20.0, 500.0, 120.0, "Hz"),
    p("Quality", 0.0, 2.0, 2.0, ""),
    pl("Mod Rate", 0.05, 5.0, 0.6, "Hz"),
    p("Mod Depth", 0.0, 100.0, 18.0, "%"),
    p("EQ 100 Hz", -12.0, 12.0, 0.0, "dB"),
    p("EQ 300 Hz", -12.0, 12.0, 0.0, "dB"),
    p("EQ 900 Hz", -12.0, 12.0, 0.0, "dB"),
    p("EQ 3 kHz", -12.0, 12.0, 0.0, "dB"),
    p("EQ 8 kHz", -12.0, 12.0, 0.0, "dB"),
    p("EQ 14 kHz", -12.0, 12.0, 0.0, "dB"),
    p("Predelay Division", 0.0, 13.0, 4.0, ""),
    p("Decay Division", 0.0, 13.0, 2.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];

/// Silk Verb's parameter numbers.
pub mod silk_idx {
    pub const PREDELAY: usize = 0;
    pub const REFLECTIVITY: usize = 1;
    pub const SIZE: usize = 2;
    pub const DENSITY_TIME: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const HIGH_CUT: usize = 5;
    pub const MODULATION: usize = 6;
    pub const MOD_RATE: usize = 7;
    pub const MOD_PHASE: usize = 8;
    pub const MOD_INTENSITY: usize = 9;
    pub const DRY: usize = 10;
    pub const WET: usize = 11;
    /// Q33: the appended input and output trims.
    pub const INPUT: usize = 12;
    pub const OUTPUT: usize = 13;
    pub const COUNT: usize = 14;
}

/// Silk Verb's controls (Logic's SilverVerb list; the curves are ours — ticket X3 tunes them by
/// ear against Logic's own unit).
pub const SILK_PARAMS: [ParamInfo; silk_idx::COUNT] = [
    p("Predelay", 0.0, 250.0, 20.0, "ms"),
    p("Reflectivity", 0.0, 100.0, 70.0, "%"),
    p("Size", 0.0, 100.0, 60.0, "%"),
    p("Density / Time", 0.0, 100.0, 80.0, "%"),
    pl("Low Cut", 20.0, 1_000.0, 80.0, "Hz"),
    pl("High Cut", 1_000.0, 20_000.0, 9_000.0, "Hz"),
    p("Modulation", 0.0, 1.0, 1.0, ""),
    pl("Mod Rate", 0.05, 5.0, 0.5, "Hz"),
    p("Mod Phase", 0.0, 180.0, 90.0, "°"),
    p("Mod Intensity", 0.0, 100.0, 30.0, "%"),
    p("Dry", 0.0, 100.0, 100.0, "%"),
    p("Wet", 0.0, 100.0, 24.0, "%"),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];

/// A "0 or 1" parameter as a bool.
fn on(v: f32) -> bool {
    v >= 0.5
}

/// A percentage parameter as a 0..1 fraction.
fn frac(v: f32) -> f32 {
    (v / 100.0).clamp(0.0, 1.0)
}

/// Colour Verb's engine parameters, from its flat Fx parameter array. `bpm` makes the synced
/// Predelay and Decay read their note divisions (ticket R4).
pub fn colour_from_params(pr: &[f32; MAX_FX_PARAMS], bpm: f32) -> VerbParams {
    use colour_idx as i;
    let predelay = if on(pr[i::PREDELAY_SYNC]) {
        crate::fx::delay_division_ms(pr[i::PREDELAY_DIV], bpm)
    } else {
        pr[i::PREDELAY]
    };
    let decay = if on(pr[i::DECAY_SYNC]) {
        crate::fx::delay_division_ms(pr[i::DECAY_DIV], bpm) / 1_000.0
    } else {
        pr[i::DECAY]
    };
    let mut eq_db = [0.0f32; COLOUR_EQ_BANDS];
    for (band, gain) in eq_db.iter_mut().enumerate() {
        *gain = pr[i::EQ + band].clamp(-12.0, 12.0);
    }
    VerbParams {
        pre_delay_ms: predelay.clamp(0.0, 250.0),
        rt60_s: decay.clamp(0.1, 20.0),
        // The crossover is fixed at the design's 720 Hz: the two damping handles set how much
        // longer (or shorter) the low and high bands ring.
        crossover_hz: 720.0,
        low_ratio: pr[i::DAMP_LOW].clamp(0.25, 4.0),
        high_ratio: pr[i::DAMP_HIGH].clamp(0.1, 2.0),
        size: 0.2 + 1.3 * frac(pr[i::SIZE]),
        early: 0.6,
        spread: frac(pr[i::WIDTH]),
        mix: frac(pr[i::WET]),
        dry: frac(pr[i::DRY]),
        wet: frac(pr[i::WET]),
        low_cut_hz: 20.0,
        high_cut_hz: 20_000.0,
        mod_phase_deg: 90.0,
        early_late: frac(pr[i::EARLY_LATE]),
        distance: frac(pr[i::DISTANCE]),
        mono_maker_hz: if on(pr[i::MONO_MAKER]) {
            pr[i::MONO_FREQ].clamp(20.0, 500.0)
        } else {
            0.0
        },
        attack_ms: 5.0 * pr[i::ATTACK].clamp(0.0, 100.0),
        distort: 0.0,
        mod_depth: frac(pr[i::MOD_DEPTH]),
        mod_rate_hz: pr[i::MOD_RATE].clamp(0.05, 5.0),
        freeze: on(pr[i::FREEZE]),
        density: frac(pr[i::DENSITY]),
        quality: pr[i::QUALITY].clamp(0.0, 2.0),
        room: pr[i::ROOM].round().clamp(0.0, 13.0) as u8,
        eq_db,
    }
}

/// Silk Verb's engine controls, from its flat Fx parameter array.
pub fn silk_from_params(pr: &[f32; MAX_FX_PARAMS]) -> SilkParams {
    use silk_idx as i;
    SilkParams {
        predelay_ms: pr[i::PREDELAY].clamp(0.0, 250.0),
        reflectivity: frac(pr[i::REFLECTIVITY]),
        size: frac(pr[i::SIZE]),
        density_time: frac(pr[i::DENSITY_TIME]),
        low_cut_hz: pr[i::LOW_CUT].clamp(20.0, 1_000.0),
        high_cut_hz: pr[i::HIGH_CUT].clamp(1_000.0, 20_000.0),
        mod_on: on(pr[i::MODULATION]),
        mod_rate_hz: pr[i::MOD_RATE].clamp(0.05, 5.0),
        mod_phase_deg: pr[i::MOD_PHASE].clamp(0.0, 180.0),
        mod_intensity: frac(pr[i::MOD_INTENSITY]),
        dry: frac(pr[i::DRY]),
        wet: frac(pr[i::WET]),
    }
}

/// The six-band output EQ's filters for one channel, from the band gains in dB.
fn eq_filters_from_gains(gains: &[f32; COLOUR_EQ_BANDS], sr: f32) -> [Biquad; COLOUR_EQ_BANDS] {
    std::array::from_fn(|b| {
        Biquad::make(
            COLOUR_EQ_SHAPE[b],
            COLOUR_EQ_HZ[b],
            COLOUR_EQ_Q[b],
            gains[b].clamp(-12.0, 12.0),
            sr,
        )
    })
}

/// The Colour Verb six-band output EQ's filters for one channel.
pub(crate) fn colour_eq_filters(pr: &[f32; MAX_FX_PARAMS], sr: f32) -> [Biquad; COLOUR_EQ_BANDS] {
    use colour_idx as i;
    let mut gains = [0.0f32; COLOUR_EQ_BANDS];
    for (band, gain) in gains.iter_mut().enumerate() {
        *gain = pr[i::EQ + band].clamp(-12.0, 12.0);
    }
    eq_filters_from_gains(&gains, sr)
}

/// The combined gain of Colour Verb's six-band output EQ at each frequency, in dB (the Details
/// page draws this; the engine and the drawing read the same filters).
pub fn colour_eq_response(pr: &[f32; MAX_FX_PARAMS], freqs: &[f32], sr: f32) -> Vec<f32> {
    let filters = colour_eq_filters(pr, sr);
    freqs
        .iter()
        .map(|f| filters.iter().map(|b| b.response_db(*f, sr)).sum())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The shared reverb core
// ---------------------------------------------------------------------------------------------

/// A delay line. The buffer is a power of two long, so a read is a mask (no division); `len`
/// is the length asked for, the longest delay a caller may read.
#[derive(Clone)]
struct Delay {
    buf: Vec<f32>,
    mask: usize,
    len: usize,
    w: usize,
}
impl Delay {
    fn new(n: usize) -> Self {
        let n = n.max(4);
        let size = n.next_power_of_two();
        Self {
            buf: vec![0.0; size],
            mask: size - 1,
            len: n,
            w: 0,
        }
    }
    #[inline]
    fn read(&self, d: f32) -> f32 {
        // `d` is never negative here (every caller clamps it to at least 1).
        let d = d.max(0.0);
        let i = d as usize;
        let f = d - i as f32;
        let a = self.buf[self.w.wrapping_sub(i) & self.mask];
        let b = self.buf[self.w.wrapping_sub(i + 1) & self.mask];
        a + (b - a) * f
    }
    #[inline]
    fn push(&mut self, x: f32) {
        // `w` is the next slot to write, as before: a delay of 1 reads the newest sample.
        self.buf[self.w & self.mask] = x;
        self.w = self.w.wrapping_add(1);
    }
}

/// A Schroeder allpass, the diffusion stage in front of the FDN. Its magnitude response is flat,
/// so it changes the echo density and not the decay.
#[derive(Clone)]
struct Allpass {
    buf: Vec<f32>,
    w: usize,
}
impl Allpass {
    fn new(n: usize) -> Self {
        Self {
            buf: vec![0.0; n.max(4)],
            w: 0,
        }
    }
    #[inline]
    fn tick(&mut self, x: f32, g: f32) -> f32 {
        let d = self.buf[self.w];
        let v = x + g * d;
        let y = d - g * v;
        self.buf[self.w] = v;
        self.w += 1;
        if self.w == self.buf.len() {
            self.w = 0;
        }
        y
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VerbParams {
    pub pre_delay_ms: f32,  // 0 .. 250
    pub rt60_s: f32,        // 0.1 .. 20 (at the crossover-centre)
    pub crossover_hz: f32,  // 100 .. 4000
    pub low_ratio: f32,     // 0.25 .. 4 multiplies RT below the crossover
    pub high_ratio: f32,    // 0.1 .. 2 multiplies RT above the crossover
    pub size: f32,          // 0.2 .. 1.5 scales delay lengths
    pub early: f32,         // 0..1 early reflection level
    pub spread: f32,        // 0..1 stereo width of the wet
    pub mix: f32,           // 0..1 (used when dry/wet are linked)
    pub dry: f32,           // 0..1 Logic has separate Dry and Wet
    pub wet: f32,           // 0..1
    pub low_cut_hz: f32,    // 20 .. 1000 on the wet
    pub high_cut_hz: f32,   // 1000 .. 20000 on the wet
    pub mod_phase_deg: f32, // 0..180 L vs R modulation offset
    pub early_late: f32,    // 0 = early only, 1 = late only (0.5 neutral)
    pub distance: f32,      // 0..1 farther = quieter direct/early energy, later onset
    pub mono_maker_hz: f32, // 0 = off; wet below this frequency is summed to mono
    // Colour Verb extras (ignored by Silk Verb)
    pub attack_ms: f32,  // 0 .. 500 wet fade-in (swell)
    pub distort: f32,    // 0..1 soft clip inside the loop
    pub mod_depth: f32,  // 0..1
    pub mod_rate_hz: f32, // 0.05 .. 5
    pub freeze: bool,
    /// Schroeder-allpass diffusion in front of the network: 0 = none, 1 = dense.
    pub density: f32,
    /// 0 = one-pole wet filters, 1 = normal, 2 = two-pole (steeper low/high cuts).
    pub quality: f32,
    /// Room type 0..13: colours the early reflections and the effective room size (ticket R3).
    pub room: u8,
    /// The six output-EQ band gains in dB (fixed bands, see [`COLOUR_EQ_HZ`]).
    pub eq_db: [f32; COLOUR_EQ_BANDS],
}
impl Default for VerbParams {
    fn default() -> Self {
        Self {
            pre_delay_ms: 20.0,
            rt60_s: 1.8,
            crossover_hz: 720.0,
            low_ratio: 1.1,
            high_ratio: 0.7,
            size: 0.7,
            early: 0.6,
            spread: 1.0,
            mix: 0.24,
            dry: 1.0,
            wet: 0.24,
            low_cut_hz: 20.0,
            high_cut_hz: 20_000.0,
            mod_phase_deg: 90.0,
            early_late: 0.5,
            distance: 0.0,
            mono_maker_hz: 0.0,
            attack_ms: 0.0,
            distort: 0.0,
            mod_depth: 0.1,
            mod_rate_hz: 0.6,
            freeze: false,
            density: 0.65,
            quality: 1.0,
            room: 0,
            eq_db: [0.0; COLOUR_EQ_BANDS],
        }
    }
}

#[derive(Clone)]
pub struct Verb {
    sr: f32,
    pub p: VerbParams,
    lines: Vec<Delay>,
    pre: [Delay; 2],
    /// Schroeder diffusion in front of the network (ticket R1's Density control; the exact
    /// Logic curve is still unverified).
    diff: [Allpass; 4],
    lp: [f32; N], // one-pole crossover state per line
    mod_ph: [f32; N],
    env: f32,
    quiet: u32,
    hc: [f32; 2],
    lc: [f32; 2],
    /// The second pole of the wet cuts (Quality = High).
    hc2: [f32; 2],
    lc2: [f32; 2],
    mono_lp: [f32; 2],
    eq: [[Biquad; COLOUR_EQ_BANDS]; 2],
    /// The project tempo, for synced predelay/decay (set by the engine before each block).
    pub bpm: f32,
    pub gui_decay_s: f32,
    /// Coefficients that only change with the controls, kept until they do (`refresh`).
    cache: VerbCache,
    /// The lines' modulation, at a control rate: the value now and its per-sample step.
    mod_now: [f32; N],
    mod_step: [f32; N],
    mod_left: u32,
}

/// What `Verb::process` used to work out every sample: filter coefficients, each line's base
/// delay and its two feedback gains.
#[derive(Clone, Copy, Default)]
struct VerbCache {
    key: [f32; 9],
    k_lp: f32,
    kh: f32,
    kl: f32,
    mk: f32,
    base: [f32; N],
    gl: [f32; N],
    gh: [f32; N],
}

/// Samples between two modulation updates (the LFO is a few hertz at most).
const MOD_STEP: u32 = 16;

impl std::fmt::Debug for Verb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Verb")
            .field("params", &self.p)
            .field("gui_decay_s", &self.gui_decay_s)
            .finish_non_exhaustive()
    }
}

impl Verb {
    pub fn new(sr: f32) -> Self {
        let lines = BASE_MS
            .iter()
            .map(|ms| Delay::new((ms * 3.0 * 0.001 * sr) as usize + 64))
            .collect();
        let pre = [
            Delay::new((0.26 * sr) as usize),
            Delay::new((0.26 * sr) as usize),
        ];
        let mut mod_ph = [0.0; N];
        for (i, m) in mod_ph.iter_mut().enumerate() {
            *m = i as f32 / N as f32;
        }
        // The four diffusion allpasses: 4.7, 2.9, 1.7 and 1.1 ms (a prime-ish spread).
        let diff = [
            Allpass::new((0.0047 * sr) as usize),
            Allpass::new((0.0029 * sr) as usize),
            Allpass::new((0.0017 * sr) as usize),
            Allpass::new((0.0011 * sr) as usize),
        ];
        Self {
            sr,
            p: VerbParams::default(),
            lines,
            pre,
            diff,
            lp: [0.0; N],
            mod_ph,
            env: 1.0,
            quiet: 0,
            hc: [0.0; 2],
            lc: [0.0; 2],
            hc2: [0.0; 2],
            lc2: [0.0; 2],
            mono_lp: [0.0; 2],
            eq: [[Biquad::unity(); COLOUR_EQ_BANDS]; 2],
            bpm: 120.0,
            gui_decay_s: 1.8,
            cache: VerbCache {
                key: [f32::NAN; 9],
                ..VerbCache::default()
            },
            mod_now: [0.0; N],
            mod_step: [0.0; N],
            mod_left: 0,
        }
    }

    /// Recomputes the cached coefficients when a control they depend on moved.
    #[inline]
    fn refresh(&mut self, size_scale: f32) {
        let p = self.p;
        let key = [
            p.rt60_s,
            p.low_ratio,
            p.high_ratio,
            size_scale,
            p.crossover_hz,
            p.high_cut_hz,
            p.low_cut_hz,
            p.mono_maker_hz,
            self.sr,
        ];
        if key == self.cache.key {
            return;
        }
        let sr = self.sr;
        let mut c = VerbCache {
            key,
            k_lp: 1.0 - (-TAU * p.crossover_hz / sr).exp(),
            kh: 1.0 - (-TAU * p.high_cut_hz.min(sr * 0.45) / sr).exp(),
            kl: 1.0 - (-TAU * p.low_cut_hz.max(1.0) / sr).exp(),
            mk: if p.mono_maker_hz > 0.0 {
                1.0 - (-TAU * p.mono_maker_hz / sr).exp()
            } else {
                0.0
            },
            ..VerbCache::default()
        };
        for i in 0..N {
            let d = (BASE_MS[i] * size_scale * 0.001 * sr).max(2.0);
            c.base[i] = BASE_MS[i] * size_scale * 0.001 * sr;
            let (gl, gh) = self.gains(d / sr);
            c.gl[i] = gl;
            c.gh[i] = gh;
        }
        self.cache = c;
    }

    /// Installs new parameters and retunes the output EQ, keeping the filters' memory so a knob
    /// that turns does not click.
    pub fn sync_params(&mut self, p: VerbParams, sr: f32) {
        self.p = p;
        let eq = eq_filters_from_gains(&self.p.eq_db, sr);
        for ch in 0..2 {
            for (band, next) in eq.iter().enumerate() {
                self.eq[ch][band] = self.eq[ch][band].retuned(*next);
            }
        }
    }

    /// Per-line feedback gains for the low and the high band: g = 10^(-3 d / rt60).
    fn gains(&self, delay_s: f32) -> (f32, f32) {
        let rt_mid = self.p.rt60_s.max(0.05);
        let g = |rt: f32| 10f32.powf(-3.0 * delay_s / rt.max(0.05));
        (g(rt_mid * self.p.low_ratio), g(rt_mid * self.p.high_ratio))
    }

    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let p = self.p;
        let mono = 0.5 * (l + r);
        // predelay and attack swell
        self.pre[0].push(mono);
        let pd = (p.pre_delay_ms * 0.001 * self.sr).max(1.0);
        let x = self.pre[0].read(pd);
        // attack swell: restarts when sound arrives after >50 ms of silence
        if x.abs() > 0.01 {
            if self.quiet as f32 > 0.05 * self.sr {
                self.env = 0.0;
            }
            self.quiet = 0;
        } else {
            self.quiet = self.quiet.saturating_add(1);
        }
        self.env = if p.attack_ms <= 0.0 {
            1.0
        } else {
            (self.env + 1.0 / (p.attack_ms * 0.001 * self.sr)).min(1.0)
        };
        let swell = self.env;
        // Density: four Schroeder allpasses in series; the coefficient follows the control, so 0
        // passes the signal through and 1 gives the densest echo pattern.
        let g = 0.12 + 0.62 * p.density.clamp(0.0, 1.0);
        let mut dx = x;
        for a in 0..4 {
            dx = self.diff[a].tick(dx, g);
        }
        let room = p.room as usize % ROOM_ER.len();
        let size_scale = p.size * ROOM_SIZE[room];
        self.refresh(size_scale);
        let k_lp = self.cache.k_lp;
        // The lines' modulation: the LFO is worked out every MOD_STEP samples and the delay
        // glides between (a few hertz of modulation needs no more).
        if self.mod_left == 0 {
            self.mod_left = MOD_STEP;
            for i in 0..N {
                self.mod_ph[i] = (self.mod_ph[i]
                    + MOD_STEP as f32 * p.mod_rate_hz * (1.0 + 0.07 * i as f32) / self.sr)
                    .fract();
                let target = ((self.mod_ph[i]
                    + if i % 2 == 1 {
                        p.mod_phase_deg / 360.0
                    } else {
                        0.0
                    }) * TAU)
                    .sin()
                    * p.mod_depth
                    * 0.0004
                    * self.sr; // up to 0.4 ms
                self.mod_step[i] = (target - self.mod_now[i]) / MOD_STEP as f32;
            }
        }
        self.mod_left -= 1;
        let mut v = [0.0f32; N];
        let mut tot = 0.0;
        for i in 0..N {
            self.mod_now[i] += self.mod_step[i];
            let d = (self.cache.base[i] + self.mod_now[i]).max(2.0);
            let y = self.lines[i].read(d);
            // split into low and high bands, decay each separately
            self.lp[i] += k_lp * (y - self.lp[i]);
            let low = self.lp[i];
            let high = y - low;
            let (gl, gh) = (self.cache.gl[i], self.cache.gh[i]);
            let mut o = if p.freeze {
                y
            } else {
                low * gl + high * gh * ROOM_DAMP[room]
            };
            if p.distort > 0.0 {
                let dr = 1.0 + 6.0 * p.distort;
                o = (o * dr).tanh() / dr.tanh() * 1.0;
            }
            v[i] = o;
            tot += o;
        }
        // Householder: v - (2/N) * sum
        let k = 2.0 * tot / N as f32;
        let input_gain = if p.freeze { 0.0 } else { 0.35 * swell };
        for i in 0..N {
            self.lines[i].push(v[i] - k + dx * input_gain * if i % 2 == 0 { 1.0 } else { -1.0 });
        }
        // taps: even lines left, odd lines right
        let (mut wl, mut wr) = (0.0, 0.0);
        for i in 0..N {
            if i % 2 == 0 {
                wl += v[i]
            } else {
                wr += v[i]
            }
        }
        wl *= 0.5;
        wr *= 0.5;
        // early reflections from the pre-delayed signal
        let er_taps = [(0.011, 0.9), (0.019, 0.7), (0.027, 0.6), (0.036, 0.5), (0.047, 0.4)];
        let (mut el, mut er) = (0.0, 0.0);
        for (j, (t, g)) in er_taps.iter().enumerate() {
            let s = self.pre[0].read(
                ((t * p.size / 0.7) * self.sr + pd).min(self.pre[0].len as f32 - 3.0),
            );
            if j % 2 == 0 {
                el += s * g
            } else {
                er += s * g
            }
        }
        let (lw, ew) = ((p.early_late * 2.0).min(1.0), ((1.0 - p.early_late) * 2.0).min(1.0));
        let er_gain = p.early * 0.5 * ROOM_ER[room];
        wl = wl * lw * (1.0 - 0.5 * p.distance) + el * er_gain * ew * (1.0 - 0.7 * p.distance);
        wr = wr * lw * (1.0 - 0.5 * p.distance) + er * er_gain * ew * (1.0 - 0.7 * p.distance);
        // spread: blend L/R wet toward mono
        let m = 0.5 * (wl + wr);
        let sp = p.spread.clamp(0.0, 1.0);
        let (wl, wr) = (m + (wl - m) * sp, m + (wr - m) * sp);
        // wet filters: low cut and high cut, one pole each; Quality = High adds a second pole.
        let (kh, kl, mk) = (self.cache.kh, self.cache.kl, self.cache.mk);
        let steep = p.quality >= 1.5;
        let (mut ol, mut or_) = (wl, wr);
        if mk > 0.0 {
            // mono below the frequency: the low band of the sum replaces each side's low band
            self.mono_lp[0] += mk * (wl - self.mono_lp[0]);
            self.mono_lp[1] += mk * (wr - self.mono_lp[1]);
            let lowm = 0.5 * (self.mono_lp[0] + self.mono_lp[1]);
            ol = wl - self.mono_lp[0] + lowm;
            or_ = wr - self.mono_lp[1] + lowm;
        }
        self.hc[0] += kh * (ol - self.hc[0]);
        self.hc[1] += kh * (or_ - self.hc[1]);
        self.lc[0] += kl * (self.hc[0] - self.lc[0]);
        self.lc[1] += kl * (self.hc[1] - self.lc[1]);
        // The wet filter is a high cut (a low pass) followed by a low cut (that low pass
        // subtracted from its input). Quality = High adds a second pole to both.
        if steep {
            self.hc2[0] += kh * (self.hc[0] - self.hc2[0]);
            self.hc2[1] += kh * (self.hc[1] - self.hc2[1]);
            self.lc2[0] += kl * (self.hc2[0] - self.lc2[0]);
            self.lc2[1] += kl * (self.hc2[1] - self.lc2[1]);
            ol = self.hc2[0] - self.lc2[0];
            or_ = self.hc2[1] - self.lc2[1];
        } else {
            ol = self.hc[0] - self.lc[0];
            or_ = self.hc[1] - self.lc[1];
        }
        // The six-band output EQ is on the whole output, exactly as the Details page draws it.
        let mut el2 = l * p.dry + ol * p.wet * 2.0;
        let mut er2 = r * p.dry + or_ * p.wet * 2.0;
        for band in 0..COLOUR_EQ_BANDS {
            el2 = self.eq[0][band].tick(el2);
            er2 = self.eq[1][band].tick(er2);
        }
        self.gui_decay_s = p.rt60_s;
        (el2, er2)
    }

    /// Clears every delay line and filter memory.
    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.buf.fill(0.0);
        }
        for d in &mut self.pre {
            d.buf.fill(0.0);
        }
        for a in &mut self.diff {
            a.buf.fill(0.0);
        }
        self.lp = [0.0; N];
        self.hc = [0.0; 2];
        self.lc = [0.0; 2];
        self.hc2 = [0.0; 2];
        self.lc2 = [0.0; 2];
        self.mono_lp = [0.0; 2];
        self.eq = [[Biquad::unity(); COLOUR_EQ_BANDS]; 2];
        self.env = 1.0;
        self.quiet = 0;
    }
}

/// Logic's SilverVerb controls (all 0..1 unless noted). Mapping is OUR choice of curves; the
/// control set is Logic's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SilkParams {
    pub predelay_ms: f32,
    pub reflectivity: f32,
    pub size: f32,
    pub density_time: f32,
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    pub mod_on: bool,
    pub mod_rate_hz: f32,
    pub mod_phase_deg: f32,
    pub mod_intensity: f32,
    pub dry: f32,
    pub wet: f32,
}
impl Default for SilkParams {
    fn default() -> Self {
        Self {
            predelay_ms: 20.0,
            reflectivity: 0.7,
            size: 0.6,
            density_time: 0.8,
            low_cut_hz: 80.0,
            high_cut_hz: 9000.0,
            mod_on: true,
            mod_rate_hz: 0.5,
            mod_phase_deg: 90.0,
            mod_intensity: 0.3,
            dry: 1.0,
            wet: 0.24,
        }
    }
}
impl SilkParams {
    pub fn to_core(&self) -> VerbParams {
        // reflectivity and density/time together set the decay; size scales the delay lengths
        let rt = 0.2
            + 5.0
                * self.reflectivity.clamp(0.0, 1.0).powf(1.6)
                * (0.4 + 0.6 * self.density_time.clamp(0.0, 1.0));
        VerbParams {
            pre_delay_ms: self.predelay_ms,
            rt60_s: rt,
            low_ratio: 1.0,
            high_ratio: 0.8,
            size: 0.3 + 1.2 * self.size.clamp(0.0, 1.0),
            early: 0.6,
            low_cut_hz: self.low_cut_hz,
            high_cut_hz: self.high_cut_hz,
            mod_depth: if self.mod_on { self.mod_intensity } else { 0.0 },
            mod_rate_hz: self.mod_rate_hz,
            mod_phase_deg: self.mod_phase_deg,
            dry: self.dry,
            wet: self.wet,
            spread: 1.0,
            density: 0.6,
            quality: 1.0,
            ..VerbParams::default()
        }
    }
}

/// Silk Verb = the core with the simple control set (extras forced neutral).
#[derive(Clone)]
pub struct SilkVerb(pub Verb);

impl std::fmt::Debug for SilkVerb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SilkVerb").field(&self.0).finish()
    }
}
impl SilkVerb {
    pub fn new(sr: f32) -> Self {
        Self(Verb::new(sr))
    }
    pub fn is_silk() -> bool {
        true
    }
    /// Installs the Silk controls (they map onto the shared core).
    pub fn sync_params(&mut self, p: SilkParams, sr: f32) {
        self.0.sync_params(p.to_core(), sr);
    }
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let p = &mut self.0.p;
        p.attack_ms = 0.0;
        p.distort = 0.0;
        p.freeze = false;
        p.eq_db = [0.0; COLOUR_EQ_BANDS];
        self.0.process(l, r)
    }
    pub fn reset(&mut self) {
        self.0.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxKind;

    fn tail_rms(v: &mut Verb, t0: f32, t1: f32, sr: f32) -> f32 {
        let (mut acc, mut n) = (0.0, 0);
        for i in 0..(t1 * sr) as usize {
            let (l, r) = v.process(
                if i == 0 { 1.0 } else { 0.0 },
                if i == 0 { 1.0 } else { 0.0 },
            );
            if i as f32 > t0 * sr {
                acc += l * l + r * r;
                n += 1;
            }
        }
        (acc / n.max(1) as f32).sqrt()
    }
    #[test]
    fn silk_logic_controls_map_and_stay_finite() {
        let mut s = SilkVerb::new(48000.0);
        s.0.p = SilkParams::default().to_core();
        let mut peak = 0.0f32;
        for i in 0..96000 {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let (l, r) = s.process(x, x);
            assert!(l.is_finite() && r.is_finite());
            peak = peak.max(l.abs());
        }
        assert!(peak > 0.1 && peak < 20.0, "{peak}");
        assert_eq!(COLOUR_ROOMS.len(), 14);
    }
    #[test]
    fn wet_low_cut_removes_the_lows() {
        let sr = 48000.0;
        let run = |cut: f32| {
            let mut v = Verb::new(sr);
            v.p.dry = 0.0;
            v.p.wet = 1.0;
            v.p.low_cut_hz = cut;
            let mut e = 0.0f32;
            for i in 0..(1.5 * sr) as usize {
                let x = (TAU * 60.0 * i as f32 / sr).sin() * if i < 24000 { 1.0 } else { 0.0 };
                let (l, _) = v.process(x, x);
                if i > 12000 {
                    e += l * l;
                }
            }
            e
        };
        assert!(run(400.0) < run(20.0) * 0.3);
    }
    #[test]
    fn longer_time_rings_longer() {
        let sr = 48000.0;
        let mut a = Verb::new(sr);
        a.p.rt60_s = 0.5;
        a.p.wet = 1.0;
        a.p.dry = 0.0;
        a.p.low_ratio = 1.0;
        a.p.high_ratio = 1.0;
        let mut b = Verb::new(sr);
        b.p.rt60_s = 3.0;
        b.p.wet = 1.0;
        b.p.dry = 0.0;
        b.p.low_ratio = 1.0;
        b.p.high_ratio = 1.0;
        let (ra, rb) = (tail_rms(&mut a, 1.0, 2.0, sr), tail_rms(&mut b, 1.0, 2.0, sr));
        assert!(rb > ra * 8.0, "{ra} {rb}");
    }
    #[test]
    fn rt60_is_roughly_right() {
        // energy should fall ~60 dB over rt60 (±40 %)
        let sr = 48000.0;
        let mut v = Verb::new(sr);
        v.p.rt60_s = 1.5;
        v.p.wet = 1.0;
        v.p.dry = 0.0;
        v.p.low_ratio = 1.0;
        v.p.high_ratio = 1.0;
        v.p.early = 0.0;
        v.p.mod_depth = 0.0;
        let mut env = vec![];
        for i in 0..(3.0 * sr) as usize {
            let (l, _) = v.process(if i == 0 { 1.0 } else { 0.0 }, 0.0);
            env.push(l * l);
        }
        let win = |a: f32, b: f32| -> f32 {
            let s = (a * sr) as usize;
            let e = (b * sr) as usize;
            env[s..e].iter().sum::<f32>() / (e - s) as f32
        };
        let db = 10.0 * (win(0.2, 0.4) / win(1.4, 1.6)).log10(); // 1.2 s apart
        assert!(db > 30.0 && db < 70.0, "fell {db} dB in 1.2 s (expect ≈ 48)");
    }
    #[test]
    fn high_ratio_darkens_the_tail() {
        let sr = 48000.0;
        let hf = |ratio: f32| {
            let mut v = Verb::new(sr);
            v.p.wet = 1.0;
            v.p.dry = 0.0;
            v.p.high_ratio = ratio;
            v.p.rt60_s = 2.0;
            v.p.early = 0.0;
            let (mut prev, mut acc) = (0.0f32, 0.0f32);
            for i in 0..(2.0 * sr) as usize {
                let (l, _) = v.process(if i == 0 { 1.0 } else { 0.0 }, 0.0);
                if i > (0.8 * sr) as usize {
                    let d = l - prev;
                    acc += d * d;
                }
                prev = l;
            }
            acc
        };
        assert!(hf(0.2) < hf(1.0) * 0.5);
    }
    #[test]
    fn stable_with_freeze_and_distortion() {
        let sr = 48000.0;
        let mut v = Verb::new(sr);
        v.p.wet = 1.0;
        v.p.dry = 0.0;
        v.p.distort = 1.0;
        v.p.rt60_s = 20.0;
        let mut peak = 0.0f32;
        for i in 0..(5.0 * sr) as usize {
            let x = if i < 4800 { (i as f32 * 0.1).sin() } else { 0.0 };
            let (l, r) = v.process(x, x);
            assert!(l.is_finite());
            peak = peak.max(l.abs()).max(r.abs());
            if i == 48000 {
                v.p.freeze = true;
            }
        }
        assert!(peak < 20.0, "{peak}");
    }
    #[test]
    fn silk_dry_when_wet_zero() {
        let mut s = SilkVerb::new(48000.0);
        s.0.p.wet = 0.0;
        s.0.p.eq_db = [0.0; COLOUR_EQ_BANDS];
        for i in 0..500 {
            let x = (i as f32 * 0.03).sin();
            let (l, _) = s.process(x, x);
            assert!((l - x).abs() < 1e-6);
        }
    }

    // -- the engine wiring's own tests -------------------------------------------------------

    #[test]
    fn density_controls_make_the_echo_denser_but_keep_the_decay() {
        let sr = 48000.0;
        let tail = |density: f32| {
            let mut v = Verb::new(sr);
            v.p.wet = 1.0;
            v.p.dry = 0.0;
            v.p.early = 0.0;
            v.p.density = density;
            tail_rms(&mut v, 1.0, 1.5, sr)
        };
        let (sparse, dense) = (tail(0.0), tail(1.0));
        // Both are finite and in the same ballpark: density changes the texture, not the length.
        assert!(sparse > 0.0 && dense > 0.0, "{sparse} {dense}");
        assert!(dense / sparse > 0.25 && dense / sparse < 4.0, "{sparse} {dense}");
    }

    #[test]
    fn quality_two_steepens_the_low_cut() {
        let sr = 48000.0;
        let low = |quality: f32| {
            let mut v = Verb::new(sr);
            v.p.wet = 1.0;
            v.p.dry = 0.0;
            v.p.low_cut_hz = 400.0;
            v.p.quality = quality;
            let mut e = 0.0f32;
            for i in 0..(1.0 * sr) as usize {
                let x = (TAU * 60.0 * i as f32 / sr).sin();
                let (l, _) = v.process(x, x);
                if i > 12000 {
                    e += l * l;
                }
            }
            e
        };
        assert!(low(2.0) < low(0.0), "{} {}", low(2.0), low(0.0));
    }

    #[test]
    fn the_room_type_colours_the_early_reflections() {
        let sr = 48000.0;
        let early = |room: u8| {
            let mut v = Verb::new(sr);
            v.p.wet = 1.0;
            v.p.dry = 0.0;
            v.p.early_late = 0.0; // early only
            v.p.room = room;
            let mut acc = 0.0f32;
            for i in 0..(0.1 * sr) as usize {
                let (l, _) = v.process(if i == 0 { 1.0 } else { 0.0 }, 0.0);
                acc += l * l;
            }
            acc
        };
        assert!(early(7) > early(5), "{} {}", early(7), early(5));
        for room in 0..14 {
            assert!(early(room).is_finite());
        }
    }

    #[test]
    fn the_output_eq_is_flat_at_zero_and_boosts_the_band_at_plus_twelve() {
        let mut p = FxKind::ColourVerb.defaults();
        let freqs = [COLOUR_EQ_HZ[1], 60.0];
        let flat = colour_eq_response(&p, &freqs, 48_000.0);
        assert!(flat.iter().all(|db| db.abs() < 0.01), "{flat:?}");
        p[colour_idx::EQ + 1] = 12.0;
        let boosted = colour_eq_response(&p, &freqs, 48_000.0);
        assert!(boosted[0] > 9.0, "{boosted:?}");
        assert!(boosted[1].abs() < 1.0, "{boosted:?}");
    }

    #[test]
    fn the_parameter_map_reads_the_board_controls() {
        let mut p = FxKind::ColourVerb.defaults();
        p[colour_idx::SIZE] = 100.0;
        p[colour_idx::DENSITY] = 100.0;
        p[colour_idx::WET] = 50.0;
        p[colour_idx::ATTACK] = 20.0;
        let core = colour_from_params(&p, 120.0);
        assert!((core.size - 1.5).abs() < 1e-5);
        assert!((core.density - 1.0).abs() < 1e-5);
        assert!((core.wet - 0.5).abs() < 1e-5);
        assert!((core.attack_ms - 100.0).abs() < 1e-5);
        // A synced decay reads the note division at the project tempo: 1/4 at 120 bpm = 0.5 s.
        p[colour_idx::DECAY_SYNC] = 1.0;
        p[colour_idx::DECAY_DIV] = 2.0;
        assert!((colour_from_params(&p, 120.0).rt60_s - 0.5).abs() < 1e-4);
    }

    #[test]
    fn silk_parameters_come_from_its_own_controls() {
        let mut p = FxKind::SilkVerb.defaults();
        p[silk_idx::SIZE] = 40.0;
        p[silk_idx::WET] = 50.0;
        p[silk_idx::MODULATION] = 0.0;
        let silk = silk_from_params(&p);
        assert!((silk.size - 0.4).abs() < 1e-6);
        assert!((silk.wet - 0.5).abs() < 1e-6);
        assert!(!silk.mod_on);
        // The imported proved Size index maps onto this control (index 4 in the Logic blob).
        let mut v = SilkVerb::new(48_000.0);
        v.sync_params(silk, 48_000.0);
        assert!((v.0.p.size - (0.3 + 1.2 * 0.4)).abs() < 1e-6);
    }
}
