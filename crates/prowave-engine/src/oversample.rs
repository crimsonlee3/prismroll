//! 2x and 4x oversampling for the effects whose nonlinearity would otherwise fold harmonics
//! back into the audible band (the Overdrive's saturation and the Compressor's gain computer).
//!
//! Each factor of two is a pair of linear-phase half-band FIR filters: one before the
//! nonlinearity (zeros inserted, then the half-band low-pass) and one after it (low-pass, then
//! every other sample kept). The filters are Kaiser-windowed half-bands designed when the mode
//! is chosen, for the sample rate the effect is running at: the passband reaches the audible
//! band (or the band the previous stage left, whichever is higher) and the stopband starts at
//! the Nyquist frequency of the rate being left, so the images of the upsampling and the aliases
//! of the downsampling are at least 80 dB down.
//!
//! The design is linear phase, so the effect reports the pair's delay through
//! [`Oversampler::latency_samples`] and the mixer's delay compensation makes up for it. At 1x
//! the effect is not oversampled at all: [`Oversampler::process`] calls the nonlinearity once
//! per sample, exactly as it did before this existed, so a project that leaves the mode off
//! sounds bit-for-bit the same.
//!
//! Nothing here allocates: every filter's state is a fixed array sized for the longest half-band
//! that the design can make ([`MAX_TAPS`]), so changing the mode on the audio thread only
//! recomputes coefficients in place.
use std::f32::consts::PI;

/// The longest half-band the design makes (odd, and 1 more than a multiple of 4 so that the
/// latency is a whole number of samples at the lower rate).
const MAX_TAPS: usize = 141;
/// Taps in one polyphase branch (the even or the odd taps of the half-band).
const MAX_PHASE: usize = MAX_TAPS.div_ceil(2);
/// The history ring of one branch: a power of two at least [`MAX_PHASE`].
const RING: usize = 128;

/// Stopband attenuation the half-band is designed for, in dB.
const ATTENUATION: f32 = 80.0;
/// Margin above the audible band, as a fraction of the higher rate.
const MARGIN: f32 = 0.005;
/// The top of the audio band, in Hz (the same 20 kHz the EQ windows show).
const AUDIO_TOP: f32 = 20_000.0;

/// One polyphase branch of a half-band filter: a direct-form FIR over every other input sample.
#[derive(Clone, Debug)]
struct Phase {
    taps: [f32; MAX_PHASE],
    len: usize,
    hist: [f32; RING],
    pos: usize,
}

impl Default for Phase {
    fn default() -> Self {
        Self {
            taps: [0.0; MAX_PHASE],
            len: 0,
            hist: [0.0; RING],
            pos: 0,
        }
    }
}

impl Phase {
    fn set(&mut self, taps: &[f32]) {
        self.len = taps.len().min(MAX_PHASE);
        self.taps = [0.0; MAX_PHASE];
        self.taps[..self.len].copy_from_slice(&taps[..self.len]);
    }

    fn clear(&mut self) {
        self.hist = [0.0; RING];
        self.pos = 0;
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        self.pos = (self.pos + 1) & (RING - 1);
        self.hist[self.pos] = x;
        let mut y = 0.0;
        let mut at = self.pos;
        for tap in &self.taps[..self.len] {
            y += tap * self.hist[at];
            at = at.wrapping_sub(1) & (RING - 1);
        }
        y
    }
}

/// One 2x upsampling stage: two polyphase branches run on the input, giving the two samples of
/// the doubled rate (already scaled by two, so the level is preserved).
#[derive(Clone, Debug, Default)]
struct UpStage {
    even: Phase,
    odd: Phase,
}

impl UpStage {
    fn design(&mut self, sr_in: f32, content_hz: f32, align: usize) -> Design {
        let d = design_halfband(sr_in, content_hz, align);
        self.even.set(&d.taps_even);
        self.odd.set(&d.taps_odd);
        d
    }

    #[inline]
    fn tick(&mut self, x: f32) -> (f32, f32) {
        (2.0 * self.even.tick(x), 2.0 * self.odd.tick(x))
    }

    fn clear(&mut self) {
        self.even.clear();
        self.odd.clear();
    }
}

/// One 2x downsampling stage: filters the two phases of the incoming doubled rate and keeps
/// every other sample.
#[derive(Clone, Debug, Default)]
struct DownStage {
    even: Phase,
    odd: Phase,
    /// The odd sample of the previous pair: the odd taps of a half-band reach one sample
    /// further back than the even ones.
    prev_odd: f32,
}

impl DownStage {
    fn design(&mut self, sr_in: f32, content_hz: f32, align: usize) -> Design {
        let d = design_halfband(sr_in, content_hz, align);
        self.even.set(&d.taps_even);
        self.odd.set(&d.taps_odd);
        d
    }

