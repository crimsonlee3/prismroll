//! Pitch Correction: real-time automatic tuning (Logic's Pitch Correction, the Auto-Tune kind).
//!
//! Two parts, both cheap enough to sit on many tracks:
//!
//! - **Tracking.** The input (mono sum) is low-passed and decimated to about 12 kHz, and every
//!   hop (about 5–8 ms) YIN finds the period on a short window: the cumulative-mean-normalised
//!   difference function, its first dip under a threshold, refined with a parabola. Quiet or
//!   unpitched frames (breaths, consonants) are left alone.
//! - **Shifting.** A pitch-synchronous delay line: the read head moves at the shift ratio
//!   through the recent input, and when it drifts out of its window it jumps by whole periods
//!   of the sung note and crossfades over one period. Because the jump is a whole number of
//!   periods, the two heads read the same part of the waveform and the splice does not click;
//!   the formants stay where they were for the small shifts tuning makes. Latency is about two
//!   periods of the voice (10–25 ms), less in Low Latency mode.
//!
//! The target is the nearest note of the chosen key and scale (minus the bypassed notes), at
//! the reference tuning plus Detune. Response (retune speed) glides the correction there;
//! Humanize slows it on held notes so they keep their life; Flex-Tune leaves expressive bends
//! that are far from any note alone. Nothing here allocates after `new`.

use crate::fx::{Biquad, ParamInfo, Shape};
use crate::MAX_FX_PARAMS;
use std::sync::atomic::{AtomicU32, Ordering};

