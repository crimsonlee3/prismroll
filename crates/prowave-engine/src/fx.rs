//! Effects for the mixer's Audio FX slots (Logic: Channel EQ, Compressor, Space Designer, Tape
//! Delay, Chorus, Phaser, Overdrive and a filter).
//!
//! An [`Fx`] is made on the UI thread (its delay lines are allocated there) and sent to the
//! audio thread inside a [`Chain`]; `process` then runs sample by sample without allocating.
//! Every effect has up to [`MAX_FX_PARAMS`] parameters in natural units (dB, Hz, ms, 0..1);
//! [`FxKind::params`] lists their names, ranges and defaults, and anything out of range or
//! not finite is clamped, so a damaged project cannot make the output blow up.
use crate::convolver::Convolver;
use crate::eq::EqState;
use crate::oversample::{Mode as OsMode, Oversampler};
use crate::plugin::{BlockEffect, PluginSlot, PLUGIN_BLOCK};
use crate::pult_eq::PultState;
use std::f32::consts::{PI, TAU};

/// Most parameters one effect has. The twelve-band EQ appends its spectral-dynamics parameters
/// after its 120 band parameters (see [`crate::eq`]), so the cap has room for 133 of them; the
/// spare slots leave room for the next appended feature without a format change.
pub const MAX_FX_PARAMS: usize = 160;
/// Most effects in one channel strip (Logic's inserts; Traven asked for 50).
pub const MAX_INSERTS: usize = 50;

/// The kinds of effect, in the order the mixer's menu lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FxKind {
    ChannelEq,
    Compressor,
    MultiComp,
    Reverb,
    Delay,
    Chorus,
    Phaser,
    Overdrive,
    Filter,
    Gate,
    /// De-esser: the split-band sibilance control (see [`crate::deesser`]).
    DeEsser,
    Limiter,
    MultiEq,
    Amp,
    /// A hosted LADSPA effect (see [`crate::plugin`]). Its parameters are positions from 0
    /// to 1 along each control port's range; the app names and scales them from the plug-in.
    Plugin,
    /// Pult EQ (Tube EQ): a Pultec-style tube equaliser (see [`crate::pult_eq`]).
    PultEq,
    /// FET 76: the fixed-threshold FET peak limiter circuit (see [`crate::analog`]).
    Fet76,
    /// Opto 2A: the two-stage optical leveling amplifier circuit (see [`crate::analog`]).
    Opto2a,
    /// Bus VCA: the bus VCA compressor circuit (see [`crate::analog`]).
    BusVca,
    /// Classic VCA: the dbx-layout VCA compressor circuit (see [`crate::analog`]).
    ClassicVca,
    /// Console 73: the three-band console equaliser (see [`crate::analog`]).
    ConsoleEq,
    /// Graphic 560: the ten-band graphic equaliser (see [`crate::analog`]).
    GraphicEq,
    /// Colour Verb: the ChromaVerb-style room reverb (see [`crate::verb`]).
    ColourVerb,
    /// Silk Verb: the SilverVerb-style simple reverb (see [`crate::verb`]).
    SilkVerb,
    /// Spreader: Logic's Stereo Spread, a two-band placement (see [`crate::spreader`]).
    Spreader,
    /// Flanger: the modulated-delay comb (see [`crate::flanger`]).
    Flanger,
    /// Pitch Correction: real-time tuning to a key and scale (see [`crate::pitch_correct`]).
    PitchCorrection,
}

/// One parameter of an effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamInfo {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
    /// The slider moves in equal steps of the logarithm (frequencies, times).
    pub log: bool,
}