    #[inline]
    fn tick(&mut self, even: f32, odd: f32) -> f32 {
        let previous = std::mem::replace(&mut self.prev_odd, odd);
        self.even.tick(even) + self.odd.tick(previous)
    }

    fn clear(&mut self) {
        self.even.clear();
        self.odd.clear();
        self.prev_odd = 0.0;
    }
}

/// What a half-band design came out as: its two polyphase branches, its length in taps, its
/// delay in samples at the higher rate, and the top of the band it passes.
struct Design {
    taps_even: [f32; MAX_PHASE],
    taps_odd: [f32; MAX_PHASE],
    /// The group delay in samples at the higher rate: (len - 1) / 2.
    delay: usize,
    /// The highest frequency the design passes, in Hz at the higher rate.
    pass_hz: f32,
}

/// Kaiser's I0 (the zeroth-order modified Bessel function of the first kind), by its series.
fn i0(x: f32) -> f32 {
    let x = x * 0.5;
    let mut sum = 1.0f32;
    let mut term = 1.0f32;
    let mut k = 1.0f32;
    loop {
        term *= (x / k) * (x / k);
        sum += term;
        k += 1.0;
        if term < 1e-9 || k > 40.0 {
            break;
        }
    }
    sum
}

/// Designs one half-band filter for going from `sr_in` to `2 * sr_in`. `content_hz` is the
/// highest frequency the signal entering the stage can have; the passband is placed above it
/// (with a little margin) and the stopband starts at the Nyquist frequency of `sr_in`.
fn design_halfband(sr_in: f32, content_hz: f32, align: usize) -> Design {
    let rate = sr_in * 2.0;
    // Normalised to the higher rate: a half-band is centred on 0.25.
    let pass = (content_hz / rate + MARGIN).clamp(0.02, 0.235);
    let width = (0.5 - 2.0 * pass).max(0.01);
    // Kaiser's estimate of the length needed for `ATTENUATION` dB over that transition.
    let beta = 0.1102 * (ATTENUATION - 8.7);
    let est = (ATTENUATION - 8.0) / (2.285 * 2.0 * PI * width);
    let mut n = est.ceil().max(15.0) as usize + 1;
    // Odd, and one more than a multiple of `align`: the delay (n - 1) / 2 is then whole, and
    // (for the second stage of 4x, align 8) still whole when halved and quartered.
    n += (1 + align - n % align) % align;
    // Keep the filter within the fixed arrays: 141 taps is over 100 dB at the widest design.
    if n > MAX_TAPS {
        n = MAX_TAPS;
        if n % align != 1 {
            n -= 4;
        }
    }
    let m = (n - 1) / 2;
    let mut h = [0.0f32; MAX_TAPS + 1];
    let denom = i0(beta).max(1e-9);
    for (i, tap) in h.iter_mut().enumerate().take(n) {
        let d = i as f32 - m as f32;
        let ideal = if d == 0.0 {
            0.5
        } else {
            let x = 0.5 * d;
            let s = if x == 0.0 {
                1.0
            } else {
                (PI * x).sin() / (PI * x)
            };
            0.5 * s
        };
        let r = d / m.max(1) as f32;
        let w = i0(beta * (1.0 - r * r).max(0.0).sqrt()) / denom;
        *tap = ideal * w;
    }
    let mut even = [0.0f32; MAX_PHASE];
    let mut odd = [0.0f32; MAX_PHASE];
    let mut n_even = 0;
    let mut n_odd = 0;
    for (i, tap) in h.iter().enumerate().take(n) {
        if i % 2 == 0 {
            even[n_even] = *tap;
            n_even += 1;
        } else {
            odd[n_odd] = *tap;
            n_odd += 1;
        }
    }
    debug_assert!(n_even <= MAX_PHASE && n_odd <= MAX_PHASE);
    Design {
        taps_even: even,
        taps_odd: odd,
        delay: m,
        pass_hz: pass * rate,
    }
}

/// The oversampled rate of an effect: 1x, 2x or 4x.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mode(pub usize);

impl Mode {
    /// The mode for an Oversampling parameter value: Off (0), 2x (1) or 4x (2).
    pub fn from_value(value: f32) -> Self {
        if !value.is_finite() {
            return Mode(1);
        }
        match value.round() as i32 {
            1 => Mode(2),
            2 => Mode(4),
            _ => Mode(1),
        }
    }

    pub fn factor(self) -> usize {
        self.0
    }

    /// The delay the oversampling filters add, in samples at the base rate.
    pub fn latency(self, sample_rate: f32) -> usize {
        match self.0 {
            2 => design_halfband(sample_rate, content_hz(sample_rate), 4).delay,
            4 => {
                let a = design_halfband(sample_rate, content_hz(sample_rate), 4);
                let b = design_halfband(sample_rate * 2.0, a.pass_hz, 8);
                a.delay + b.delay / 2
            }
            _ => 0,
        }
    }
}

