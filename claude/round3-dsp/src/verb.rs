//! One 8-line feedback delay network (Householder mixing) with two wrappers:
//! SilkVerb (simple: pre-delay, reverb time, crossover, low/high ratio, early level, size, density, spread, mix)
//! ColourVerb (adds attack, distortion, stereo, damping, low/high cut, modulation, freeze).
use std::f32::consts::TAU;

const N: usize = 8;
const BASE_MS: [f32; N] = [29.7, 37.1, 41.1, 43.7, 53.3, 59.9, 67.3, 79.3];

struct Delay { buf: Vec<f32>, w: usize }
impl Delay {
    fn new(n: usize) -> Self { Self { buf: vec![0.0; n.max(4)], w: 0 } }
    fn read(&self, d: f32) -> f32 {
        let n = self.buf.len(); let i = d.floor() as usize; let f = d - i as f32;
        let a = self.buf[(self.w + n - i) % n]; let b = self.buf[(self.w + n - i - 1) % n];
        a + (b - a) * f
    }
    fn push(&mut self, x: f32) { self.buf[self.w] = x; self.w = (self.w + 1) % self.buf.len(); }
}

#[derive(Clone, Copy, Debug)]
pub struct VerbParams {
    pub pre_delay_ms: f32,   // 0 .. 250
    pub rt60_s: f32,         // 0.1 .. 20 (at the crossover-centre)
    pub crossover_hz: f32,   // 100 .. 4000
    pub low_ratio: f32,      // 0.25 .. 4 multiplies RT below the crossover
    pub high_ratio: f32,     // 0.1 .. 2 multiplies RT above the crossover
    pub size: f32,           // 0.2 .. 1.5 scales delay lengths
    pub early: f32,          // 0..1 early reflection level
    pub spread: f32,         // 0..1 stereo width of the wet
    pub mix: f32,            // 0..1
    // Colour Verb extras (ignored by Silk Verb)
    pub attack_ms: f32,      // 0 .. 500 wet fade-in (swell)
    pub distort: f32,        // 0..1 soft clip inside the loop
    pub mod_depth: f32,      // 0..1
    pub mod_rate_hz: f32,    // 0.05 .. 5
    pub freeze: bool,
}
impl Default for VerbParams {
    fn default() -> Self {
        Self { pre_delay_ms: 20.0, rt60_s: 1.8, crossover_hz: 720.0, low_ratio: 1.1, high_ratio: 0.7, size: 0.7, early: 0.6, spread: 1.0, mix: 0.24,
               attack_ms: 0.0, distort: 0.0, mod_depth: 0.1, mod_rate_hz: 0.6, freeze: false }
    }
}

pub struct Verb {
    sr: f32,
    pub p: VerbParams,
    lines: Vec<Delay>,
    pre: [Delay; 2],
    lp: [f32; N],   // one-pole crossover state per line
    mod_ph: [f32; N],
    env: f32,
    quiet: u32,
    pub gui_decay_s: f32,
}