/// The controls, in the order the window shows them.
pub mod idx {
    /// The key's root, 0 = C … 11 = B.
    pub const ROOT: usize = 0;
    /// The scale (see [`super::SCALES`]).
    pub const SCALE: usize = 1;
    /// The voice: 0 Soprano, 1 Alto, 2 Tenor, 3 Low Male (the range the tracker scans; Logic's
    /// Normal is Tenor, its Low is Low Male).
    pub const VOICE: usize = 2;
    /// Retune speed: how long the correction takes to reach the note, in ms (0 = hard tune).
    pub const RESPONSE: usize = 3;
    /// Detune: an offset of the target notes, in cents.
    pub const DETUNE: usize = 4;
    /// Reference tuning, in cents from A = 440 Hz (Logic's Ref. Pitch).
    pub const REF_PITCH: usize = 5;
    /// Humanize: held notes are corrected more slowly (0–100 %).
    pub const HUMANIZE: usize = 6;
    /// Flex-Tune: how far from a note the voice may wander before it is pulled (0–100 %).
    pub const FLEX: usize = 7;
    /// Transpose the whole output, in semitones.
    pub const TRANSPOSE: usize = 8;
    /// Wet / dry, 0–100 %.
    pub const MIX: usize = 9;
    /// Low Latency for tracking (0 off, 1 on).
    pub const LOW_LATENCY: usize = 10;
    /// The notes left uncorrected: one bit per pitch class, bit 0 = C.
    pub const BYPASS_MASK: usize = 11;
    /// The output trim, in dB.
    pub const OUTPUT: usize = 12;
    /// Formant shift, in semitones (0 keeps the singer's own; Low Latency mode has none).
    pub const FORMANT: usize = 13;
    /// How many parameters.
    pub const COUNT: usize = 14;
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

/// The controls.
pub const PARAMS: [ParamInfo; idx::COUNT] = [
    p("Root", 0.0, 11.0, 0.0, ""),
    p("Scale", 0.0, (SCALES.len() - 1) as f32, 0.0, ""),
    p("Voice", 0.0, 3.0, 2.0, ""),
    p("Response", 0.0, 400.0, 20.0, "ms"),
    p("Detune", -100.0, 100.0, 0.0, "ct"),
    p("Ref. Pitch", -50.0, 50.0, 0.0, "ct"),
    p("Humanize", 0.0, 100.0, 0.0, "%"),
    p("Flex-Tune", 0.0, 100.0, 0.0, "%"),
    p("Transpose", -12.0, 12.0, 0.0, "st"),
    p("Mix", 0.0, 100.0, 100.0, "%"),
    p("Low Latency", 0.0, 1.0, 0.0, ""),
    p("Bypass Notes", 0.0, 4095.0, 0.0, ""),
    p("Output", -12.0, 12.0, 0.0, "dB"),
    p("Formant", -6.0, 6.0, 0.0, "st"),
];

/// The voices' names and the pitch range each one scans (Hz).
pub const VOICES: [(&str, f32, f32); 4] = [
    ("Soprano", 175.0, 1400.0),
    ("Alto", 125.0, 1050.0),
    ("Tenor", 90.0, 800.0),
    ("Low Male", 60.0, 520.0),
];

fn voice(pr: &[f32; MAX_FX_PARAMS]) -> (f32, f32) {
    let v = VOICES[(pr[idx::VOICE].round().max(0.0) as usize).min(VOICES.len() - 1)];
    (v.1, v.2)
}

/// The longest grain half, in periods, and the most a formant shift stretches a grain read.
const GRAIN_MAX: f32 = 1.25;
const FORMANT_MAX: f32 = 1.414_214;

/// The scales, as twelve-bit masks of the notes in them (bit 0 = the root).
pub const SCALES: [(&str, u16); 13] = [
    ("Chromatic", 0xFFF),
    ("Major", mask(&[0, 2, 4, 5, 7, 9, 11])),
    ("Minor", mask(&[0, 2, 3, 5, 7, 8, 10])),
    ("Harmonic Minor", mask(&[0, 2, 3, 5, 7, 8, 11])),
    ("Melodic Minor", mask(&[0, 2, 3, 5, 7, 9, 11])),
    ("Dorian", mask(&[0, 2, 3, 5, 7, 9, 10])),
    ("Phrygian", mask(&[0, 1, 3, 5, 7, 8, 10])),
    ("Lydian", mask(&[0, 2, 4, 6, 7, 9, 11])),
    ("Mixolydian", mask(&[0, 2, 4, 5, 7, 9, 10])),
    ("Locrian", mask(&[0, 1, 3, 5, 6, 8, 10])),
    ("Major Pentatonic", mask(&[0, 2, 4, 7, 9])),
    ("Minor Pentatonic", mask(&[0, 3, 5, 7, 10])),
    ("Blues", mask(&[0, 3, 5, 6, 7, 10])),
];

const fn mask(notes: &[u8]) -> u16 {
    let mut m = 0u16;
    let mut i = 0;
    while i < notes.len() {
        m |= 1 << notes[i];
        i += 1;
    }
    m
}

/// The pitch classes (bit 0 = C) a key, scale and bypass mask leave as targets.
pub fn allowed_notes(root: usize, scale: usize, bypass: u16) -> u16 {
    let m = SCALES[scale.min(SCALES.len() - 1)].1;
    let root = root % 12;
    let rotated = ((m << root) | (m >> (12 - root))) & 0xFFF;
    rotated & !bypass & 0xFFF
}

/// The nearest allowed note to `midi` (a fractional MIDI note), or `None` if none is allowed.
pub fn nearest_note(midi: f32, allowed: u16) -> Option<f32> {
    if allowed == 0 || !midi.is_finite() {
        return None;
    }
    let base = midi.round() as i32;
    let mut best: Option<(f32, i32)> = None;
    for k in -6..=6 {
        let n = base + k;
        if allowed & (1 << n.rem_euclid(12)) != 0 {
            let d = (n as f32 - midi).abs();
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, n));
            }
        }
    }
    best.map(|(_, n)| n as f32)
}

/// The decimated tracker's rate, roughly.
const TRACK_RATE: f32 = 12_000.0;
/// The largest analysis window (decimated samples) and lag the buffers are sized for.
const MAX_WIN: usize = 512;
const MAX_LAG: usize = 400;
/// The delay line's length (a power of two, at least 100 ms at 192 kHz would be 32768; at the
/// usual rates 8192 is ample and the period clamp keeps the heads inside it).
const LINE: usize = 1 << 14;

/// What the window's meter reads (see [`PitchCorrect::meter`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    /// The detected note as a fractional MIDI number, or `None` while unpitched.
    pub detected: Option<f32>,
    /// The target note (MIDI), or `None`.
    pub target: Option<f32>,
    /// The correction being applied now, in cents (Transpose not included).
    pub correction_cents: f32,
}

/// The open window's live reading, published from the audio thread (lock-free) by the insert
/// the window watches (see `core::process_chain`) and read by the GUI each frame.
pub struct Telemetry {
    detected: AtomicU32,
    target: AtomicU32,
    correction: AtomicU32,
    seq: AtomicU32,
}