/// The highest frequency the effect's own audio band reaches, in Hz.
fn content_hz(sample_rate: f32) -> f32 {
    (0.45 * sample_rate).min(AUDIO_TOP)
}

/// One effect's oversampling: up to two 2x stages.
#[derive(Clone, Debug)]
pub(crate) struct Oversampler {
    sr: f32,
    mode: Mode,
    latency: usize,
    up_a: [UpStage; 2],
    down_a: [DownStage; 2],
    up_b: [UpStage; 2],
    down_b: [DownStage; 2],
}

impl Default for Oversampler {
    fn default() -> Self {
        Self {
            sr: 48_000.0,
            mode: Mode(1),
            latency: 0,
            up_a: Default::default(),
            down_a: Default::default(),
            up_b: Default::default(),
            down_b: Default::default(),
        }
    }
}

impl Oversampler {
    /// An oversampler for a new effect (not yet configured: call [`Self::set_mode`]).
    pub(crate) fn new(sample_rate: f32) -> Self {
        Self {
            sr: if sample_rate.is_finite() {
                sample_rate.clamp(8_000.0, 384_000.0)
            } else {
                48_000.0
            },
            ..Self::default()
        }
    }

    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    /// The delay the current mode adds, in samples at the base rate.
    pub(crate) fn latency_samples(&self) -> usize {
        self.latency
    }

