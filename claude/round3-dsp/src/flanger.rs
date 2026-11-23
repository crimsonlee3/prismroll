//! Flanger: modulated delay with feedback, optional through-zero, stereo phase offset.
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub struct FlangerParams {
    pub rate_hz: f32,      // 0.05 .. 10
    pub depth: f32,        // 0 .. 1 (fraction of the sweep range)
    pub delay_ms: f32,     // 0.1 .. 10 (centre delay)
    pub feedback: f32,     // -0.95 .. 0.95
    pub stereo_deg: f32,   // 0 .. 180 LFO phase offset R vs L
    pub low_cut_hz: f32,   // 20 .. 1000, high-pass in the feedback path
    pub mix: f32,          // 0 .. 1
    pub out_db: f32,
    pub shape: LfoShape,
    pub through_zero: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LfoShape { Sine, Triangle, Random }

impl FlangerParams {
    /// Logic's five controls (Rate Hz, Intensity 0..1, Feedback -1..1, Mix 0..1); everything of ours stays neutral
    /// so an imported project keeps Logic's behaviour.
    pub fn from_logic(rate_hz: f32, intensity: f32, feedback: f32, mix: f32) -> Self {
        Self { rate_hz, depth: intensity, feedback: feedback.clamp(-0.95, 0.95), mix, stereo_deg: 0.0, low_cut_hz: 20.0, through_zero: false, ..Self::default() }
    }
    /// Rate from a note value when Sync is on: `beats` = 1.0 for a quarter note, 4.0 for a bar.
    pub fn sync_rate_hz(bpm: f32, beats: f32) -> f32 { bpm / 60.0 / beats }
}

impl Default for FlangerParams {
    fn default() -> Self {
        Self { rate_hz: 0.42, depth: 0.62, delay_ms: 1.4, feedback: 0.55, stereo_deg: 90.0, low_cut_hz: 120.0, mix: 0.5, out_db: 0.0, shape: LfoShape::Sine, through_zero: true }
    }
}

struct Line { buf: Vec<f32>, w: usize }
impl Line {
    fn new(n: usize) -> Self { Self { buf: vec![0.0; n], w: 0 } }
    fn push(&mut self, x: f32) { self.buf[self.w] = x; self.w = (self.w + 1) % self.buf.len(); }
    /// fractional read, `d` samples back (d >= 1), linear interpolation
    fn read(&self, d: f32) -> f32 {
        let n = self.buf.len();
        let i = d.floor() as usize;
        let f = d - i as f32;
        let a = self.buf[(self.w + n - i) % n];
        let b = self.buf[(self.w + n - i - 1) % n];
        a + (b - a) * f
    }
}

pub struct Flanger {
    sr: f32,
    pub p: FlangerParams,
    line: [Line; 2],
    dry: [Line; 2],
    phase: f32,
    fb_state: [f32; 2],
    hp_z: [f32; 2],
    rnd: u32,
    rnd_cur: f32,
    rnd_next: f32,
    /// published each block for the GUI (wait-free copy): LFO phase 0..1 and current delay in ms for L
    pub gui_phase: f32,
    pub gui_delay_ms: f32,
}

impl Flanger {
    pub fn new(sr: f32) -> Self {
        let n = (0.025 * sr) as usize + 8;
        Self { sr, p: FlangerParams::default(), line: [Line::new(n), Line::new(n)], dry: [Line::new(n), Line::new(n)], phase: 0.0, fb_state: [0.0; 2], hp_z: [0.0; 2], rnd: 1, rnd_cur: 0.0, rnd_next: 0.5, gui_phase: 0.0, gui_delay_ms: 1.4 }
    }
    fn lfo(&mut self, ph: f32) -> f32 {
        match self.p.shape {
            LfoShape::Sine => (ph * TAU).sin(),
            LfoShape::Triangle => 4.0 * (ph - (ph + 0.5).floor()).abs() - 1.0,
            LfoShape::Random => self.rnd_cur + (self.rnd_next - self.rnd_cur) * ph, // glides between random targets
        }
    }
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let p = self.p;
        self.phase += p.rate_hz / self.sr;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.rnd = self.rnd.wrapping_mul(1664525).wrapping_add(1013904223);
            self.rnd_cur = self.rnd_next;
            self.rnd_next = (self.rnd >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
        }
        let ph_r = (self.phase + p.stereo_deg / 360.0).fract();
        let m = [self.lfo(self.phase), self.lfo(ph_r)];
        let sweep = p.delay_ms * p.depth; // ms
        let hp_a = (-TAU * p.low_cut_hz / self.sr).exp();
        let g = 10f32.powf(p.out_db / 20.0);
        let x = [l, r];
        let mut y = [0.0f32; 2];
        for c in 0..2 {
            // through-zero: the wet path sweeps across the dry one, so the delay centre is shifted down by `sweep`
            let centre = if p.through_zero { sweep } else { p.delay_ms };
            let d_ms = (centre + sweep * m[c]).max(0.02);
            let d = (d_ms * 0.001 * self.sr).max(1.0);
            if c == 0 { self.gui_delay_ms = d_ms; }
            let wet = self.line[c].read(d);
            // high-pass in the feedback path keeps low end from building up
            let hp = wet - self.hp_z[c];
            self.hp_z[c] = wet * (1.0 - hp_a) + self.hp_z[c] * hp_a;
            let fb = hp * p.feedback;
            self.line[c].push(x[c] + fb);
            // through-zero: the dry signal is delayed by the centre so wet can be earlier or later than it
            self.dry[c].push(x[c]);
            let dry = if p.through_zero { self.dry[c].read((centre * 0.001 * self.sr).max(1.0)) } else { x[c] };
            y[c] = (dry * (1.0 - p.mix * 0.5) + wet * p.mix * 0.5) * g;
        }
        self.gui_phase = self.phase;
        (y[0], y[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sync_rate_matches_note_value() {
        assert!((FlangerParams::sync_rate_hz(120.0, 1.0) - 2.0).abs() < 1e-6);   // 1/4 at 120 bpm = 2 Hz
        assert!((FlangerParams::sync_rate_hz(120.0, 4.0) - 0.5).abs() < 1e-6);   // one bar
    }
    #[test]
    fn mix_zero_is_dry() {
        let mut f = Flanger::new(48000.0);
        f.p.mix = 0.0; f.p.through_zero = false;
        f.p.out_db = 0.0;
        for i in 0..2000 {
            let x = (i as f32 * 0.05).sin();
            let (l, r) = f.process(x, x);
            assert!((l - x).abs() < 1e-5 && (r - x).abs() < 1e-5);
        }
    }
    #[test]
    fn stable_at_max_feedback() {
        for fbk in [0.95, -0.95] {
            let mut f = Flanger::new(48000.0);
            f.p.feedback = fbk;
            f.p.mix = 1.0;
            let mut peak = 0.0f32;
            for i in 0..480000 {
                let x = if i % 24000 == 0 { 1.0 } else { 0.0 };
                let (l, r) = f.process(x, x);
                assert!(l.is_finite() && r.is_finite());
                peak = peak.max(l.abs()).max(r.abs());
            }
            assert!(peak < 40.0, "peak {peak}");
        }
    }
    #[test]
    fn comb_notches_move_with_delay() {
        // static delay d: first notch of a feedback-free comb sits at 1/(2d)
        let sr = 48000.0;
        let mut f = Flanger::new(sr);
        f.p.rate_hz = 0.0; f.p.depth = 0.0; f.p.feedback = 0.0; f.p.mix = 1.0; f.p.through_zero = false; f.p.delay_ms = 1.0; f.p.stereo_deg = 0.0;
        let notch = 500.0; // Hz, expected null at 1/(2*1ms)
        let mut acc_n = 0.0; let mut acc_p = 0.0;
        for i in 0..48000 {
            let t = i as f32 / sr;
            let (l, _) = f.process((TAU * notch * t).sin(), 0.0);
            if i > 4800 { acc_n += l * l; }
        }
        let mut g = Flanger::new(sr);
        g.p = f.p;
        for i in 0..48000 {
            let t = i as f32 / sr;
            let (l, _) = g.process((TAU * 1000.0 * t).sin(), 0.0);
            if i > 4800 { acc_p += l * l; }
        }
        assert!(acc_n < acc_p * 0.05, "null at 500 Hz {acc_n} vs peak at 1 kHz {acc_p}");
    }
}