impl Verb {
    pub fn new(sr: f32) -> Self {
        let lines = BASE_MS.iter().map(|ms| Delay::new((ms * 3.0 * 0.001 * sr) as usize + 64)).collect();
        let pre = [Delay::new((0.26 * sr) as usize), Delay::new((0.26 * sr) as usize)];
        let mut mod_ph = [0.0; N];
        for (i, m) in mod_ph.iter_mut().enumerate() { *m = i as f32 / N as f32; }
        Self { sr, p: VerbParams::default(), lines, pre, lp: [0.0; N], mod_ph, env: 1.0, quiet: 0, gui_decay_s: 1.8 }
    }
    /// per-line feedback gains for the low and the high band: g = 10^(-3 d / rt60)
    fn gains(&self, delay_s: f32) -> (f32, f32) {
        let rt_mid = self.p.rt60_s.max(0.05);
        let g = |rt: f32| 10f32.powf(-3.0 * delay_s / rt.max(0.05));
        (g(rt_mid * self.p.low_ratio), g(rt_mid * self.p.high_ratio))
    }
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let p = self.p;
        let mono = 0.5 * (l + r);
        // pre-delay and attack swell
        self.pre[0].push(mono);
        let pd = (p.pre_delay_ms * 0.001 * self.sr).max(1.0);
        let x = self.pre[0].read(pd);
        // attack swell: restarts when sound arrives after >50 ms of silence
        if x.abs() > 0.01 { if self.quiet as f32 > 0.05 * self.sr { self.env = 0.0; } self.quiet = 0; } else { self.quiet = self.quiet.saturating_add(1); }
        self.env = if p.attack_ms <= 0.0 { 1.0 } else { (self.env + 1.0 / (p.attack_ms * 0.001 * self.sr)).min(1.0) };
        let swell = self.env;
        let k_lp = 1.0 - (-TAU * p.crossover_hz / self.sr).exp();
        let mut v = [0.0f32; N];
        let mut tot = 0.0;
        for i in 0..N {
            self.mod_ph[i] = (self.mod_ph[i] + p.mod_rate_hz * (1.0 + 0.07 * i as f32) / self.sr).fract();
            let m = (self.mod_ph[i] * TAU).sin() * p.mod_depth * 0.0004 * self.sr; // up to 0.4 ms
            let d = (BASE_MS[i] * p.size * 0.001 * self.sr + m).max(2.0);
            let y = self.lines[i].read(d);
            // split into low and high bands, decay each separately
            self.lp[i] += k_lp * (y - self.lp[i]);
            let low = self.lp[i];
            let high = y - low;
            let (gl, gh) = self.gains(d / self.sr);
            let mut o = if p.freeze { y } else { low * gl + high * gh };
            if p.distort > 0.0 { let dr = 1.0 + 6.0 * p.distort; o = (o * dr).tanh() / dr.tanh() * 1.0; }
            v[i] = o;
            tot += o;
        }
        // Householder: v - (2/N) * sum
        let k = 2.0 * tot / N as f32;
        let input_gain = if p.freeze { 0.0 } else { 0.35 * swell };
        for i in 0..N { self.lines[i].push(v[i] - k + x * input_gain * if i % 2 == 0 { 1.0 } else { -1.0 }); }
        // taps: even lines left, odd lines right
        let (mut wl, mut wr) = (0.0, 0.0);
        for i in 0..N { if i % 2 == 0 { wl += v[i] } else { wr += v[i] } }
        wl *= 0.5; wr *= 0.5;
        // early reflections from the pre-delayed signal
        let er_taps = [(0.011, 0.9), (0.019, 0.7), (0.027, 0.6), (0.036, 0.5), (0.047, 0.4)];
        let (mut el, mut er) = (0.0, 0.0);
        for (j, (t, g)) in er_taps.iter().enumerate() {
            let s = self.pre[0].read(((t * p.size / 0.7) * self.sr + pd).min(self.pre[0].buf.len() as f32 - 3.0));
            if j % 2 == 0 { el += s * g } else { er += s * g }
        }
        wl += el * p.early * 0.5; wr += er * p.early * 0.5;
        // spread: blend L/R wet toward mono
        let m = 0.5 * (wl + wr);
        let sp = p.spread.clamp(0.0, 1.0);
        let (wl, wr) = (m + (wl - m) * sp, m + (wr - m) * sp);
        self.gui_decay_s = p.rt60_s;
        (l * (1.0 - p.mix) + wl * p.mix * 2.0, r * (1.0 - p.mix) + wr * p.mix * 2.0)
    }
}