pub static TELEMETRY: Telemetry = Telemetry {
    detected: AtomicU32::new(0x7fc0_0000),
    target: AtomicU32::new(0x7fc0_0000),
    correction: AtomicU32::new(0),
    seq: AtomicU32::new(0),
};

/// Publishes a reading (the audio thread).
pub fn publish(m: &Meter) {
    let nan = f32::NAN;
    TELEMETRY.detected.store(m.detected.unwrap_or(nan).to_bits(), Ordering::Relaxed);
    TELEMETRY.target.store(m.target.unwrap_or(nan).to_bits(), Ordering::Relaxed);
    TELEMETRY.correction.store(m.correction_cents.to_bits(), Ordering::Relaxed);
    TELEMETRY.seq.fetch_add(1, Ordering::Release);
}

/// The latest reading and its sequence number (it moves while the watched insert runs).
pub fn latest() -> (Meter, u32) {
    let seq = TELEMETRY.seq.load(Ordering::Acquire);
    let f = |a: &AtomicU32| {
        let v = f32::from_bits(a.load(Ordering::Relaxed));
        v.is_finite().then_some(v)
    };
    (
        Meter {
            detected: f(&TELEMETRY.detected),
            target: f(&TELEMETRY.target),
            correction_cents: f(&TELEMETRY.correction).unwrap_or(0.0),
        },
        seq,
    )
}

#[derive(Clone, Debug)]
pub(crate) struct PitchCorrect {
    sr: f32,
    // ---- tracking
    decim: usize,
    phase: usize,
    aa: [Biquad; 2],
    track: Box<[f32]>,
    track_pos: usize,
    since_hop: usize,
    frame: Box<[f32]>,
    diff: Box<[f32]>,
    /// The voice's period at the audio rate, in samples (0 = unpitched).
    period: f32,
    detected: Option<f32>,
    target: Option<f32>,
    note_held: f32,
    // ---- correction
    /// The shift applied now and the one it glides to, in semitones.
    shift: f32,
    want: f32,
    // ---- shifting
    line: [Box<[f32]>; 2],
    w: usize,
    d: f32,
    d_old: f32,
    fade: f32,
    fade_len: f32,
    // ---- PSOLA
    acc: [Box<[f32]>; 2],
    wsum: Box<[f32]>,
    ts: f64,
    am: f64,
    out_gain: f32,
    meter_tick: u32,
}

impl PitchCorrect {
    pub(crate) fn new(sr: f32) -> Self {
        let sr = if sr > 0.0 { sr } else { 48_000.0 };
        let decim = ((sr / TRACK_RATE).round() as usize).max(1);
        let fs = sr / decim as f32;
        let cut = (fs * 0.42).min(sr * 0.45);
        let q = std::f32::consts::FRAC_1_SQRT_2;
        Self {
            sr,
            decim,
            phase: 0,
            aa: [Biquad::make(Shape::Low, cut, q, 0.0, sr), Biquad::make(Shape::Low, cut, q, 0.0, sr)],
            track: vec![0.0; 2 * (MAX_WIN + MAX_LAG)].into_boxed_slice(),
            track_pos: 0,
            since_hop: 0,
            frame: vec![0.0; MAX_WIN + MAX_LAG].into_boxed_slice(),
            diff: vec![0.0; MAX_LAG + 2].into_boxed_slice(),
            period: 0.0,
            detected: None,
            target: None,
            note_held: 0.0,
            shift: 0.0,
            want: 0.0,
            line: [vec![0.0; LINE].into_boxed_slice(), vec![0.0; LINE].into_boxed_slice()],
            w: 0,
            d: sr * 0.02,
            d_old: 0.0,
            fade: 1.0,
            fade_len: 1.0,
            acc: [vec![0.0; LINE].into_boxed_slice(), vec![0.0; LINE].into_boxed_slice()],
            wsum: vec![0.0; LINE].into_boxed_slice(),
            ts: 0.0,
            am: 0.0,
            out_gain: 1.0,
            meter_tick: 0,
        }
    }