impl ParamInfo {
    /// The value at position `n` (0..=1) along the range (equal steps of the logarithm for
    /// a `log` parameter).
    pub fn from_norm(&self, n: f32) -> f32 {
        let n = if n.is_finite() {
            n.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.log && self.min > 0.0 {
            self.min * (self.max / self.min).powf(n)
        } else {
            self.min + (self.max - self.min) * n
        }
    }

    /// The position (0..=1) of `v` along the range; the inverse of [`ParamInfo::from_norm`].
    pub fn to_norm(&self, v: f32) -> f32 {
        let v = if v.is_finite() {
            v.clamp(self.min, self.max)
        } else {
            self.default
        };
        let n = if self.log && self.min > 0.0 {
            (v / self.min).ln() / (self.max / self.min).ln()
        } else {
            (v - self.min) / (self.max - self.min)
        };
        n.clamp(0.0, 1.0)
    }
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

/// The appended **Auto Gain** switch, shared by every mixing effect that has it: 0 is off, 1 is
/// on. It is appended after each effect's own parameters, so old projects (which stop before it)
/// load with auto gain off and sound exactly as before. (The Multi-Band Compressor appends its
/// band mute/solo switches after it: see [`MULTICOMP_MUTE`].) The engine measures the effect's
/// input and output level and rides a make-up gain; see [`AutoGain`].
pub const AUTO_GAIN_PARAM: ParamInfo = p("Auto Gain", 0.0, 1.0, 0.0, "");
/// Q27's appended trims, after each unit's own parameters (and after Auto Gain), so saved
/// parameter indices and automation lanes never move.
pub const COMP_INPUT: usize = 7;
pub const MULTICOMP_INPUT: usize = 20;
pub const MULTICOMP_OUTPUT: usize = 21;
pub const GATE_INPUT: usize = 6;
pub const GATE_OUTPUT: usize = 7;
pub const LIMIT_OUTPUT: usize = 4;
pub const CHORUS_INPUT: usize = 5;
pub const CHORUS_OUTPUT: usize = 6;
pub const PHASER_INPUT: usize = 6;
pub const PHASER_OUTPUT: usize = 7;
pub const DELAY_INPUT: usize = 7;
pub const DELAY_OUTPUT: usize = 8;
pub const REVERB_INPUT: usize = 32;
pub const REVERB_OUTPUT: usize = 33;
pub const DRIVE_INPUT: usize = 5;
pub const DRIVE_OUTPUT: usize = 6;
pub const FILTER_INPUT: usize = 3;
pub const FILTER_OUTPUT: usize = 4;
pub const AMP_INPUT: usize = 9;
pub const AMP_OUTPUT: usize = 10;

/// The Channel EQ and the Multi-Band EQ share one twelve-band engine; see [`crate::eq`].
const EQ_PARAMS: &[ParamInfo] = crate::eq::info();
const COMP_PARAMS: [ParamInfo; 8] = [
    p("Threshold", -60.0, 0.0, -18.0, "dB"),
    p("Ratio", 1.0, 20.0, 3.0, ":1"),
    pl("Attack", 0.1, 100.0, 10.0, "ms"),
    pl("Release", 10.0, 1000.0, 120.0, "ms"),
    p("Make-up", 0.0, 24.0, 0.0, "dB"),
    p("Oversampling", 0.0, 4.0, 0.0, ""),
    AUTO_GAIN_PARAM,
    // Q27: the input gain stage, appended so no saved index or automation lane moves.
    p("Input", -30.0, 30.0, 0.0, "dB"),
];
/// The Multi-Band Compressor: three bands with their own threshold, ratio and make-up gain,
/// the two crossovers between them, one attack and release for all three, Auto Gain, and (last)
/// a mute and a solo switch per band.
const MULTICOMP_PARAMS: [ParamInfo; 22] = [
    p("Low Threshold", -60.0, 0.0, -18.0, "dB"),
    p("Low Ratio", 1.0, 20.0, 3.0, ":1"),
    p("Low Gain", 0.0, 24.0, 0.0, "dB"),
    pl("Low/Mid", 50.0, 2000.0, 250.0, "Hz"),
    p("Mid Threshold", -60.0, 0.0, -18.0, "dB"),
    p("Mid Ratio", 1.0, 20.0, 3.0, ":1"),
    p("Mid Gain", 0.0, 24.0, 0.0, "dB"),
    pl("Mid/High", 1000.0, 12000.0, 3000.0, "Hz"),
    p("High Threshold", -60.0, 0.0, -18.0, "dB"),
    p("High Ratio", 1.0, 20.0, 3.0, ":1"),
    p("High Gain", 0.0, 24.0, 0.0, "dB"),
    pl("Attack", 0.1, 100.0, 10.0, "ms"),
    pl("Release", 10.0, 1000.0, 120.0, "ms"),
    AUTO_GAIN_PARAM,
    p("Low Mute", 0.0, 1.0, 0.0, ""),
    p("Mid Mute", 0.0, 1.0, 0.0, ""),
    p("High Mute", 0.0, 1.0, 0.0, ""),
    p("Low Solo", 0.0, 1.0, 0.0, ""),
    p("Mid Solo", 0.0, 1.0, 0.0, ""),
    p("High Solo", 0.0, 1.0, 0.0, ""),
    // Q27: the whole unit's input and output trims, appended after the per-band switches so
    // every saved index and automation lane keeps its control.
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
/// The appended per-band **Mute** switches of the Multi-Band Compressor: band `b`'s is
/// `MULTICOMP_MUTE + b` (0: passing, 1: silenced). They are appended after the Auto Gain
/// switch, so every saved parameter index keeps its control and old projects load with no band
/// muted.
pub const MULTICOMP_MUTE: usize = 14;
/// The appended per-band **Solo** switches of the Multi-Band Compressor: band `b`'s is
/// `MULTICOMP_SOLO + b` (0: not soloed, 1: soloed). A soloed band plays at unity while the
/// other two are silenced; a muted band stays silent whatever its solo switch says. As with
/// the mutes, this is appended so nothing already saved moves.
pub const MULTICOMP_SOLO: usize = 17;

/// Space Designer (Logic's own ranges and starting values): see [`crate::convolver::sd`] for
/// where each one sits.
const REVERB_PARAMS: [ParamInfo; 34] = [
    p("Predelay", 0.0, 500.0, 15.0, "ms"),
    pl("Length", 0.1, 10.0, 4.52, "s"),
    pl("Size", 10.0, 1000.0, 100.0, "%"),
    pl("X-Over", 200.0, 16000.0, 710.0, "Hz"),
    p("Lo Spread", 0.0, 100.0, 100.0, "%"),
    p("Hi Spread", 0.0, 200.0, 100.0, "%"),
    p("Dry", -96.0, 6.0, -12.5, "dB"),
    p("Wet", -96.0, 6.0, -7.0, "dB"),
    p("Input", -96.0, 6.0, 0.0, "dB"),
    p("Init Level", 0.0, 100.0, 100.0, "%"),
    p("Attack", 0.0, 2000.0, 122.0, "ms"),
    pl("Decay", 0.01, 10.0, 4.52, "s"),
    p("Decay Curve", 0.0, 1.0, 0.0, ""),
    p("End Level", 0.0, 100.0, 18.0, "%"),
    p("IR Offset", 0.0, 2.0, 0.0, "s"),
    p("Reverse", 0.0, 1.0, 0.0, ""),
    p("Quality", 0.0, 1.0, 1.0, ""),
    p("Output EQ", 0.0, 1.0, 1.0, ""),
    p("Filter Env", 0.0, 1.0, 0.0, ""),
    p("Volume Env", 0.0, 1.0, 1.0, ""),
    p("IR Type", 0.0, 2.0, 0.0, ""),
    p("IR", 0.0, 5.0, 0.0, ""),
    p("Density", 0.0, 1.0, 0.5, ""),
    p("Diffuse", 0.0, 1.0, 0.5, ""),
    p("Early Reflections", 0.0, 1.0, 0.5, ""),
    pl("Filter Start", 100.0, 20000.0, 20000.0, "Hz"),
    pl("Filter End", 100.0, 20000.0, 5000.0, "Hz"),
    p("Resonance", 0.0, 1.0, 0.1, ""),
    p("Output EQ Low", -12.0, 12.0, -2.0, "dB"),
    p("Output EQ High", -12.0, 12.0, -1.0, "dB"),
    // Appended tempo sync for the Predelay: a file saved before them (30 values) loads with
    // Sync off and sounds exactly as before. (`convolver::sd::COUNT` stays 30: it is the
    // number of settings that shape the impulse response, and these two do not.)
    p("Sync", 0.0, 1.0, 0.0, ""),
    p("Division", 0.0, 13.0, 2.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
const DELAY_PARAMS: [ParamInfo; 9] = [
    pl("Time", 1.0, 2000.0, 375.0, "ms"),
    p("Feedback", 0.0, 0.95, 0.35, ""),
    pl("Tone", 500.0, 16000.0, 6000.0, "Hz"),
    p("Ping-Pong", 0.0, 1.0, 0.0, ""),
    p("Mix", 0.0, 1.0, 0.3, ""),
    // The two tempo-sync settings are appended so the five free-time parameters above keep
    // their indices in projects, presets and automation.
    p("Sync", 0.0, 1.0, 0.0, ""),
    p("Division", 0.0, 13.0, 2.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
const CHORUS_PARAMS: [ParamInfo; 7] = [
    pl("Rate", 0.05, 5.0, 0.6, "Hz"),
    p("Depth", 0.0, 8.0, 3.0, "ms"),
    p("Mix", 0.0, 1.0, 0.5, ""),
    // Appended so the free Rate keeps index 0 in projects, presets and automation; a file
    // saved before them (3 values) loads with Sync off and sounds exactly as before.
    p("Sync", 0.0, 1.0, 0.0, ""),
    p("Division", 0.0, 13.0, 2.0, ""),
    // Q33: the appended trims, after the sync pair.
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
const PHASER_PARAMS: [ParamInfo; 8] = [
    pl("Rate", 0.05, 8.0, 0.4, "Hz"),
    p("Depth", 0.0, 1.0, 0.7, ""),
    p("Feedback", 0.0, 0.9, 0.4, ""),
    p("Mix", 0.0, 1.0, 0.5, ""),
    // Appended tempo sync, as on the Chorus.
    p("Sync", 0.0, 1.0, 0.0, ""),
    p("Division", 0.0, 13.0, 2.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
/// The appended tempo-sync parameters of the Chorus: Sync on/off, and the note division (an
/// index into [`DELAY_DIVISION_NAMES`]).
pub const CHORUS_SYNC: usize = 3;
pub const CHORUS_DIVISION: usize = 4;
/// The appended tempo-sync parameters of the Phaser.
pub const PHASER_SYNC: usize = 4;
pub const PHASER_DIVISION: usize = 5;

const DRIVE_PARAMS: [ParamInfo; 7] = [
    p("Drive", 0.0, 40.0, 6.0, "dB"),
    pl("Tone", 500.0, 16000.0, 8000.0, "Hz"),
    p("Level", -24.0, 6.0, -3.0, "dB"),
    p("Mix", 0.0, 1.0, 1.0, ""),
    p("Oversampling", 0.0, 4.0, 0.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
const FILTER_PARAMS: [ParamInfo; 5] = [
    pl("Cutoff", 20.0, 20000.0, 1000.0, "Hz"),
    pl("Resonance", 0.5, 10.0, 0.7, ""),
    p("Mode", 0.0, 2.0, 0.0, ""),
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
const GATE_PARAMS: [ParamInfo; 8] = [
    p("Threshold", -80.0, 0.0, -50.0, "dB"),
    p("Range", -80.0, 0.0, -60.0, "dB"),
    pl("Attack", 0.1, 50.0, 1.0, "ms"),
    p("Hold", 0.0, 500.0, 50.0, "ms"),
    pl("Release", 5.0, 1000.0, 150.0, "ms"),
    AUTO_GAIN_PARAM,
    // Q27: input and output trims.
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
const LIMIT_PARAMS: [ParamInfo; 5] = [
    p("Gain", 0.0, 24.0, 0.0, "dB"),
    p("Ceiling", -12.0, 0.0, -0.3, "dB"),
    pl("Release", 10.0, 1000.0, 100.0, "ms"),
    AUTO_GAIN_PARAM,
    // Q27: the output trim after the ceiling; `Gain` above is the input drive.
    p("Output", -20.0, 20.0, 0.0, "dB"),
];
/// A hosted plug-in's parameters: 32 positions from 0 to 1. The app names them and shows
/// their real ranges from the plug-in's own description.
/// A hosted plug-in's parameters: positions from 0 to 1. The app names them and shows their
/// real ranges from the plug-in's own description; these are the fallback names.
const PLUGIN_PARAMS: [ParamInfo; MAX_FX_PARAMS] = [ParamInfo {
    name: "Parameter",
    min: 0.0,
    max: 1.0,
    default: 0.5,
    unit: "",
    log: false,
}; MAX_FX_PARAMS];

/// Pult EQ's dials (see `pult_eq.rs`): the selectors are whole numbers, the boosts and cuts run
/// 0 to 10 like the hardware's dials.
const PULT_PARAMS: [ParamInfo; crate::pult_eq::idx::COUNT] = [
    p("Mode", 0.0, 3.0, 1.0, ""),
    p("Input", -12.0, 12.0, 0.0, "dB"),
    // The delivered plug-in's panel defaults: 100 Hz low corner and 10 kHz high bell.
    p("Low Freq", 0.0, 3.0, 3.0, ""),
    p("Low Boost", 0.0, 10.0, 0.0, ""),
    p("Low Atten", 0.0, 10.0, 0.0, ""),
    p("High Boost", 0.0, 10.0, 0.0, ""),
    p("High Freq", 0.0, 5.0, 3.0, ""),
    p("Bandwidth", 0.0, 10.0, 5.0, ""),
    p("High Atten", 0.0, 10.0, 0.0, ""),
    p("Atten Freq", 0.0, 2.0, 1.0, ""),
    p("Drive", 0.0, 10.0, 0.0, ""),
    p("Output", -12.0, 12.0, 0.0, "dB"),
];
const AMP_PARAMS: [ParamInfo; 11] = [
    p("Amp", 0.0, 4.0, 0.0, ""),
    p("Gain", 0.0, 40.0, 12.0, "dB"),
    p("Bass", -12.0, 12.0, 0.0, "dB"),
    p("Mid", -12.0, 12.0, 0.0, "dB"),
    p("Treble", -12.0, 12.0, 0.0, "dB"),
    p("Presence", 0.0, 10.0, 5.0, ""),
    p("Master", -24.0, 6.0, -6.0, "dB"),
    p("Cabinet", 0.0, 3.0, 0.0, ""),
    p("Mic", 0.0, 1.0, 0.5, ""),
    // Q33: the appended trims, after the amp's own controls.
    p("Input", -30.0, 30.0, 0.0, "dB"),
    p("Output", -20.0, 20.0, 0.0, "dB"),
];

/// The amp models, in the order of the "Amp" parameter (Logic's Amp Designer has a list of
/// amplifier models; these are Pro Wave's own).
pub const AMP_MODELS: [&str; 5] = [
    "Clean Combo",
    "Tweed",
    "British Crunch",
    "Plexi Lead",
    "Bass Amp",
];

/// The speaker cabinets, in the order of the "Cabinet" parameter ("Off" is a direct signal).
pub const AMP_CABS: [&str; 4] = ["1x12 Combo", "4x12 British", "4x10 Bass", "Off"];

/// What makes one amplifier model sound like itself: its gain structure, the filters around
/// the valves and the centres of its tone stack.
struct AmpModel {
    /// Input sensitivity: how hard the first valve is driven at 0 dB of Gain.
    input: f32,
    /// Trim of each of the four gain stages (each also gets a quarter of the Gain knob).
    stages: [f32; 4],
    /// Grid bias of every stage: the asymmetry that makes the even harmonics.
    bias: f32,
    /// Input high-pass (Hz): rumble and handling noise.
    input_hp: f32,
    /// Low-pass before the valves (Hz): the amp's own loss of the very top.
    pre_lp: f32,
    /// Inter-stage coupling capacitors (Hz): the bass does not build up in the chain.
    coupling_hz: f32,
    bass_hz: f32,
    mid_hz: f32,
    mid_q: f32,
    treble_hz: f32,
    presence_hz: f32,
    /// How strongly Presence acts (1.0 = ±6 dB).
    presence_amt: f32,
    /// Makes up the quietness of the gain structure, in dB.
    level_db: f32,
}

static AMP_VOICES: [AmpModel; 5] = [
    AmpModel {
        input: 1.0,
        stages: [1.0, 0.9, 0.8, 0.7],
        bias: 0.05,
        input_hp: 55.0,
        pre_lp: 8_000.0,
        coupling_hz: 90.0,
        bass_hz: 110.0,
        mid_hz: 650.0,
        mid_q: 0.8,
        treble_hz: 3_000.0,
        presence_hz: 4_500.0,
        presence_amt: 0.6,
        level_db: 6.0,
    },
    AmpModel {
        input: 1.2,
        stages: [1.0, 0.85, 0.7, 0.6],
        bias: 0.12,
        input_hp: 50.0,
        pre_lp: 7_200.0,
        coupling_hz: 75.0,
        bass_hz: 120.0,
        mid_hz: 500.0,
        mid_q: 0.9,
        treble_hz: 3_100.0,
        presence_hz: 4_200.0,
        presence_amt: 0.7,
        level_db: 7.0,
    },
    AmpModel {
        input: 1.6,
        stages: [1.0, 0.8, 0.65, 0.55],
        bias: 0.1,
        input_hp: 60.0,
        pre_lp: 7_000.0,
        coupling_hz: 65.0,
        bass_hz: 100.0,
        mid_hz: 800.0,
        mid_q: 1.2,
        treble_hz: 3_300.0,
        presence_hz: 5_200.0,
        presence_amt: 1.0,
        level_db: 6.0,
    },
    AmpModel {
        input: 2.2,
        stages: [1.0, 0.8, 0.6, 0.5],
        bias: 0.16,
        input_hp: 65.0,
        pre_lp: 6_800.0,
        coupling_hz: 55.0,
        bass_hz: 90.0,
        mid_hz: 900.0,
        mid_q: 1.3,
        treble_hz: 3_500.0,
        presence_hz: 6_000.0,
        presence_amt: 1.2,
        level_db: 6.0,
    },
    AmpModel {
        input: 1.1,
        stages: [1.0, 0.9, 0.8, 0.7],
        bias: 0.08,
        input_hp: 35.0,
        pre_lp: 6_000.0,
        coupling_hz: 40.0,
        bass_hz: 80.0,
        mid_hz: 550.0,
        mid_q: 0.7,
        treble_hz: 2_600.0,
        presence_hz: 3_000.0,
        presence_amt: 0.4,
        level_db: 5.0,
    },
];

/// The colour of a speaker cabinet: its low cut, two resonances and two low-passes.
struct CabVoice {
    hp: f32,
    /// (frequency, gain, Q) of each resonance.
    peak1: [f32; 3],
    peak2: [f32; 3],
    lp1: f32,
    lp2: f32,
}

static AMP_CAB_VOICES: [CabVoice; 3] = [
    CabVoice {
        hp: 95.0,
        peak1: [120.0, 3.0, 1.2],
        peak2: [2_600.0, 2.5, 0.9],
        lp1: 5_200.0,
        lp2: 7_500.0,
    },
    CabVoice {
        hp: 80.0,
        peak1: [110.0, 4.0, 1.1],
        peak2: [2_200.0, 3.0, 1.0],
        lp1: 4_700.0,
        lp2: 6_800.0,
    },
    CabVoice {
        hp: 40.0,
        peak1: [90.0, 2.5, 1.0],
        peak2: [1_800.0, 2.0, 0.8],
        lp1: 4_200.0,
        lp2: 6_000.0,
    },
];

/// One side of the 31-tap half-band filter that doubles the sample rate around the valves
/// (Kaiser window, 8 stops at the base rate, about 45 dB down from 6 kHz). The taps are
/// symmetric, so only one side is stored; the centre is the flat half.
const HB_SIDE: [f32; 8] = [
    0.313_045_53,
    -0.091_224_81,
    0.041_536_7,
    -0.019_227_64,
    0.008_020_324,
    -0.002_734_441,
    0.000_642_254,
    -0.000_049_63,
];
const HB_CENTRE: f32 = 0.499_983_4;
/// The delay the Amp Designer's up and down half-band pair adds, in samples at the base rate:
/// measured as 14.5 samples (the impulse response splits evenly between two samples), so
/// it is reported rounded up, to keep the mix from running ahead of the amp.
const AMP_LATENCY: usize = 15;

/// The Multi-Band EQ is the same twelve-band engine as the Channel EQ.
const MULTI_PARAMS: &[ParamInfo] = crate::eq::info();

/// The names of the Oversampling parameter's positions.
pub const OVERSAMPLING_NAMES: [&str; 5] = ["Off", "2×", "4×", "8×", "16×"];

/// The oversampled factor a value of the Oversampling parameter asks for (1, 2, 4, 8 or 16).
pub fn oversampling_factor(value: f32) -> usize {
    OsMode::from_value(value).factor()
}

/// The delays the Oversampling factors add at `sample_rate` (the index is the parameter value:
/// 0 = Off), for a UI that lists the choices. All values are in samples at the base rate.
pub fn oversampling_latencies(sample_rate: f32) -> [usize; 5] {
    let sr = sample_rate.clamp(8_000.0, 384_000.0);
    std::array::from_fn(|v| OsMode::from_value(v as f32).latency(sr))
}

/// The delay an Oversampling mode adds, in samples at `sample_rate`.
pub fn oversampling_latency(value: f32, sample_rate: f32) -> usize {
    OsMode::from_value(value).latency(sample_rate.clamp(8_000.0, 384_000.0))
}

/// The names of the Tape Delay's tempo-sync divisions, in the order of the Division parameter.
///
/// The first six are the plain notes, then their dotted forms, then their triplets. A dotted
/// note is one and a half times its plain length and a triplet two thirds, as in Logic.
pub const DELAY_DIVISION_NAMES: [&str; 14] = [
    "1/1", "1/2", "1/4", "1/8", "1/16", "1/32", "1/2 D", "1/4 D", "1/8 D", "1/16 D", "1/2 T",
    "1/4 T", "1/8 T", "1/16 T",
];

/// How many quarter-note beats each of [`DELAY_DIVISION_NAMES`] lasts.
const DELAY_DIVISION_BEATS: [f64; 14] = [
    4.0,
    2.0,
    1.0,
    0.5,
    0.25,
    0.125,
    3.0,
    1.5,
    0.75,
    0.375,
    4.0 / 3.0,
    2.0 / 3.0,
    1.0 / 3.0,
    1.0 / 6.0,
];

/// The tempo the Tape Delay's sync divisions are measured against before the engine sends it
/// the project tempo (the engine sends the real one before the first sample is played).
const DEFAULT_BPM: f32 = 120.0;

/// The exact delay time a tempo-sync division asks for, in milliseconds at `bpm`: one quarter
/// note is `60 / bpm` seconds and each division is a whole, dotted or triplet fraction of it.
pub fn delay_division_ms(division: f32, bpm: f32) -> f32 {
    let bpm = if bpm.is_finite() {
        bpm.clamp(crate::tempo_map::MIN_BPM, crate::tempo_map::MAX_BPM)
    } else {
        DEFAULT_BPM
    };
    let index = if division.is_finite() {
        (division.round() as i32).clamp(0, DELAY_DIVISION_BEATS.len() as i32 - 1) as usize
    } else {
        2
    };
    (DELAY_DIVISION_BEATS[index] * 60.0 / bpm as f64 * 1000.0) as f32
}

/// The rate a tempo-synced LFO (the Chorus's and the Phaser's) runs at for a note division:
/// one whole cycle per note value, so 1/4 at 120 BPM is 2 Hz. The effect clamps it to its Rate
/// knob's range, so a very short division at a fast tempo never runs faster than the knob can.
pub fn division_rate_hz(division: f32, bpm: f32) -> f32 {
    let ms = delay_division_ms(division, bpm).max(1e-3);
    1000.0 / ms
}

/// How many quarter-note beats a Tempo Sync division lasts (the index is the Division
/// parameter's value: 0 = 1/1, 2 = 1/4, 4 = 1/16, then the dotted and triplet forms).
pub fn delay_division_beats(division: f32) -> f64 {
    let index = if division.is_finite() {
        (division.round() as i32).clamp(0, DELAY_DIVISION_BEATS.len() as i32 - 1) as usize
    } else {
        2
    };
    DELAY_DIVISION_BEATS[index]
}

/// The delay time a Tape Delay's parameters ask for, in milliseconds: the free Time knob, or
/// in sync mode the note division at `bpm` (see [`delay_division_ms`]).
pub fn delay_time_ms(params: &[f32; MAX_FX_PARAMS], bpm: f32) -> f32 {
    let pr = &FxKind::Delay.clamp_params(*params);
    if pr[5] >= 0.5 {
        delay_division_ms(pr[6], bpm)
    } else {
        pr[0]
    }
}

/// How long the Limiter looks ahead, in seconds.
const LOOKAHEAD: f32 = 0.002;

/// The Limiter's look-ahead window in samples (its delay is one less).
fn limiter_len(sr: f32) -> usize {
    ((LOOKAHEAD * sr).round() as usize).max(2)
}

impl FxKind {
    pub const ALL: [FxKind; 24] = [
        FxKind::ChannelEq,
        FxKind::Compressor,
        FxKind::MultiComp,
        FxKind::Reverb,
        FxKind::Delay,
        FxKind::Chorus,
        FxKind::Phaser,
        FxKind::Overdrive,
        FxKind::Filter,
        FxKind::Gate,
        FxKind::Limiter,
        FxKind::MultiEq,
        FxKind::Amp,
        FxKind::PultEq,
        FxKind::Fet76,
        FxKind::Opto2a,
        FxKind::BusVca,
        FxKind::ClassicVca,
        FxKind::ConsoleEq,
        FxKind::GraphicEq,
        FxKind::ColourVerb,
        FxKind::SilkVerb,
        FxKind::Flanger,
        FxKind::PitchCorrection,
    ];

    /// The name the mixer shows in the slot.
    pub fn name(self) -> &'static str {
        match self {
            FxKind::ChannelEq => "Channel EQ",
            FxKind::Compressor => "Compressor",
            FxKind::MultiComp => "Multi-Band Compressor",
            FxKind::Reverb => "Space D",
            FxKind::Delay => "Tape Delay",
            FxKind::Chorus => "Chorus",
            FxKind::Phaser => "Phaser",
            FxKind::Overdrive => "Overdrive",
            FxKind::Filter => "Filter",
            FxKind::Gate => "Noise Gate",
            FxKind::DeEsser => "De-esser",
            FxKind::Spreader => "Spreader",
            FxKind::PitchCorrection => "Pitch Correction",
            FxKind::Limiter => "Limiter",
            FxKind::MultiEq => "Multi-Band EQ",
            FxKind::Amp => "Amp Designer",
            FxKind::Plugin => "Plug-in",
            // The register's approved placeholder name for the Pultec-style unit (the faceplate
            // prints the board's own model name, TUBE EQP). Old projects saved "Pult EQ": see
            // `from_name`, which keeps that spelling.
            FxKind::PultEq => "Tube EQ",
            FxKind::Fet76 => "FET 76",
            FxKind::Opto2a => "Opto 2A",
            FxKind::BusVca => "Bus VCA",
            FxKind::ClassicVca => "Classic VCA",
            FxKind::ConsoleEq => "Console EQ",
            FxKind::GraphicEq => "Graphic EQ",
            FxKind::ColourVerb => "Colour Verb",
            FxKind::SilkVerb => "Silk Verb",
            FxKind::Flanger => "Flanger",
        }
    }

    /// How many samples the effect delays the sound by (its look-ahead or its filters'
    /// delay), at `sample_rate`. The mixer delays every other strip by the same amount.
    pub fn latency_samples(self, sample_rate: f32) -> usize {
        match self {
            FxKind::Limiter => limiter_len(sample_rate.clamp(8_000.0, 384_000.0)) - 1,
            FxKind::Amp => AMP_LATENCY,
            FxKind::Plugin => PLUGIN_BLOCK,
            FxKind::Reverb => crate::convolver::BLOCK,
            // The Tube EQ's valve runs at 4x, and its delivery-match all-pass adds 15 samples
            // on top of the pair's 6 (see `pult_eq.rs`).
            FxKind::PultEq => crate::pult_eq::LATENCY_SAMPLES,
            _ => 0,
        }
    }

    /// How many samples the effect delays the sound by with `params`, at `sample_rate`
    /// (an effect's oversampling adds the delay of its half-band filters).
    pub fn latency_samples_with(self, params: &[f32; MAX_FX_PARAMS], sample_rate: f32) -> usize {
        let p = self.clamp_params(*params);
        match self {
            // The Channel EQ's delay: the linear-phase FIR's half while the Q26 switch is on,
            // else the STFT's frame while a spectral band runs (see `crate::eq::latency_for`).
            FxKind::ChannelEq => crate::eq::latency_for(&p),
            FxKind::MultiEq => crate::eq::spectral_latency(&p),
            // The Graphic 560's Linear Phase switch adds the FIR's half; with IN off the unit
            // is dry, so there is nothing to compensate.
            FxKind::GraphicEq
                if p[crate::eq::GRAPHIC_LINEAR_PHASE] >= 0.5
                    && p[crate::analog::idx::graphic::IN] >= 0.5 =>
            {
                crate::eq::linear::LATENCY
            }
            FxKind::Overdrive => oversampling_latency(p[4], sample_rate),
            FxKind::PitchCorrection => {
                crate::pitch_correct::PitchCorrect::latency_samples(&p, sample_rate)
            }
            FxKind::Compressor => oversampling_latency(p[5], sample_rate),
            // The ported analog units run their nonlinearity inside 4x oversampling, as the
            // delivered plug-ins do, so the mixer has to compensate their half-bands.
            FxKind::Fet76 | FxKind::Opto2a | FxKind::ConsoleEq => {
                oversampling_latency(2.0, sample_rate)
            }
            // The Tube EQ's 4x pair plus the delivery-match all-pass; Off runs neither.
            FxKind::PultEq if p[crate::pult_eq::idx::MODE].round() as i32 == 0 => 0,
            FxKind::PultEq => crate::pult_eq::LATENCY_SAMPLES,
            // Through-zero Flanger delays its dry path by the sweep centre (Delay x Intensity),
            // so the wet can sweep across it; the mixer compensates the same amount.
            FxKind::Flanger if p[crate::flanger::idx::THRU_ZERO] >= 0.5 => {
                let ms = p[crate::flanger::idx::DELAY]
                    * (p[crate::flanger::idx::INTENSITY] / 100.0).clamp(0.0, 1.0);
                ((ms * 0.001 * sample_rate).round() as usize).min(48_000)
            }
            _ => self.latency_samples(sample_rate),
        }
    }

    /// The new parameter list for a saved one, including projects and presets written before
    /// the twelve-band EQ layout. Every other effect keeps its old indices, so this only pads
    /// with defaults for them.
    pub fn migrate_params(self, values: &[f32]) -> [f32; MAX_FX_PARAMS] {
        if let Some(layout) = crate::eq::legacy::Layout::of(self) {
            return crate::eq::legacy::migrate(layout, values);
        }
        let mut p = self.defaults();
        for (slot, v) in p.iter_mut().zip(values) {
            *slot = *v;
        }
        self.clamp_params(p)
    }

    /// For an automation lane written against an old EQ layout: the new flat parameter index
    /// and the new normalised value (0..=1) that drive the same Hz/dB.
    pub fn migrate_param_norm(
        self,
        saved_len: usize,
        old_index: usize,
        norm: f32,
    ) -> Option<(usize, f32)> {
        let layout = crate::eq::legacy::Layout::of(self)?;
        if !crate::eq::legacy::is_legacy(layout, saved_len) {
            return None;
        }
        crate::eq::legacy::migrate_normalized(layout, old_index, norm)
    }

    /// Rewrites an EQ's dynamics saved before the Pro-Q dynamics (project format 2 and older)
    /// so it sounds the same; nothing for every other effect. See
    /// [`crate::eq::legacy::migrate_dynamics`].
    pub fn migrate_dynamics(self, params: &mut [f32; MAX_FX_PARAMS]) {
        if crate::eq::legacy::Layout::of(self).is_some() {
            crate::eq::legacy::migrate_dynamics(params);
        }
    }

    /// For an automation point written before the Pro-Q dynamics: the new normalised value of
    /// an EQ's Dyn Range or Dyn Thresh point; `None` when the point keeps its value.
    pub fn migrate_dynamics_norm(self, param: usize, norm: f32) -> Option<f32> {
        crate::eq::legacy::Layout::of(self)?;
        crate::eq::legacy::migrate_dynamics_norm(param, norm)
    }

    /// For an automation point written before an EQ's gain range became ±30 dB: the new
    /// normalised value that drives the same band gain; `None` when the point keeps its value.
    pub fn migrate_gain_norm(self, param: usize, norm: f32) -> Option<f32> {
        crate::eq::legacy::Layout::of(self)?;
        crate::eq::legacy::migrate_gain_norm(param, norm)
    }

    /// For a MIDI Learn mapping or similar index written against an old EQ layout: the new
    /// flat parameter index.
    pub fn migrate_param_index(self, saved_len: usize, old_index: usize) -> Option<usize> {
        let layout = crate::eq::legacy::Layout::of(self)?;
        if !crate::eq::legacy::is_legacy(layout, saved_len) {
            return None;
        }
        crate::eq::legacy::param_index(layout, old_index)
    }

    /// The kind for a name from a project file or a Library patch (several spellings).
    pub fn from_name(name: &str) -> Option<FxKind> {
        let n = name.trim().to_ascii_lowercase();
        Some(match n.as_str() {
            "channel eq" | "eq" => FxKind::ChannelEq,
            "compressor" => FxKind::Compressor,
            "multi-band compressor"
            | "multiband compressor"
            | "multi band compressor"
            | "multipressor"
            | "multipr"
            | "multi-pressor" => FxKind::MultiComp,
            // Logic's own short names for stock units whose menus show a long one ("Spread" is
            // Stereo Spread, "Delay D" Delay Designer, "Microphaser" the Phaser).
            "spread" => FxKind::Spreader,
            "delay d" | "delayd" | "delay designer" => FxKind::Delay,
            "ptverb" | "platinumverb" | "platinum verb" => FxKind::Reverb,
            "enverb" | "envelope reverb" => FxKind::Reverb,
            "smpledly" | "sample delay" | "sampledelay" => FxKind::Delay,
            "clipdist" | "clip dist" | "clip distortion" => FxKind::Overdrive,
            "microphaser" => FxKind::Phaser,
            "ensemble" | "chorus ensemble" => FxKind::Chorus,
            "bass amp" | "studio bass" => FxKind::Amp,
            "space d" | "space designer" | "reverb" => FxKind::Reverb,
            "tape delay" | "delay" | "echo" => FxKind::Delay,
            // Logic's Stereo Delay is the same unit under another name.
            "st-delay" | "st delay" | "stereo delay" | "stereodelay" => FxKind::Delay,
            // Logic's Modulator is a chorus ensemble; our Chorus is the same effect family.
            "modulator" => FxKind::Chorus,
            "chorus" => FxKind::Chorus,
            "phaser" => FxKind::Phaser,
            "overdrive" | "distortion" => FxKind::Overdrive,
            "filter" => FxKind::Filter,
            "noise gate" | "gate" => FxKind::Gate,
            "limiter" | "adaptive limiter" => FxKind::Limiter,
            "multi-band eq" | "multiband eq" | "multi band eq" => FxKind::MultiEq,
            "amp designer" | "amp" | "guitar amp" => FxKind::Amp,
            "plug-in" | "plugin" | "ladspa" => FxKind::Plugin,
            "pult eq" | "pulteq" | "pultec eq" | "tube eq" | "tube eqp" => FxKind::PultEq,
            "fet 76" | "fet76" | "vintage fet" | "fet" => FxKind::Fet76,
            "opto 2a" | "opto2a" | "opto" | "vintage opto" => FxKind::Opto2a,
            "bus vca" | "busvca" | "vintage vca" => FxKind::BusVca,
            "classic vca" | "classicvca" => FxKind::ClassicVca,
            "console eq" | "console 73" | "console73" | "vintage console eq" => FxKind::ConsoleEq,
            "graphic eq" | "graphic 560" | "graphic560" | "vintage graphic eq" => FxKind::GraphicEq,
            // Our round-3 names, and the Logic stock names they convert from.
            "colour verb" | "color verb" | "chromaverb" => FxKind::ColourVerb,
            "silk verb" | "silververb" => FxKind::SilkVerb,
            "flanger" => FxKind::Flanger,
            "deesser" | "de-esser" | "deesser 2" | "de-esser 2" | "de esser 2" => {
                FxKind::DeEsser
            }
            "spreader" | "stereo spread" | "stereo spreader" => FxKind::Spreader,
            "pitch correction" | "pitchcorrection" | "pitch correct" | "pitchcor"
            | "pitch cor" | "auto-tune" | "autotune" => {
                FxKind::PitchCorrection
            }
            _ => return None,
        })
    }

    /// Names, ranges and defaults of the parameters.
    pub fn params(self) -> &'static [ParamInfo] {
        match self {
            FxKind::ChannelEq => EQ_PARAMS,
            FxKind::Compressor => &COMP_PARAMS,
            FxKind::MultiComp => &MULTICOMP_PARAMS,
            FxKind::Reverb => &REVERB_PARAMS,
            FxKind::Delay => &DELAY_PARAMS,
            FxKind::Chorus => &CHORUS_PARAMS,
            FxKind::Phaser => &PHASER_PARAMS,
            FxKind::Overdrive => &DRIVE_PARAMS,
            FxKind::Filter => &FILTER_PARAMS,
            FxKind::Gate => &GATE_PARAMS,
            FxKind::DeEsser => &crate::deesser::PARAMS,
            FxKind::Spreader => &crate::spreader::PARAMS,
            FxKind::PitchCorrection => &crate::pitch_correct::PARAMS,
            FxKind::Limiter => &LIMIT_PARAMS,
            FxKind::MultiEq => MULTI_PARAMS,
            FxKind::Amp => &AMP_PARAMS,
            FxKind::Plugin => &PLUGIN_PARAMS,
            FxKind::PultEq => &PULT_PARAMS,
            FxKind::Fet76 => &crate::analog::FET_PARAMS,
            FxKind::Opto2a => &crate::analog::OPTO_PARAMS,
            FxKind::BusVca => &crate::analog::BUS_PARAMS,
            FxKind::ClassicVca => &crate::analog::DBX_PARAMS,
            FxKind::ConsoleEq => &crate::analog::CONSOLE_PARAMS,
            FxKind::GraphicEq => &crate::eq::GRAPHIC_PARAMS,
            FxKind::ColourVerb => &crate::verb::COLOUR_PARAMS,
            FxKind::SilkVerb => &crate::verb::SILK_PARAMS,
            FxKind::Flanger => &crate::flanger::FLANGER_PARAMS,
        }
    }

    /// The index of the appended **Auto Gain** parameter for the effects that have one (the
    /// compressor, the multi-band compressor, the gate, the limiter and both EQs), or `None`.
    /// It is always the last parameter, so a project written before it loads with it off.
    pub fn auto_gain_param(self) -> Option<usize> {
        self.params()
            .iter()
            .position(|info| info.name == AUTO_GAIN_PARAM.name)
    }

    /// The appended Input and Output gain parameters of a stock dynamics/EQ unit (Q27), in
    /// parameter order; `None` where the unit has no such stage of its own. They are applied
    /// around the unit's DSP in [`Fx::process`], so they are real, automatable controls.
    pub fn io_gains(self) -> (Option<usize>, Option<usize>) {
        match self {
            Self::ChannelEq | Self::MultiEq => {
                (Some(crate::eq::INPUT), Some(crate::eq::OUTPUT))
            }
            Self::Compressor => (Some(COMP_INPUT), None),
            Self::MultiComp => (Some(MULTICOMP_INPUT), Some(MULTICOMP_OUTPUT)),
            Self::Gate => (Some(GATE_INPUT), Some(GATE_OUTPUT)),
            // The Limiter's `Gain` is the input drive; the output trim is appended.
            Self::Limiter => (None, Some(LIMIT_OUTPUT)),
            Self::Opto2a => (Some(crate::analog::idx::opto::INPUT), None),
            Self::BusVca => (Some(crate::analog::idx::bus::INPUT), None),
            Self::ClassicVca => (Some(crate::analog::idx::dbx::INPUT), None),
            Self::GraphicEq => (
                Some(crate::analog::idx::graphic::INPUT),
                Some(crate::analog::idx::graphic::OUTPUT),
            ),
            Self::Chorus => (Some(CHORUS_INPUT), Some(CHORUS_OUTPUT)),
            Self::Phaser => (Some(PHASER_INPUT), Some(PHASER_OUTPUT)),
            Self::Flanger => (
                Some(crate::flanger::idx::INPUT),
                Some(crate::flanger::idx::OUTPUT),
            ),
            Self::Delay => (Some(DELAY_INPUT), Some(DELAY_OUTPUT)),
            Self::Reverb => (Some(REVERB_INPUT), Some(REVERB_OUTPUT)),
            Self::ColourVerb => (
                Some(crate::verb::colour_idx::INPUT),
                Some(crate::verb::colour_idx::OUTPUT),
            ),
            Self::SilkVerb => (
                Some(crate::verb::silk_idx::INPUT),
                Some(crate::verb::silk_idx::OUTPUT),
            ),
            Self::Amp => (Some(AMP_INPUT), Some(AMP_OUTPUT)),
            Self::Overdrive => (Some(DRIVE_INPUT), Some(DRIVE_OUTPUT)),
            Self::Filter => (Some(FILTER_INPUT), Some(FILTER_OUTPUT)),
            _ => (None, None),
        }
    }

    /// The two parameters the bottom bar's I/O entry drives (Q34): the appended trims where
    /// the unit has them, else the faceplate control that is that stage (the FET 76, Console
    /// 73 and Tube EQP's Input/Output; the Compressor's Make-up, the Bus VCA's Make-up, the
    /// Opto's Gain and the Classic VCA's Output are their output; the Limiter's Gain is its
    /// input). `None` for a hosted plug-in, which brings its own.
    pub fn io_pair(self) -> Option<(usize, usize)> {
        Some(match self {
            Self::Plugin => return None,
            Self::Fet76 => (0, 1),
            Self::ConsoleEq => (0, 9),
            Self::PultEq => (1, 11),
            Self::Compressor => (COMP_INPUT, 4),
            Self::MultiComp => (MULTICOMP_INPUT, MULTICOMP_OUTPUT),
            Self::Gate => (GATE_INPUT, GATE_OUTPUT),
            Self::DeEsser => (crate::deesser::idx::OUTPUT, crate::deesser::idx::OUTPUT),
            Self::Spreader => (crate::spreader::idx::OUTPUT, crate::spreader::idx::OUTPUT),
            Self::PitchCorrection => (
                crate::pitch_correct::idx::OUTPUT,
                crate::pitch_correct::idx::OUTPUT,
            ),
            Self::Limiter => (0, LIMIT_OUTPUT),
            Self::Opto2a => (crate::analog::idx::opto::INPUT, crate::analog::idx::opto::GAIN),
            Self::BusVca => (crate::analog::idx::bus::INPUT, crate::analog::idx::bus::MAKEUP),
            Self::ClassicVca => (
                crate::analog::idx::dbx::INPUT,
                crate::analog::idx::dbx::OUTPUT,
            ),
            Self::GraphicEq => (
                crate::analog::idx::graphic::INPUT,
                crate::analog::idx::graphic::OUTPUT,
            ),
            Self::ChannelEq | Self::MultiEq => (crate::eq::INPUT, crate::eq::OUTPUT),
            Self::Chorus => (CHORUS_INPUT, CHORUS_OUTPUT),
            Self::Phaser => (PHASER_INPUT, PHASER_OUTPUT),
            Self::Flanger => (crate::flanger::idx::INPUT, crate::flanger::idx::OUTPUT),
            Self::Delay => (DELAY_INPUT, DELAY_OUTPUT),
            Self::Reverb => (REVERB_INPUT, REVERB_OUTPUT),
            Self::ColourVerb => (
                crate::verb::colour_idx::INPUT,
                crate::verb::colour_idx::OUTPUT,
            ),
            Self::SilkVerb => (crate::verb::silk_idx::INPUT, crate::verb::silk_idx::OUTPUT),
            Self::Amp => (AMP_INPUT, AMP_OUTPUT),
            Self::Overdrive => (DRIVE_INPUT, DRIVE_OUTPUT),
            Self::Filter => (FILTER_INPUT, FILTER_OUTPUT),
        })
    }

    /// Whether the unit carries an input and an output stage (Q33): [`FxKind::io_pair`] is the
    /// two controls, appended or on the face.
    pub fn io_stages(self) -> (bool, bool) {
        (self.io_pair().is_some(), self.io_pair().is_some())
    }

    /// The parameters of a new effect of this kind.
    pub fn defaults(self) -> [f32; MAX_FX_PARAMS] {
        let mut v = [0.0; MAX_FX_PARAMS];
        for (slot, info) in v.iter_mut().zip(self.params()) {
            *slot = info.default;
        }
        v
    }

    /// `values` with each parameter put into its range (not finite: its default); the unused
    /// ones are zero.
    pub fn clamp_params(self, values: [f32; MAX_FX_PARAMS]) -> [f32; MAX_FX_PARAMS] {
        let mut v = [0.0; MAX_FX_PARAMS];
        for ((slot, info), x) in v.iter_mut().zip(self.params()).zip(values) {
            *slot = if x.is_finite() {
                x.clamp(info.min, info.max)
            } else {
                info.default
            };
        }
        v
    }
}

/// One biquad filter (RBJ cookbook), per channel state in transposed direct form II.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    LowShelf,
    HighShelf,
    Peak,
    Low,
    High,
    Band,
    Notch,
    AllPass,
}

/// A first-order section (for 6 and 18 dB/octave cuts and shelves).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape1 {
    Low,
    High,
    LowShelf,
    HighShelf,
}

impl Biquad {
    pub(crate) fn unity() -> Self {
        Self {
            b0: 1.0,
            ..Self::default()
        }
    }

    pub(crate) fn make(shape: Shape, freq: f32, q: f32, gain_db: f32, sr: f32) -> Self {
        let f = freq.clamp(10.0, sr * 0.45);
        let w = TAU * f / sr;
        let (sin, cos) = (w.sin(), w.cos());
        let q = q.max(0.1);
        let alpha = sin / (2.0 * q);
        let a = 10f32.powf(gain_db / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match shape {
            Shape::Peak => (
                1.0 + alpha * a,
                -2.0 * cos,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos,
                1.0 - alpha / a,
            ),
            Shape::LowShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos + s),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                    a * ((a + 1.0) - (a - 1.0) * cos - s),
                    (a + 1.0) + (a - 1.0) * cos + s,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                    (a + 1.0) + (a - 1.0) * cos - s,
                )
            }
            Shape::HighShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos + s),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                    a * ((a + 1.0) + (a - 1.0) * cos - s),
                    (a + 1.0) - (a - 1.0) * cos + s,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos),
                    (a + 1.0) - (a - 1.0) * cos - s,
                )
            }
            Shape::Low => (
                (1.0 - cos) * 0.5,
                1.0 - cos,
                (1.0 - cos) * 0.5,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            Shape::High => (
                (1.0 + cos) * 0.5,
                -(1.0 + cos),
                (1.0 + cos) * 0.5,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            Shape::Band => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
            Shape::Notch => (1.0, -2.0 * cos, 1.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
            Shape::AllPass => (
                1.0 - alpha,
                -2.0 * cos,
                1.0 + alpha,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
        };
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            ..Self::default()
        }
    }

    /// A first-order section: one-pole low or high pass, or a first-order shelf whose gain
    /// reaches `gain_db` at DC (low shelf) or Nyquist (high shelf). Bilinear with the corner
    /// prewarped to `freq`, so the cut is 3 dB at `freq` and the shelf half way up there.
    pub(crate) fn make_1st(shape: Shape1, freq: f32, gain_db: f32, sr: f32) -> Self {
        let f = freq.clamp(10.0, sr * 0.45);
        let k = (PI * f / sr).tan();
        let a = 10f32.powf(gain_db / 20.0);
        // A first-order shelf's corner is where its gain is half way up (in dB), which is at
        // the geometric mean of its pole and zero: prewarp the frequency there, not at the
        // -3 dB point of a plain pole.
        let shelf_k = if gain_db.abs() < 1e-4 {
            k
        } else if shape == Shape1::LowShelf {
            k / a.sqrt()
        } else {
            k * a.sqrt()
        };
        let (b0, b1, a1, a0) = match shape {
            Shape1::Low => (k, k, k - 1.0, 1.0 + k),
            Shape1::High => (1.0, -1.0, k - 1.0, 1.0 + k),
            Shape1::LowShelf => (
                1.0 + a * shelf_k,
                a * shelf_k - 1.0,
                shelf_k - 1.0,
                1.0 + shelf_k,
            ),
            Shape1::HighShelf => (a + shelf_k, shelf_k - a, shelf_k - 1.0, 1.0 + shelf_k),
        };
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: 0.0,
            a1: a1 / a0,
            a2: 0.0,
            ..Self::default()
        }
    }

    /// A filter from coefficients, with no memory (for a cached design rebuilt as a gain
    /// moves).
    pub(crate) fn raw(b0: f32, b1: f32, b2: f32, a1: f32, a2: f32) -> Self {
        Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            ..Self::default()
        }
    }

    /// The new filter with the old one's memory, so a knob that turns does not click.
    pub(crate) fn retuned(self, new: Biquad) -> Biquad {
        Biquad {
            z1: self.z1,
            z2: self.z2,
            ..new
        }
    }

    /// The same filter with its memory cleared.
    pub(crate) fn cleared(self) -> Self {
        Self {
            z1: 0.0,
            z2: 0.0,
            ..self
        }
    }

    #[inline]
    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    /// Gain in dB at `freq`.
    /// [`Biquad::response_db`] with the bin's trigonometry handed in: the same magnitude
    /// response, for evaluating one filter over every bin of an FFT grid without recomputing
    /// sines (the EQ's spectral bands weigh their per-bin range this way).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn response_db_with(&self, cos1: f32, sin1: f32, cos2: f32, sin2: f32) -> f32 {
        let nr = self.b0 + self.b1 * cos1 + self.b2 * cos2;
        let ni = -(self.b1 * sin1 + self.b2 * sin2);
        let dr = 1.0 + self.a1 * cos1 + self.a2 * cos2;
        let di = -(self.a1 * sin1 + self.a2 * sin2);
        let num = nr * nr + ni * ni;
        let den = (dr * dr + di * di).max(1e-20);
        10.0 * (num / den).max(1e-20).log10()
    }

    pub(crate) fn response_db(&self, freq: f32, sr: f32) -> f32 {
        let w = TAU * freq.clamp(1.0, sr * 0.5) / sr;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = -(self.b1 * s1 + self.b2 * s2);
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = -(self.a1 * s1 + self.a2 * s2);
        let num = nr * nr + ni * ni;
        let den = (dr * dr + di * di).max(1e-20);
        10.0 * (num / den).max(1e-20).log10()
    }
}

/// The gain in dB of an EQ (`ChannelEq` or `MultiEq`; flat for any other kind) at each of
/// `freqs`, for drawing its curve.
pub fn response_db(kind: FxKind, params: [f32; MAX_FX_PARAMS], freqs: &[f32], sr: f32) -> Vec<f32> {
    let params = kind.clamp_params(params);
    match kind {
        FxKind::ChannelEq | FxKind::MultiEq => crate::eq::response_db(&params, freqs, sr),
        FxKind::PultEq if params[crate::pult_eq::idx::MODE].round() as i32 != 0 => {
            let filters = crate::pult_eq::filters(&params, sr);
            freqs
                .iter()
                .map(|f| filters.iter().map(|b| b.response_db(*f, sr)).sum())
                .collect()
        }
        FxKind::ConsoleEq => {
            let filters = crate::analog::console_filters(&params, sr);
            freqs
                .iter()
                .map(|f| filters.iter().map(|b| b.response_db(*f, sr)).sum())
                .collect()
        }
        FxKind::GraphicEq => {
            let filters = crate::analog::graphic_filters(&params, sr);
            freqs
                .iter()
                .map(|f| filters.iter().map(|b| b.response_db(*f, sr)).sum())
                .collect()
        }
        // Colour Verb's Details page draws the six-band output EQ the engine is running.
        FxKind::ColourVerb => crate::verb::colour_eq_response(&params, freqs, sr),
        _ => vec![0.0; freqs.len()],
    }
}

/// The Channel EQ's gain in dB at each of `freqs` (for drawing its curve).
pub fn eq_response_db(params: [f32; MAX_FX_PARAMS], freqs: &[f32], sr: f32) -> Vec<f32> {
    response_db(FxKind::ChannelEq, params, freqs, sr)
}

/// A delay line with linear interpolation. The buffer is a power of two long.
#[derive(Clone, Debug)]
struct Line {
    buf: Vec<f32>,
    pos: usize,
    mask: usize,
}

impl Line {
    fn new(max_samples: usize) -> Self {
        let len = (max_samples + 2).next_power_of_two().max(4);
        Self {
            buf: vec![0.0; len],
            pos: 0,
            mask: len - 1,
        }
    }

    #[inline]
    fn push(&mut self, x: f32) {
        self.pos = (self.pos + 1) & self.mask;
        self.buf[self.pos] = x;
    }

    /// The sample written `delay` samples ago (a fraction is interpolated).
    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let d = delay.clamp(1.0, (self.mask - 1) as f32);
        let whole = d as usize;
        let frac = d - whole as f32;
        let a = self.buf[self.pos.wrapping_sub(whole) & self.mask];
        let b = self.buf[self.pos.wrapping_sub(whole + 1) & self.mask];
        a + (b - a) * frac
    }
}

fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// The linear gains of the Dry, Wet and Input settings of Space Designer (-96 dB is off).
fn space_gains(pr: &[f32]) -> [f32; 3] {
    use crate::convolver::sd;
    let db = |x: f32| {
        if x <= -95.9 {
            0.0
        } else {
            10f32.powf(x / 20.0)
        }
    };
    [db(pr[sd::DRY]), db(pr[sd::WET]), db(pr[sd::INPUT])]
}

/// The Output EQ of Space Designer: low shelf at 100 Hz, high shelf at 10 kHz.
fn space_eq(pr: &[f32], sr: f32) -> [Biquad; 2] {
    use crate::convolver::sd;
    [
        Biquad::make(Shape::LowShelf, 100.0, 0.707, pr[sd::OUT_LO], sr),
        Biquad::make(Shape::HighShelf, 10_000.0, 0.707, pr[sd::OUT_HI], sr),
    ]
}

/// Space Designer: the convolver and what goes around it. The response itself is made off
/// the audio thread and handed over with [`Fx::set_convolver`].
#[derive(Clone, Debug)]
struct SpaceState {
    conv: Box<Convolver>,
    /// The input before the convolver is delayed by the Predelay; the dry sound by what the
    /// convolver delays, so the two stay in time.
    pre: [Line; 2],
    dry: [Line; 2],
    /// The Output EQ on the reverb only: a low shelf at 100 Hz and a high shelf at 10 kHz.
    eq: [[Biquad; 2]; 2],
    /// The input level (linear, falls slowly), for the Input meter.
    in_peak: f32,
    /// The gain the Dry, Wet and Input settings make (linear), smoothed so a move does not
    /// click.
    gains: [f32; 3],
    /// The project tempo the synced Predelay division is measured against.
    bpm: f32,
}

impl SpaceState {
    fn new(sr: f32, params: &[f32; MAX_FX_PARAMS]) -> Self {
        let pre_max = (0.5 * sr) as usize + 4;
        let eq = |_: usize| space_eq(params, sr);
        Self {
            conv: Box::new(Convolver::for_params(params, sr)),
            pre: [Line::new(pre_max), Line::new(pre_max)],
            dry: [
                Line::new(crate::convolver::BLOCK + 4),
                Line::new(crate::convolver::BLOCK + 4),
            ],
            eq: [eq(0), eq(1)],
            gains: space_gains(params),
            in_peak: 0.0,
            bpm: DEFAULT_BPM,
        }
    }

    /// The engine's project tempo, for a tempo-synced Predelay.
    fn set_tempo(&mut self, bpm: f32) {
        if bpm.is_finite() && bpm > 0.0 {
            self.bpm = bpm;
        }
    }
}

#[derive(Clone, Debug)]
struct CompState {
    /// The smoothed gain reduction, in dB (0 or more).
    reduction: f32,
    /// 1x, 2x or 4x around the gain computer.
    os: Box<Oversampler>,
}

/// The Multi-Band Compressor's filters and one gain reduction per band. Each crossover is
/// Linkwitz-Riley 4th order (two Butterworth sections), so the three bands add back to the
/// input when no band compresses.
#[derive(Clone, Debug)]
struct MultiCompState {
    /// Low band: two low-pass sections at the low/mid crossover, per channel.
    low: [[Biquad; 2]; 2],
    /// Mid band: two high-pass sections at the low/mid crossover, then two low-pass sections
    /// at the mid/high crossover, per channel.
    mid: [[Biquad; 4]; 2],
    /// High band: two high-pass sections at the mid/high crossover, per channel.
    high: [[Biquad; 2]; 2],
    /// Gain reduction per band (low, mid, high) in dB.
    reduction: [f32; 3],
}

impl MultiCompState {
    fn new() -> Self {
        Self {
            low: [[Biquad::unity(); 2]; 2],
            mid: [[Biquad::unity(); 4]; 2],
            high: [[Biquad::unity(); 2]; 2],
            reduction: [0.0; 3],
        }
    }
}

/// The crossover filters of the Multi-Band Compressor at its two split frequencies.
fn multicomp_filters(
    pr: &[f32; MAX_FX_PARAMS],
    sr: f32,
) -> ([Biquad; 2], [Biquad; 4], [Biquad; 2]) {
    // A 4th-order Linkwitz-Riley crossover: two Butterworth (Q = 0.71) sections in a row.
    let q = std::f32::consts::FRAC_1_SQRT_2;
    let low = pr[3].clamp(20.0, sr * 0.45);
    let high = pr[7].clamp(low * 1.05, sr * 0.45);
    let low_pass = Biquad::make(Shape::Low, low, q, 0.0, sr);
    let low_high_pass = Biquad::make(Shape::High, low, q, 0.0, sr);
    let high_pass = Biquad::make(Shape::High, high, q, 0.0, sr);
    let high_low_pass = Biquad::make(Shape::Low, high, q, 0.0, sr);
    (
        [low_pass, low_pass],
        [low_high_pass, low_high_pass, high_low_pass, high_low_pass],
        [high_pass, high_pass],
    )
}

/// The gain reduction a compressor takes for a level, in dB, with Logic's 6 dB soft knee.
#[inline]
fn compression_reduction(level_db: f32, threshold: f32, ratio: f32) -> f32 {
    let over = level_db - threshold;
    let knee = 6.0;
    let slope = 1.0 - 1.0 / ratio.max(1.0);
    if over <= -knee / 2.0 {
        0.0
    } else if over >= knee / 2.0 {
        over * slope
    } else {
        let x = over + knee / 2.0;
        slope * x * x / (2.0 * knee)
    }
}

/// How long (in seconds) the Tape Delay takes to glide to a new delay time when the tempo or
/// the division changes: a one-pole on the delay length, so the read pointer moves instead of
/// jumping and a tempo change re-times the repeats without a click.
const DELAY_RETIME_SECONDS: f32 = 0.03;

#[derive(Clone, Debug)]
struct DelayState {
    lines: [Line; 2],
    tone: [f32; 2],
    /// The sample rate the lines were made for (the glide coefficient below is precomputed for
    /// it, so nothing transcendental runs on the audio thread).
    sr: f32,
    /// The parameters of the last `apply`, kept so the tempo can re-aim the glide without
    /// walking into `Fx`.
    params: [f32; MAX_FX_PARAMS],
    /// The delay length being played, in samples: smoothed towards what the parameters and the
    /// tempo ask for, so a tempo change re-times the repeats without a click. Kept in f64: at
    /// 48 kHz a 30 ms time constant is 1440 samples, and an f32 one-pole stalls about two
    /// samples short of its target (one ulp of the delay length is already half the step).
    current: f64,
    /// The delay length the parameters and the tempo ask for now, in samples. Recomputed only
    /// when one of those changes (a parameter move or the per-block tempo), never per sample.
    target: f64,
    /// The one-pole coefficient of the glide to a new target, precomputed for `sr`.
    retime: f64,
    /// The project tempo in quarter notes per minute, sent by the engine.
    bpm: f32,
    /// Whether any sample has been played yet. Until then a new target is taken at once (there
    /// is no sound to click), so the first repeat of a project is already at its right time.
    started: bool,
}

impl DelayState {
    fn new(sr: f32, params: &[f32; MAX_FX_PARAMS]) -> Self {
        let mut state = Self {
            lines: [
                Line::new((2.05 * sr) as usize),
                Line::new((2.05 * sr) as usize),
            ],
            tone: [0.0; 2],
            sr,
            params: *params,
            current: 1.0,
            target: 1.0,
            retime: 1.0 - (-1.0 / (f64::from(DELAY_RETIME_SECONDS) * f64::from(sr))).exp(),
            bpm: DEFAULT_BPM,
            started: false,
        };
        // The free-time setting is the fallback for a project saved with sync on and played
        // before the engine sends its tempo.
        state.retarget();
        state.current = state.target;
        state
    }

    /// Recomputes the target length from the parameters and the tempo in force.
    fn retarget(&mut self) {
        self.target = f64::from(delay_target_samples(self.sr, &self.params, self.bpm));
    }

    /// New parameters (already in range), which may change the synced delay length.
    fn set_params(&mut self, params: &[f32; MAX_FX_PARAMS]) {
        if self.params != *params {
            self.params = *params;
            self.retarget();
        }
    }

    /// The engine sends the project tempo (at the playhead) before it processes the block.
    fn set_tempo(&mut self, bpm: f32) {
        if bpm.is_finite() && bpm > 0.0 && bpm != self.bpm {
            self.bpm = bpm;
            self.retarget();
        }
    }
}

/// The delay length the parameters ask for at `bpm`, in samples at `sr` (at least one).
/// `params` must already be in range (the effect keeps them there). This runs when a parameter
/// or the tempo moves, not on the per-sample path.
fn delay_target_samples(sr: f32, params: &[f32; MAX_FX_PARAMS], bpm: f32) -> f32 {
    let ms = if params[5] >= 0.5 {
        delay_division_ms(params[6], bpm)
    } else {
        params[0]
    };
    (ms * 0.001 * sr).max(1.0)
}

#[derive(Clone, Debug)]
struct ChorusState {
    lines: [Line; 2],
    phase: f32,
    /// The LFO rate now, in Hz: the free Rate knob, or the synced division at `bpm`.
    rate_hz: f32,
    /// The project tempo the synced rate follows.
    bpm: f32,
    /// The settings the rate is derived from (kept so a tempo change is a retune, not a
    /// per-sample division).
    params: [f32; MAX_FX_PARAMS],
}

impl ChorusState {
    fn new(sr: f32, params: &[f32; MAX_FX_PARAMS]) -> Self {
        let mut state = Self {
            lines: [Line::new((0.05 * sr) as usize), Line::new((0.05 * sr) as usize)],
            phase: 0.0,
            rate_hz: params[0],
            bpm: DEFAULT_BPM,
            params: *params,
        };
        state.retune();
        state
    }

    /// The rate from the settings: the free Rate knob, or one LFO cycle per synced division,
    /// kept inside the Rate knob's range.
    fn retune(&mut self) {
        let rate = if self.params[CHORUS_SYNC] >= 0.5 {
            division_rate_hz(self.params[CHORUS_DIVISION], self.bpm)
        } else {
            self.params[0]
        };
        let info = &FxKind::Chorus.params()[0];
        self.rate_hz = rate.clamp(info.min, info.max);
    }

    /// New settings (already in range): they may change the synced rate.
    fn set_params(&mut self, params: &[f32; MAX_FX_PARAMS]) {
        if self.params != *params {
            self.params = *params;
            self.retune();
        }
    }

    /// The engine sends the project tempo before it processes the block.
    fn set_tempo(&mut self, bpm: f32) {
        if bpm.is_finite() && bpm > 0.0 && bpm != self.bpm {
            self.bpm = bpm;
            self.retune();
        }
    }
}

#[derive(Clone, Debug)]
struct PhaserState {
    // First-order allpass memory per stage and channel, and the last output for feedback.
    x1: [[f32; 4]; 2],
    y1: [[f32; 4]; 2],
    last: [f32; 2],
    phase: f32,
    /// The first-order allpass coefficient and notch centre the last sample used, published to
    /// the display so it draws the response the audio thread is really running (no sample rate
    /// on the GUI side).
    allpass: f32,
    center_hz: f32,
    /// The LFO rate now: the free Rate knob, or the synced division at `bpm`.
    rate_hz: f32,
    bpm: f32,
    params: [f32; MAX_FX_PARAMS],
}

impl PhaserState {
    fn new(params: &[f32; MAX_FX_PARAMS]) -> Self {
        let mut state = Self {
            x1: [[0.0; 4]; 2],
            y1: [[0.0; 4]; 2],
            last: [0.0; 2],
            phase: 0.0,
            allpass: 0.0,
            center_hz: 300.0,
            rate_hz: params[0],
            bpm: DEFAULT_BPM,
            params: *params,
        };
        state.retune();
        state
    }

    /// The rate from the settings: the free Rate knob, or one LFO cycle per synced division.
    fn retune(&mut self) {
        let rate = if self.params[PHASER_SYNC] >= 0.5 {
            division_rate_hz(self.params[PHASER_DIVISION], self.bpm)
        } else {
            self.params[0]
        };
        let info = &FxKind::Phaser.params()[0];
        self.rate_hz = rate.clamp(info.min, info.max);
    }

    fn set_params(&mut self, params: &[f32; MAX_FX_PARAMS]) {
        if self.params != *params {
            self.params = *params;
            self.retune();
        }
    }

    fn set_tempo(&mut self, bpm: f32) {
        if bpm.is_finite() && bpm > 0.0 && bpm != self.bpm {
            self.bpm = bpm;
            self.retune();
        }
    }
}

#[derive(Clone, Debug)]
struct DriveState {
    tone: [f32; 2],
    // One-pole DC blocker per channel (run at the oversampled rate).
    dc_in: [f32; 2],
    dc_out: [f32; 2],
    /// 1x, 2x or 4x around the saturation.
    os: Box<Oversampler>,
    /// The dry sound, delayed by the oversampling latency so a mixed effect does not comb.
    dry: [Line; 2],
}

#[derive(Clone, Debug)]
struct GateState {
    /// Level follower, linear.
    env: f32,
    open: bool,
    hold_left: u32,
    gain: f32,
}

#[derive(Clone, Debug)]
struct LimiterState {
    /// The sound delayed by the look-ahead, per channel.
    delay: [Vec<f32>; 2],
    /// The gain each of the last samples needed, and the same after the sliding minimum
    /// and the moving average (which make the gain ramp down before the peak arrives).
    needs: Vec<f32>,
    avg: Vec<f32>,
    avg_sum: f32,
    pos: usize,
    /// The gain after the release.
    gain: f32,
}

impl LimiterState {
    fn new(sr: f32) -> Self {
        let n = limiter_len(sr);
        Self {
            delay: [vec![0.0; n], vec![0.0; n]],
            needs: vec![1.0; n],
            avg: vec![1.0; n],
            avg_sum: n as f32,
            pos: 0,
            gain: 1.0,
        }
    }
}

/// A 31-tap half-band filter, one run per channel: doubles or halves the rate with about
/// 45 dB of image and alias rejection.
#[derive(Clone, Copy, Debug, Default)]
struct Halfband {
    buf: [f32; 32],
    /// Where the newest sample went.
    pos: usize,
}

impl Halfband {
    /// One sample in, one sample out.
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        self.pos = (self.pos + 1) & 31;
        self.buf[self.pos] = x;
        let at = |d: usize| self.buf[(self.pos + 32 - d) & 31];
        // The centre tap is the middle of the window, fifteen samples back.
        let mut y = HB_CENTRE * at(15);
        for (i, w) in HB_SIDE.iter().enumerate() {
            let k = 2 * i + 1;
            y += w * (at(15 - k) + at(15 + k));
        }
        y
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

/// The Amp Designer: four valve stages that clip softly (with a little asymmetry for the even
/// harmonics), the model's tone stack, a speaker cabinet and a microphone position. The
/// valves run at twice the sample rate, through a half-band filter, so the harmonics they
/// make do not fold back into the audible range.
#[derive(Clone, Debug)]
struct AmpState {
    input_hp: [Biquad; 2],
    pre_lp: [Biquad; 2],
    coupling: [[Biquad; 3]; 2],
    tone: [[Biquad; 4]; 2],
    cab: [[Biquad; 5]; 2],
    mic: [Biquad; 2],
    up: [Halfband; 2],
    down: [Halfband; 2],
    dc_in: [f32; 2],
    dc_out: [f32; 2],
    /// Gain of each valve stage, from the Gain knob and the model.
    stage_gain: [f32; 4],
    bias: f32,
    bias_dc: f32,
    master: f32,
}

impl AmpState {
    fn new() -> Self {
        Self {
            input_hp: [Biquad::unity(); 2],
            pre_lp: [Biquad::unity(); 2],
            coupling: [[Biquad::unity(); 3]; 2],
            tone: [[Biquad::unity(); 4]; 2],
            cab: [[Biquad::unity(); 5]; 2],
            mic: [Biquad::unity(); 2],
            up: [Halfband::default(); 2],
            down: [Halfband::default(); 2],
            dc_in: [0.0; 2],
            dc_out: [0.0; 2],
            stage_gain: [1.0; 4],
            bias: 0.0,
            bias_dc: 0.0,
            master: 1.0,
        }
    }

    /// One sample through the four valve stages, at twice the sample rate.
    #[inline]
    fn distort(&mut self, ch: usize, mut x: f32) -> f32 {
        for stage in 0..4 {
            // The coupling capacitor between the valves takes out the DC the bias adds.
            if stage > 0 {
                x = self.coupling[ch][stage - 1].tick(x);
            }
            x = (x * self.stage_gain[stage] + self.bias).tanh() - self.bias_dc;
        }
        x
    }
}

/// Per-effect **Auto Gain** (Logic's Compressor has one; FabFilter calls it Auto Gain on Pro-C
/// and Pro-L): the level the effect's own processing takes away is measured and put back by a
/// make-up gain, so bypassing the effect does not change how loud it sounds.
///
/// **What is measured.** A short-window RMS of the signal going into the effect and of the
/// signal coming out of it, after a first-order high-pass at 38 Hz on each channel: the corner
/// of the high-pass stage of BS.1770 / ITU-R K-weighting, so DC and rumble do not dominate the
/// measure. The high shelf stage is left out (it needs two more biquads per channel for a few
/// tenths of a dB on bright material), so this is "K-weighted-ish RMS", not a full LUFS meter.
/// The window is a one-pole average of the power with a time constant of 50 ms, for both
/// signals; the same filter memory is used whether the switch is on or off, but the work is
/// skipped entirely while it is off.
///
/// **The correction.** The target make-up is the ratio of the two powers in dB, limited to
/// plus or minus [`AUTO_GAIN_LIMIT_DB`] so a near-silent output cannot ask for an enormous
/// gain. It is not applied at once: the make-up rides up with a 1.5 s time constant and down
/// with a 3 s one (Logic/FabFilter times are in this range too), so a compressor's own 10 ms
/// envelope cannot pump the auto gain; the gain moves over seconds. The measurement freezes
/// while the input is below [`AUTO_GAIN_FLOOR_DB`] (or the output is effectively silent), so
/// silence does not wind the gain up to the ceiling and produce a jump when the music returns.
///
/// The applied make-up is reported by [`Fx::auto_gain_db`] for the window's read-out. Nothing
/// here runs while the parameter is 0, so a project saved before the parameter existed sounds
/// bit-identically (the golden checksum test covers that).
#[derive(Clone, Copy, Debug)]
struct AutoGain {
    /// One-pole high-pass memory of the input and the output: the previous input and previous
    /// high-passed output, per channel.
    in_prev: [[f32; 2]; 2],
    out_prev: [[f32; 2]; 2],
    /// The high-pass coefficient and the measurement one-pole's coefficient.
    hp: f32,
    meas: f32,
    /// Mean-square power of the (weighted) input and output.
    in_pow: f32,
    out_pow: f32,
    /// The make-up gain being applied now, in dB (0 while off).
    makeup_db: f32,
}

/// The most make-up Auto Gain may apply, up or down, in dB.
pub const AUTO_GAIN_LIMIT_DB: f32 = 24.0;
/// The Auto Gain measurement window: a one-pole on the power, in seconds.
pub const AUTO_GAIN_WINDOW_S: f32 = 0.05;
/// How fast the make-up rises towards a larger value (the compressor starting to work), in
/// seconds. In the seconds range on purpose: the auto gain must not follow the compressor's
/// own envelope.
pub const AUTO_GAIN_RISE_S: f32 = 1.5;
/// How fast it falls back (the processing letting go), in seconds.
pub const AUTO_GAIN_FALL_S: f32 = 3.0;
/// The input level below which the measurement freezes, in dBFS.
pub const AUTO_GAIN_FLOOR_DB: f32 = -70.0;
/// The high-pass corner of the measurement weighting, in Hz (BS.1770's high-pass stage).
pub const AUTO_GAIN_HP_HZ: f32 = 38.0;

impl AutoGain {
    fn new(sr: f32) -> Self {
        Self {
            in_prev: [[0.0; 2]; 2],
            out_prev: [[0.0; 2]; 2],
            hp: (-std::f32::consts::TAU * AUTO_GAIN_HP_HZ / sr).exp(),
            meas: 1.0 - (-1.0 / (AUTO_GAIN_WINDOW_S * sr)).exp(),
            in_pow: 0.0,
            out_pow: 0.0,
            makeup_db: 0.0,
        }
    }

    fn reset(&mut self) {
        self.in_prev = [[0.0; 2]; 2];
        self.out_prev = [[0.0; 2]; 2];
        self.in_pow = 0.0;
        self.out_pow = 0.0;
        self.makeup_db = 0.0;
    }

    /// One sample of measurement and gain. `input` and `output` are the effect's stereo pair
    /// before and after its processing; returns the make-up gain in dB to apply to the output.
    #[inline]
    fn tick(&mut self, input: (f32, f32), output: (f32, f32), sr: f32) -> f32 {
        let mut pin = 0.0;
        let mut pout = 0.0;
        let a = self.hp;
        for ch in 0..2 {
            let x = if ch == 0 { input.0 } else { input.1 };
            let hp = x - self.in_prev[0][ch] + a * self.in_prev[1][ch];
            self.in_prev[0][ch] = x;
            self.in_prev[1][ch] = hp;
            pin += hp * hp;
            let y = if ch == 0 { output.0 } else { output.1 };
            let hp = y - self.out_prev[0][ch] + a * self.out_prev[1][ch];
            self.out_prev[0][ch] = y;
            self.out_prev[1][ch] = hp;
            pout += hp * hp;
        }
        let k = self.meas;
        self.in_pow += (pin - self.in_pow) * k;
        self.out_pow += (pout - self.out_pow) * k;
        // Below the floor there is nothing to measure, and below an effectively silent output
        // the ratio would ask for the ceiling: freeze instead of winding the gain up.
        if self.in_pow > 10f32.powf(AUTO_GAIN_FLOOR_DB / 10.0) && self.out_pow > 1e-10 {
            let target = (10.0 * (self.in_pow / self.out_pow).log10())
                .clamp(-AUTO_GAIN_LIMIT_DB, AUTO_GAIN_LIMIT_DB);
            let secs = if target > self.makeup_db {
                AUTO_GAIN_RISE_S
            } else {
                AUTO_GAIN_FALL_S
            };
            let k = 1.0 - (-1.0 / (secs * sr)).exp();
            self.makeup_db += (target - self.makeup_db) * k;
        }
        self.makeup_db
    }
}

/// Most chorus voices a [`FxMotion`] snapshot can carry (the display's array; the engine's
/// chorus has two, one per side).
pub const MAX_MOTION_VOICES: usize = 4;

/// Which time-based effect a [`FxMotion`] snapshot describes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionSource {
    /// The effect is not one of the displayed time-based effects.
    #[default]
    None,
    /// Tape Delay: the echo field.
    Delay,
    /// Chorus: the voice field.
    Chorus,
    /// Phaser: the sweeping notches and the LFO strip.
    Phaser,
    /// Flanger: the comb response sweeping with the LFO.
    Flanger,
}

/// What a time-based effect publishes to its own display, once per audio sample.
///
/// The engine's app-facing tap copies this into a triple buffer about 120 times a second, so the
/// delay's echo field and the chorus/phaser displays animate with the modulation the audio
/// thread is really running — not with a GUI-side guess. Filling it is a handful of multiplies
/// and (for the chorus) two sines, so it is safe on the per-sample path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FxMotion {
    /// Which effect this is, so the display knows which half of the struct is meaningful.
    pub source: MotionSource,
    /// The effect is processing (not bypassed); a bypassed display holds still, dimmed.
    pub active: bool,
    /// Tape Delay: the smoothed delay time the engine is playing now, in ms, per side.
    pub delay_ms: [f32; 2],
    /// Tape Delay: feedback (0..0.95), ping-pong cross amount (0..1) and mix (0..1).
    pub feedback: f32,
    pub ping_pong: f32,
    pub mix: f32,
    /// Chorus and Phaser: the LFO phase in turns (0..1) and its rate in Hz.
    pub phase: f32,
    pub rate_hz: f32,
    /// Chorus: depth in ms. Phaser: sweep amount (0..1).
    pub depth: f32,
    /// Chorus: how many voices are sounding, and each voice's current delay in ms and pan
    /// (-1 hard left, +1 hard right). Only the first `voices` entries are meaningful.
    pub voices: u8,
    pub voice_delay_ms: [f32; MAX_MOTION_VOICES],
    pub voice_pan: [f32; MAX_MOTION_VOICES],
    /// Phaser: the allpass stages in series, the current notch centre in Hz, the first-order
    /// allpass coefficient at this phase, and the feedback amount.
    pub stages: u8,
    pub center_hz: f32,
    pub allpass_a: f32,
}

#[derive(Clone, Debug)]
enum State {
    Gate(GateState),
    Limiter(Box<LimiterState>),
    /// The Channel EQ and the Multi-Band EQ (one twelve-band engine, see [`crate::eq`]).
    Eq(Box<EqState>),
    Comp(CompState),
    MultiComp(Box<MultiCompState>),
    Reverb(Box<SpaceState>),
    Delay(Box<DelayState>),
    Chorus(Box<ChorusState>),
    Phaser(Box<PhaserState>),
    Drive(DriveState),
    Filter([Biquad; 2]),
    Amp(Box<AmpState>),
    Plugin(Box<PluginSlot>),
    /// The de-esser (see [`crate::deesser`]).
    DeEsser(Box<crate::deesser::DeEsser>),
    /// The spreader (see [`crate::spreader`]).
    Spreader(Box<crate::spreader::Spreader>),
    /// Pitch Correction (see [`crate::pitch_correct`]).
    PitchCorrect(Box<crate::pitch_correct::PitchCorrect>),
    PultEq(Box<PultState>),
    /// The analog set's compressor and equaliser circuits (see [`crate::analog`]).
    Analog(Box<crate::analog::AnalogState>),
    /// The Graphic 560's ported ten-band engine (see [`crate::eq::graphic`]).
    Graphic(Box<crate::eq::graphic::GraphicEq>),
    /// Colour Verb's room reverb (see [`crate::verb`]).
    ColourVerb(Box<crate::verb::Verb>),
    /// Silk Verb's simple reverb (the same core, see [`crate::verb`]).
    SilkVerb(Box<crate::verb::SilkVerb>),
    /// The Flanger's modulated delay (see [`crate::flanger`]).
    Flanger(Box<crate::flanger::Flanger>),
}

/// One effect with its state. Make it with [`Fx::new`] off the audio thread.
#[derive(Clone, Debug)]
pub struct Fx {
    kind: FxKind,
    sr: f32,
    /// What is played now, and what the user set (automation moves the first and
    /// [`Fx::restore`] goes back to the second).
    params: [f32; MAX_FX_PARAMS],
    base: [f32; MAX_FX_PARAMS],
    bypass: bool,
    state: State,
    /// The appended Auto Gain parameter's index, for the effects that have one.
    auto_param: Option<usize>,
    /// The auto-gain measurement and make-up (see [`AutoGain`]).
    auto: AutoGain,
    /// The project tempo at the playhead, in quarter notes per minute: the effects whose
    /// parameters can be tempo-synced (Tape Delay, Colour Verb, Flanger) read it.
    bpm: f32,
}

impl Fx {
    pub fn new(kind: FxKind, params: [f32; MAX_FX_PARAMS], bypass: bool, sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() {
            sample_rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        let state = match kind {
            FxKind::ChannelEq | FxKind::MultiEq => State::Eq(Box::new(EqState::new(sr))),
            FxKind::Compressor => State::Comp(CompState {
                reduction: 0.0,
                os: Box::new(Oversampler::new(sr)),
            }),
            FxKind::MultiComp => State::MultiComp(Box::new(MultiCompState::new())),
            FxKind::Reverb => {
                State::Reverb(Box::new(SpaceState::new(sr, &kind.clamp_params(params))))
            }
            FxKind::Delay => {
                State::Delay(Box::new(DelayState::new(sr, &kind.clamp_params(params))))
            }
            FxKind::Chorus => State::Chorus(Box::new(ChorusState::new(
                sr,
                &kind.clamp_params(params),
            ))),
            FxKind::Phaser => State::Phaser(Box::new(PhaserState::new(
                &kind.clamp_params(params),
            ))),
            FxKind::Overdrive => State::Drive(DriveState {
                tone: [0.0; 2],
                dc_in: [0.0; 2],
                dc_out: [0.0; 2],
                os: Box::new(Oversampler::new(sr)),
                dry: [Line::new(256), Line::new(256)],
            }),
            FxKind::Filter => State::Filter([Biquad::unity(); 2]),
            FxKind::DeEsser => State::DeEsser(Box::new(crate::deesser::DeEsser::new(sr))),
            FxKind::Spreader => State::Spreader(Box::new(crate::spreader::Spreader::new(sr))),
            FxKind::PitchCorrection => {
                State::PitchCorrect(Box::new(crate::pitch_correct::PitchCorrect::new(sr)))
            }
            FxKind::Gate => State::Gate(GateState {
                env: 0.0,
                open: false,
                hold_left: 0,
                gain: 0.0,
            }),
            FxKind::Limiter => State::Limiter(Box::new(LimiterState::new(sr))),
            FxKind::Amp => State::Amp(Box::new(AmpState::new())),
            FxKind::Plugin => State::Plugin(Box::new(PluginSlot::empty())),
            FxKind::PultEq => State::PultEq(Box::new(PultState::new())),
            FxKind::Fet76
            | FxKind::Opto2a
            | FxKind::BusVca
            | FxKind::ClassicVca
            | FxKind::ConsoleEq => State::Analog(Box::new(crate::analog::AnalogState::new(
                kind,
                &kind.clamp_params(params),
                sr,
            ))),
            // The Graphic 560's engine lives in `eq::graphic`: his delivered DSP, ported.
            FxKind::GraphicEq => State::Graphic(Box::new(crate::eq::graphic::GraphicEq::new(
                sr,
                &kind.clamp_params(params),
            ))),
            FxKind::ColourVerb => State::ColourVerb(Box::new(crate::verb::Verb::new(sr))),
            FxKind::SilkVerb => State::SilkVerb(Box::new(crate::verb::SilkVerb::new(sr))),
            FxKind::Flanger => State::Flanger(Box::new(crate::flanger::Flanger::new(sr))),
        };
        let mut fx = Self {
            kind,
            sr,
            params: kind.defaults(),
            base: kind.defaults(),
            bypass,
            state,
            auto_param: kind.auto_gain_param(),
            auto: AutoGain::new(sr),
            bpm: DEFAULT_BPM,
        };
        fx.set(params, bypass);
        fx
    }

    pub fn kind(&self) -> FxKind {
        self.kind
    }

    /// New parameter values (put into range here) and bypass. Cheap and allocation free, so
    /// it can run on the audio thread while the effect plays.
    pub fn set(&mut self, params: [f32; MAX_FX_PARAMS], bypass: bool) {
        self.base = self.kind.clamp_params(params);
        self.params = self.base;
        self.bypass = bypass;
        self.apply();
    }

    /// Moves parameter `i` to `value` (put into range) without changing what the user set:
    /// this is what automation does. Out of range indexes do nothing.
    pub fn set_param(&mut self, i: usize, value: f32) {
        if let Some(info) = self.kind.params().get(i) {
            if value.is_finite() {
                self.params[i] = value.clamp(info.min, info.max);
                self.apply();
            }
        }
    }

    /// Goes back to the parameters the user set (automation stopped).
    pub fn restore(&mut self) {
        if self.params != self.base {
            self.params = self.base;
            self.apply();
        }
    }

    /// The project tempo, in quarter notes per minute, at the playhead. The engine sends it
    /// before each block; the effects that follow the tempo use it: the Tape Delay's synced
    /// time, the Chorus's and the Phaser's synced LFO rate, and Space Designer's synced
    /// Predelay.
    pub fn set_tempo(&mut self, bpm: f32) {
        let bpm = if bpm.is_finite() {
            bpm.clamp(crate::tempo_map::MIN_BPM, crate::tempo_map::MAX_BPM)
        } else {
            DEFAULT_BPM
        };
        let changed = (bpm - self.bpm).abs() > 0.001;
        self.bpm = bpm;
        match &mut self.state {
            State::Delay(s) => s.set_tempo(bpm),
            State::Chorus(s) => s.set_tempo(bpm),
            State::Phaser(s) => s.set_tempo(bpm),
            State::Reverb(s) => s.set_tempo(bpm),
            _ => {}
        }
        // The synced Colour Verb / Flanger times follow the tempo; re-map them only when it moved.
        if changed && matches!(self.kind, FxKind::ColourVerb | FxKind::Flanger) {
            self.apply();
        }
    }

    /// Space Designer: puts a new response in place (made with [`Convolver::for_params`] off the
    /// audio thread) and returns the old one, to be freed off that thread. Any other effect
    /// returns `conv` at once.
    pub fn set_convolver(&mut self, conv: Box<Convolver>) -> Box<Convolver> {
        match &mut self.state {
            State::Reverb(s) => std::mem::replace(&mut s.conv, conv),
            _ => conv,
        }
    }

    /// Space Designer: the level of the sound going into the convolver (linear, 0 for any other
    /// effect or while bypassed), for the Input meter.
    pub fn input_level(&self) -> f32 {
        match &self.state {
            State::Reverb(s) if !self.bypass => s.in_peak,
            _ => 0.0,
        }
    }

    /// A hosted-plug-in effect ([`FxKind::Plugin`]): puts the plug-in in place (made off the
    /// audio thread) and gives it the current parameters. Any other effect drops `plugin` at
    /// once, so call this off the audio thread.
    pub fn set_plugin(&mut self, plugin: Box<dyn BlockEffect>) {
        if let State::Plugin(s) = &mut self.state {
            s.set_plugin(plugin);
            self.apply();
        }
    }

    /// The block a hosted effect ([`FxKind::Plugin`]) is fed, and the block of latency it
    /// adds; `None` for any other effect. Allocation free.
    pub fn plugin_block(&self) -> Option<usize> {
        match &self.state {
            State::Plugin(s) => Some(s.block()),
            _ => None,
        }
    }

    /// Changes the block of a hosted effect ([`FxKind::Plugin`]): the live track uses the
    /// device callback size, a background track [`PLUGIN_BLOCK`]. The slot's buffers were sized
    /// for [`PLUGIN_BLOCK`] when the chain was built, so this allocates nothing even on the
    /// audio thread. No-op for any other effect.
    pub fn set_plugin_block(&mut self, block: usize) {
        if let State::Plugin(s) = &mut self.state {
            s.set_block(block);
        }
    }

    /// Whether this is a [`FxKind::Plugin`] effect with its plug-in loaded.
    pub fn has_plugin(&self) -> bool {
        matches!(&self.state, State::Plugin(s) if s.has_plugin())
    }

    /// The parameter values being played.
    pub fn current(&self) -> [f32; MAX_FX_PARAMS] {
        self.params
    }

    /// The Tape Delay's smoothed delay length in samples (tests read it to see a tempo change
    /// re-time without jumping); `None` for any other effect.
    #[cfg(test)]
    pub(crate) fn smoothed_delay_samples(&self) -> Option<f32> {
        match &self.state {
            State::Delay(s) => Some(s.current as f32),
            _ => None,
        }
    }

    /// The delay this effect puts on the sound now, in samples (none while bypassed): the
    /// effect's own look-ahead plus the half-band filters of its oversampling mode.
    pub fn latency_samples(&self) -> usize {
        if self.bypass {
            0
        } else {
            match &self.state {
                State::Plugin(s) => s.block() + s.reported_latency(),
                State::Drive(s) => s.os.latency_samples(),
                State::Comp(c) => c.os.latency_samples(),
                State::Eq(s) => s.latency_samples(),
                State::PultEq(s) => s.latency_samples(),
                State::Graphic(s) => s.latency_samples(),
                State::Analog(s) => s.latency_samples(),
                State::PitchCorrect(_) => {
                    crate::pitch_correct::PitchCorrect::latency_samples(&self.params, self.sr)
                }
                _ => self.kind.latency_samples(self.sr),
            }
        }
    }

    /// Recomputes the filters from `params`, keeping their memory so a moving knob does not
    /// click.
    fn apply(&mut self) {
        let pr = self.params;
        let sr = self.sr;
        match &mut self.state {
            State::Eq(s) => s.set_params(&pr),
            State::Chorus(s) => s.set_params(&pr),
            State::Phaser(s) => s.set_params(&pr),
            State::Reverb(s) => {
                let new = space_eq(&pr, sr);
                for ch in s.eq.iter_mut() {
                    for (old, n) in ch.iter_mut().zip(new) {
                        *old = old.retuned(n);
                    }
                }
            }
            State::MultiComp(s) => {
                let (low, mid, high) = multicomp_filters(&pr, sr);
                for ch in 0..2 {
                    for (old, n) in s.low[ch].iter_mut().zip(low) {
                        *old = Biquad {
                            z1: old.z1,
                            z2: old.z2,
                            ..n
                        };
                    }
                    for (old, n) in s.mid[ch].iter_mut().zip(mid) {
                        *old = Biquad {
                            z1: old.z1,
                            z2: old.z2,
                            ..n
                        };
                    }
                    for (old, n) in s.high[ch].iter_mut().zip(high) {
                        *old = Biquad {
                            z1: old.z1,
                            z2: old.z2,
                            ..n
                        };
                    }
                }
            }
            State::Filter(f) => {
                let shape = match pr[2].round() as i32 {
                    1 => Shape::High,
                    2 => Shape::Band,
                    _ => Shape::Low,
                };
                let n = Biquad::make(shape, pr[0], pr[1], 0.0, sr);
                for old in f.iter_mut() {
                    *old = Biquad {
                        z1: old.z1,
                        z2: old.z2,
                        ..n
                    };
                }
            }
            State::Comp(c) => c.os.set_mode(OsMode::from_value(pr[5])),
            State::Drive(s) => s.os.set_mode(OsMode::from_value(pr[4])),
            // The Tape Delay's length follows Sync and Division (and the tempo, separately), so
            // an automated parameter change only re-aims the glide; the memory is kept.
            State::Delay(s) => s.set_params(&pr),
            State::Plugin(s) => s.apply_settings(&pr),
            State::PultEq(s) => s.retune(&pr, sr),
            State::Analog(s) => s.retune(&pr, sr),
            State::Graphic(s) => s.retune(&pr, sr),
            State::ColourVerb(s) => {
                let params = crate::verb::colour_from_params(&pr, self.bpm);
                s.sync_params(params, sr);
            }
            State::SilkVerb(s) => {
                let params = crate::verb::silk_from_params(&pr);
                s.sync_params(params, sr);
            }
            State::Flanger(s) => s.p = crate::flanger::from_params(&pr, self.bpm),
            State::Amp(s) => {
                let model = &AMP_VOICES[pr[0].round().clamp(0.0, 4.0) as usize];
                // The Gain knob is spread over the four valves, so each one clips in turn.
                let drive = (10f32.powf(pr[1] / 20.0) * model.input).max(1e-6);
                for (stage, trim) in s.stage_gain.iter_mut().zip(model.stages) {
                    *stage = (drive.powf(0.25) * trim).max(1e-3);
                }
                s.bias = model.bias;
                s.bias_dc = model.bias.tanh();
                s.master = 10f32.powf((pr[6] + model.level_db) / 20.0);
                let mic = pr[8];
                // The coupling capacitors sit between valves, so they run at the doubled rate.
                let sr2 = sr * 2.0;
                let input_hp = Biquad::make(Shape::High, model.input_hp, 0.7, 0.0, sr);
                let pre_lp = Biquad::make(Shape::Low, model.pre_lp, 0.7, 0.0, sr);
                let coupling = [Biquad::make(Shape::High, model.coupling_hz, 0.7, 0.0, sr2); 3];
                let presence = ((pr[5] - 5.0) / 5.0 * 6.0 * model.presence_amt).clamp(-12.0, 12.0);
                let tone = [
                    Biquad::make(Shape::LowShelf, model.bass_hz, 0.7, pr[2], sr),
                    Biquad::make(Shape::Peak, model.mid_hz, model.mid_q, pr[3], sr),
                    Biquad::make(Shape::HighShelf, model.treble_hz, 0.7, pr[4], sr),
                    Biquad::make(Shape::HighShelf, model.presence_hz, 0.7, presence, sr),
                ];
                let cab_index = pr[7].round().clamp(0.0, 3.0) as usize;
                let cab = if cab_index == 3 {
                    [Biquad::unity(); 5]
                } else {
                    let c = &AMP_CAB_VOICES[cab_index];
                    // Towards the edge of the cone the microphone hears less of the top.
                    let edge = 0.6 + 0.4 * mic;
                    let off_axis = (mic - 0.5) * 2.0;
                    [
                        Biquad::make(Shape::High, c.hp, 0.7, 0.0, sr),
                        Biquad::make(Shape::Peak, c.peak1[0], c.peak1[2], c.peak1[1], sr),
                        Biquad::make(
                            Shape::Peak,
                            c.peak2[0],
                            c.peak2[2],
                            c.peak2[1] + off_axis,
                            sr,
                        ),
                        Biquad::make(Shape::Low, c.lp1 * edge, 0.75, 0.0, sr),
                        Biquad::make(Shape::Low, c.lp2 * edge, 0.6, 0.0, sr),
                    ]
                };
                let mic_shelf = Biquad::make(Shape::HighShelf, 3_500.0, 0.7, -4.0 + 6.0 * mic, sr);
                for ch in 0..2 {
                    // Keep each filter's memory so a moving knob does not click.
                    s.input_hp[ch] = s.input_hp[ch].retuned(input_hp);
                    s.pre_lp[ch] = s.pre_lp[ch].retuned(pre_lp);
                    for (old, n) in s.coupling[ch].iter_mut().zip(&coupling) {
                        *old = old.retuned(*n);
                    }
                    for (old, n) in s.tone[ch].iter_mut().zip(tone) {
                        *old = old.retuned(n);
                    }
                    for (old, n) in s.cab[ch].iter_mut().zip(cab) {
                        *old = old.retuned(n);
                    }
                    s.mic[ch] = s.mic[ch].retuned(mic_shelf);
                }
            }
            _ => {}
        }
    }

    pub fn bypassed(&self) -> bool {
        self.bypass
    }

    /// Gain reduction in dB (0 or more) of a compressor, gate, limiter or dynamic EQ band,
    /// else 0.
    /// Pitch Correction's live reading, every few hundred samples (`None` for other effects and
    /// between readings).
    pub fn pitch_meter(&mut self) -> Option<crate::pitch_correct::Meter> {
        match &mut self.state {
            State::PitchCorrect(s) if !self.bypass => s.take_meter(),
            _ => None,
        }
    }

    pub fn reduction_db(&self) -> f32 {
        let db = |g: f32| (-20.0 * g.max(1e-6).log10()).max(0.0);
        match &self.state {
            State::Eq(s) if !self.bypass => s.dynamic_reduction_db(),
            State::Comp(c) if !self.bypass => c.reduction,
            // Bands that are muted, or silenced because another band is soloed, are not
            // taking the level down; a soloed band plays at unity. Their reduction is not
            // what the strip's GR meter should show.
            State::MultiComp(c) if !self.bypass => {
                let soloed = |b: usize| self.params[MULTICOMP_SOLO + b] >= 0.5;
                if (0..3).any(soloed) {
                    0.0
                } else {
                    (0..3)
                        .filter(|b| self.params[MULTICOMP_MUTE + b] < 0.5)
                        .map(|b| c.reduction[b])
                        .fold(0.0, f32::max)
                }
            }
            State::Gate(g) if !self.bypass => db(g.gain),
            State::Limiter(l) if !self.bypass => db(l.gain),
            State::Analog(s) if !self.bypass => s.reduction_db(),
            _ => 0.0,
        }
    }

    /// The make-up gain **Auto Gain** is applying now, in dB (0 while it is off, while the
    /// effect is bypassed, or for an effect that has no Auto Gain): the read-out next to the
    /// switch. It is the number the engine adds to the effect's own output.
    pub fn auto_gain_db(&self) -> f32 {
        let on = self
            .auto_param
            .is_some_and(|i| self.params.get(i).is_some_and(|v| *v >= 0.5));
        if on && !self.bypass {
            self.auto.makeup_db
        } else {
            0.0
        }
    }

    /// The Multi-Band Compressor's gain reduction per band (low, mid, high) in dB, for the
    /// display's per-band GR bars; `None` for every other effect. A band that is muted, or
    /// silenced because another band is soloed, takes no gain down and reads 0; a soloed band
    /// plays at unity, so it reads 0 too.
    pub fn multicomp_band_reduction(&self) -> Option<[f32; 3]> {
        match &self.state {
            State::MultiComp(c) if !self.bypass => {
                let muted = |b: usize| self.params[MULTICOMP_MUTE + b] >= 0.5;
                let soloed = |b: usize| self.params[MULTICOMP_SOLO + b] >= 0.5;
                let any_solo = (0..3).any(soloed);
                Some(std::array::from_fn(|b| {
                    if muted(b) || (any_solo && !soloed(b)) || soloed(b) {
                        0.0
                    } else {
                        c.reduction[b]
                    }
                }))
            }
            State::MultiComp(_) => Some([0.0; 3]),
            _ => None,
        }
    }

    /// A watched EQ's per-bin spectral dynamic gain (the moving part of a spectral band's
    /// curve), for the display's shaded spectral area; `None` for every other effect.
    pub fn spectral_gain(&self) -> Option<crate::eq::SpectralTrace<'_>> {
        match &self.state {
            State::Eq(s) => Some(s.spectral_trace()),
            _ => None,
        }
    }

    /// An EQ's per-band dynamic gain change now (dB, negative while a band compresses), for
    /// the display's moving dynamic range; `None` for every other effect.
    pub fn band_dynamics(&self) -> Option<[f32; crate::eq::BANDS]> {
        match &self.state {
            State::Eq(s) if !self.bypass => Some(s.band_dynamics()),
            State::Eq(_) => Some([0.0; crate::eq::BANDS]),
            _ => None,
        }
    }

    /// What this effect's own display needs to animate with the modulation the audio thread is
    /// really running: the Tape Delay's smoothed time, feedback and ping-pong, or the
    /// chorus/phaser LFO phase and voice offsets. `None` data for every other effect
    /// ([`MotionSource::None`]). Call once per sample right after [`Fx::process`]; it never
    /// allocates and only adds a few multiplies (two sines for the chorus).
    pub fn motion(&self) -> FxMotion {
        let pr = self.params;
        let mut m = FxMotion {
            active: !self.bypass,
            ..FxMotion::default()
        };
        match &self.state {
            State::Delay(s) => {
                m.source = MotionSource::Delay;
                // The smoothed read time the engine is playing, per side: the two sides share
                // one time today, but the display is written for the day they do not.
                let ms = (s.current as f32) * 1000.0 / self.sr;
                m.delay_ms = [ms, ms];
                m.feedback = pr[1];
                m.ping_pong = pr[3];
                m.mix = pr[4];
            }
            State::Chorus(s) => {
                m.source = MotionSource::Chorus;
                m.phase = s.phase;
                m.rate_hz = s.rate_hz;
                m.depth = pr[1];
                m.mix = pr[2];
                // One voice per side, each with its own LFO phase (the right is a quarter turn
                // behind the left), exactly as the engine reads its two delay lines.
                m.voices = 2;
                const BASE_MS: f32 = 12.0;
                for (v, offset) in [0.0f32, 0.25].into_iter().enumerate() {
                    m.voice_delay_ms[v] = BASE_MS + pr[1] * ((s.phase + offset) * TAU).sin();
                    m.voice_pan[v] = if v == 0 { -1.0 } else { 1.0 };
                }
            }
            State::Phaser(s) => {
                m.source = MotionSource::Phaser;
                m.phase = s.phase;
                m.rate_hz = s.rate_hz;
                m.depth = pr[1];
                m.mix = pr[3];
                m.stages = 4;
                m.center_hz = s.center_hz;
                m.allpass_a = s.allpass;
                m.feedback = pr[2];
            }
            State::Flanger(s) => {
                m.source = MotionSource::Flanger;
                m.phase = s.gui_phase;
                m.rate_hz = s.p.rate_hz;
                m.depth = s.p.depth;
                m.delay_ms = [s.gui_delay_ms; 2];
                m.feedback = s.p.feedback;
                m.mix = s.p.mix;
            }
            _ => {}
        }
        m
    }

    /// A block of stereo samples through the effect, in one call.
    ///
    /// This is the shape a strip's effects will be processed in (see `Chain::process_block`):
    /// the engine's per-frame loop feeds whole device blocks through each chain, which lets the
    /// strips be run on more than one thread and keeps a hosted plug-in's block call at the
    /// plug-in's own size. Every effect here is sample-recursive, so the default is a loop; the
    /// result is identical to [`Fx::process`] called per sample, which the tests check.
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let frames = l.len().min(r.len());
        for i in 0..frames {
            let (a, b) = self.process(l[i], r[i]);
            l[i] = a;
            r[i] = b;
        }
    }

    /// One stereo sample through the effect.
    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.bypass {
            return (l, r);
        }
        let pr = self.params;
        let sr = self.sr;
        // Q27: the appended input trim, before the unit's own processing; the output trim is
        // applied after it (and after Auto Gain, so the user's trim is not compensated back).
        let (ig, og) = self.kind.io_gains();
        let (l, r) = match ig {
            Some(i) => {
                let g = 10f32.powf(pr[i] / 20.0);
                (l * g, r * g)
            }
            None => (l, r),
        };
        let (mut ol, mut or) = match &mut self.state {
            State::Eq(s) => s.process(l, r),
            State::Comp(c) => {
                // The gain computer runs at the oversampled rate when the mode is on, so the
                // gain changes it makes cannot fold back either.
                let threshold = pr[0];
                let ratio = pr[1];
                let attack = pr[2];
                let release = pr[3];
                let makeup = pr[4];
                let os = &mut *c.os;
                let reduction = &mut c.reduction;
                if os.mode().factor() == 1 {
                    let level = l.abs().max(r.abs()).max(1e-6);
                    let target = compression_reduction(20.0 * level.log10(), threshold, ratio);
                    // Attack when the reduction grows, release when it falls.
                    let ms = if target > *reduction { attack } else { release };
                    let k = 1.0 - (-1.0 / (ms * 0.001 * sr)).exp();
                    *reduction += (target - *reduction) * k;
                    let g = 10f32.powf((makeup - *reduction) / 20.0);
                    (l * g, r * g)
                } else {
                    let sr_hi = sr * os.mode().factor() as f32;
                    os.process(l, r, &mut |l, r| {
                        let level = l.abs().max(r.abs()).max(1e-6);
                        let target = compression_reduction(20.0 * level.log10(), threshold, ratio);
                        let ms = if target > *reduction { attack } else { release };
                        let k = 1.0 - (-1.0 / (ms * 0.001 * sr_hi)).exp();
                        *reduction += (target - *reduction) * k;
                        let g = 10f32.powf((makeup - *reduction) / 20.0);
                        (l * g, r * g)
                    })
                }
            }
            State::MultiComp(s) => {
                let [ll, lr] = &mut s.low;
                let [ml, mr] = &mut s.mid;
                let [hl, hr] = &mut s.high;
                // Filter each channel once into its three bands.
                let bands = [
                    [
                        ll.iter_mut().fold(l, |v, f| f.tick(v)),
                        lr.iter_mut().fold(r, |v, f| f.tick(v)),
                    ],
                    [
                        ml.iter_mut().fold(l, |v, f| f.tick(v)),
                        mr.iter_mut().fold(r, |v, f| f.tick(v)),
                    ],
                    [
                        hl.iter_mut().fold(l, |v, f| f.tick(v)),
                        hr.iter_mut().fold(r, |v, f| f.tick(v)),
                    ],
                ];
                // Per-band mute and solo (Pro-MB's S and M on the band headers): a soloed
                // band plays at unity and the other bands are pulled to -inf; a muted band is
                // silenced, solo or not.
                let muted = [
                    pr[MULTICOMP_MUTE] >= 0.5,
                    pr[MULTICOMP_MUTE + 1] >= 0.5,
                    pr[MULTICOMP_MUTE + 2] >= 0.5,
                ];
                let soloed = [
                    pr[MULTICOMP_SOLO] >= 0.5,
                    pr[MULTICOMP_SOLO + 1] >= 0.5,
                    pr[MULTICOMP_SOLO + 2] >= 0.5,
                ];
                let any_solo = soloed.iter().any(|s| *s);
                let mut out = [0.0f32; 2];
                for (band, [left, right]) in bands.iter().enumerate() {
                    let (threshold, ratio, make_up) = match band {
                        0 => (pr[0], pr[1], pr[2]),
                        1 => (pr[4], pr[5], pr[6]),
                        _ => (pr[8], pr[9], pr[10]),
                    };
                    // Both channels share one reduction, so the stereo image holds.
                    let level = left.abs().max(right.abs()).max(1e-6);
                    let target = compression_reduction(20.0 * level.log10(), threshold, ratio);
                    let ms = if target > s.reduction[band] {
                        pr[11]
                    } else {
                        pr[12]
                    };
                    let k = 1.0 - (-1.0 / (ms * 0.001 * sr)).exp();
                    s.reduction[band] += (target - s.reduction[band]) * k;
                    // Unity for a soloed band (its own compression is heard through, not
                    // applied); the mute wins over the solo.
                    let g = if muted[band] {
                        0.0
                    } else if any_solo {
                        if soloed[band] {
                            1.0
                        } else {
                            0.0
                        }
                    } else {
                        10f32.powf((make_up - s.reduction[band]) / 20.0)
                    };
                    out[0] += left * g;
                    out[1] += right * g;
                }
                (out[0], out[1])
            }
            State::Reverb(s) => {
                use crate::convolver::sd;
                // Smooth the three gains (about 5 ms).
                let target = space_gains(&pr);
                let k = 1.0 - (-1.0 / (0.005 * sr)).exp();
                for (g, t) in s.gains.iter_mut().zip(target) {
                    *g += (t - *g) * k;
                }
                let (in_g, wet_g, dry_g) = (s.gains[2], s.gains[1], s.gains[0]);
                // A damaged input must not get into the convolver, where it would stay.
                let (l, r) = (finite_or_zero(l), finite_or_zero(r));
                s.in_peak = (s.in_peak * 0.99997)
                    .max((l * in_g).abs())
                    .max((r * in_g).abs());
                s.pre[0].push(l * in_g);
                s.pre[1].push(r * in_g);
                // The Predelay is the free knob, or the note division at the project tempo.
                let predelay_ms = if pr[sd::PREDELAY_SYNC] >= 0.5 {
                    delay_division_ms(pr[sd::PREDELAY_DIVISION], s.bpm)
                } else {
                    pr[sd::PREDELAY]
                };
                let d = (predelay_ms * 0.001 * sr).max(1.0);
                let (wl, wr) = s.conv.tick(s.pre[0].read(d), s.pre[1].read(d));
                let (mut wl, mut wr) = (wl, wr);
                if pr[sd::OUTPUT_EQ] >= 0.5 {
                    for b in s.eq[0].iter_mut() {
                        wl = b.tick(wl);
                    }
                    for b in s.eq[1].iter_mut() {
                        wr = b.tick(wr);
                    }
                }
                s.dry[0].push(l);
                s.dry[1].push(r);
                let lat = crate::convolver::BLOCK as f32;
                (
                    s.dry[0].read(lat) * dry_g + wl * wet_g,
                    s.dry[1].read(lat) * dry_g + wr * wet_g,
                )
            }
            State::Delay(s) => {
                // The time comes from the tempo-sync division, or from the free Time knob when
                // sync is off. A new time is glided to (one-pole) so a tempo change or a
                // division change re-times the repeats instead of clicking. The target and the
                // glide coefficient are precomputed, so the per-sample path is two adds and a
                // multiply (plus the usual read/interpolation).
                let limit = (s.lines[0].mask - 1) as f32;
                let target = s.target.min(f64::from(limit));
                if s.started {
                    s.current += (target - s.current) * s.retime;
                } else {
                    // Nothing has been played yet, so there is no sound that could click: take
                    // the time exactly, which keeps a project's first repeats on the grid.
                    s.current = target;
                    s.started = true;
                }
                let d = (s.current as f32).clamp(1.0, limit);
                let tone = 1.0 - (-TAU * pr[2] / sr).exp();
                let (dl, dr) = (s.lines[0].read(d), s.lines[1].read(d));
                // Ping-pong sends each repeat to the other side.
                let (fl, fr) = (
                    dl * (1.0 - pr[3]) + dr * pr[3],
                    dr * (1.0 - pr[3]) + dl * pr[3],
                );
                s.tone[0] += (fl - s.tone[0]) * tone;
                s.tone[1] += (fr - s.tone[1]) * tone;
                s.lines[0].push(l + s.tone[0] * pr[1]);
                s.lines[1].push(r + s.tone[1] * pr[1]);
                (l + dl * pr[4], r + dr * pr[4])
            }
            State::Chorus(s) => {
                s.phase += s.rate_hz / sr;
                if s.phase >= 1.0 {
                    s.phase -= 1.0;
                }
                let base = 0.012 * sr;
                let depth = pr[1] * 0.001 * sr;
                let mod_l = (s.phase * TAU).sin();
                let mod_r = ((s.phase + 0.25) * TAU).sin();
                s.lines[0].push(l);
                s.lines[1].push(r);
                let wl = s.lines[0].read(base + depth * mod_l);
                let wr = s.lines[1].read(base + depth * mod_r);
                (
                    l * (1.0 - pr[2] * 0.5) + wl * pr[2],
                    r * (1.0 - pr[2] * 0.5) + wr * pr[2],
                )
            }
            State::Phaser(s) => {
                s.phase += s.rate_hz / sr;
                if s.phase >= 1.0 {
                    s.phase -= 1.0;
                }
                // The notch sweeps between 300 Hz and 3 kHz, in equal musical steps.
                let sweep = 0.5 + 0.5 * (s.phase * TAU).sin();
                let hz = 300.0 * 10f32.powf(sweep * pr[1]);
                let t = (PI * hz / sr).tan();
                let a = (t - 1.0) / (t + 1.0);
                // The display draws this sample's real response from these two numbers.
                s.allpass = a;
                s.center_hz = hz;
                let input = [l, r];
                let mut out = [0f32; 2];
                for ch in 0..2 {
                    let mut x = input[ch] + s.last[ch] * pr[2];
                    for st in 0..4 {
                        let y = a * x + s.x1[ch][st] - a * s.y1[ch][st];
                        s.x1[ch][st] = x;
                        s.y1[ch][st] = y;
                        x = y;
                    }
                    s.last[ch] = x;
                    out[ch] = input[ch] * (1.0 - pr[3] * 0.5) + x * pr[3] * 0.5;
                }
                (out[0], out[1])
            }
            State::Drive(s) => {
                let drive = 10f32.powf(pr[0] / 20.0);
                let level = 10f32.powf(pr[2] / 20.0);
                let tone = 1.0 - (-TAU * pr[1] / sr).exp();
                let mix = pr[3];
                let factor = s.os.mode().factor();
                // The DC blocker keeps its time constant at the oversampled rate.
                let dc_r = 0.995f32.powf(1.0 / factor as f32);
                let dc_in = &mut s.dc_in;
                let dc_out = &mut s.dc_out;
                let os = &mut *s.os;
                // The saturation runs at the oversampled rate; the tone filter and the mix are
                // linear, so they stay at the base rate.
                let (cl, cr) = os.process(l, r, &mut |l, r| {
                    let mut shaped = [0f32; 2];
                    for (ch, x) in [l, r].into_iter().enumerate() {
                        let clip = (x * drive).tanh();
                        // Remove the DC the shaping can add.
                        let dc = clip - dc_in[ch] + dc_r * dc_out[ch];
                        dc_in[ch] = clip;
                        dc_out[ch] = dc;
                        shaped[ch] = dc;
                    }
                    (shaped[0], shaped[1])
                });
                s.tone[0] += (cl - s.tone[0]) * tone;
                s.tone[1] += (cr - s.tone[1]) * tone;
                // The dry half waits for the oversampled half, so a mix does not comb.
                let (dry_l, dry_r) = if factor > 1 {
                    s.dry[0].push(l);
                    s.dry[1].push(r);
                    let d = s.os.latency_samples() as f32;
                    (s.dry[0].read(d), s.dry[1].read(d))
                } else {
                    (l, r)
                };
                (
                    dry_l * (1.0 - mix) + s.tone[0] * level * mix,
                    dry_r * (1.0 - mix) + s.tone[1] * level * mix,
                )
            }
            State::Filter(f) => (f[0].tick(l), f[1].tick(r)),
            State::Plugin(s) => s.tick(l, r),
            State::PultEq(s) => s.process(&pr, l, r),
            State::Analog(s) => s.process(&pr, l, r),
            State::Graphic(s) => s.process(&pr, l, r),
            State::Amp(s) => {
                let input = [l, r];
                let mut out = [0f32; 2];
                for ch in 0..2 {
                    let filtered = s.input_hp[ch].tick(input[ch]);
                    let x = s.pre_lp[ch].tick(filtered);
                    // Twice the rate around the valves, so their harmonics fold back far
                    // above what is heard. The half-band filter restores the level.
                    let u0 = s.up[ch].tick(x) * 2.0;
                    let u1 = s.up[ch].tick(0.0) * 2.0;
                    let y0 = s.distort(ch, u0);
                    let y1 = s.distort(ch, u1);
                    let _ = s.down[ch].tick(y0);
                    let mut y = s.down[ch].tick(y1);
                    for f in s.tone[ch].iter_mut() {
                        y = f.tick(y);
                    }
                    for f in s.cab[ch].iter_mut() {
                        y = f.tick(y);
                    }
                    y = s.mic[ch].tick(y);
                    // The output coupling capacitor: no DC leaves the amplifier.
                    let dc = y - s.dc_in[ch] + 0.995 * s.dc_out[ch];
                    s.dc_in[ch] = y;
                    s.dc_out[ch] = dc;
                    out[ch] = dc * s.master;
                }
                (out[0], out[1])
            }
            State::DeEsser(s) => s.process(&pr, l, r),
            State::Spreader(s) => s.process(&pr, l, r),
            State::PitchCorrect(s) => s.process(&pr, l, r),
            State::Gate(s) => {
                // About 5 ms of memory in the level, so one low sample of a wave does not
                // close the gate.
                s.env = l.abs().max(r.abs()).max(s.env * (1.0 - 200.0 / sr));
                let open_at = 10f32.powf(pr[0] / 20.0);
                if s.env > open_at {
                    s.open = true;
                    s.hold_left = (pr[3] * 0.001 * sr) as u32;
                } else if s.open && s.env < open_at * 0.708 {
                    if s.hold_left > 0 {
                        s.hold_left -= 1;
                    } else {
                        s.open = false;
                    }
                }
                let target = if s.open {
                    1.0
                } else {
                    10f32.powf(pr[1] / 20.0)
                };
                let ms = if target > s.gain { pr[2] } else { pr[4] };
                s.gain += (target - s.gain) * (1.0 - (-1.0 / (ms * 0.001 * sr)).exp());
                (l * s.gain, r * s.gain)
            }
            State::Limiter(s) => {
                let gain_in = 10f32.powf(pr[0] / 20.0);
                let ceiling = 10f32.powf(pr[1] / 20.0);
                let n = s.needs.len();
                let (xl, xr) = (l * gain_in, r * gain_in);
                let peak = xl.abs().max(xr.abs());
                let need = if peak > ceiling { ceiling / peak } else { 1.0 };
                let pos = s.pos;
                s.needs[pos] = need;
                // The gain the loudest of the last n samples asks for, averaged over n
                // samples: it is reached before that loudest sample comes out.
                let lowest = s.needs.iter().fold(1.0f32, |m, v| m.min(*v));
                s.avg_sum += lowest - s.avg[pos];
                s.avg[pos] = lowest;
                let smooth = (s.avg_sum / n as f32).clamp(0.0, 1.0);
                let release = 1.0 - (-1.0 / (pr[2] * 0.001 * sr)).exp();
                if smooth < s.gain {
                    s.gain = smooth;
                } else {
                    s.gain += (smooth - s.gain) * release;
                }
                s.delay[0][pos] = xl;
                s.delay[1][pos] = xr;
                s.pos = (pos + 1) % n;
                // The sound that went in n - 1 samples ago.
                let (dl, dr) = (s.delay[0][s.pos], s.delay[1][s.pos]);
                (
                    (dl * s.gain).clamp(-ceiling, ceiling),
                    (dr * s.gain).clamp(-ceiling, ceiling),
                )
            }
            State::ColourVerb(s) => s.process(l, r),
            State::SilkVerb(s) => s.process(l, r),
            State::Flanger(s) => s.process(l, r),
        };
        // Auto Gain: the level the processing just took away (or added) is measured and put
        // back, so bypassing the effect does not change the perceived loudness. It is off in
        // every project saved before the parameter existed, and then this costs one compare.
        if let Some(i) = self.auto_param {
            if pr[i] >= 0.5 {
                // A gate closing is the effect doing its job, not a level the loudness should
                // make up for: while it is shut the measurement is frozen, the same way it is
                // frozen below the input floor. Otherwise a held quiet passage would wind the
                // make-up up and boost the next open one when the gate lets go.
                let measuring = !matches!(&self.state, State::Gate(g) if g.gain <= 0.5);
                if measuring {
                    self.auto.tick((l, r), (ol, or), sr);
                }
                let g = 10f32.powf(self.auto.makeup_db / 20.0);
                ol *= g;
                or *= g;
            }
        }
        // Q27: the appended output trim, the last thing the unit does.
        if let Some(o) = og {
            let g = 10f32.powf(pr[o] / 20.0);
            ol *= g;
            or *= g;
        }
        // A bad sample (NaN, infinity) never travels on: it becomes silence and the
        // effect's memory is dropped by the caller's next reset.
        if ol.is_finite() && or.is_finite() {
            (ol, or)
        } else {
            self.reset();
            (0.0, 0.0)
        }
    }