    /// Changes how far the effect oversamples, redesigning the half-bands in place. No
    /// allocation: the coefficients and history are fixed arrays.
    pub(crate) fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode && (mode.0 == 1 || self.latency != 0) {
            return;
        }
        self.mode = mode;
        let content = content_hz(self.sr);
        match mode.0 {
            2 => {
                let d = self.up_a[0].design(self.sr, content, 4);
                self.down_a[0].design(self.sr, content, 4);
                self.up_a[1].design(self.sr, content, 4);
                self.down_a[1].design(self.sr, content, 4);
                self.latency = d.delay;
            }
            4 => {
                let a = self.up_a[0].design(self.sr, content, 4);
                self.down_a[0].design(self.sr, content, 4);
                self.up_a[1].design(self.sr, content, 4);
                self.down_a[1].design(self.sr, content, 4);
                let content_b = a.pass_hz;
                let b = self.up_b[0].design(self.sr * 2.0, content_b, 8);
                self.down_b[0].design(self.sr * 2.0, content_b, 8);
                self.up_b[1].design(self.sr * 2.0, content_b, 8);
                self.down_b[1].design(self.sr * 2.0, content_b, 8);
                self.latency = a.delay + b.delay / 2;
            }
            _ => {
                self.mode = Mode(1);
                self.latency = 0;
            }
        }
    }

    /// Runs the effect's nonlinearity at the oversampled rate. `nonlinear` gets one (left,
    /// right) sample at the oversampled rate and returns what the effect does to it.
    #[inline]
    pub(crate) fn process<F>(&mut self, l: f32, r: f32, nonlinear: &mut F) -> (f32, f32)
    where
        F: FnMut(f32, f32) -> (f32, f32),
    {
        match self.mode.0 {
            1 => nonlinear(l, r),
            2 => {
                let (l0, l1) = self.up_a[0].tick(l);
                let (r0, r1) = self.up_a[1].tick(r);
                let (y0, z0) = nonlinear(l0, r0);
                let (y1, z1) = nonlinear(l1, r1);
                (self.down_a[0].tick(y0, y1), self.down_a[1].tick(z0, z1))
            }
            _ => {
                let (la0, la1) = self.up_a[0].tick(l);
                let (ra0, ra1) = self.up_a[1].tick(r);
                let (lb0, lb1) = self.up_b[0].tick(la0);
                let (lb2, lb3) = self.up_b[0].tick(la1);
                let (rb0, rb1) = self.up_b[1].tick(ra0);
                let (rb2, rb3) = self.up_b[1].tick(ra1);
                let (y0, z0) = nonlinear(lb0, rb0);
                let (y1, z1) = nonlinear(lb1, rb1);
                let (y2, z2) = nonlinear(lb2, rb2);
                let (y3, z3) = nonlinear(lb3, rb3);
                let dl0 = self.down_b[0].tick(y0, y1);
                let dl1 = self.down_b[0].tick(y2, y3);
                let dr0 = self.down_b[1].tick(z0, z1);
                let dr1 = self.down_b[1].tick(z2, z3);
                (self.down_a[0].tick(dl0, dl1), self.down_a[1].tick(dr0, dr1))
            }
        }
    }

    /// Puts the filter memory back to silence, keeping the mode.
    pub(crate) fn reset(&mut self) {
        for u in self.up_a.iter_mut().chain(self.up_b.iter_mut()) {
            u.clear();
        }
        for d in self.down_a.iter_mut().chain(self.down_b.iter_mut()) {
            d.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// A hot sine, so the echo of an impulse stands out.
    fn sine(hz: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (TAU * hz * i as f32 / SR).sin() * 0.5)
            .collect()
    }

    #[test]
    fn the_filter_lengths_are_odd_and_one_more_than_a_multiple_of_four() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for content in [20_000.0, 10_000.0, 1_000.0] {
                let d = design_halfband(sr, content, 4);
                let len = d.delay * 2 + 1;
                assert!(len % 2 == 1, "{sr} {content}: {len}");
                assert_eq!(len % 4, 1, "{sr} {content}: {len}");
                assert!(len <= MAX_TAPS);
            }
        }
    }

    /// Runs one sample through the oversampler with a gain of one and returns it.
    fn identity(os: &mut Oversampler, x: f32) -> f32 {
        os.process(x, x, &mut |l, r| (l, r)).0
    }

    #[test]
    fn the_round_trip_is_linear_phase_with_the_reported_latency() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for mode in [Mode(2), Mode(4)] {
                let mut os = Oversampler::new(sr);
                os.set_mode(mode);
                let reported = os.latency_samples();
                assert!(reported > 0, "{sr} {mode:?}");
                let n = reported + 2000;
                let mut out = Vec::new();
                for i in 0..n {
                    out.push(identity(&mut os, if i == 100 { 1.0 } else { 0.0 }));
                }
                // The impulse comes out (as a symmetric response) at the reported latency.
                let peak = out
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let centre = (peak as f32) - 100.0;
                assert!(
                    (centre - reported as f32).abs() < 1.0,
                    "{sr} {mode:?}: reported {reported}, peak {centre}"
                );
                // Unity gain at DC (the response sums to one).
                let mut os = Oversampler::new(sr);
                os.set_mode(mode);
                let mut y = 0.0;
                for _ in 0..(reported + 500) {
                    y = identity(&mut os, 1.0);
                }
                assert!((y - 1.0).abs() < 0.01, "{sr} {mode:?}: {y}");
            }
        }
    }

    #[test]
    fn the_round_trip_nulls_a_tone_at_the_reported_latency() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for mode in [Mode(2), Mode(4)] {
                for hz in [100.0f32, 1_000.0, 5_000.0] {
                    let n = 24_000usize;
                    let input: Vec<f32> = (0..n)
                        .map(|i| (TAU * hz * i as f32 / sr).sin() * 0.5)
                        .collect();
                    let mut os = Oversampler::new(sr);
                    os.set_mode(mode);
                    let latency = os.latency_samples();
                    let mut wet = Vec::with_capacity(n);
                    for x in &input {
                        wet.push(identity(&mut os, *x));
                    }
                    // The dry sound delayed by the reported latency lines up with the wet
                    // one: the filters are linear phase, so nothing of the tone is left.
                    let mut worst = 0f32;
                    for i in 8_000..n - latency {
                        worst = worst.max((wet[i] - input[i - latency]).abs());
                    }
                    assert!(
                        worst < 5e-3,
                        "{sr} {mode:?} {hz} Hz: worst difference {worst} at latency {latency}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_mode_can_change_in_place_and_a_reset_silences_it() {
        let mut os = Oversampler::new(SR);
        assert_eq!(os.mode(), Mode(1));
        assert_eq!(os.latency_samples(), 0);
        os.set_mode(Mode(2));
        let two = os.latency_samples();
        os.set_mode(Mode(4));
        let four = os.latency_samples();
        assert!(two > 0 && four > two, "{two} {four}");
        for _ in 0..10_000 {
            identity(&mut os, 0.5);
        }
        os.set_mode(Mode(1));
        assert_eq!(os.latency_samples(), 0);
        // Back to 1x the round trip is exact and adds no delay.
        for i in 0..10 {
            let x = if i == 3 { 0.25 } else { 0.0 };
            assert_eq!(identity(&mut os, x), x);
        }
        os.set_mode(Mode(4));
        for _ in 0..10_000 {
            identity(&mut os, 0.5);
        }
        os.reset();
        for _ in 0..100 {
            assert_eq!(identity(&mut os, 0.0), 0.0);
        }
    }

    #[test]
    fn a_tone_passes_at_its_own_level() {
        for mode in [Mode(2), Mode(4)] {
            let mut os = Oversampler::new(SR);
            os.set_mode(mode);
            let input = sine(1_000.0, 48_000);
            let mut out = Vec::new();
            for x in &input {
                out.push(identity(&mut os, *x));
            }
            let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            let level = rms(&out[20_000..]) / rms(&input[20_000..]);
            assert!((level - 1.0).abs() < 0.01, "{mode:?}: {level}");
        }
    }
}