    /// Clears the memory without allocating.
    pub(crate) fn reset(&mut self) {
        self.track.fill(0.0);
        self.line[0].fill(0.0);
        self.line[1].fill(0.0);
        for b in &mut self.aa {
            *b = b.cleared();
        }
        self.period = 0.0;
        self.detected = None;
        self.target = None;
        self.shift = 0.0;
        self.want = 0.0;
        self.d = self.sr * 0.02;
        self.fade = 1.0;
        self.acc[0].fill(0.0);
        self.acc[1].fill(0.0);
        self.wsum.fill(0.0);
        self.ts = 0.0;
        self.am = 0.0;
    }

    /// The nominal delay, for the host's latency compensation.
    pub(crate) fn latency_samples(params: &[f32; MAX_FX_PARAMS], sr: f32) -> usize {
        if params[idx::LOW_LATENCY] >= 0.5 {
            // The delay line sits about one and a half periods of a 150 Hz voice back.
            (1.5 * sr / 150.0) as usize
        } else {
            Self::psola_latency_for(params, sr)
        }
    }

    /// A reading every 256 samples (about 190 a second), for the window.
    pub(crate) fn take_meter(&mut self) -> Option<Meter> {
        self.meter_tick += 1;
        if self.meter_tick >= 256 {
            self.meter_tick = 0;
            Some(self.meter())
        } else {
            None
        }
    }

    pub(crate) fn meter(&self) -> Meter {
        Meter {
            detected: self.detected,
            target: self.target,
            correction_cents: match (self.detected, self.target) {
                (Some(_), Some(_)) => self.shift * 100.0,
                _ => 0.0,
            },
        }
    }

    /// The tracker: YIN over the decimated window ending now.
    fn analyse(&mut self, pr: &[f32; MAX_FX_PARAMS]) {
        let fs = self.sr / self.decim as f32;
        let (fmin, fmax) = voice(pr);
        let lag_max = ((fs / (fmin * 0.9)) as usize).min(MAX_LAG);
        let lag_min = ((fs / fmax) as usize).max(2);
        let win = (lag_max * 2).clamp(192, MAX_WIN);
        let n = win + lag_max;
        let len = self.track.len() / 2;
        // The track ring is mirrored (written twice), so the last `n` samples are contiguous.
        let start = self.track_pos + len - n;
        self.frame[..n].copy_from_slice(&self.track[start..start + n]);
        let x = &self.frame[..n];
        let energy: f32 = x[lag_max..].iter().map(|v| v * v).sum::<f32>() / win as f32;
        if energy < 1e-6 {
            self.period = 0.0;
            self.detected = None;
            return;
        }
        // d(tau) = sum (x_j - x_{j+tau})^2 over the window at the end of the frame.
        let base = lag_max;
        self.diff[0] = 0.0;
        let mut running = 0.0f32;
        let mut found: Option<usize> = None;
        let thresh = 0.15f32;
        for tau in 1..=lag_max {
            let a = &x[base - tau..base - tau + win];
            let b = &x[base..base + win];
            let mut s = 0.0f32;
            for j in 0..win {
                let e = b[j] - a[j];
                s += e * e;
            }
            running += s;
            let cm = if running > 0.0 { s * tau as f32 / running } else { 1.0 };
            self.diff[tau] = cm;
            if found.is_none() && tau > lag_min && cm < thresh {
                found = Some(tau);
            }
            // Past the first dip: stop once it rises again.
            if let Some(f) = found {
                if tau > f + 1 && self.diff[tau] > self.diff[tau - 1] {
                    break;
                }
            }
        }
        let tau = match found {
            Some(f) => {
                // Walk down to the dip's bottom.
                let mut t = f;
                while t + 1 <= lag_max && self.diff[t + 1] < self.diff[t] {
                    t += 1;
                }
                t
            }
            None => {
                self.period = 0.0;
                self.detected = None;
                return;
            }
        };
        let t = tau as f32;
        let refined = if tau > 1 && tau < lag_max {
            let (a, b, c) = (self.diff[tau - 1], self.diff[tau], self.diff[tau + 1]);
            let den = a - 2.0 * b + c;
            if den.abs() > 1e-9 {
                t + 0.5 * (a - c) / den
            } else {
                t
            }
        } else {
            t
        };
        let f0 = fs / refined;
        if !(fmin * 0.9..=fmax * 1.1).contains(&f0) {
            self.period = 0.0;
            self.detected = None;
            return;
        }
        self.period = self.sr / f0;
        let a4 = 440.0 * 2f32.powf(pr[idx::REF_PITCH] / 1200.0);
        self.detected = Some(69.0 + 12.0 * (f0 / a4).log2());
    }