    /// Clears the effect's memory (tails, filter state).
    pub fn reset(&mut self) {
        let sr = self.sr;
        match &mut self.state {
            State::Eq(s) => s.reset(),
            State::DeEsser(s) => **s = crate::deesser::DeEsser::new(sr),
            State::Spreader(s) => **s = crate::spreader::Spreader::new(sr),
            State::PitchCorrect(s) => s.reset(),
            State::Filter(f) => f.iter_mut().for_each(|b| *b = b.cleared()),
            State::Gate(g) => {
                g.env = 0.0;
                g.open = false;
                g.hold_left = 0;
                g.gain = 0.0;
            }
            State::Limiter(l) => **l = LimiterState::new(sr),
            State::Comp(c) => {
                c.reduction = 0.0;
                c.os.reset();
            }
            State::MultiComp(c) => {
                c.reduction = [0.0; 3];
                for b in c
                    .low
                    .iter_mut()
                    .flatten()
                    .chain(c.mid.iter_mut().flatten())
                    .chain(c.high.iter_mut().flatten())
                {
                    *b = b.cleared();
                }
            }
            State::Reverb(s) => {
                s.conv.clear();
                for b in s.eq.iter_mut().flatten() {
                    *b = b.cleared();
                }
                for l in s.pre.iter_mut().chain(s.dry.iter_mut()) {
                    l.buf.fill(0.0);
                }
            }
            State::Delay(s) => {
                s.lines.iter_mut().for_each(|l| l.buf.fill(0.0));
                s.tone = [0.0; 2];
            }
            State::Chorus(s) => s.lines.iter_mut().for_each(|l| l.buf.fill(0.0)),
            State::Phaser(s) => {
                s.x1 = [[0.0; 4]; 2];
                s.y1 = [[0.0; 4]; 2];
                s.last = [0.0; 2];
            }
            State::Drive(s) => {
                s.tone = [0.0; 2];
                s.dc_in = [0.0; 2];
                s.dc_out = [0.0; 2];
                s.os.reset();
                s.dry.iter_mut().for_each(|l| l.buf.fill(0.0));
            }
            State::ColourVerb(s) => s.reset(),
            State::SilkVerb(s) => s.reset(),
            State::Flanger(s) => s.reset(),
            State::Plugin(s) => s.reset(),
            State::PultEq(s) => s.reset(),
            State::Analog(s) => s.reset(),
            State::Graphic(s) => s.reset(),
            State::Amp(s) => {
                s.input_hp.iter_mut().for_each(|b| *b = b.cleared());
                s.pre_lp.iter_mut().for_each(|b| *b = b.cleared());
                s.coupling
                    .iter_mut()
                    .flatten()
                    .for_each(|b| *b = b.cleared());
                s.tone.iter_mut().flatten().for_each(|b| *b = b.cleared());
                s.cab.iter_mut().flatten().for_each(|b| *b = b.cleared());
                s.mic.iter_mut().for_each(|b| *b = b.cleared());
                s.up.iter_mut().for_each(Halfband::clear);
                s.down.iter_mut().for_each(Halfband::clear);
                s.dc_in = [0.0; 2];
                s.dc_out = [0.0; 2];
            }
        }
        self.auto.reset();
    }
}