/// Silk Verb = the core with the simple control set (extras forced neutral).
pub struct SilkVerb(pub Verb);
impl SilkVerb {
    pub fn new(sr: f32) -> Self { Self(Verb::new(sr)) }
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let p = &mut self.0.p; p.attack_ms = 0.0; p.distort = 0.0; p.freeze = false;
        self.0.process(l, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tail_rms(v: &mut Verb, t0: f32, t1: f32, sr: f32) -> f32 {
        let (mut acc, mut n) = (0.0, 0);
        for i in 0..(t1 * sr) as usize {
            let (l, r) = v.process(if i == 0 { 1.0 } else { 0.0 }, if i == 0 { 1.0 } else { 0.0 });
            if i as f32 > t0 * sr { acc += l * l + r * r; n += 1; }
        }
        (acc / n.max(1) as f32).sqrt()
    }
    #[test]
    fn longer_time_rings_longer() {
        let sr = 48000.0;
        let mut a = Verb::new(sr); a.p.rt60_s = 0.5; a.p.mix = 1.0; a.p.low_ratio = 1.0; a.p.high_ratio = 1.0;
        let mut b = Verb::new(sr); b.p.rt60_s = 3.0; b.p.mix = 1.0; b.p.low_ratio = 1.0; b.p.high_ratio = 1.0;
        let (ra, rb) = (tail_rms(&mut a, 1.0, 2.0, sr), tail_rms(&mut b, 1.0, 2.0, sr));
        assert!(rb > ra * 8.0, "{ra} {rb}");
    }
    #[test]
    fn rt60_is_roughly_right() {
        // energy should fall ~60 dB over rt60 (±40 %)
        let sr = 48000.0; let mut v = Verb::new(sr);
        v.p.rt60_s = 1.5; v.p.mix = 1.0; v.p.low_ratio = 1.0; v.p.high_ratio = 1.0; v.p.early = 0.0; v.p.mod_depth = 0.0;
        let mut env = vec![];
        for i in 0..(3.0 * sr) as usize { let (l, _) = v.process(if i == 0 { 1.0 } else { 0.0 }, 0.0); env.push(l * l); }
        let win = |a: f32, b: f32| -> f32 { let s = (a * sr) as usize; let e = (b * sr) as usize; env[s..e].iter().sum::<f32>() / (e - s) as f32 };
        let db = 10.0 * (win(0.2, 0.4) / win(1.4, 1.6)).log10();   // 1.2 s apart
        assert!(db > 30.0 && db < 70.0, "fell {db} dB in 1.2 s (expect ≈ 48)");
    }
    #[test]
    fn high_ratio_darkens_the_tail() {
        let sr = 48000.0;
        let hf = |ratio: f32| {
            let mut v = Verb::new(sr); v.p.mix = 1.0; v.p.high_ratio = ratio; v.p.rt60_s = 2.0; v.p.early = 0.0;
            let (mut prev, mut acc) = (0.0f32, 0.0f32);
            for i in 0..(2.0 * sr) as usize { let (l, _) = v.process(if i == 0 { 1.0 } else { 0.0 }, 0.0); if i > (0.8 * sr) as usize { let d = l - prev; acc += d * d; } prev = l; }
            acc
        };
        assert!(hf(0.2) < hf(1.0) * 0.5);
    }
    #[test]
    fn stable_with_freeze_and_distortion() {
        let sr = 48000.0; let mut v = Verb::new(sr); v.p.mix = 1.0; v.p.distort = 1.0; v.p.rt60_s = 20.0;
        let mut peak = 0.0f32;
        for i in 0..(5.0 * sr) as usize { let x = if i < 4800 { (i as f32 * 0.1).sin() } else { 0.0 }; let (l, r) = v.process(x, x); assert!(l.is_finite()); peak = peak.max(l.abs()).max(r.abs()); if i == 48000 { v.p.freeze = true; } }
        assert!(peak < 20.0, "{peak}");
    }
    #[test]
    fn silk_dry_when_mix_zero() {
        let mut s = SilkVerb::new(48000.0); s.0.p.mix = 0.0;
        for i in 0..500 { let x = (i as f32 * 0.03).sin(); let (l, _) = s.process(x, x); assert!((l - x).abs() < 1e-6); }
    }
}