    /// The correction to glide to, from what was detected (semitones, Transpose included).
    fn retarget(&mut self, pr: &[f32; MAX_FX_PARAMS], hop_s: f32) {
        let transpose = pr[idx::TRANSPOSE];
        let Some(midi) = self.detected else {
            self.target = None;
            self.note_held = 0.0;
            self.want = transpose;
            return;
        };
        let allowed = allowed_notes(
            pr[idx::ROOT].round() as usize,
            pr[idx::SCALE].round() as usize,
            pr[idx::BYPASS_MASK].round().clamp(0.0, 4095.0) as u16,
        );
        let Some(note) = nearest_note(midi, allowed) else {
            self.target = None;
            self.want = transpose;
            return;
        };
        if self.target.is_some_and(|t| (t - note).abs() < 0.5) {
            self.note_held += hop_s;
        } else {
            self.note_held = 0.0;
        }
        self.target = Some(note);
        let dev = note + pr[idx::DETUNE] / 100.0 - midi;
        // Flex-Tune: full pull near the note, none for a bend far from it.
        let flex = (pr[idx::FLEX] / 100.0).clamp(0.0, 1.0);
        let amount = if flex <= 0.0 {
            1.0
        } else {
            let zone = 0.5 * (1.0 - 0.8 * flex);
            (1.0 - (dev.abs() - zone) / zone).clamp(0.0, 1.0)
        };
        self.want = dev * amount + transpose;
    }