/// The effects of one channel strip, in order.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    pub fx: Vec<Fx>,
}

impl Chain {
    /// A chain of at most [`MAX_INSERTS`] effects.
    pub fn new(mut fx: Vec<Fx>) -> Self {
        fx.truncate(MAX_INSERTS);
        Self { fx }
    }

    #[inline]
    pub fn process(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        for f in self.fx.iter_mut() {
            (l, r) = f.process(l, r);
        }
        (l, r)
    }

    /// A whole block through the chain, one effect after another: effect 0 over the block,
    /// then effect 1 over its output, and so on. Sample-for-sample that is exactly
    /// [`Chain::process`] called on each frame; the test `a_block_through_a_chain_is_the_same_as_each_sample`
    /// pins it.
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        for f in self.fx.iter_mut() {
            f.process_block(l, r);
        }
    }

    /// The largest gain reduction of the compressors in the chain, in dB.
    pub fn reduction_db(&self) -> f32 {
        self.fx.iter().map(Fx::reduction_db).fold(0.0, f32::max)
    }

    /// The loudest Space Designer input level in the chain (linear).
    pub fn input_level(&self) -> f32 {
        self.fx.iter().map(Fx::input_level).fold(0.0, f32::max)
    }

    /// The delay of the whole chain, in samples.
    pub fn latency_samples(&self) -> usize {
        self.fx.iter().map(Fx::latency_samples).sum()
    }

    /// Automation: moves parameter `param` of effect `slot` (no effect there: nothing).
    pub fn set_param(&mut self, slot: usize, param: usize, value: f32) {
        if let Some(fx) = self.fx.get_mut(slot) {
            fx.set_param(param, value);
        }
    }

    /// Automation: moves parameter `param` of effect `slot` to position `norm` (0..=1) along
    /// the parameter's range.
    pub fn set_param_norm(&mut self, slot: usize, param: usize, norm: f32) {
        if let Some(fx) = self.fx.get_mut(slot) {
            if let State::Plugin(s) = &mut fx.state {
                // A hosted plug-in takes any of its own parameters, not only the generic ones.
                s.set_param(param, norm);
            } else if let Some(info) = fx.kind().params().get(param) {
                fx.set_param(param, info.from_norm(norm));
            }
        }
    }

    /// Puts every effect back to the parameters the user set.
    pub fn restore(&mut self) {
        self.fx.iter_mut().for_each(Fx::restore);
    }

    /// The project tempo at the playhead, for the effects that follow it (the Tape Delay's
    /// sync). The engine sends it before each block; nothing here allocates.
    pub fn set_tempo(&mut self, bpm: f32) {
        for fx in &mut self.fx {
            fx.set_tempo(bpm);
        }
    }

    /// The block every hosted effect in the chain is fed: the device callback size on the live
    /// track, [`PLUGIN_BLOCK`] on a background track (see [`Fx::set_plugin_block`]). Allocation
    /// free, so the engine can call it on the audio thread when the live track changes.
    pub fn set_plugin_block(&mut self, block: usize) {
        for fx in &mut self.fx {
            fx.set_plugin_block(block);
        }
    }
}