    #[inline]
    fn read(line: &[f32], pos: f32) -> f32 {
        // 4-point Hermite.
        let i = pos.floor();
        let f = pos - i;
        let i = i as isize;
        let m = LINE as isize - 1;
        let at = |k: isize| line[((i + k) & m) as usize];
        let (y0, y1, y2, y3) = (at(-1), at(0), at(1), at(2));
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * f + c2) * f + c1) * f + y1
    }

    /// The delay-line shifter (Low Latency): the read head moves at `ratio`; when it drifts out
    /// of its window it jumps by whole periods and crossfades over one (half in this mode).
    fn delay_line(&mut self, ratio: f32) -> [f32; 2] {
        let t = if self.period > 0.0 { self.period } else { 0.012 * self.sr };
        let t = t.clamp(self.sr / 1200.0, (LINE as f32 / 6.0).min(self.sr / 40.0));
        let dmin = 0.5 * t + 4.0;
        let dmax = dmin + 2.0 * t;
        self.d += 1.0 - ratio;
        if self.fade < 1.0 {
            self.d_old += 1.0 - ratio;
        } else if self.d < dmin || self.d > dmax {
            let mut nd = self.d;
            if nd < dmin {
                let k = ((dmin + t - nd) / t).ceil().max(1.0);
                nd += k * t;
            } else {
                let k = ((nd - (dmax - t)) / t).ceil().max(1.0);
                nd -= k * t;
            }
            let nd = nd.clamp(4.0, (LINE - 8) as f32);
            self.d_old = self.d.clamp(2.0, (LINE - 8) as f32);
            self.d = nd;
            self.fade = 0.0;
            self.fade_len = 0.5 * t;
        }
        let w = self.w as f32;
        let mut out = [Self::read(&self.line[0], w - self.d), Self::read(&self.line[1], w - self.d)];
        if self.fade < 1.0 {
            let g = 0.5 - 0.5 * (std::f32::consts::PI * self.fade).cos();
            for (ch, o) in out.iter_mut().enumerate() {
                let old = Self::read(&self.line[ch], w - self.d_old);
                *o = old + (*o - old) * g;
            }
            self.fade = (self.fade + 1.0 / self.fade_len.max(1.0)).min(1.0);
        }
        out
    }

    /// The longest period the voice setting allows, in samples.
    fn t_cap(&self, pr: &[f32; MAX_FX_PARAMS]) -> f32 {
        self.sr / (voice(pr).0 * 0.9)
    }

    /// PSOLA's fixed output delay: room for the longest grain read ahead and laid down.
    fn psola_latency(&self, pr: &[f32; MAX_FX_PARAMS]) -> usize {
        Self::psola_latency_for(pr, self.sr)
    }

    fn psola_latency_for(pr: &[f32; MAX_FX_PARAMS], sr: f32) -> usize {
        let t = sr / (voice(pr).0 * 0.9);
        (t * (GRAIN_MAX + GRAIN_MAX * FORMANT_MAX + 0.6) + 4.0).min((LINE / 2) as f32) as usize
    }

    /// TD-PSOLA. Grains two periods long (Hann) are taken around analysis marks one period of
    /// the voice apart and laid down at synthesis marks one *corrected* period apart, so the
    /// pitch moves and each grain keeps its own spectrum (the formants). Formant reads the
    /// grain faster or slower, which moves the formants alone. The overlap is normalised by
    /// the window sum, so any spacing keeps the level.
    fn psola(&mut self, pr: &[f32; MAX_FX_PARAMS], ratio: f32, formant: f32) -> [f32; 2] {
        let mask = LINE - 1;
        let n = self.w as f64;
        let lat = self.psola_latency(pr) as f64;
        let t_cap = self.t_cap(pr);
        let t = if self.period > 0.0 { self.period } else { 0.006 * self.sr };
        let t = t.clamp(self.sr / 1500.0, t_cap);
        let t_out = t / ratio;
        let half = t_out.max(t).min(GRAIN_MAX * t);
        // Keep the marks near the output: after a reset or a long jump, start again just ahead
        // of what is being read.
        let o = n - lat;
        if self.ts < o || self.ts > n {
            self.ts = o + half as f64 + 1.0;
            self.am = self.ts;
        }
        // Lay down every grain whose input is all here.
        let reach = (half * formant) as f64;
        while self.ts + reach + t as f64 * 0.5 + 2.0 <= n {
            // The analysis mark nearest the synthesis time, one period after the last.
            while self.am + t as f64 * 0.5 < self.ts {
                self.am += t as f64;
            }
            if self.am > self.ts + t as f64 {
                self.am = self.ts;
            }
            let ta = self.am as f32;
            let ts = self.ts;
            let h = half.ceil() as isize;
            let base = ts.floor() as isize;
            let frac = (ts - ts.floor()) as f32;
            for k in -h..=h {
                let x = k as f32 - frac;
                let u = x / half;
                if u.abs() >= 1.0 {
                    continue;
                }
                let wv = 0.5 + 0.5 * (std::f32::consts::PI * u).cos();
                let src = ta + x * formant;
                let at = ((base + k) as usize) & mask;
                self.acc[0][at] += wv * Self::read(&self.line[0], src);
                self.acc[1][at] += wv * Self::read(&self.line[1], src);
                self.wsum[at] += wv;
            }
            self.ts += t_out as f64;
        }
        // Read the finished output.
        let oi = (self.w.wrapping_sub(lat as usize)) & mask;
        let ws = self.wsum[oi];
        // Where the windows barely overlap, fade rather than blow the gaps up.
        let g = if ws > 0.25 { 1.0 / ws } else { ws.max(0.0) * 16.0 };
        let out = [self.acc[0][oi] * g, self.acc[1][oi] * g];
        self.acc[0][oi] = 0.0;
        self.acc[1][oi] = 0.0;
        self.wsum[oi] = 0.0;
        out
    }

    pub(crate) fn process(&mut self, pr: &[f32; MAX_FX_PARAMS], l: f32, r: f32) -> (f32, f32) {
        // ---- tracking (decimated)
        let a = self.aa[0].tick(0.5 * (l + r));
        let m = self.aa[1].tick(a);
        self.phase += 1;
        if self.phase >= self.decim {
            self.phase = 0;
            let len = self.track.len() / 2;
            self.track[self.track_pos] = m;
            self.track[self.track_pos + len] = m;
            self.track_pos = (self.track_pos + 1) % len;
            self.since_hop += 1;
            let low_lat = pr[idx::LOW_LATENCY] >= 0.5;
            let hop = if low_lat { 48 } else { 80 };
            if self.since_hop >= hop {
                self.since_hop = 0;
                self.analyse(pr);
                let hop_s = hop as f32 * self.decim as f32 / self.sr;
                self.retarget(pr, hop_s);
            }
        }
        // ---- glide the correction
        let response = pr[idx::RESPONSE].max(0.0) * 0.001;
        let humanize = (pr[idx::HUMANIZE] / 100.0).clamp(0.0, 1.0);
        let tau = response + humanize * 0.25 * (self.note_held / 0.3).min(1.0);
        if tau <= 0.0005 {
            self.shift = self.want;
        } else {
            let k = 1.0 - (-1.0 / (tau * self.sr)).exp();
            self.shift += (self.want - self.shift) * k;
        }
        // ---- shift: Low Latency runs the delay line (formants follow the pitch); otherwise
        // PSOLA keeps the singer's formants and lets Formant move them on their own.
        let mask = LINE - 1;
        self.line[0][self.w & mask] = l;
        self.line[1][self.w & mask] = r;
        let ratio = 2f32.powf(self.shift / 12.0).clamp(0.5, 2.0);
        let low_lat = pr[idx::LOW_LATENCY] >= 0.5;
        let (out, dry_delay) = if low_lat {
            let out = self.delay_line(ratio);
            (out, self.d as usize)
        } else {
            let formant = 2f32.powf(pr[idx::FORMANT].clamp(-6.0, 6.0) / 12.0);
            let out = self.psola(pr, ratio, formant);
            (out, self.psola_latency(pr))
        };
        self.w = self.w.wrapping_add(1);
        // ---- mix and trim
        let mix = (pr[idx::MIX] / 100.0).clamp(0.0, 1.0);
        let target_gain = 10f32.powf(pr[idx::OUTPUT] / 20.0);
        self.out_gain += (target_gain - self.out_gain) * 0.001;
        let (yl, yr) = if mix < 1.0 {
            let dl = self.line[0][(self.w.wrapping_sub(1 + dry_delay)) & mask];
            let dr = self.line[1][(self.w.wrapping_sub(1 + dry_delay)) & mask];
            (dl + (out[0] - dl) * mix, dr + (out[1] - dr) * mix)
        } else {
            (out[0], out[1])
        };
        (yl * self.out_gain, yr * self.out_gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> [f32; MAX_FX_PARAMS] {
        let mut pr = [0.0; MAX_FX_PARAMS];
        for (i, p) in PARAMS.iter().enumerate() {
            pr[i] = p.default;
        }
        pr
    }

    /// The frequency of `x` by counting upward zero crossings.
    fn freq_of(x: &[f32], sr: f32) -> f32 {
        let mut first = None;
        let mut last = 0;
        let mut n = 0;
        for i in 1..x.len() {
            if x[i - 1] <= 0.0 && x[i] > 0.0 {
                if first.is_none() {
                    first = Some(i);
                } else {
                    n += 1;
                }
                last = i;
            }
        }
        n as f32 * sr / (last - first.unwrap()) as f32
    }

    fn run(pr: &[f32; MAX_FX_PARAMS], hz: f32, secs: f32) -> (Vec<f32>, PitchCorrect) {
        let sr = 48_000.0;
        let mut pc = PitchCorrect::new(sr);
        let n = (secs * sr) as usize;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f32 / sr;
            // A voice-like tone: fundamental plus two harmonics.
            let ph = std::f32::consts::TAU * hz * t;
            let x = 0.4 * ph.sin() + 0.2 * (2.0 * ph).sin() + 0.1 * (3.0 * ph).sin();
            out.push(pc.process(pr, x, x).0);
        }
        (out, pc)
    }

    #[test]
    fn scales_and_nearest_notes() {
        // C major leaves out the black keys.
        let a = allowed_notes(0, 1, 0);
        assert_eq!(a, 0b1010_1011_0101);
        assert_eq!(nearest_note(61.2, a), Some(62.0));
        assert_eq!(nearest_note(60.4, a), Some(60.0));
        // D major has F# and C#.
        let d = allowed_notes(2, 1, 0);
        assert!(d & (1 << 6) != 0 && d & (1 << 1) != 0 && d & (1 << 5) == 0);
        // Bypassing every note leaves nothing to tune to.
        assert_eq!(nearest_note(60.0, allowed_notes(0, 0, 0xFFF)), None);
    }

    #[test]
    fn a_flat_note_is_pulled_to_the_scale() {
        // 30 cents flat of A3 (220 Hz): hard tune lands it on 220 Hz.
        let mut pr = params();
        pr[idx::RESPONSE] = 0.0;
        let hz = 220.0 * 2f32.powf(-0.30 / 12.0);
        let (out, pc) = run(&pr, hz, 1.5);
        let tail = &out[out.len() - 24_000..];
        let f = freq_of(tail, 48_000.0);
        assert!((f - 220.0).abs() < 1.2, "corrected to {f} Hz (input {hz})");
        let m = pc.meter();
        assert_eq!(m.target, Some(57.0));
        assert!((m.correction_cents - 30.0).abs() < 3.0, "{m:?}");
    }

    #[test]
    fn bypass_mix_and_transpose() {
        // Transpose +12 with everything bypassed: an octave up, no tuning.
        let mut pr = params();
        pr[idx::BYPASS_MASK] = 4095.0;
        pr[idx::TRANSPOSE] = 12.0;
        pr[idx::RESPONSE] = 0.0;
        let (out, _) = run(&pr, 200.0, 1.0);
        let f = freq_of(&out[out.len() - 24_000..], 48_000.0);
        assert!((f - 400.0).abs() < 4.0, "{f}");
        // An in-tune note passes at its own pitch.
        let pr = params();
        let (out, _) = run(&pr, 220.0, 1.0);
        let f = freq_of(&out[out.len() - 24_000..], 48_000.0);
        assert!((f - 220.0).abs() < 1.0, "{f}");
    }

    #[test]
    fn the_splices_do_not_click() {
        // A steady tone shifted by a third of a semitone: no sample-to-sample jump much
        // larger than the tone's own steepest slope.
        let mut pr = params();
        pr[idx::RESPONSE] = 0.0;
        let hz = 196.0 * 2f32.powf(0.33 / 12.0);
        let (out, _) = run(&pr, hz, 1.0);
        let slope = std::f32::consts::TAU * hz * 3.0 * 0.7 / 48_000.0 * 1.6;
        let worst = out[12_000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(worst < slope, "worst step {worst} vs {slope}");
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn formant_moves_the_tone_not_the_pitch_and_the_level_holds() {
        let mut pr = params();
        pr[idx::RESPONSE] = 0.0;
        pr[idx::FORMANT] = 4.0;
        let hz = 220.0 * 2f32.powf(-0.2 / 12.0);
        let (out, _) = run(&pr, hz, 1.5);
        let tail = &out[out.len() - 24_000..];
        let f = freq_of(tail, 48_000.0);
        assert!((f - 220.0).abs() < 1.5, "{f}");
        // The input's RMS is about 0.33; PSOLA's normalised overlap keeps it near that.
        let level = rms(tail);
        assert!((0.2..0.5).contains(&level), "level {level}");
    }

    #[test]
    fn low_latency_mode_also_tunes() {
        let mut pr = params();
        pr[idx::RESPONSE] = 0.0;
        pr[idx::LOW_LATENCY] = 1.0;
        let hz = 330.0 * 2f32.powf(0.3 / 12.0);
        let (out, _) = run(&pr, hz, 1.5);
        let f = freq_of(&out[out.len() - 24_000..], 48_000.0);
        // E4 = 329.6 Hz.
        assert!((f - 329.6).abs() < 1.6, "{f}");
    }

    #[test]
    fn every_voice_tracks_its_range() {
        for (v, hz) in [(0.0, 523.25), (1.0, 349.2), (2.0, 196.0), (3.0, 98.0)] {
            let mut pr = params();
            pr[idx::VOICE] = v;
            pr[idx::RESPONSE] = 0.0;
            let off = hz * 2f32.powf(0.25 / 12.0);
            let (out, pc) = run(&pr, off, 1.5);
            let f = freq_of(&out[out.len() - 24_000..], 48_000.0);
            assert!((f - hz).abs() < hz * 0.006, "voice {v}: {f} vs {hz}");
            assert!(pc.meter().target.is_some());
        }
    }

    /// `cargo test --release -p prowave-engine pitch_cpu -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn pitch_cpu() {
        let mut pr = params();
        pr[idx::SCALE] = 1.0;
        let t = std::time::Instant::now();
        let (out, _) = run(&pr, 211.0, 10.0);
        let el = t.elapsed().as_secs_f64();
        println!("10 s of audio in {:.1} ms = {:.2}% of one core ({})", el * 1e3, el * 10.0, out.len());
    }
}