/// The compensation delays of one strip (see `EngineCore`): `before` delays the sound
/// ahead of the strip's sends and fader, `after` the sound that goes to the mix. Both are
/// made off the audio thread, with their exact lengths.
#[derive(Clone, Debug, Default)]
pub struct Pdc {
    before: [Line; 2],
    after: [Line; 2],
    before_len: usize,
    after_len: usize,
}

impl Default for Line {
    fn default() -> Self {
        Line::new(1)
    }
}

impl Pdc {
    /// Delays of `before` and `after` samples (at most 192 000 each, 4 s at 48 kHz).
    pub fn new(before: usize, after: usize) -> Self {
        let (before, after) = (before.min(192_000), after.min(192_000));
        Self {
            before: [Line::new(before), Line::new(before)],
            after: [Line::new(after), Line::new(after)],
            before_len: before,
            after_len: after,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.before_len == 0 && self.after_len == 0
    }

    pub fn lengths(&self) -> (usize, usize) {
        (self.before_len, self.after_len)
    }

    #[inline]
    pub fn delay_before(&mut self, l: f32, r: f32) -> (f32, f32) {
        Self::through(&mut self.before, self.before_len, l, r)
    }

    #[inline]
    pub fn delay_after(&mut self, l: f32, r: f32) -> (f32, f32) {
        Self::through(&mut self.after, self.after_len, l, r)
    }

    #[inline]
    fn through(lines: &mut [Line; 2], len: usize, l: f32, r: f32) -> (f32, f32) {
        if len == 0 {
            return (l, r);
        }
        lines[0].push(l);
        lines[1].push(r);
        (lines[0].read(len as f32), lines[1].read(len as f32))
    }
}

#[cfg(test)]
mod tests {
    /// The block API is the engine's future strip shape: a chain over a whole device block must
    /// give exactly what the same chain gives sample by sample, or nothing that follows (mixing,
    /// meters, capture) can be trusted to stay the same.
    #[test]
    fn a_block_through_a_chain_is_the_same_as_each_sample() {
        let kinds = [
            FxKind::ChannelEq,
            FxKind::Compressor,
            FxKind::Delay,
            FxKind::Gate,
            FxKind::PultEq,
            FxKind::Fet76,
            FxKind::ColourVerb,
        ];
        let block = 512;
        let mut chains: Vec<Chain> = kinds
            .iter()
            .map(|kind| Chain::new(vec![Fx::new(*kind, kind.defaults(), false, 48_000.0)]))
            .collect();
        let mut l = vec![0f32; block];
        let mut r = vec![0f32; block];
        for i in 0..block {
            let t = i as f32 / 48_000.0;
            l[i] = 0.3 * (std::f32::consts::TAU * 220.0 * t).sin();
            r[i] = 0.25 * (std::f32::consts::TAU * 331.0 * t).sin();
        }
        for chain in chains.iter_mut() {
            // One chain, sample by sample; the other over the block.
            let mut one = Chain::new(chain.fx.iter().map(|fx| fx.clone()).collect());
            let (mut bl, mut br) = (l.clone(), r.clone());
            chain.process_block(&mut bl, &mut br);
            let mut sl = Vec::with_capacity(block);
            let mut sr = Vec::with_capacity(block);
            for i in 0..block {
                let (a, b) = one.process(l[i], r[i]);
                sl.push(a);
                sr.push(b);
            }
            assert_eq!(bl, sl, "left channel differs for {:?}", chain.fx[0].kind());
            assert_eq!(br, sr, "right channel differs for {:?}", chain.fx[0].kind());
        }
    }

    use super::*;

    const SR: f32 = 48_000.0;

    fn sine(hz: f32, secs: f32, amp: f32) -> Vec<f32> {
        (0..(secs * SR) as usize)
            .map(|i| (i as f32 * TAU * hz / SR).sin() * amp)
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    fn run(fx: &mut Fx, input: &[f32]) -> Vec<f32> {
        input.iter().map(|x| fx.process(*x, *x).0).collect()
    }

    fn with(kind: FxKind, set: &[(usize, f32)]) -> Fx {
        let mut p = kind.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        Fx::new(kind, p, false, SR)
    }

    #[test]
    fn every_kind_has_names_and_consistent_defaults() {
        for k in FxKind::ALL {
            assert_eq!(FxKind::from_name(k.name()), Some(k), "{k:?}");
            let d = k.defaults();
            assert_eq!(k.clamp_params(d), d, "{k:?}");
            for info in k.params() {
                assert!(info.min < info.max && (info.min..=info.max).contains(&info.default));
                assert!(!info.log || info.min > 0.0);
            }
            assert!(k.params().len() <= MAX_FX_PARAMS);
        }
        assert_eq!(FxKind::from_name("Space Designer"), Some(FxKind::Reverb));
        assert_eq!(FxKind::from_name("MultiMeter"), None);
    }

    #[test]
    fn wild_parameters_are_put_into_range() {
        for k in FxKind::ALL {
            let bad = [f32::NAN, f32::INFINITY, -1e30, 1e30, f32::NEG_INFINITY, 7.0];
            let wild: [f32; MAX_FX_PARAMS] = std::array::from_fn(|i| bad[i % bad.len()]);
            let fixed = k.clamp_params(wild);
            for (v, info) in fixed.iter().zip(k.params()) {
                assert!((info.min..=info.max).contains(v), "{k:?} {v}");
            }
            let mut fx = Fx::new(k, wild, false, SR);
            let out = run(&mut fx, &sine(440.0, 0.3, 0.8));
            // The EQ's twelve bands can each sit at ±30 dB now, so its wildest curve is much
            // louder than before; what matters is that nothing goes NaN or infinite.
            assert!(out.iter().all(|x| x.is_finite() && x.abs() < 1e6), "{k:?}");
        }
    }

    #[test]
    fn a_bypassed_effect_passes_the_sound_through() {
        for k in FxKind::ALL {
            let mut fx = Fx::new(k, k.defaults(), true, SR);
            assert_eq!(fx.process(0.25, -0.5), (0.25, -0.5), "{k:?}");
        }
    }

    #[test]
    fn the_multiband_compressor_leaves_the_sound_alone_when_no_band_compresses() {
        // A 0 dB threshold with a ratio of 1 reduces nothing, so the three bands must add back
        // to the input (the crossovers are Linkwitz-Riley, which sums flat).
        let mut fx = with(
            FxKind::MultiComp,
            &[(0, 0.0), (1, 1.0), (4, 0.0), (5, 1.0), (8, 0.0), (9, 1.0)],
        );
        let input = sine(440.0, 0.5, 0.5);
        let out = run(&mut fx, &input);
        let settled = 4_800..;
        let ratio = rms(&out[settled.clone()]) / rms(&input[settled]);
        assert!((ratio - 1.0).abs() < 0.02, "{ratio}");
        assert!(out.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn the_multiband_compressor_turns_down_only_the_band_over_its_threshold() {
        // Only the low band compresses, hard.
        let only_low = &[
            (0, -60.0),
            (1, 20.0),
            (4, 0.0),
            (5, 1.0),
            (8, 0.0),
            (9, 1.0),
        ];
        let level = |hz: f32| {
            let mut fx = with(FxKind::MultiComp, only_low);
            let input = sine(hz, 0.6, 0.5);
            let out = run(&mut fx, &input);
            rms(&out[9_600..]) / rms(&input[9_600..])
        };
        assert!(level(60.0) < 0.3, "{}", level(60.0));
        assert!((level(8_000.0) - 1.0).abs() < 0.05, "{}", level(8_000.0));
    }

    /// The level of a sine at `hz` through the Multi-Band Compressor with the flat settings
    /// plus `extra`, relative to the input (1.0 = untouched).
    fn multicomp_level(hz: f32, extra: &[(usize, f32)]) -> f32 {
        // The bands are flat (threshold 0 dB, ratio 1), so only the switches change the sum.
        let mut set = vec![(0, 0.0), (1, 1.0), (4, 0.0), (5, 1.0), (8, 0.0), (9, 1.0)];
        set.extend_from_slice(extra);
        let mut fx = with(FxKind::MultiComp, &set);
        let input = sine(hz, 0.5, 0.6);
        let out = run(&mut fx, &input);
        rms(&out[9_600..]) / rms(&input[9_600..])
    }

    #[test]
    fn muting_a_multiband_band_silences_only_that_band() {
        let mute_low = [(MULTICOMP_MUTE, 1.0)];
        // The low band is muted: 60 Hz goes, the mid and high bands still sum to the input.
        let low = multicomp_level(60.0, &mute_low);
        assert!(
            low < 0.02,
            "the muted low band must be gone from the summed output, got {low}"
        );
        for hz in [1_000.0, 8_000.0] {
            let level = multicomp_level(hz, &mute_low);
            assert!(
                (level - 1.0).abs() < 0.02,
                "the other bands must pass at {hz} Hz, got {level}"
            );
        }
        // Muting the mid band leaves 60 Hz and 8 kHz alone.
        let mute_mid = [(MULTICOMP_MUTE + 1, 1.0)];
        let mid_gone = multicomp_level(1_000.0, &mute_mid);
        assert!(mid_gone < 0.02, "the muted mid band: {mid_gone}");
        assert!((multicomp_level(60.0, &mute_mid) - 1.0).abs() < 0.02);
        assert!((multicomp_level(8_000.0, &mute_mid) - 1.0).abs() < 0.02);
    }

    #[test]
    fn soloing_a_multiband_band_plays_it_alone_and_at_unity() {
        // The low band would compress 60 Hz hard; soloed, it must play at unity and the other
        // bands must be silenced.
        let compressing_low = [(0, -60.0), (1, 20.0)];
        let level = |hz: f32, extra: &[(usize, f32)]| {
            let mut set = vec![(4, 0.0), (5, 1.0), (8, 0.0), (9, 1.0)];
            set.extend_from_slice(&compressing_low);
            set.extend_from_slice(extra);
            let mut fx = with(FxKind::MultiComp, &set);
            let input = sine(hz, 0.5, 0.6);
            let out = run(&mut fx, &input);
            rms(&out[9_600..]) / rms(&input[9_600..])
        };
        let solo_low = [(MULTICOMP_SOLO, 1.0)];
        // The compressed low band is turned down a long way...
        let compressed = level(60.0, &[]);
        assert!(
            compressed < 0.1,
            "the low band should compress: {compressed}"
        );
        // ...but a soloed band plays at unity, whatever its own compressor is doing.
        let soloed = level(60.0, &solo_low);
        assert!(
            (soloed - 1.0).abs() < 0.05,
            "a soloed band must play at unity, got {soloed}"
        );
        // The other bands are pulled to -inf: their tones only leak through the crossover.
        for hz in [1_000.0, 8_000.0] {
            let other = level(hz, &solo_low);
            assert!(other < 0.02, "the {hz} Hz band should be silent: {other}");
        }
        // A mute wins over a solo: a muted, soloed band is silent.
        let both = [(MULTICOMP_SOLO, 1.0), (MULTICOMP_MUTE, 1.0)];
        assert!(level(60.0, &both) < 0.02);
    }

    #[test]
    fn a_silenced_multiband_band_reports_no_gain_reduction() {
        let mut p = FxKind::MultiComp.defaults();
        // The low band compresses hard.
        p[0] = -60.0;
        p[1] = 20.0;
        let mut fx = Fx::new(FxKind::MultiComp, p, false, SR);
        let input = sine(60.0, 0.5, 0.5);
        let _ = run(&mut fx, &input);
        let reduction = fx
            .multicomp_band_reduction()
            .expect("a multiband compressor");
        assert!(
            reduction[0] > 10.0,
            "the low band compresses: {reduction:?}"
        );
        // Muted (or soloed at unity), it is not turning the summed output down: the GR meter
        // must not claim it is.
        for param in [MULTICOMP_MUTE, MULTICOMP_SOLO] {
            let mut p = FxKind::MultiComp.defaults();
            p[0] = -60.0;
            p[1] = 20.0;
            p[param] = 1.0;
            let mut fx = Fx::new(FxKind::MultiComp, p, false, SR);
            let mut input = sine(60.0, 0.5, 0.5);
            for x in input.iter_mut() {
                fx.process(*x, *x);
            }
            let reduction = fx
                .multicomp_band_reduction()
                .expect("a multiband compressor");
            assert!(
                reduction[0] == 0.0,
                "a silenced band reads 0: {reduction:?}"
            );
            assert_eq!(fx.reduction_db(), 0.0);
        }
    }

    /// The flat index of a band setting in the twelve-band EQ.
    fn eq_index(band: usize, field: usize) -> usize {
        crate::eq::index(band, field)
    }

    #[test]
    fn the_eq_boosts_and_cuts_where_asked() {
        let gain = eq_index(1, crate::eq::field::GAIN);
        let freq = eq_index(1, crate::eq::field::FREQ);
        let q = eq_index(1, crate::eq::field::Q);
        let mut up = with(FxKind::ChannelEq, &[(gain, 12.0), (freq, 1000.0), (q, 1.0)]);
        let tone = sine(1000.0, 0.5, 0.1);
        let boosted = rms(&run(&mut up, &tone)[12_000..]) / rms(&tone[12_000..]);
        assert!((boosted - 4.0).abs() < 0.3, "{boosted}");
        let mut far = with(FxKind::ChannelEq, &[(gain, 12.0), (freq, 1000.0), (q, 4.0)]);
        let low = sine(100.0, 0.5, 0.1);
        let ratio = rms(&run(&mut far, &low)[12_000..]) / rms(&low[12_000..]);
        assert!((ratio - 1.0).abs() < 0.1, "{ratio}");
        // The drawn curve agrees with the sound.
        let curve = eq_response_db(
            with(FxKind::ChannelEq, &[(gain, 12.0), (freq, 1000.0)]).params,
            &[1000.0, 50.0],
            SR,
        );
        assert!(
            (curve[0] - 12.0).abs() < 0.5 && curve[1].abs() < 1.5,
            "{curve:?}"
        );
        // A flat EQ changes nothing.
        let mut flat = with(FxKind::ChannelEq, &[]);
        let same = run(&mut flat, &tone);
        assert!(same.iter().zip(&tone).all(|(a, b)| (a - b).abs() < 1e-5));
    }

    #[test]
    fn the_compressor_reduces_loud_sound_and_leaves_quiet_alone() {
        let set = [(0, -20.0), (1, 4.0), (2, 1.0), (3, 50.0)];
        let mut c = with(FxKind::Compressor, &set);
        let loud = sine(440.0, 1.0, 0.8); // -2 dB
        let out = run(&mut c, &loud);
        let reduction = 20.0 * (rms(&loud[30_000..]) / rms(&out[30_000..])).log10();
        // 18 dB over a 4:1 ratio leaves 4.5 dB, so about 13.5 dB are taken away.
        assert!((reduction - 13.5).abs() < 1.5, "{reduction}");
        assert!(c.reduction_db() > 10.0);
        let mut quiet = with(FxKind::Compressor, &set);
        let soft = sine(440.0, 0.5, 0.01);
        let out = run(&mut quiet, &soft);
        assert!((rms(&out) / rms(&soft) - 1.0).abs() < 0.02);
        let mut makeup = with(FxKind::Compressor, &[(0, 0.0), (4, 6.0)]);
        let out = run(&mut makeup, &soft);
        assert!((rms(&out) / rms(&soft) - 2.0).abs() < 0.1);
    }

    #[test]
    fn the_delay_repeats_and_the_reverb_rings_out() {
        let mut d = with(FxKind::Delay, &[(0, 100.0), (1, 0.5), (4, 1.0)]);
        let mut hits = Vec::new();
        for i in 0..(0.5 * SR) as usize {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let (l, _) = d.process(x, x);
            if l.abs() > 0.05 && i > 10 {
                hits.push(i);
            }
        }
        // Repeats 100 ms apart (4800 samples), each about half as loud as the one before.
        assert!(
            hits.iter().any(|i| (*i as i32 - 4800).abs() < 5),
            "{hits:?}"
        );
        assert!(
            hits.iter().any(|i| (*i as i32 - 9600).abs() < 5),
            "{hits:?}"
        );
    }

    /// The delay parameters of a clean synced echo: fully wet, no feedback, tone out of the
    /// way, sync on and the given division.
    fn synced_delay(division: f32) -> Fx {
        let mut p = FxKind::Delay.defaults();
        p[1] = 0.0; // Feedback
        p[2] = 16_000.0; // Tone
        p[4] = 1.0; // Mix: fully wet
        p[5] = 1.0; // Sync
        p[6] = division;
        Fx::new(FxKind::Delay, p, false, SR)
    }

    /// Where an impulse sent through `fx` comes out, in samples: the first output after the
    /// dry sound whose level is more than a third of the impulse's. The delay line reads one
    /// sample behind the write, so a 100 ms setting at 48 kHz comes out at 4801.
    fn echo_at(fx: &mut Fx, n: usize) -> Option<usize> {
        for i in 0..n {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let (l, _) = fx.process(x, x);
            if i > 10 && l.abs() > 0.35 {
                return Some(i);
            }
        }
        None
    }

    /// The delay length the effect is playing, in samples (tests only).
    fn delay_samples(fx: &Fx) -> f32 {
        match &fx.state {
            State::Delay(s) => s.current as f32,
            _ => panic!("not a delay"),
        }
    }

    #[test]
    fn the_delay_publishes_the_time_it_is_really_playing() {
        // A free-time 100 ms echo: the display gets the smoothed read time the engine plays
        // (not the parameter's target), plus the feedback, ping-pong and mix it draws from.
        let mut p = FxKind::Delay.defaults();
        p[0] = 100.0;
        p[1] = 0.4;
        p[3] = 1.0;
        p[4] = 0.35;
        let mut fx = Fx::new(FxKind::Delay, p, false, SR);
        for _ in 0..4_800 {
            fx.process(0.0, 0.0);
        }
        let m = fx.motion();
        assert_eq!(m.source, MotionSource::Delay);
        assert!(m.active);
        assert!(
            (m.delay_ms[0] - 100.0).abs() < 0.01,
            "the display time: {}",
            m.delay_ms[0]
        );
        assert_eq!(m.delay_ms[0], m.delay_ms[1]);
        assert!((m.feedback - 0.4).abs() < 1e-6);
        assert!((m.ping_pong - 1.0).abs() < 1e-6);
        assert!((m.mix - 0.35).abs() < 1e-6);
        // While the tempo glides the read time, the published time glides with it (the display
        // must not jump its nodes to the target while the ears hear a glide).
        let mut synced = synced_delay(2.0);
        synced.set_tempo(120.0);
        synced.process(0.0, 0.0);
        let steady = synced.motion().delay_ms[0];
        synced.set_tempo(140.0);
        synced.process(0.0, 0.0);
        let moved = synced.motion().delay_ms[0];
        assert!(
            moved < steady && moved > steady - 1.0,
            "{steady} then {moved}"
        );
        // Bypassed: the display is told to hold still, but the times stay meaningful so the
        // static pattern is still the effect's own.
        let off = Fx::new(FxKind::Delay, p, true, SR);
        let m = off.motion();
        assert_eq!(m.source, MotionSource::Delay);
        assert!(!m.active);
        assert!((m.delay_ms[0] - 100.0).abs() < 0.01);
    }

    #[test]
    fn the_chorus_publishes_the_lfo_phase_and_each_voices_delay() {
        let mut p = FxKind::Chorus.defaults();
        p[0] = 2.0; // Rate
        p[1] = 4.0; // Depth in ms
        p[2] = 0.5; // Mix
        let mut fx = Fx::new(FxKind::Chorus, p, false, SR);
        let samples = 6_000;
        for _ in 0..samples {
            fx.process(0.0, 0.0);
        }
        let m = fx.motion();
        assert_eq!(m.source, MotionSource::Chorus);
        let phase = (2.0 * samples as f32 / SR).fract();
        assert!(
            (m.phase - phase).abs() < 1e-3,
            "the display phase {} must be the engine's {phase}",
            m.phase
        );
        assert!((m.rate_hz - 2.0).abs() < 1e-6);
        assert!((m.depth - 4.0).abs() < 1e-6);
        assert_eq!(m.voices, 2);
        // Each voice sits where the engine's own LFO puts it: base 12 ms plus the sine of its
        // phase, and hard left / hard right because the two delay lines feed one side each.
        for (v, offset) in [0.0f32, 0.25].into_iter().enumerate() {
            let want = 12.0 + 4.0 * ((phase + offset) * std::f32::consts::TAU).sin();
            assert!(
                (m.voice_delay_ms[v] - want).abs() < 0.01,
                "voice {v}: {} vs {want}",
                m.voice_delay_ms[v]
            );
        }
        assert_eq!([m.voice_pan[0], m.voice_pan[1]], [-1.0, 1.0]);
        // The phase advances with the audio clock, not with GUI frames.
        for _ in 0..(SR * 0.1) as usize {
            fx.process(0.0, 0.0);
        }
        let later = fx.motion().phase;
        let advanced = (later - phase).rem_euclid(1.0);
        assert!((advanced - 0.2).abs() < 1e-3, "advanced by {advanced}");
    }

    #[test]
    fn the_phaser_publishes_the_response_it_is_really_running() {
        let mut p = FxKind::Phaser.defaults();
        p[0] = 0.5; // Rate
        p[1] = 0.7; // Depth
        p[2] = 0.4; // Feedback
        let mut fx = Fx::new(FxKind::Phaser, p, false, SR);
        for _ in 0..12_000 {
            fx.process(0.0, 0.0);
        }
        let m = fx.motion();
        assert_eq!(m.source, MotionSource::Phaser);
        assert_eq!(m.stages, 4);
        let phase = (0.5 * 12_000.0 / SR).fract();
        assert!((m.phase - phase).abs() < 1e-3);
        // The centre the engine computed for this sample, from the same sweep the DSP runs.
        let sweep = 0.5 + 0.5 * (phase * std::f32::consts::TAU).sin();
        let hz = 300.0 * 10f32.powf(sweep * 0.7);
        assert!(
            (m.center_hz - hz).abs() < 0.5,
            "the centre: {} vs {hz}",
            m.center_hz
        );
        assert!(m.center_hz >= 300.0 && m.center_hz <= 3000.0);
        // The allpass coefficient is the one the sample is filtered with, so the GUI can draw
        // the real notches without knowing the sample rate.
        let t = (std::f32::consts::PI * hz / SR).tan();
        let a = (t - 1.0) / (t + 1.0);
        assert!((m.allpass_a - a).abs() < 1e-5, "{} vs {a}", m.allpass_a);
        assert!((m.feedback - 0.4).abs() < 1e-6);
        assert!((m.mix - 0.5).abs() < 1e-6);
        // Every other effect publishes no motion of its own.
        let eq = Fx::new(FxKind::ChannelEq, FxKind::ChannelEq.defaults(), false, SR);
        assert_eq!(eq.motion().source, MotionSource::None);
    }

    #[test]
    fn the_delay_division_table_is_exact_at_a_known_tempo() {
        // The indices are the Division parameter; the first six are plain notes, then dotted,
        // then triplets.
        let n = |name: &str| {
            DELAY_DIVISION_NAMES
                .iter()
                .position(|d| *d == name)
                .unwrap_or_else(|| panic!("no {name}"))
        };
        // One quarter note at 120 BPM is exactly 500 ms.
        assert_eq!(delay_division_ms(n("1/4") as f32, 120.0), 500.0);
        // A dotted eighth is 3/8 of a second, a triplet eighth 1/6 (both exact in ms).
        assert!((delay_division_ms(n("1/8 D") as f32, 120.0) - 375.0).abs() < 1e-4);
        assert!((delay_division_ms(n("1/8 T") as f32, 120.0) - 166.666_67).abs() < 1e-3);
        // Every division scales with the tempo: at 90 BPM a 1/4 is 2/3 of a second.
        assert!((delay_division_ms(n("1/4") as f32, 90.0) - 666.666_7).abs() < 1e-3);
        assert!((delay_division_ms(n("1/2") as f32, 120.0) - 1000.0).abs() < 1e-4);
        // Out-of-range and non-finite values are clamped, not trusted.
        assert_eq!(
            delay_division_ms(-5.0, 120.0),
            delay_division_ms(0.0, 120.0)
        );
        assert_eq!(
            delay_division_ms(99.0, 120.0),
            delay_division_ms(13.0, 120.0)
        );
        assert_eq!(delay_division_ms(2.0, f32::NAN), 500.0);
        assert_eq!(delay_division_ms(2.0, 1e9), delay_division_ms(2.0, 990.0));
    }

    /// The whole Division list at 120 BPM, in milliseconds and 48 kHz samples. The expected
    /// column is worked out by hand (a quarter note is 500 ms at 120 BPM; dotted is 3/2 of the
    /// plain note, a triplet 2/3), so this is a table check, not a re-derivation of the code.
    #[test]
    fn the_whole_division_list_at_120_bpm_is_the_note_table() {
        let expected_ms = [
            2_000.0f32, 1_000.0, 500.0, 250.0, 125.0, 62.5, // plain
            1_500.0, 750.0, 375.0, 187.5, // dotted
            666.666_7, 333.333_34, 166.666_67, 83.333_336, // triplet
        ];
        assert_eq!(DELAY_DIVISION_NAMES.len(), expected_ms.len());
        for (i, (name, want)) in DELAY_DIVISION_NAMES.iter().zip(expected_ms).enumerate() {
            let got = delay_division_ms(i as f32, 120.0);
            let samples = (got * 0.001 * SR).round() as usize;
            println!("H5 {name}: {got:.4} ms = {samples} samples at 120 BPM");
            assert!(
                (got - want).abs() < 1e-2,
                "{name}: {got} ms, expected {want}"
            );
        }
        // The exact acceptance point: 1/4 at 120 BPM is exactly 500 ms (no rounding at all).
        let quarter = DELAY_DIVISION_NAMES
            .iter()
            .position(|d| *d == "1/4")
            .unwrap_or(usize::MAX);
        assert_eq!(delay_division_ms(quarter as f32, 120.0), 500.0);
        assert_eq!((500.0 * 0.001 * SR) as usize, 24_000);
    }

    #[test]
    fn the_delay_appends_its_sync_parameters_instead_of_renumbering() {
        // Projects, presets and automation address the delay's parameters by index, so the
        // five free-time parameters keep 0..=4 and Sync/Division are appended as 5 and 6.
        let names: Vec<&str> = DELAY_PARAMS.iter().map(|p| p.name).collect();
        assert_eq!(
            &names[..7],
            [
                "Time",
                "Feedback",
                "Tone",
                "Ping-Pong",
                "Mix",
                "Sync",
                "Division"
            ]
        );
        // Q33 appends the trims after them, so no saved index moves.
        assert_eq!(&names[7..], ["Input", "Output"]);
        assert_eq!((DELAY_INPUT, DELAY_OUTPUT), (7, 8));
        assert_eq!(DELAY_PARAMS[5].min, 0.0);
        assert_eq!(DELAY_PARAMS[5].max, 1.0);
        assert_eq!(DELAY_PARAMS[5].default, 0.0, "sync starts off");
        assert_eq!(DELAY_PARAMS[6].default, 2.0, "the default division is 1/4");
        assert_eq!(DELAY_PARAMS[6].max, DELAY_DIVISION_NAMES.len() as f32 - 1.0);
        // A five-value project written before sync existed still gets its free time exactly,
        // with sync off, and is unaffected by the tempo.
        let old = [375.0f32, 0.35, 6_000.0, 0.0, 0.3];
        let migrated = FxKind::Delay.migrate_params(&old);
        for (i, v) in old.iter().enumerate() {
            assert_eq!(migrated[i], *v, "parameter {i} moved");
        }
        assert_eq!(migrated[5], 0.0);
        assert_eq!(FxKind::Delay.defaults()[5], 0.0);
        assert_eq!(delay_time_ms(&migrated, 90.0), 375.0);
        assert_eq!(delay_time_ms(&migrated, 174.0), 375.0);
    }

    #[test]
    fn a_synced_delay_repeats_at_the_division_time() {
        // At 48 kHz and 120 BPM these divisions are whole numbers of samples: 1/4 is 24000,
        // dotted 1/8 is 18000 and triplet 1/8 is 8000. The line's read-before-write convention
        // makes the echo come out one sample later.
        for (division, ms) in [(2.0f32, 500.0f32), (8.0, 375.0), (12.0, 166.666_67)] {
            assert!((delay_division_ms(division, 120.0) - ms).abs() < 1e-3);
            let mut fx = synced_delay(division);
            fx.set_tempo(120.0);
            assert_eq!(fx.latency_samples(), 0, "a delay is a wet effect");
            let expected = (ms * 0.001 * SR).round() as usize;
            let got = echo_at(&mut fx, expected + 2_000);
            println!(
                "H5 synced echo at 120 BPM: division {division} = {ms:.4} ms = {expected} samples, echo at {got:?}"
            );
            assert_eq!(got, Some(expected + 1), "division {division} ({ms} ms)");
        }
        // A tempo the engine sends before the first sample is honoured exactly on the first
        // repeat, not glided into from the default.
        let mut fx = synced_delay(2.0);
        fx.set_tempo(90.0); // 1/4 at 90 BPM is 666.67 ms
        let got = echo_at(&mut fx, 34_000);
        println!("H5 synced echo at 90 BPM: 1/4 = 32000 samples, echo at {got:?}");
        assert_eq!(got, Some(32_000 + 1), "90 BPM: {got:?}");
    }

    #[test]
    fn free_time_mode_is_unchanged() {
        // Sync off: the Time knob still sets the repeat, and the division setting is ignored,
        // so two delays that differ only in Division sound exactly alike.
        let free = |division: f32| {
            let mut p = FxKind::Delay.defaults();
            p[0] = 100.0;
            p[1] = 0.0;
            p[2] = 16_000.0;
            p[4] = 1.0;
            p[5] = 0.0;
            p[6] = division;
            let mut fx = Fx::new(FxKind::Delay, p, false, SR);
            fx.set_tempo(90.0);
            let mut out = Vec::new();
            for i in 0..12_000 {
                out.push(fx.process(if i == 0 { 1.0 } else { 0.0 }, 0.0).0);
            }
            out
        };
        let a = free(2.0);
        let b = free(12.0);
        assert_eq!(a, b, "the division must not matter with sync off");
        let echo = a
            .iter()
            .enumerate()
            .skip(10)
            .find(|(_, v)| v.abs() > 0.35)
            .map(|(i, _)| i);
        assert_eq!(echo, Some(4801), "100 ms at 48 kHz");
        // The public helper agrees with the knob.
        let mut p = FxKind::Delay.defaults();
        p[0] = 100.0;
        assert_eq!(delay_time_ms(&p, 90.0), 100.0);
        p[5] = 1.0;
        p[6] = 2.0;
        assert!((delay_time_ms(&p, 90.0) - 666.666_7).abs() < 1e-3);
    }

    /// The Chorus, the Phaser and Space Designer append their tempo-sync parameters after the
    /// free controls, so every project, preset and automation index written before them keeps
    /// its meaning; a file saved before them loads with Sync off and sounds exactly as before.
    #[test]
    fn the_chorus_phaser_and_reverb_append_their_sync_parameters_instead_of_renumbering() {
        use crate::convolver::sd;
        assert_eq!(
            (CHORUS_SYNC, CHORUS_DIVISION, PHASER_SYNC, PHASER_DIVISION),
            (3, 4, 4, 5)
        );
        for (kind, sync, division) in [
            (FxKind::Chorus, CHORUS_SYNC, CHORUS_DIVISION),
            (FxKind::Phaser, PHASER_SYNC, PHASER_DIVISION),
            (FxKind::Reverb, sd::PREDELAY_SYNC, sd::PREDELAY_DIVISION),
        ] {
            let params = kind.params();
            assert_eq!(params[sync].name, "Sync", "{kind:?}");
            assert_eq!(params[sync].default, 0.0, "{kind:?}: sync starts off");
            assert_eq!(params[division].name, "Division", "{kind:?}");
            assert_eq!(params[division].max, DELAY_DIVISION_NAMES.len() as f32 - 1.0);
        }
        // The free controls keep their indices.
        assert_eq!(FxKind::Chorus.params()[0].name, "Rate");
        assert_eq!(FxKind::Phaser.params()[0].name, "Rate");
        assert_eq!(FxKind::Reverb.params()[sd::PREDELAY].name, "Predelay");
        // An old chorus (three values) and an old Space Designer (thirty) load with their free
        // settings exactly as saved and Sync off.
        let old_chorus = [0.9f32, 5.0, 0.4];
        let migrated = FxKind::Chorus.migrate_params(&old_chorus);
        assert_eq!(&migrated[..3], &old_chorus);
        assert_eq!((migrated[CHORUS_SYNC], migrated[CHORUS_DIVISION]), (0.0, 2.0));
        let mut old_reverb = FxKind::Reverb.defaults();
        old_reverb[sd::PREDELAY] = 123.0;
        old_reverb[sd::WET] = -3.0;
        let migrated = FxKind::Reverb.migrate_params(&old_reverb[..30]);
        assert_eq!(&migrated[..30], &old_reverb[..30]);
        assert_eq!((migrated[30], migrated[31]), (0.0, 2.0));
    }

    /// A synced chorus runs one LFO cycle per note division (1/4 at 120 BPM is 2 Hz), a tempo
    /// change re-times it before the next sample, and the knob's own range bounds it.
    #[test]
    fn a_synced_chorus_and_phaser_run_one_cycle_per_division_at_the_tempo() {
        let mut chorus_params = FxKind::Chorus.defaults();
        chorus_params[CHORUS_SYNC] = 1.0;
        chorus_params[CHORUS_DIVISION] = 2.0; // 1/4: the fourth name
        assert_eq!(DELAY_DIVISION_NAMES[2], "1/4");
        let mut chorus = Fx::new(FxKind::Chorus, chorus_params, false, SR);
        // Before the engine has sent a tempo the default 120 BPM applies.
        assert!((chorus.motion().rate_hz - 2.0).abs() < 1e-6);
        chorus.set_tempo(120.0);
        assert!((chorus.motion().rate_hz - 2.0).abs() < 1e-6);
        // An eighth of a second is a quarter of an LFO cycle at 2 Hz.
        for _ in 0..(SR as usize / 8) {
            chorus.process(0.0, 0.0);
        }
        let phase = match &chorus.state {
            State::Chorus(s) => s.phase,
            _ => panic!("not a chorus"),
        };
        assert!((phase - 0.25).abs() < 1e-3, "phase {phase}");
        // Half the tempo, half the rate: a quarter second is a quarter cycle at 1 Hz.
        chorus.set_tempo(60.0);
        assert!((chorus.motion().rate_hz - 1.0).abs() < 1e-6);
        for _ in 0..(SR as usize / 4) {
            chorus.process(0.0, 0.0);
        }
        let phase = match &chorus.state {
            State::Chorus(s) => s.phase,
            _ => panic!("not a chorus"),
        };
        assert!((phase - 0.5).abs() < 1e-3, "phase {phase}");
        // A very short division at a fast tempo cannot run the LFO past the Rate knob's range.
        let mut fast = FxKind::Chorus.defaults();
        fast[CHORUS_SYNC] = 1.0;
        fast[CHORUS_DIVISION] = 5.0; // 1/32
        let mut chorus = Fx::new(FxKind::Chorus, fast, false, SR);
        chorus.set_tempo(990.0);
        assert_eq!(chorus.motion().rate_hz, FxKind::Chorus.params()[0].max);
        // The Phaser has the same controls.
        let mut phaser_params = FxKind::Phaser.defaults();
        phaser_params[PHASER_SYNC] = 1.0;
        phaser_params[PHASER_DIVISION] = 2.0; // 1/4
        let mut phaser = Fx::new(FxKind::Phaser, phaser_params, false, SR);
        phaser.set_tempo(120.0);
        assert!((phaser.motion().rate_hz - 2.0).abs() < 1e-6);
        phaser.set_tempo(90.0);
        assert!((phaser.motion().rate_hz - 1.5).abs() < 1e-6);
        // With Sync off the Rate knob is the rate and the tempo does not move it.
        let mut free_params = FxKind::Phaser.defaults();
        free_params[0] = 0.75;
        let mut free = Fx::new(FxKind::Phaser, free_params, false, SR);
        free.set_tempo(174.0);
        assert_eq!(free.motion().rate_hz, 0.75);
    }

    /// A synced Space Designer Predelay plays the note division at the tempo, exactly like the
    /// free knob set to the same time: 1/4 at 120 BPM is 500 ms of predelay, 1/4 at 240 BPM
    /// 250 ms. The whole output is compared sample for sample (the two settings must be the
    /// same predelay, not merely a similar one).
    #[test]
    fn a_synced_reverb_predelay_is_the_division_time() {
        use crate::convolver::sd;
        let reverb = |predelay: Option<f32>, division: f32, bpm: f32| {
            let mut p = FxKind::Reverb.defaults();
            p[sd::DRY] = -96.0; // the dry sound is what makes the comparison about the reverb
            p[sd::WET] = 0.0;
            p[sd::INPUT] = 0.0;
            p[sd::OUTPUT_EQ] = 0.0;
            if let Some(ms) = predelay {
                p[sd::PREDELAY] = ms;
                p[sd::PREDELAY_SYNC] = 0.0;
            } else {
                p[sd::PREDELAY_SYNC] = 1.0;
                p[sd::PREDELAY_DIVISION] = division;
            }
            let mut fx = Fx::new(FxKind::Reverb, p, false, SR);
            fx.set_tempo(bpm);
            fx
        };
        for (division, bpm, ms) in [(2.0f32, 120.0f32, 500.0f32), (2.0, 240.0, 250.0)] {
            assert!((delay_division_ms(division, bpm) - ms).abs() < 1e-3);
            let mut free = reverb(Some(ms), 0.0, 120.0);
            let mut synced = reverb(None, division, bpm);
            for i in 0..(crate::convolver::BLOCK + (ms * 0.001 * SR) as usize + 4_000) {
                let x = if i == 0 { 1.0 } else { 0.0 };
                let a = free.process(x, x);
                let b = synced.process(x, x);
                assert_eq!(a, b, "division {division} at {bpm} BPM, sample {i}");
            }
        }
    }

    #[test]
    fn a_tempo_change_re_times_the_delay_smoothly() {
        // A 1/4 repeat at 120 BPM is 24000 samples; at 140 BPM it is 20571.43. The change must
        // glide the read pointer, not jump it: a jump clicks and breaks the tape illusion.
        let mut fx = synced_delay(2.0);
        fx.set_tempo(120.0);
        let tone = |i: usize| 0.25 * (TAU * 440.0 * i as f32 / SR).sin();
        let mut last = 0.0f32;
        let mut worst_step = 0f32;
        for i in 0..24_000 {
            let (l, _) = fx.process(tone(i), tone(i));
            if i > 0 {
                worst_step = worst_step.max((l - last).abs());
            }
            last = l;
        }
        assert!((delay_samples(&fx) - 24_000.0).abs() < 1e-3);
        fx.set_tempo(140.0);
        // The click test: a jump would step the wet sound by up to the full sine amplitude;
        // a glide only bends its pitch, which stays within a small multiple of a 440 Hz sine's
        // own slope (about 0.0144 per sample at this level).
        for i in 24_000..(24_000 + 4_800) {
            let (l, _) = fx.process(tone(i), tone(i));
            worst_step = worst_step.max((l - last).abs());
            last = l;
        }
        assert!(worst_step < 0.1, "worst sample step {worst_step}");
        println!(
            "H5 tempo change 120->140 BPM: worst sample step {worst_step:.4} (a jump would step up to 0.25)"
        );
        // The read pointer moved towards the new time gradually: after 100 ms it is most of
        // the way there but not all of it, and after a second it is exactly on it.
        let mut fx = synced_delay(2.0);
        fx.set_tempo(120.0);
        fx.process(0.0, 0.0);
        assert!((delay_samples(&fx) - 24_000.0).abs() < 1e-3);
        fx.set_tempo(140.0);
        fx.process(0.0, 0.0);
        let after_one = delay_samples(&fx);
        assert!(
            after_one > 23_990.0 && after_one < 24_000.0,
            "the first sample of a tempo change must move the pointer, not jump it: {after_one}"
        );
        for _ in 0..(0.1 * SR) as usize {
            fx.process(0.0, 0.0);
        }
        let after_100ms = delay_samples(&fx);
        let new = 60.0 / 140.0 * SR;
        assert!(
            after_100ms > new && after_100ms < 23_000.0,
            "after 100 ms: {after_100ms} (new {new})"
        );
        for _ in 0..SR as usize {
            fx.process(0.0, 0.0);
        }

        println!(
            "H5 retime glide: 1 sample {after_one:.2} -> 100 ms {after_100ms:.2} -> 1 s {:.2} samples (new {new:.2})",
            delay_samples(&fx)
        );
        assert!(
            (delay_samples(&fx) - new).abs() < 1.0,
            "after a second: {} (new {new})",
            delay_samples(&fx)
        );
        // Free mode does not follow the tempo at all.
        let mut free = Fx::new(FxKind::Delay, FxKind::Delay.defaults(), false, SR);
        free.process(0.0, 0.0);
        let before = delay_samples(&free);
        free.set_tempo(140.0);
        free.process(0.0, 0.0);
        assert_eq!(delay_samples(&free), before);
    }

    /// Space Designer's first sample of sound in the left output for an impulse, and the
    /// loudest sample after `after` samples.
    fn space_response(settings: &[(usize, f32)], secs: f32, after: usize) -> (Option<usize>, f32) {
        let mut rv = with(FxKind::Reverb, settings);
        let (mut first, mut tail) = (None, 0.0f32);
        for i in 0..(secs * SR) as usize {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let (l, _) = rv.process(x, x);
            if first.is_none() && l.abs() > 2e-4 {
                first = Some(i);
            }
            if i > after {
                tail = tail.max(l.abs());
            }
        }
        (first, tail)
    }

    #[test]
    fn space_designer_is_a_convolution_reverb_with_dry_wet_and_predelay() {
        use crate::convolver::{sd, BLOCK};
        // Dry only: the impulse comes out as late as the convolver, so dry and wet line up.
        let dry_only = [(sd::DRY, 0.0), (sd::WET, -96.0)];
        let (first, tail) = space_response(&dry_only, 1.0, BLOCK + 8);
        assert_eq!(
            first,
            Some(BLOCK),
            "the dry sound is delayed by the latency"
        );
        assert!(tail < 1e-4, "no reverb when Wet is off: {tail}");
        assert_eq!(FxKind::Reverb.latency_samples(SR), BLOCK);

        // Wet only: a tail that is there after half a second and has died after four.
        let wet_only = [(sd::DRY, -96.0), (sd::WET, 0.0), (sd::LENGTH, 3.0)];
        let (_, tail) = space_response(&wet_only, 1.0, 24_000);
        assert!(tail > 5e-6, "no tail: {tail}");
        let (_, late) = space_response(&wet_only, 4.0, 3 * SR as usize + 4000);
        assert!(late < 1e-3, "the tail does not die: {late}");

        // Output EQ: a big cut of the high shelf makes the reverb quieter in the highs, and the
        // dry sound is not touched by it.
        let mut eq_a = wet_only.to_vec();
        eq_a.push((sd::OUTPUT_EQ, 1.0));
        eq_a.push((sd::OUT_HI, 0.0));
        eq_a.push((sd::OUT_LO, 0.0));
        let mut eq_b = eq_a.clone();
        eq_b.push((sd::OUT_HI, -12.0));
        let energy = |settings: &[(usize, f32)]| {
            let mut rv = with(FxKind::Reverb, settings);
            let mut prev = 0.0f32;
            let mut e = 0.0f32;
            for i in 0..(0.5 * SR) as usize {
                let (l, _) = rv.process(if i == 0 { 1.0 } else { 0.0 }, 0.0);
                e += (l - prev) * (l - prev);
                prev = l;
            }
            e
        };
        assert!(
            energy(&eq_b) < energy(&eq_a) * 0.6,
            "the high shelf does nothing"
        );

        // Predelay moves the start of the reverb.
        let mut a = wet_only.to_vec();
        a.push((sd::PREDELAY, 0.0));
        a.push((sd::VOLUME_ENV, 0.0));
        a.push((sd::OUTPUT_EQ, 0.0));
        let mut b = a.clone();
        b.push((sd::PREDELAY, 100.0));
        let (fa, _) = space_response(&a, 0.6, 0);
        let (fb, _) = space_response(&b, 0.6, 0);
        let (fa, fb) = (fa.unwrap_or(0), fb.unwrap_or(0));
        assert!(
            (fb as f32 - fa as f32 - 0.1 * SR).abs() < 400.0,
            "predelay 100 ms: {fa} -> {fb}"
        );

        // Reset silences it at once.
        let mut rv = with(FxKind::Reverb, &wet_only);
        for i in 0..4000 {
            rv.process(if i == 0 { 1.0 } else { 0.0 }, 0.0);
        }
        rv.reset();
        assert_eq!(rv.process(0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn a_new_response_replaces_the_old_one_and_the_old_one_is_handed_back() {
        use crate::convolver::{sd, Convolver};
        let mut params = FxKind::Reverb.defaults();
        let mut rv = Fx::new(FxKind::Reverb, params, false, SR);
        params[sd::REVERSE] = 1.0;
        let old = rv.set_convolver(Box::new(Convolver::for_params(&params, SR)));
        assert!(old.partitions() > 1);
        // Another kind of effect gives it straight back.
        let mut filter = Fx::new(FxKind::Filter, FxKind::Filter.defaults(), false, SR);
        let n = old.partitions();
        assert_eq!(filter.set_convolver(old).partitions(), n);
    }

    #[test]
    fn filter_overdrive_chorus_and_phaser_do_what_they_say() {
        let hi = sine(8000.0, 0.3, 0.5);
        let lo = sine(100.0, 0.3, 0.5);
        let mut lp = with(FxKind::Filter, &[(0, 500.0)]);
        assert!(rms(&run(&mut lp, &hi)[5000..]) < 0.02);
        let mut lp = with(FxKind::Filter, &[(0, 500.0)]);
        assert!(rms(&run(&mut lp, &lo)[5000..]) > 0.3);
        let mut hp = with(FxKind::Filter, &[(0, 2000.0), (2, 1.0)]);
        assert!(rms(&run(&mut hp, &lo)[5000..]) < 0.02);

        // Overdrive squashes the peaks: the output is flatter than a plain gain would be.
        let mut od = with(FxKind::Overdrive, &[(0, 30.0), (1, 16000.0), (2, 0.0)]);
        let out = run(&mut od, &sine(200.0, 0.3, 0.5));
        let peak = out[5000..].iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(peak < 1.3 && rms(&out[5000..]) > 0.5, "{peak}");

        let mut ch = with(FxKind::Chorus, &[]);
        let out = run(&mut ch, &sine(440.0, 0.5, 0.5));
        assert!(rms(&out[10_000..]) > 0.1);
        let mut ph = with(FxKind::Phaser, &[]);
        let out = run(&mut ph, &sine(440.0, 0.5, 0.5));
        assert!(rms(&out[10_000..]) > 0.1 && out.iter().all(|x| x.abs() < 3.0));
    }

    #[test]
    fn changing_a_knob_does_not_click_and_a_chain_runs_in_order() {
        // Band 4 is a bell at 500 Hz by default.
        let gain = eq_index(4, crate::eq::field::GAIN);
        let mut fx = with(FxKind::ChannelEq, &[(gain, 6.0)]);
        let tone = sine(300.0, 0.4, 0.5);
        let mut last = 0.0f32;
        let mut worst = 0.0f32;
        for (i, x) in tone.iter().enumerate() {
            if i == 9000 {
                let mut p = fx.params;
                p[gain] = -12.0;
                fx.set(p, false);
            }
            let y = fx.process(*x, *x).0;
            worst = worst.max((y - last).abs());
            last = y;
        }
        assert!(worst < 0.2, "{worst}");

        let mut chain = Chain::new(vec![
            with(FxKind::Compressor, &[(0, -30.0), (1, 10.0)]),
            with(FxKind::ChannelEq, &[]),
        ]);
        let mut peak = 0f32;
        for (i, x) in sine(440.0, 0.5, 0.9).into_iter().enumerate() {
            let y = chain.process(x, x).0.abs();
            if i > 2000 {
                peak = peak.max(y);
            }
        }
        assert!(peak < 0.5 && chain.reduction_db() > 5.0, "{peak}");
        // Q12 raised MAX_INSERTS to 50: a chain longer than that is still cut to the cap.
        let many = Chain::new(
            (0..MAX_INSERTS + 5)
                .map(|_| with(FxKind::Chorus, &[]))
                .collect(),
        );
        assert_eq!(many.fx.len(), MAX_INSERTS);
    }

    #[test]
    fn the_gate_closes_on_quiet_sound_and_opens_on_loud_sound() {
        let mut g = with(
            FxKind::Gate,
            &[(0, -30.0), (1, -60.0), (2, 0.5), (3, 20.0), (4, 30.0)],
        );
        // Noise at -50 dB is shut out: -60 dB range means a thousandth of the level.
        let quiet = sine(300.0, 0.5, 0.003);
        let out = run(&mut g, &quiet);
        assert!(
            rms(&out[20_000..]) < rms(&quiet) * 0.02,
            "{}",
            rms(&out[20_000..])
        );
        assert!(g.reduction_db() > 40.0);
        // A loud tone opens it.
        let loud = sine(300.0, 0.3, 0.5);
        let out = run(&mut g, &loud);
        assert!((rms(&out[6_000..]) / rms(&loud[6_000..]) - 1.0).abs() < 0.05);
        assert!(g.reduction_db() < 1.0);
        // It stays open for the hold time and then closes again.
        let silence = vec![0.0f32; 48_000];
        let out = run(&mut g, &silence);
        assert!(out.iter().all(|x| x.is_finite()));
        let mut quiet_again = with(FxKind::Gate, &[(0, -30.0), (1, -80.0)]);
        run(&mut quiet_again, &loud);
        let tail = run(&mut quiet_again, &sine(300.0, 0.4, 0.003));
        assert!(rms(&tail[12_000..]) < 0.0005);
    }

    #[test]
    fn the_limiter_never_passes_the_ceiling_and_delays_by_its_look_ahead() {
        let mut lim = with(FxKind::Limiter, &[(1, -6.0), (2, 50.0)]);
        let loud = sine(200.0, 0.5, 1.5);
        let out = run(&mut lim, &loud);
        let ceiling = 10f32.powf(-6.0 / 20.0);
        assert!(
            out.iter().all(|x| x.abs() <= ceiling + 1e-5),
            "{}",
            out.iter().fold(0f32, |m, x| m.max(x.abs()))
        );
        // It does limit: the tone is pushed down to the ceiling, not cut away.
        assert!(rms(&out[20_000..]) > 0.3);
        assert!(lim.reduction_db() > 6.0);
        // Quiet sound passes at its own level, a look-ahead late.
        let mut lim = with(FxKind::Limiter, &[]);
        let delay = FxKind::Limiter.latency_samples(SR);
        assert_eq!(delay, lim.latency_samples());
        assert!(delay > 50 && delay < 200, "{delay}");
        let mut got = Vec::new();
        for i in 0..2000 {
            let x = if i == 100 { 0.25 } else { 0.0 };
            got.push(lim.process(x, x).0);
        }
        let at = got.iter().position(|v| v.abs() > 0.01);
        assert_eq!(
            at,
            Some(100 + delay),
            "the click comes out one look-ahead later"
        );
        assert!((got[100 + delay] - 0.25).abs() < 1e-5);
        // A bypassed limiter adds no delay.
        let mut off = Fx::new(FxKind::Limiter, FxKind::Limiter.defaults(), true, SR);
        assert_eq!(off.latency_samples(), 0);
        assert_eq!(off.process(0.5, 0.5), (0.5, 0.5));
        // A single sharp peak is held to the ceiling too (the gain is down before it comes).
        let mut lim = with(FxKind::Limiter, &[(1, -3.0), (2, 20.0)]);
        let mut peak = 0f32;
        for i in 0..4000 {
            let x = if i == 2000 { 4.0 } else { 0.05 };
            peak = peak.max(lim.process(x, -x).0.abs());
        }
        assert!(peak <= 10f32.powf(-3.0 / 20.0) + 1e-5, "{peak}");
    }

    #[test]
    fn the_multi_band_eq_has_twelve_bands_and_the_curve_follows_them() {
        use crate::eq::field;
        let mut pr = FxKind::MultiEq.defaults();
        pr[eq_index(0, field::FREQ)] = 80.0;
        pr[eq_index(0, field::GAIN)] = 9.0; // low shelf up
        pr[eq_index(2, field::FREQ)] = 800.0;
        pr[eq_index(2, field::GAIN)] = -12.0; // a bell cut at 800 Hz
        pr[eq_index(2, field::Q)] = 2.0;
        pr[eq_index(11, field::FREQ)] = 10_000.0;
        pr[eq_index(11, field::GAIN)] = 6.0; // high shelf up
        let curve = response_db(FxKind::MultiEq, pr, &[30.0, 800.0, 17_000.0, 2_000.0], SR);
        assert!(curve[0] > 6.0, "{curve:?}");
        assert!((curve[1] + 12.0).abs() < 1.5, "{curve:?}");
        assert!(curve[2] > 4.0, "{curve:?}");
        assert!(curve[3].abs() < 4.0);
        // The sound agrees with the curve.
        let mut fx = Fx::new(FxKind::MultiEq, pr, false, SR);
        let tone = sine(800.0, 0.5, 0.2);
        let out = run(&mut fx, &tone);
        let db = 20.0 * (rms(&out[12_000..]) / rms(&tone[12_000..])).log10();
        assert!((db + 12.0).abs() < 1.5, "{db}");
        // A flat one changes nothing, and it does not click when a band moves.
        let mut flat = Fx::new(FxKind::MultiEq, FxKind::MultiEq.defaults(), false, SR);
        let same = run(&mut flat, &tone);
        assert!(same.iter().zip(&tone).all(|(a, b)| (a - b).abs() < 1e-4));
        assert_eq!(response_db(FxKind::Reverb, pr, &[1000.0], SR), [0.0]);
        // All twelve bands are addressable, and the twelve-band kinds share one layout.
        assert_eq!(
            FxKind::ChannelEq.params().len(),
            FxKind::MultiEq.params().len()
        );
        assert_eq!(FxKind::ChannelEq.params().len(), crate::eq::PARAMS);
    }

    #[test]
    fn automation_moves_a_parameter_and_restore_puts_the_users_value_back() {
        // Band 5 is a bell at 1 kHz by default.
        let gain = eq_index(5, crate::eq::field::GAIN);
        let mut fx = with(FxKind::ChannelEq, &[(gain, 6.0)]);
        let tone = sine(1000.0, 0.4, 0.1);
        let base = rms(&run(&mut fx, &tone)[10_000..]);
        fx.set_param(gain, -12.0);
        assert_eq!(fx.current()[gain], -12.0);
        let moved = rms(&run(&mut fx, &tone)[10_000..]);
        assert!(moved < base * 0.4, "{moved} {base}");
        fx.set_param(gain, 500.0);
        assert_eq!(fx.current()[gain], 30.0, "put into range");
        fx.set_param(999, 1.0);
        fx.set_param(0, f32::NAN);
        fx.restore();
        assert_eq!(fx.current()[gain], 6.0);
        // Setting new base values forgets an automated one.
        fx.set_param(gain, 0.0);
        let mut p = fx.current();
        p[gain] = 3.0;
        fx.set(p, false);
        assert_eq!(fx.current()[gain], 3.0);
        let mut chain = Chain::new(vec![fx]);
        chain.set_param(0, gain, -3.0);
        chain.set_param(7, gain, -3.0);
        chain.restore();
        assert_eq!(chain.fx[0].current()[gain], 3.0);
    }

    /// Amplitude of the sine at `hz` in `x` (a one-bin DFT).
    fn tone_amp(x: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, v) in x.iter().enumerate() {
            let a = TAU * hz * i as f32 / SR;
            re += v * a.cos();
            im -= v * a.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len().max(1) as f32
    }

    #[test]
    fn the_halfband_filter_has_unity_gain_and_keeps_a_tone() {
        // Sum of the taps is one: a steady level stays the same.
        let mut hb = Halfband::default();
        let mut y = 0.0;
        for _ in 0..64 {
            y = hb.tick(1.0);
        }
        assert!((y - 1.0).abs() < 0.01, "{y}");
        // Doubling the rate and halving it again returns the tone at its own level.
        let tone = sine(1000.0, 0.5, 0.5);
        let mut up = Halfband::default();
        let mut down = Halfband::default();
        let mut out = Vec::new();
        for x in &tone {
            let u0 = up.tick(*x) * 2.0;
            let u1 = up.tick(0.0) * 2.0;
            let _ = down.tick(u0);
            out.push(down.tick(u1));
        }
        let level = rms(&out[10_000..]) / rms(&tone[10_000..]);
        assert!((level - 1.0).abs() < 0.01, "{level}");
    }

    #[test]
    fn the_amp_designer_saturates_harder_as_the_gain_goes_up() {
        let input = sine(200.0, 0.5, 0.3);
        let thd = |gain: f32| {
            // Plexi Lead, flat tone, cabinet off, master up so only the valves shape it.
            let mut fx = with(
                FxKind::Amp,
                &[
                    (0, 3.0),
                    (1, gain),
                    (2, 0.0),
                    (3, 0.0),
                    (4, 0.0),
                    (5, 5.0),
                    (6, -6.0),
                    (7, 3.0),
                    (8, 0.5),
                ],
            );
            let out = run(&mut fx, &input);
            let out = &out[12_000..];
            let fundamental = tone_amp(out, 200.0);
            let rest = (rms(out).powi(2) - 0.5 * fundamental * fundamental)
                .max(0.0)
                .sqrt();
            let peak = out.iter().fold(0f32, |m, x| m.max(x.abs()));
            // The valves keep the peaks in hand instead of letting the gain blow them up.
            assert!(peak < 3.0, "gain {gain}: peak {peak}");
            rest / fundamental.max(1e-6)
        };
        let clean = thd(0.0);
        let crunch = thd(18.0);
        let lead = thd(36.0);
        assert!(clean < 0.1, "clean: {clean}");
        assert!(crunch > clean * 2.0, "{clean} -> {crunch}");
        assert!(lead > crunch, "{crunch} -> {lead}");
    }

    #[test]
    fn the_amp_designer_models_and_cabinets_sound_different() {
        // The same hot input through each model: no two make the same sound.
        let input = sine(220.0, 0.4, 0.4);
        let sound = |model: f32| {
            let mut fx = with(FxKind::Amp, &[(0, model), (1, 24.0), (7, 3.0)]);
            run(&mut fx, &input)[12_000..].to_vec()
        };
        let all: Vec<Vec<f32>> = (0..5).map(|m| sound(m as f32)).collect();
        for (a, x) in all.iter().enumerate() {
            for (b, y) in all.iter().enumerate().skip(a + 1) {
                let different = x.iter().zip(y).any(|(p, q)| (p - q).abs() > 1e-3);
                assert!(different, "models {a} and {b} sound alike");
            }
        }
        // A cabinet takes the top off; Off leaves it alone.
        let high = sine(8000.0, 0.4, 0.05);
        let through = |cab: f32| {
            let mut fx = with(
                FxKind::Amp,
                &[(0, 0.0), (1, 0.0), (6, 0.0), (7, cab), (8, 0.5)],
            );
            rms(&run(&mut fx, &high)[12_000..])
        };
        let combo = through(0.0);
        let off = through(3.0);
        assert!(combo < off * 0.2, "combo {combo}, off {off}");
        // The microphone position matters too: the edge is duller than on-axis.
        let edge = {
            let mut fx = with(
                FxKind::Amp,
                &[(0, 0.0), (1, 0.0), (6, 0.0), (7, 0.0), (8, 0.0)],
            );
            rms(&run(&mut fx, &high)[12_000..])
        };
        let centre = {
            let mut fx = with(
                FxKind::Amp,
                &[(0, 0.0), (1, 0.0), (6, 0.0), (7, 0.0), (8, 1.0)],
            );
            rms(&run(&mut fx, &high)[12_000..])
        };
        assert!(edge < centre * 0.7, "edge {edge}, centre {centre}");
    }

    #[test]
    fn the_amp_designer_reports_its_oversampling_delay_and_reset_silences_it() {
        // The up and down half-band pair delays the sound by about 14.5 samples; the amp
        // reports it rounded up (see AMP_LATENCY).
        let mut up = Halfband::default();
        let mut down = Halfband::default();
        let mut pair = Vec::new();
        for i in 0..120 {
            let x = if i == 50 { 1.0 } else { 0.0 };
            let u0 = up.tick(x) * 2.0;
            let u1 = up.tick(0.0) * 2.0;
            let _ = down.tick(u0);
            pair.push(down.tick(u1));
        }
        let centre = pair
            .iter()
            .enumerate()
            .map(|(i, v)| (i as f32) * v.abs())
            .sum::<f32>()
            / pair.iter().map(|v| v.abs()).sum::<f32>();
        let measured = centre - 50.0;
        assert!((measured - 14.5).abs() < 0.2, "delay {measured}");
        let reported = FxKind::Amp.latency_samples(SR);
        assert_eq!(reported, 15);
        assert!(reported as f32 >= measured && (reported as f32) - measured < 1.0);

        let mut fx = with(FxKind::Amp, &[(0, 3.0), (1, 30.0)]);
        assert_eq!(fx.latency_samples(), 15);
        run(&mut fx, &sine(200.0, 0.2, 0.5));
        fx.reset();
        assert_eq!(fx.process(0.0, 0.0), (0.0, 0.0));
        // A bypassed amp passes the sound straight through, so it adds no delay.
        let bypassed = Fx::new(FxKind::Amp, FxKind::Amp.defaults(), true, SR);
        assert_eq!(bypassed.latency_samples(), 0);
    }

    /// The reference sound of each effect that the EQ and oversampling work does not extend:
    /// a checksum of its output for a fixed stereo input, taken from the build before the
    /// change. Changing an effect that is not being extended must change its number.
    const GOLDEN: [(FxKind, u64); 12] = [
        (FxKind::Compressor, 0xe61b_bd33_b2ab_e550),
        (FxKind::MultiComp, 0x4e84_b0d7_18a1_5cf1),
        (FxKind::Reverb, 0x4f70_9d10_c713_d9e1),
        (FxKind::Delay, 0xc7ce_4489_67f7_882a),
        (FxKind::Chorus, 0x8956_d175_da09_89c0),
        (FxKind::Phaser, 0xf26a_434f_aef5_f34c),
        (FxKind::Overdrive, 0xd690_3e73_2288_2889),
        (FxKind::Filter, 0xec82_325d_f88c_ef70),
        (FxKind::Gate, 0xed63_51ba_618b_844e),
        (FxKind::Limiter, 0x7117_753b_d493_5bb7),
        (FxKind::Amp, 0x828f_8a37_ea58_65e0),
        // The Tube EQ's High Freq selector became the delivered unit's six positions
        // (Traven's call: 3, 5, 8, 10, 12 and 16 kHz). Every parameter in this golden sound is
        // set 37 % along its range, so the shorter selector names a different frequency than
        // the old seven-position one did; the sound is meant to be his from here on. Projects
        // are migrated by `project_io` (`PULT_HIGH_FREQ_VERSION`).
        // 0.5.4: the Tube EQ gained the delivery-match all-pass (15 more samples of latency,
        // the measured difference from the delivered plug-in). Its linear response is now the
        // delivered one, so the checksum moves on purpose; when it is off (Mode 0) the sound is
        // bit-identical to every build before this one.
        (FxKind::PultEq, 0x600a_403c_a900_d4a7),
    ];

    fn golden_mix(i: usize) -> (f32, f32) {
        let t = i as f32 / SR;
        let l = 0.4 * (TAU * 220.0 * t).sin() + 0.2 * (TAU * 1234.0 * t).sin();
        let r = 0.35 * (TAU * 330.0 * t).sin() + 0.15 * (TAU * 2711.0 * t).sin();
        (l, r)
    }

    /// The parameters the golden build played: each existing parameter 37% along its range,
    /// then the few settings the old checksums were taken with. The Oversampling parameter is
    /// forced off, so this pins the unchanged 1x sound of the effects being extended too.
    fn golden_params(kind: FxKind) -> [f32; MAX_FX_PARAMS] {
        let old_len = match kind {
            FxKind::Compressor => 5,
            FxKind::Overdrive => 4,
            // The two tempo-sync settings were appended to the delay, so its golden sound is
            // the five-parameter one (and sync defaults to off).
            FxKind::Delay => 5,
            _ => kind.params().len(),
        };
        let mut p = kind.defaults();
        for (i, info) in kind.params().iter().enumerate().take(old_len) {
            p[i] = info.min + (info.max - info.min) * 0.37;
        }
        for (i, info) in kind.params().iter().enumerate() {
            if info.name == "Oversampling" {
                p[i] = 0.0;
            }
            // Auto Gain is appended; the golden sound is the effect as it was without it.
            if info.name == AUTO_GAIN_PARAM.name {
                p[i] = 0.0;
            }
        }
        // Q27: the appended input/output trims are appended too; the golden sound is the one
        // before them, so they must be neutral (they are set 37 % along otherwise).
        let (io_in, io_out) = kind.io_gains();
        for k in [io_in, io_out].into_iter().flatten() {
            p[k] = 0.0;
        }
        match kind {
            FxKind::Delay => {
                p[0] = 40.0;
                p[1] = 0.5;
                p[2] = 5_000.0;
                p[3] = 0.3;
                p[4] = 0.6;
            }
            FxKind::Filter => {
                p[0] = 800.0;
                p[1] = 2.0;
                p[2] = 1.0;
            }
            FxKind::Limiter => {
                p[0] = 6.0;
                p[1] = -3.0;
                p[2] = 50.0;
            }
            _ => {}
        }
        kind.clamp_params(p)
    }

    fn golden_checksum(kind: FxKind, params: [f32; MAX_FX_PARAMS]) -> u64 {
        let mut fx = Fx::new(kind, params, false, SR);
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for i in 0..9_600 {
            let (l, r) = golden_mix(i);
            let (a, b) = fx.process(l, r);
            for v in [a, b] {
                // Quantised to 16 bits before hashing. The exact bit pattern of a computed f32
                // depends on the CPU's FMA contraction and libm rounding, so a raw-bits hash
                // only matches on the architecture that produced it — which is why this test was
                // red on CI and green locally. 16 bits is ~-90 dBFS, far finer than any
                // unintended sound change we would want to catch.
                let q = (v.clamp(-1.0, 1.0) * 32_768.0).round() as i64;
                h ^= q as u64;
                h = h.wrapping_mul(0x100_0000_01b3);
            }
        }
        h
    }

    #[test]
    fn the_effects_that_were_not_extended_sound_exactly_as_before() {
        for (kind, want) in GOLDEN {
            let got = golden_checksum(kind, golden_params(kind));
            assert_eq!(
                got, want,
                "{kind:?} changed: its output no longer matches the previous build (got {got:#x}, want {want:#x})"
            );
        }
    }

    /// The null test for old projects, after Auto Gain was appended: the parameter arrays a
    /// project saved before it existed (the old lengths) go through the same
    /// [`FxKind::migrate_params`] the project loader uses, the appended switch lands at its
    /// default 0, and the output is the previous build's, sample for sample (16-bit quantised
    /// checksums: the values the effects put out before Auto Gain was added).
    #[test]
    fn old_projects_load_with_auto_gain_off_and_sound_identical() {
        for (kind, old_len, want) in [
            (
                FxKind::ChannelEq,
                crate::eq::BAND_PARAMS,
                0xfe37_88ee_7a29_b3d9u64,
            ),
            (
                FxKind::MultiEq,
                crate::eq::BAND_PARAMS,
                0xfe37_88ee_7a29_b3d9,
            ),
            (FxKind::Compressor, 6, 0xe61b_bd33_b2ab_e550),
            (FxKind::MultiComp, 13, 0x4e84_b0d7_18a1_5cf1),
            (FxKind::Gate, 5, 0xed63_51ba_618b_844e),
            (FxKind::Limiter, 3, 0x7117_753b_d493_5bb7),
        ] {
            let auto = kind
                .auto_gain_param()
                .unwrap_or_else(|| panic!("{kind:?} has no Auto Gain parameter"));
            assert_eq!(kind.params()[auto].name, "Auto Gain");
            assert_eq!(kind.params()[auto].default, 0.0, "{kind:?}");
            let old = golden_params(kind)[..old_len].to_vec();
            let migrated = kind.migrate_params(&old);
            assert_eq!(migrated[auto], 0.0, "{kind:?}: auto gain came on by itself");
            assert_eq!(
                golden_checksum(kind, migrated),
                want,
                "{kind:?}'s old project no longer sounds as it did"
            );
        }
        // The effects without the feature did not gain a parameter.
        for kind in [FxKind::Reverb, FxKind::Delay, FxKind::Amp] {
            assert_eq!(kind.auto_gain_param(), None, "{kind:?}");
        }
    }

    /// The measured level correction: a tone into the compressor with 12 dB of gain reduction,
    /// with Auto Gain on, comes out at the level it went in; with it off it comes out 12 dB
    /// down (the number the brief asks for). Runs the effect for several seconds so the
    /// seconds-range make-up has settled, and measures the last second.
    #[test]
    fn a_compressed_tone_with_auto_gain_comes_back_to_its_input_level() {
        // A 100 Hz tone at -20 dBFS peak. 4:1 over a -36 dB threshold is 12 dB of reduction;
        // the test's 1 ms attack and 1 s release make it steady (the stock 10 ms/120 ms pair
        // lets the reduction follow the waveform, which is real but not what this measures).
        let tone = sine(100.0, 6.0, 0.1);
        let level = |x: &[f32]| 20.0 * rms(&x[x.len() - 48_000..]).log10();
        let input_db = level(&tone);
        let params = |auto: f32| {
            let mut p = FxKind::Compressor.defaults();
            p[0] = -36.0;
            p[1] = 4.0;
            p[2] = 1.0;
            p[3] = 1000.0;
            p[4] = 0.0;
            p[6] = auto;
            p
        };
        let mut off = Fx::new(FxKind::Compressor, params(0.0), false, SR);
        let out_off = run(&mut off, &tone);
        let off_db = level(&out_off);
        assert!(
            (input_db - off_db - 12.0).abs() < 1.0,
            "auto gain off: {:.2} dB in, {:.2} dB out",
            input_db,
            off_db
        );
        assert_eq!(off.auto_gain_db(), 0.0);
        assert!(
            (off.reduction_db() - 12.0).abs() < 0.5,
            "the test's gain reduction is {:.2} dB, not 12",
            off.reduction_db()
        );
        let mut on = Fx::new(FxKind::Compressor, params(1.0), false, SR);
        let out_on = run(&mut on, &tone);
        let on_db = level(&out_on);
        assert!(
            (on_db - input_db).abs() < 1.0,
            "auto gain on: {:.2} dB in, {:.2} dB out (make-up {:.2} dB)",
            input_db,
            on_db,
            on.auto_gain_db()
        );
        // The make-up it found is the reduction it removed: about +12 dB.
        let makeup = on.auto_gain_db();
        assert!(
            (makeup - 12.0).abs() < 1.0,
            "auto gain made up {makeup:.2} dB"
        );
        println!(
            "Auto Gain: input {input_db:.2} dBFS, off {off_db:.2} dBFS ({:.2} dB down), \
             on {on_db:.2} dBFS (make-up {makeup:.2} dB)",
            input_db - off_db
        );
    }

    /// A gate's closed spans must not wind Auto Gain up: the drop from a shut gate is the
    /// gate's own work, so the make-up holds while it is shut instead of climbing towards the
    /// limit and boosting the next passage that opens it.
    #[test]
    fn auto_gain_on_a_gate_holds_while_the_gate_is_shut() {
        // A tone 30 dB below the threshold, so the gate stays shut for the whole test; a
        // 30 dB range leaves the output above the measurement's silence floor, which is the
        // case that used to climb (a silent output is already frozen by the engine).
        let quiet = sine(100.0, 4.0, 10f32.powf(-46.0 / 20.0));
        let params = |auto: f32| {
            let mut p = FxKind::Gate.defaults();
            p[0] = -16.0; // threshold
            p[1] = -30.0; // range
            if let Some(i) = FxKind::Gate.auto_gain_param() {
                p[i] = auto;
            }
            p
        };
        let mut gate = Fx::new(FxKind::Gate, params(1.0), false, SR);
        let out = run(&mut gate, &quiet);
        // The gate is shut at the end of the run; its gain reduction is the range.
        assert!(
            gate.reduction_db() > 20.0,
            "the test's gate is not shut ({:.1} dB of reduction)",
            gate.reduction_db()
        );
        let makeup = gate.auto_gain_db();
        assert!(
            makeup.abs() < 1.0,
            "a shut gate wound the auto gain to {makeup:.2} dB"
        );
        // And it did not lift the closed floor either: the output stays the range down.
        let level = |x: &[f32]| 20.0 * rms(&x[x.len() - 48_000..]).log10();
        let in_db = level(&quiet);
        let out_db = level(&out);
        assert!(
            (in_db - out_db - 30.0).abs() < 2.0,
            "closed gate: {in_db:.2} dB in, {out_db:.2} dB out"
        );
    }

    #[test]
    fn oversampling_is_a_real_parameter_on_the_nonlinear_effects() {
        assert_eq!(OVERSAMPLING_NAMES, ["Off", "2×", "4×", "8×", "16×"]);
        for kind in [FxKind::Overdrive, FxKind::Compressor] {
            let info = kind
                .params()
                .iter()
                .find(|i| i.name == "Oversampling")
                .unwrap_or_else(|| panic!("{kind:?} has no Oversampling parameter"));
            assert_eq!(info.min, 0.0);
            assert_eq!(info.max, 4.0);
            assert_eq!(info.default, 0.0);
        }
        assert_eq!(oversampling_factor(0.0), 1);
        assert_eq!(oversampling_factor(1.0), 2);
        assert_eq!(oversampling_factor(2.0), 4);
        assert_eq!(oversampling_factor(3.0), 8);
        assert_eq!(oversampling_factor(4.0), 16);
        assert_eq!(oversampling_factor(f32::NAN), 1);
        // An untouched effect has none.
        assert!(FxKind::Reverb
            .params()
            .iter()
            .all(|i| i.name != "Oversampling"));
    }

    #[test]
    fn oversampling_reports_a_latency_that_the_delay_compensation_makes_up_for() {
        let sr = SR;
        // The parameter is 0..=4 and every position is a real factor with a real delay; this
        // is the table the app's PDC reads (`latency_samples_with` and the same helper).
        let table = oversampling_latencies(sr);
        println!("H4 oversampling latency at {sr} Hz (parameter 0..=4, samples): {table:?}");
        for (kind, opt_index) in [(FxKind::Overdrive, 4usize), (FxKind::Compressor, 5)] {
            let off = Fx::new(kind, kind.defaults(), false, sr);
            assert_eq!(off.latency_samples(), 0, "{kind:?} off");
            assert_eq!(kind.latency_samples_with(&kind.defaults(), sr), 0);
            let mut last = 0;
            for (mode, factor) in [(1.0f32, 2usize), (2.0, 4), (3.0, 8), (4.0, 16)] {
                let mut p = kind.defaults();
                p[opt_index] = mode;
                let fx = Fx::new(kind, p, false, sr);
                let latency = fx.latency_samples();
                assert_eq!(latency, oversampling_latency(mode, sr), "{kind:?}");
                assert_eq!(latency, table[mode as usize], "{kind:?}");
                assert_eq!(oversampling_factor(mode), factor, "{kind:?}");
                assert!(latency > 0, "{kind:?} {factor}x");
                assert!(latency > last, "{kind:?} {factor}x: {latency} vs {last}");
                last = latency;
                // The static kind+params report the same number (the app's PDC uses it).
                assert_eq!(kind.latency_samples_with(&p, sr), latency);
                // A bypassed effect adds no delay and no oversampling.
                let off = Fx::new(kind, p, true, sr);
                assert_eq!(off.latency_samples(), 0, "{kind:?} bypassed");
            }
            println!(
                "H4 {kind:?}: instance and static latency agree for 2x/4x/8x/16x ({} samples at 16x)",
                table[4]
            );
        }
        // The higher modes are the later ones, and the factor list is monotonic.
        assert_eq!(table[0], 0);
        assert!(table.windows(2).all(|w| w[1] > w[0]), "{table:?}");
        for v in 1..=4 {
            assert_eq!(table[v], oversampling_latency(v as f32, sr));
        }
    }

    #[test]
    fn oversampling_keeps_the_dry_and_wet_paths_aligned_for_a_null_test() {
        // The Overdrive at 100% dry passes its input, delayed by exactly the oversampling
        // latency, so a delay-compensated dry copy nulls against it.
        for (mode, factor) in [(1.0f32, 2usize), (2.0, 4), (3.0, 8), (4.0, 16)] {
            let mut p = FxKind::Overdrive.defaults();
            p[4] = mode;
            p[3] = 0.0; // Mix: fully dry
            let mut fx = Fx::new(FxKind::Overdrive, p, false, SR);
            let latency = fx.latency_samples();
            assert!(latency > 0);
            let mut pdc = Pdc::new(latency, 0);
            let tone = sine(997.0, 0.5, 0.25);
            let mut worst = 0f32;
            for (i, x) in tone.iter().enumerate() {
                let wet = fx.process(*x, *x);
                let dry = pdc.delay_before(*x, *x);
                if i > 8_000 {
                    worst = worst.max((wet.0 - dry.0).abs()).max((wet.1 - dry.1).abs());
                }
            }
            println!(
                "H4 overdrive null at reported latency, {factor}x: {latency} samples, worst |wet-dry| {worst:.3e}"
            );
            assert!(worst < 1e-6, "{factor}x: misaligned by {worst}");
        }
        // A compressor whose ratio is 1:1 is a clean delay: the same null holds.
        for (mode, factor) in [(1.0f32, 2usize), (2.0, 4), (3.0, 8), (4.0, 16)] {
            let mut p = FxKind::Compressor.defaults();
            p[1] = 1.0; // Ratio 1:1: no compression
            p[5] = mode;
            let mut fx = Fx::new(FxKind::Compressor, p, false, SR);
            let latency = fx.latency_samples();
            let mut pdc = Pdc::new(latency, 0);
            let tone = sine(997.0, 0.4, 0.25);
            let mut worst = 0f32;
            for (i, x) in tone.iter().enumerate() {
                let wet = fx.process(*x, *x);
                let dry = pdc.delay_before(*x, *x);
                if i > 8_000 {
                    worst = worst.max((wet.0 - dry.0).abs());
                }
            }
            // The four-stage cascade's passband ripple is a little larger than the one- and
            // two-stage ones, but still far below anything audible: the paths are aligned.
            let tolerance = if factor == 16 { 4e-4 } else { 1e-4 };
            println!(
                "H4 compressor null at reported latency, {factor}x: {latency} samples, worst |wet-dry| {worst:.3e} (tolerance {tolerance:.0e})"
            );
            assert!(worst < tolerance, "{factor}x compressor: {worst}");
        }
    }

    /// The amplitude of the sine at `hz` in `x` (a one-bin DFT at `sr`).
    fn tone_amp_at(x: &[f32], hz: f32, sr: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, v) in x.iter().enumerate() {
            let a = TAU * hz * i as f32 / sr;
            re += v * a.cos();
            im -= v * a.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len().max(1) as f32
    }

    /// The sum of the amplitudes at the frequencies where the harmonics of `hz` fold back
    /// (harmonics above Nyquist) in `x`, relative to the fundamental.
    fn alias_floor_at(x: &[f32], hz: f32, sr: f32) -> f32 {
        let mut alias = 0.0f32;
        let mut used = Vec::new();
        for k in 2..60 {
            let f = k as f32 * hz;
            if f <= sr * 0.5 {
                continue;
            }
            let mut folded = f % sr;
            if folded > sr * 0.5 {
                folded = sr - folded;
            }
            if !(20.0..=sr * 0.5 - 20.0).contains(&folded) {
                continue;
            }
            // Skip a folding point that a real harmonic already occupies: the alias is
            // buried under it and the measurement would not be about aliasing.
            let near_harmonic = (1..60)
                .map(|j| j as f32 * hz)
                .filter(|h| *h <= sr * 0.5)
                .any(|h| (h - folded).abs() < 120.0);
            if near_harmonic {
                continue;
            }
            used.push(folded);
        }
        used.sort_by(|a, b| a.total_cmp(b));
        used.dedup_by(|a, b| (*a - *b).abs() < 1.0);
        for f in used {
            alias += tone_amp_at(x, f, sr);
        }
        alias / tone_amp_at(x, hz, sr).max(1e-9)
    }

    fn alias_floor(x: &[f32], hz: f32) -> f32 {
        alias_floor_at(x, hz, SR)
    }

    #[test]
    fn oversampling_lowers_the_alias_floor_of_the_drive() {
        // 7.013 kHz: almost all of its harmonics above Nyquist fold onto empty frequencies,
        // so what is left there is aliasing.
        let hz = 7_013.0f32;
        let input = sine(hz, 0.6, 0.9);
        let floor = |mode: f32| {
            let mut p = FxKind::Overdrive.defaults();
            p[0] = 30.0; // Drive
            p[1] = 16_000.0; // Tone out of the way
            p[2] = 0.0; // Level
            p[3] = 1.0; // Mix: fully wet
            p[4] = mode;
            let mut fx = Fx::new(FxKind::Overdrive, p, false, SR);
            let out = run(&mut fx, &input);
            alias_floor(&out[8_000..], hz)
        };
        let off = floor(0.0);
        let floors = [
            ("2×", floor(1.0)),
            ("4×", floor(2.0)),
            ("8×", floor(3.0)),
            ("16×", floor(4.0)),
        ];
        println!("alias floor: Off {off:.3e}, {floors:?}");
        let [two, four, eight, sixteen] = floors.map(|(_, v)| v);
        assert!(off > 0.1, "no aliasing to measure: {off}");
        // A clear drop and, from then on, a monotonic improvement with every factor: each
        // stage removes the images of the stage below, so the aliases only get quieter.
        assert!(two < off * 0.5, "2x: {off} -> {two}");
        assert!(four < off * 0.32, "4x: {off} -> {four}");
        assert!(eight < off * 0.2, "8x: {off} -> {eight}");
        assert!(sixteen < off * 0.15, "16x: {off} -> {sixteen}");
        assert!(four < two, "4x {four} vs 2x {two}");
        assert!(eight < four, "8x {eight} vs 4x {four}");
        assert!(sixteen < eight, "16x {sixteen} vs 8x {eight}");
        // The fundamental is unchanged: oversampling fixes what folds back, not the tone.
        let fundamental = |mode: f32| {
            let mut p = FxKind::Overdrive.defaults();
            p[0] = 30.0;
            p[1] = 16_000.0;
            p[2] = 0.0;
            p[3] = 1.0;
            p[4] = mode;
            let mut fx = Fx::new(FxKind::Overdrive, p, false, SR);
            tone_amp(&run(&mut fx, &input)[8_000..], hz)
        };
        let a = fundamental(0.0);
        for (mode, factor) in [(1.0f32, 2), (2.0, 4), (3.0, 8), (4.0, 16)] {
            let b = fundamental(mode);
            assert!((b / a - 1.0).abs() < 0.1, "{factor}x: {a} {b}");
        }
    }

    #[test]
    fn the_eq_dynamics_and_oversampling_do_not_allocate_while_playing() {
        use crate::eq::field;
        let mut eq = FxKind::ChannelEq.defaults();
        eq[crate::eq::index(0, field::DYN_RANGE)] = -12.0;
        eq[crate::eq::index(0, field::DYN_THRESHOLD)] = -30.0;
        let mut eq = Fx::new(FxKind::ChannelEq, eq, false, SR);
        let mut p = FxKind::Overdrive.defaults();
        p[4] = 4.0; // 16x
        let mut drive = Fx::new(FxKind::Overdrive, p, false, SR);
        let mut p = FxKind::Compressor.defaults();
        p[5] = 4.0; // 16x
        let mut comp = Fx::new(FxKind::Compressor, p, false, SR);
        // Warm the filter memories up first.
        for i in 0..2_000 {
            let x = 0.5 * (TAU * 440.0 * i as f32 / SR).sin();
            eq.process(x, x);
            drive.process(x, x);
            comp.process(x, x);
        }
        assert_no_alloc::assert_no_alloc(|| {
            for i in 0..2_000 {
                let x = 0.5 * (TAU * 440.0 * i as f32 / SR).sin();
                eq.process(x, x);
                drive.process(x, x);
                comp.process(x, x);
            }
        });
        println!("H4 assert_no_alloc: 2000 samples at 16x on the drive and compressor passed");
    }

    #[test]
    fn switching_the_oversampling_factor_on_the_audio_thread_does_not_allocate() {
        // Automation can move the Oversampling parameter, so `set_mode` (which redesigns the
        // half-bands in place) runs on the audio thread: it must not allocate even at 16x.
        let mut p = FxKind::Overdrive.defaults();
        p[0] = 20.0;
        let mut drive = Fx::new(FxKind::Overdrive, p, false, SR);
        let mut comp = Fx::new(FxKind::Compressor, p, false, SR);
        for i in 0..2_000 {
            let x = 0.5 * (TAU * 440.0 * i as f32 / SR).sin();
            drive.process(x, x);
            comp.process(x, x);
        }
        assert_no_alloc::assert_no_alloc(|| {
            for (i, mode) in [4.0f32, 1.0, 2.0, 3.0, 0.0, 4.0].into_iter().enumerate() {
                drive.set_param(4, mode);
                comp.set_param(5, mode);
                for k in 0..200 {
                    let x = 0.5 * (TAU * (440.0 + i as f32) * (k as f32) / SR).sin();
                    drive.process(x, x);
                    comp.process(x, x);
                }
            }
        });
        println!("H4 assert_no_alloc: switching Off/2x/4x/8x/16x (twice) while playing passed");
    }

    #[test]
    fn oversampling_off_is_still_exactly_the_unoversampled_drive() {
        // The same checksum as the previous build, without going through migrate.
        let drive = golden_checksum(FxKind::Overdrive, golden_params(FxKind::Overdrive));
        let mut p = golden_params(FxKind::Overdrive);
        p[4] = 0.0;
        assert_eq!(golden_checksum(FxKind::Overdrive, p), drive);
        // And the compressor.
        let comp = golden_checksum(FxKind::Compressor, golden_params(FxKind::Compressor));
        let mut p = golden_params(FxKind::Compressor);
        p[5] = 0.0;
        assert_eq!(golden_checksum(FxKind::Compressor, p), comp);
    }

    #[test]
    fn an_oversampled_compressor_still_compresses() {
        let mut p = FxKind::Compressor.defaults();
        p[0] = -20.0;
        p[1] = 4.0;
        p[2] = 1.0;
        p[3] = 50.0;
        p[5] = 1.0; // 2x
        let mut fx = Fx::new(FxKind::Compressor, p, false, SR);
        let loud = sine(440.0, 1.0, 0.8);
        let out = run(&mut fx, &loud);
        let reduction = 20.0 * (rms(&loud[30_000..]) / rms(&out[30_000..])).log10();
        assert!((reduction - 13.5).abs() < 2.0, "{reduction}");
        assert!(fx.reduction_db() > 8.0);
    }

    #[test]
    fn delay_compensation_lines_delay_exactly() {
        let mut pdc = Pdc::new(10, 25);
        assert_eq!(pdc.lengths(), (10, 25));
        assert!(!pdc.is_empty() && Pdc::new(0, 0).is_empty());
        let mut a = Vec::new();
        let mut b = Vec::new();
        for i in 0..80 {
            let x = if i == 3 { 1.0 } else { 0.0 };
            a.push(pdc.delay_before(x, -x).0);
            b.push(pdc.delay_after(x, -x).1);
        }
        assert_eq!(a.iter().position(|v| *v == 1.0), Some(13));
        assert_eq!(b.iter().position(|v| *v == -1.0), Some(28));
        let mut none = Pdc::new(0, 0);
        assert_eq!(none.delay_before(0.5, 0.25), (0.5, 0.25));
        assert_eq!(Pdc::new(usize::MAX, 0).lengths().0, 192_000);
    }

    /// Q27: every stock dynamics/EQ that lacked an input or output trim has one, appended
    /// after its old parameters (so no saved index or automation lane moved), with the agreed
    /// ranges.
    #[test]
    fn the_appended_input_and_output_trims_are_last_and_in_range() {
        for (kind, want_in, want_out) in [
            (FxKind::ChannelEq, true, true),
            (FxKind::MultiEq, true, true),
            (FxKind::Compressor, true, false),
            (FxKind::MultiComp, true, true),
            (FxKind::Gate, true, true),
            (FxKind::Limiter, false, true),
            (FxKind::Opto2a, true, false),
            (FxKind::BusVca, true, false),
            (FxKind::ClassicVca, true, false),
            (FxKind::GraphicEq, true, true),
            (FxKind::Chorus, true, true),
            (FxKind::Phaser, true, true),
            (FxKind::Flanger, true, true),
            (FxKind::Delay, true, true),
            (FxKind::Reverb, true, true),
            (FxKind::ColourVerb, true, true),
            (FxKind::SilkVerb, true, true),
            (FxKind::Amp, true, true),
            (FxKind::Overdrive, true, true),
            (FxKind::Filter, true, true),
        ] {
            let (i, o) = kind.io_gains();
            assert_eq!(i.is_some(), want_in, "{kind:?} input");
            assert_eq!(o.is_some(), want_out, "{kind:?} output");
            if let Some(i) = i {
                let info = kind.params()[i];
                assert_eq!(info.name, "Input", "{kind:?}");
                assert_eq!((info.min, info.max, info.default), (-30.0, 30.0, 0.0));
                assert!(i > kind.params().len() - 4, "{kind:?}: appended last");
            }
            if let Some(o) = o {
                let info = kind.params()[o];
                assert_eq!(info.name, "Output", "{kind:?}");
                assert_eq!((info.min, info.max, info.default), (-20.0, 20.0, 0.0));
                assert!(o > kind.params().len() - 4, "{kind:?}: appended last");
            }
        }
        // The older units already had both and keep their own (not duplicated centrally).
        for kind in [FxKind::Fet76, FxKind::ConsoleEq, FxKind::PultEq] {
            let names: Vec<&str> = kind.params().iter().map(|p| p.name).collect();
            assert!(names.contains(&"Input") && names.contains(&"Output"), "{kind:?}");
            assert_eq!(kind.io_gains(), (None, None), "{kind:?} is not doubled");
        }
        // No saved index moved: the old parameters keep their places.
        assert_eq!(FxKind::Compressor.params()[4].name, "Make-up");
        assert_eq!(FxKind::Limiter.params()[0].name, "Gain");
        assert_eq!(FxKind::MultiComp.params()[14].name, "Low Mute");
        assert_eq!(FxKind::ChannelEq.auto_gain_param(), Some(crate::eq::AUTO_GAIN));
        assert_eq!(crate::eq::AUTO_GAIN, 133, "the EQ's old indices are untouched");
    }

    /// Q33: every stock unit that processes audio carries an input and an output stage —
    /// appended, or a faceplate control that is that stage on the older hardware units. A new
    /// processing unit that forgets both fails here.
    #[test]
    fn every_stock_processing_unit_carries_both_a_input_and_an_output() {
        for kind in FxKind::ALL {
            if kind == FxKind::Plugin {
                continue; // a hosted plug-in brings its own I/O
            }
            let (i, o) = kind
                .io_pair()
                .unwrap_or_else(|| panic!("{kind:?} has no I/O pair"));
            assert!(i < kind.params().len(), "{kind:?}: input index");
            assert!(o < kind.params().len(), "{kind:?}: output index");
        }
    }

    /// Q27/Q33: the trims are real, not just parameters — +6 dB at the output measures +6 dB
    /// on the unit's own output, and +6 dB at the input likewise.
    #[test]
    fn six_db_of_output_gain_is_six_db_measured_and_input_gain_is_too() {
        let kind = FxKind::ChannelEq;
        let (i, o) = kind.io_gains();
        let base = kind.defaults();
        let mut with_out = base;
        with_out[o.unwrap()] = 6.0;
        let mut with_in = base;
        with_in[i.unwrap()] = 6.0;
        let level = |kind: FxKind, mut fx: Fx| {
            let mut acc = 0.0f64;
            let mut n = 0usize;
            for k in 0..4_800 {
                let t = k as f32 / 48_000.0;
                let x = (std::f32::consts::TAU * 1_000.0 * t).sin() * 0.1;
                let (l, _) = fx.process(x, x);
                acc += f64::from(l) * f64::from(l);
                n += 1;
            }
            (acc / n as f64).sqrt() as f32
        };
        let dry = level(kind, Fx::new(kind, base, false, 48_000.0));
        let out = level(kind, Fx::new(kind, with_out, false, 48_000.0));
        let inp = level(kind, Fx::new(kind, with_in, false, 48_000.0));
        let db = |a: f32, b: f32| 20.0 * (a / b).log10();
        assert!(
            (db(out, dry) - 6.0).abs() < 0.05,
            "output trim: {:.2} dB",
            db(out, dry)
        );
        assert!(
            (db(inp, dry) - 6.0).abs() < 0.05,
            "input trim: {:.2} dB",
            db(inp, dry)
        );
        // The analog Graphic 560's appended trims go through the same boundary.
        let g = FxKind::GraphicEq;
        let (gi, go) = g.io_gains();
        let mut flat = g.defaults();
        flat[gi.unwrap()] = 6.0;
        let mut boosted = g.defaults();
        boosted[go.unwrap()] = 6.0;
        let dry = level(g, Fx::new(g, g.defaults(), false, 48_000.0));
        let fin = level(g, Fx::new(g, flat, false, 48_000.0));
        let fout = level(g, Fx::new(g, boosted, false, 48_000.0));
        assert!((db(fin, dry) - 6.0).abs() < 0.05, "Graphic input: {:.2}", db(fin, dry));
        assert!((db(fout, dry) - 6.0).abs() < 0.05, "Graphic output: {:.2}", db(fout, dry));
        // Q33: the Chorus' appended output trim, measured on a dry mix (Mix = 0).
        let c = FxKind::Chorus;
        let (ci, co) = c.io_gains();
        let mut flat = c.defaults();
        flat[2] = 0.0; // Mix = dry, so only the trim changes the level
        let mut boost_out = flat;
        boost_out[co.unwrap()] = 6.0;
        let mut boost_in = flat;
        boost_in[ci.unwrap()] = 6.0;
        let dry = level(c, Fx::new(c, flat, false, 48_000.0));
        let loud_out = level(c, Fx::new(c, boost_out, false, 48_000.0));
        let loud_in = level(c, Fx::new(c, boost_in, false, 48_000.0));
        assert!(
            (db(loud_out, dry) - 6.0).abs() < 0.05,
            "Chorus output trim: {:.2} dB",
            db(loud_out, dry)
        );
        assert!(
            (db(loud_in, dry) - 6.0).abs() < 0.05,
            "Chorus input trim: {:.2} dB",
            db(loud_in, dry)
        );
    }
}
