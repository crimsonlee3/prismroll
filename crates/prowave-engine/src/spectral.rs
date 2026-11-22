//! Spectral dynamics core: a streaming STFT with 75 % overlap-add and a per-bin gain callback.
//!
//! Logic Pro equivalent: none (Pro-Q 4's *spectral dynamics*; see [`crate::eq`]). A normal
//! dynamic EQ moves a whole band's gain; this processor lets each FFT bin inside a band's range
//! decide for itself, so a resonance can be ducked while the rest of the band passes untouched.
//!
//! # Why an STFT
//!
//! The band's gain is applied to the complex spectrum of a short window of the signal: analysis
//! (windowed FFT) → a gain per positive-frequency bin → synthesis (inverse FFT, window, add).
//!
//! - **Window**: square-root Hann for both analysis and synthesis, so the product of the two
//!   windows is a Hann window; with four overlapping frames (`hop = size / 4`) the sum of the
//!   window products is exactly 2, which the processor divides out. A gain of 0 dB in every bin
//!   therefore reconstructs the input (floating-point rounding only).
//! - **Latency**: `size - 1` samples. A frame that starts at sample `p` cannot be transformed
//!   before its last sample `p + size - 1` arrives, and the newest frame a sample needs is the
//!   one starting at that sample's own hop, so the cleanest constant delay is one frame minus
//!   one sample. The engine reports it through the effect's latency so the mixer's delay
//!   compensation makes up for it; a band that is not spectral adds nothing.
//! - **No zipper**: the overlap-add itself cross-fades four frames over every output sample, so
//!   even a gain that steps at a frame boundary is applied through a smooth window sum. The EQ
//!   layer additionally smooths its per-bin gain with the band's attack/release.
//!
//! Everything is allocated when the processor is made:
//! [`SpectralProcessor::process`] allocates, locks and logs nothing.
//!
//! # Resolution
//!
//! [`Resolution::Low`] is a 1024-point FFT (46.9 Hz per bin at 48 kHz), [`Resolution::Medium`]
//! 2048 and [`Resolution::High`] 4096. The spectrum and bin ranges are computed at the chosen
//! size; changing the resolution restarts the overlap-add from silence (a resolution change is
//! not a parameter that moves during a note in practice, and restarting keeps it click-free).
#![forbid(unsafe_code)]

use crate::convolver::Fft;
use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};

/// FFT sizes the spectral processor offers, in samples.
pub const SIZES: [usize; 3] = [1024, 2048, 4096];
/// The largest FFT size (the High resolution).
pub const MAX_SIZE: usize = SIZES[2];
/// Positive-frequency bins at [`MAX_SIZE`].
pub const MAX_BINS: usize = MAX_SIZE / 2 + 1;
/// Frames overlap four deep: a hop of `size / 4` (75 %).
pub const OVERLAP: usize = 4;
/// Display bins a published per-bin gain curve has, logarithmically spaced from
/// [`crate::analyzer::MIN_HZ`] to [`crate::analyzer::MAX_HZ`]. The display is much coarser than
/// the FFT on purpose: 192 points is more than the 920-pixel EQ display can resolve, and it
/// keeps the wait-free publish small.
pub const DISPLAY_BINS: usize = 192;

/// The FFT resolution of the spectral dynamics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// 1024-point FFT: 46.9 Hz bins at 48 kHz, the shortest latency.
    Low,
    /// 2048-point FFT: 23.4 Hz bins at 48 kHz.
    Medium,
    /// 4096-point FFT: 11.7 Hz bins at 48 kHz, the best low-frequency detail.
    High,
}

impl Resolution {
    /// The resolutions in menu order.
    pub const ALL: [Resolution; 3] = [Resolution::Low, Resolution::Medium, Resolution::High];

    /// The FFT size this resolution uses, in samples.
    pub fn size(self) -> usize {
        match self {
            Resolution::Low => SIZES[0],
            Resolution::Medium => SIZES[1],
            Resolution::High => SIZES[2],
        }
    }

    /// The parameter value (0, 1, 2) of this resolution.
    pub fn value(self) -> f32 {
        match self {
            Resolution::Low => 0.0,
            Resolution::Medium => 1.0,
            Resolution::High => 2.0,
        }
    }

    /// The resolution a parameter value names (anything else is Medium).
    pub fn from_value(value: f32) -> Self {
        if !value.is_finite() {
            return Resolution::Medium;
        }
        match value.round().clamp(0.0, 2.0) as u8 {
            0 => Resolution::Low,
            1 => Resolution::Medium,
            _ => Resolution::High,
        }
    }

    /// The display name.
    pub fn name(self) -> &'static str {
        match self {
            Resolution::Low => "Low",
            Resolution::Medium => "Medium",
            Resolution::High => "High",
        }
    }

    /// The latency this resolution adds, in samples (`size - 1`; the same at every sample rate
    /// because the FFT size is fixed).
    pub fn latency(self) -> usize {
        self.size() - 1
    }

    /// The index of this resolution among [`Resolution::ALL`] (0..=2), for parameter values.
    pub fn index(self) -> usize {
        match self {
            Resolution::Low => 0,
            Resolution::Medium => 1,
            Resolution::High => 2,
        }
    }
}

/// The FFT tables and windows every spectral processor shares (they depend only on the size).
/// Built once, off the audio thread, when the first equaliser is made.
struct Kernels {
    ffts: [Fft; 3],
    window: [[f32; MAX_SIZE]; 3],
    window_sum: [f32; 3],
}

impl Kernels {
    fn new() -> Self {
        let ffts = [Fft::new(SIZES[0]), Fft::new(SIZES[1]), Fft::new(SIZES[2])];
        let mut window = [[0.0f32; MAX_SIZE]; 3];
        let mut window_sum = [0.0f32; 3];
        for (i, size) in SIZES.iter().copied().enumerate() {
            let mut sum = 0.0;
            for (n, w) in window[i].iter_mut().take(size).enumerate() {
                // Square-root Hann: the analysis and synthesis windows multiply to a Hann
                // window, whose four phases sum to 2.
                *w = (0.5 - 0.5 * (TAU * n as f32 / size as f32).cos()).sqrt();
                sum += *w;
            }
            window_sum[i] = sum;
        }
        Self {
            ffts,
            window,
            window_sum,
        }
    }
}

/// The shared kernels, built on first use (from the thread that makes an equaliser, never the
/// audio thread).
fn kernels() -> Arc<Kernels> {
    static KERNELS: OnceLock<Arc<Kernels>> = OnceLock::new();
    KERNELS.get_or_init(|| Arc::new(Kernels::new())).clone()
}

/// One analysis frame, handed to a [`BinGain`] once per hop.
#[derive(Clone, Copy)]
pub struct Frame<'a> {
    /// The sample rate the analysis runs at.
    pub sample_rate: f32,
    /// The FFT size.
    pub size: usize,
    /// The number of positive-frequency bins (including DC and Nyquist), `size / 2 + 1`.
    pub bins: usize,
    /// The sum of the analysis window, for calibrating a sine's magnitude to 0 dB.
    window_sum: f32,
    re_l: &'a [f32],
    im_l: &'a [f32],
    re_r: &'a [f32],
    im_r: &'a [f32],
}

impl Frame<'_> {
    /// The centre frequency of bin `k`, in Hz.
    pub fn bin_hz(&self, k: usize) -> f32 {
        k.min(self.bins - 1) as f32 * self.sample_rate / self.size as f32
    }

    /// The level of bin `k` in dBFS (a full-scale sine reads 0 dB), from the louder channel so
    /// the two channels trigger together and the stereo image holds.
    pub fn bin_db(&self, k: usize) -> f32 {
        let mag = self.bin_amplitude(k);
        if mag > 1e-7 {
            20.0 * mag.log10()
        } else {
            -120.0
        }
    }

    /// The linear amplitude of bin `k` (the loudest channel), `1.0` for a full-scale sine.
    fn bin_amplitude(&self, k: usize) -> f32 {
        let lm = self.re_l[k] * self.re_l[k] + self.im_l[k] * self.im_l[k];
        let rm = self.re_r[k] * self.re_r[k] + self.im_r[k] * self.im_r[k];
        lm.max(rm).sqrt() * 2.0 / self.window_sum
    }
}

/// The per-bin gain policy: the EQ implements this to put its spectral bands' dynamic gain on
/// the spectrum. Called once per frame, on the audio thread, and must not allocate.
pub trait BinGain {
    /// Writes the gain in dB for each positive-frequency bin 0..`frame.bins` into `gain_db`.
    /// The values are applied symmetrically to the positive and negative frequencies, so the
    /// output stays real. `gain_db` is longer than `frame.bins`; only the first are read.
    fn gains_db(&mut self, frame: &Frame, gain_db: &mut [f32]);
}

/// A streaming STFT with 75 % overlap-add: stereo in, stereo out, one sample at a time.
///
/// The caller supplies a [`BinGain`] that decides the gain of every FFT bin per frame. With a
/// gain of 0 dB everywhere the output is the input delayed by [`SpectralProcessor::latency`]
/// (floating-point rounding only), which is what makes a spectral band with no dynamics null
/// against the static EQ.
#[derive(Clone)]
pub struct SpectralProcessor {
    sample_rate: f32,
    kernels: Arc<Kernels>,
    resolution: Resolution,
    size: usize,
    hop: usize,
    latency: usize,
    window: [f32; MAX_SIZE],
    window_sum: f32,
    /// The newest `size` input samples per channel, circular.
    input: [[f32; MAX_SIZE]; 2],
    /// Overlap-add accumulators per channel, circular.
    output: [[f32; MAX_SIZE]; 2],
    /// Windowed spectrum of both channels (analysis scratch).
    re_l: [f32; MAX_SIZE],
    im_l: [f32; MAX_SIZE],
    re_r: [f32; MAX_SIZE],
    im_r: [f32; MAX_SIZE],
    /// The gain in dB the last frame asked for, per bin.
    gains_db: [f32; MAX_BINS],
    /// Samples received since the last reset.
    t: u64,
    /// Whether the first frame's zero-padded pre-roll is done.
    started: bool,
}

impl SpectralProcessor {
    /// Builds a processor at `sample_rate` with [`Resolution::Medium`]. All buffers are
    /// allocated here; the FFT tables and windows are shared by every processor.
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let mut processor = Self {
            sample_rate,
            kernels: kernels(),
            resolution: Resolution::Medium,
            size: 0,
            hop: 0,
            latency: 0,
            window: [0.0; MAX_SIZE],
            window_sum: 0.0,
            input: [[0.0; MAX_SIZE]; 2],
            output: [[0.0; MAX_SIZE]; 2],
            re_l: [0.0; MAX_SIZE],
            im_l: [0.0; MAX_SIZE],
            re_r: [0.0; MAX_SIZE],
            im_r: [0.0; MAX_SIZE],
            gains_db: [0.0; MAX_BINS],
            t: 0,
            started: false,
        };
        processor.set_resolution(Resolution::Medium);
        processor
    }

    /// The sample rate the processor runs at.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// The resolution in use.
    pub fn resolution(&self) -> Resolution {
        self.resolution
    }

    /// The FFT size in use.
    pub fn size(&self) -> usize {
        self.size
    }

    /// The hop between frames, `size / 4`.
    pub fn hop(&self) -> usize {
        self.hop
    }

    /// The delay the processor adds, in samples (`size - 1`).
    pub fn latency(&self) -> usize {
        self.latency
    }

    /// Changes the FFT resolution and restarts the overlap-add from silence. Allocation-free
    /// (the tables and windows are shared), so a parameter change can do it on the audio
    /// thread.
    pub fn set_resolution(&mut self, resolution: Resolution) {
        let index = resolution.index();
        self.resolution = resolution;
        self.size = SIZES[index];
        self.hop = self.size / OVERLAP;
        self.latency = self.size - 1;
        self.window[..self.size].copy_from_slice(&self.kernels.window[index][..self.size]);
        self.window_sum = self.kernels.window_sum[index];
        self.reset();
    }

    /// Clears the signal memory and the delay: the next output starts from silence.
    pub fn reset(&mut self) {
        self.input = [[0.0; MAX_SIZE]; 2];
        self.output = [[0.0; MAX_SIZE]; 2];
        self.re_l = [0.0; MAX_SIZE];
        self.im_l = [0.0; MAX_SIZE];
        self.re_r = [0.0; MAX_SIZE];
        self.im_r = [0.0; MAX_SIZE];
        self.gains_db = [0.0; MAX_BINS];
        self.t = 0;
        self.started = false;
    }

    /// One stereo sample in, one out (delayed by [`latency`](Self::latency) samples). The gain
    /// callback is called once per hop with the newest analysis frame. Allocation-free.
    #[inline]
    pub fn process<G: BinGain>(&mut self, l: f32, r: f32, gains: &mut G) -> (f32, f32) {
        let t = self.t as usize;
        self.input[0][t % self.size] = l;
        self.input[1][t % self.size] = r;
        let now = t + 1;

        // A frame ending at `now` starts at `now - size`, which is on the hop grid.
        if now >= self.size && (now - self.size).is_multiple_of(self.hop) {
            let start = (now - self.size) as isize;
            if self.started {
                self.analyze(start);
                self.call_gains(gains);
                self.synthesize(start);
            } else {
                // The first frame: the three frames before it are needed to reconstruct the
                // first hop of output, and all of their input has arrived by now. Compute the
                // gains once from the newest frame and apply them to all four, so the first
                // samples already have the right level instead of fading in.
                self.analyze(start);
                self.call_gains(gains);
                for back in (0..OVERLAP).rev() {
                    let pre = start - (back as isize) * self.hop as isize;
                    self.synthesize_gains_only(pre);
                }
                self.started = true;
            }
        }

        if now > self.latency {
            let n = now - 1 - self.latency;
            let index = n % self.size;
            let out = (self.output[0][index] * 0.5, self.output[1][index] * 0.5);
            self.output[0][index] = 0.0;
            self.output[1][index] = 0.0;
            self.t += 1;
            out
        } else {
            self.t += 1;
            (0.0, 0.0)
        }
    }

    /// One analysis frame at absolute start `start` (may be negative during the pre-roll).
    fn analyze(&mut self, start: isize) {
        let n = self.size;
        let window = &self.window;
        let input = &self.input;
        for j in 0..n {
            let abs = start + j as isize;
            if abs < 0 {
                self.re_l[j] = 0.0;
                self.re_r[j] = 0.0;
            } else {
                let index = (abs as usize) % n;
                self.re_l[j] = input[0][index] * window[j];
                self.re_r[j] = input[1][index] * window[j];
            }
            self.im_l[j] = 0.0;
            self.im_r[j] = 0.0;
        }
        let fft = &self.kernels.ffts[self.resolution.index()];
        fft.run(&mut self.re_l, &mut self.im_l, false);
        fft.run(&mut self.re_r, &mut self.im_r, false);
    }

    /// Hands the analysis frame to the gain policy.
    fn call_gains<G: BinGain>(&mut self, gains: &mut G) {
        let frame = Frame {
            sample_rate: self.sample_rate,
            size: self.size,
            bins: self.size / 2 + 1,
            window_sum: self.window_sum,
            re_l: &self.re_l,
            im_l: &self.im_l,
            re_r: &self.re_r,
            im_r: &self.im_r,
        };
        gains.gains_db(&frame, &mut self.gains_db);
    }

    /// Applies the current gains at frame start `start`, unmoved by any new policy decision.
    fn synthesize(&mut self, start: isize) {
        self.apply_gains();
        self.overlap_add(start);
    }

    /// The pre-roll frames: analyse the old frame at `start`, apply the gains already computed
    /// for the newest frame, and overlap-add it.
    fn synthesize_gains_only(&mut self, start: isize) {
        self.analyze(start);
        self.apply_gains();
        self.overlap_add(start);
    }

    /// Multiplies both channels' spectra by the per-bin gains (symmetric in frequency).
    fn apply_gains(&mut self) {
        let bins = self.size / 2 + 1;
        for k in 0..bins {
            let db = self.gains_db[k];
            let g = if db.is_finite() {
                10f32.powf(db.clamp(-120.0, 60.0) / 20.0)
            } else {
                1.0
            };
            // Positive frequency, and its negative mirror (bin `size - k`).
            self.re_l[k] *= g;
            self.im_l[k] *= g;
            self.re_r[k] *= g;
            self.im_r[k] *= g;
            if k > 0 && k < self.size / 2 {
                let m = self.size - k;
                self.re_l[m] *= g;
                self.im_l[m] *= g;
                self.re_r[m] *= g;
                self.im_r[m] *= g;
            }
        }
    }

    /// Inverse transform, synthesis window, and add into the overlap-add ring.
    fn overlap_add(&mut self, start: isize) {
        let n = self.size;
        let inverse = true;
        let fft = &self.kernels.ffts[self.resolution.index()];
        fft.run(&mut self.re_l, &mut self.im_l, inverse);
        fft.run(&mut self.re_r, &mut self.im_r, inverse);
        for j in 0..n {
            let abs = start + j as isize;
            if abs < 0 {
                continue;
            }
            let index = (abs as usize) % n;
            let w = self.window[j];
            self.output[0][index] += self.re_l[j] * w;
            self.output[1][index] += self.re_r[j] * w;
        }
    }
}

impl std::fmt::Debug for SpectralProcessor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpectralProcessor")
            .field("sample_rate", &self.sample_rate)
            .field("resolution", &self.resolution)
            .field("size", &self.size)
            .field("latency", &self.latency)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// A fixed gain for the bins whose centre frequency lies inside a range: the simplest
    /// possible policy, enough to test the STFT itself.
    struct BandGain {
        lo_hz: f32,
        hi_hz: f32,
        db: f32,
    }

    impl BinGain for BandGain {
        fn gains_db(&mut self, frame: &Frame, gain_db: &mut [f32]) {
            for (k, out) in gain_db.iter_mut().enumerate() {
                if k >= frame.bins {
                    break;
                }
                let hz = frame.bin_hz(k);
                *out = if hz >= self.lo_hz && hz <= self.hi_hz {
                    self.db
                } else {
                    0.0
                };
            }
        }
    }

    /// An all-zero-gain policy: the processor must reconstruct the input, delayed.
    struct Null;

    impl BinGain for Null {
        fn gains_db(&mut self, frame: &Frame, gain_db: &mut [f32]) {
            for out in gain_db.iter_mut().take(frame.bins) {
                *out = 0.0;
            }
        }
    }

    fn sine(hz: f32, n: usize) -> f32 {
        (TAU * hz * n as f32 / SR).sin()
    }

    /// Runs `input` through a fresh processor with the given policy and returns the output.
    fn run<G: BinGain>(
        resolution: Resolution,
        input: &[f32],
        gains: &mut G,
    ) -> (SpectralProcessor, Vec<f32>) {
        let mut processor = SpectralProcessor::new(SR);
        processor.set_resolution(resolution);
        let mut out = Vec::with_capacity(input.len());
        for &x in input {
            let (l, _) = processor.process(x, x, gains);
            out.push(l);
        }
        (processor, out)
    }

    fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
    }

    fn db(ratio: f32) -> f32 {
        20.0 * ratio.max(1e-12).log10()
    }

    #[test]
    fn a_tone_inside_the_band_is_reduced_by_the_bands_gain() {
        for resolution in Resolution::ALL {
            let n = SR as usize; // 1 s
            let input: Vec<f32> = (0..n).map(|i| 0.5 * sine(1_000.0, i)).collect();
            let mut gain = BandGain {
                lo_hz: 800.0,
                hi_hz: 1_200.0,
                db: -12.0,
            };
            let (processor, out) = run(resolution, &input, &mut gain);
            // Skip the delay and the 42 ms the overlap-add takes to settle.
            let skip = processor.latency() + processor.size();
            let before = rms(&input[skip..]);
            let after = rms(&out[skip..]);
            let reduction = db(after / before);
            assert!(
                (reduction + 12.0).abs() < 0.5,
                "{:?}: expected -12 dB, got {reduction:.2} dB",
                resolution
            );
        }
    }

    #[test]
    fn a_tone_outside_the_band_passes_untouched() {
        let n = SR as usize;
        let input: Vec<f32> = (0..n).map(|i| 0.5 * sine(1_000.0, i)).collect();
        // The gain acts only well above the tone; its leakage there is negligible.
        let mut gain = BandGain {
            lo_hz: 3_500.0,
            hi_hz: 4_500.0,
            db: -18.0,
        };
        let (processor, out) = run(Resolution::Medium, &input, &mut gain);
        let skip = processor.latency() + processor.size();
        let before = rms(&input[skip..]);
        let after = rms(&out[skip..]);
        assert!(
            db(after / before).abs() < 0.1,
            "a 1 kHz tone outside the band must not change: {:.3} dB",
            db(after / before)
        );
        // And sample-by-sample it is the delayed input.
        let latency = processor.latency();
        let mut worst = 0.0f32;
        for i in skip..n {
            worst = worst.max((out[i] - input[i - latency]).abs());
        }
        assert!(worst < 1e-3, "untouched output differs by {worst}");
    }

    #[test]
    fn no_dynamics_nulls_against_the_delayed_input() {
        for resolution in Resolution::ALL {
            let n = SR as usize / 2;
            let mut input = Vec::with_capacity(n);
            for i in 0..n {
                // Music-like: a few tones and a little noise.
                input.push(
                    0.3 * sine(220.0, i)
                        + 0.2 * sine(3_000.0, i)
                        + 0.05 * ((i as f32 * 12_989.0).sin()),
                );
            }
            let (processor, out) = run(resolution, &input, &mut Null);
            let latency = processor.latency();
            let mut worst = 0.0f32;
            let mut reference = 0.0f32;
            for i in latency..n {
                let diff = out[i] - input[i - latency];
                worst = worst.max(diff.abs());
                reference = reference.max(input[i - latency].abs());
            }
            let null_db = db(worst / reference);
            assert!(
                null_db < -100.0,
                "{:?}: no-dynamics null is {null_db:.1} dB, want below -100 dB",
                resolution
            );
        }
    }

    #[test]
    fn the_reported_latency_is_the_delay_it_adds() {
        for (resolution, size) in Resolution::ALL.into_iter().zip(SIZES) {
            assert_eq!(resolution.latency(), size - 1);
            let mut input = vec![0.0f32; 8_000];
            input[100] = 1.0;
            let mut gain = BandGain {
                lo_hz: 0.0,
                hi_hz: 24_000.0,
                db: 0.0,
            };
            let (processor, out) = run(resolution, &input, &mut gain);
            assert_eq!(processor.latency(), size - 1, "{resolution:?}");
            // The impulse shows up exactly `latency` samples later.
            let peak = out
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                .map(|(i, _)| i)
                .unwrap_or(0);
            assert_eq!(
                peak,
                100 + processor.latency(),
                "{resolution:?}: impulse at {peak}, latency says {}",
                processor.latency()
            );
            // Nothing comes out before the delay (the pre-roll only fills the first hop).
            let early = out[..processor.latency()]
                .iter()
                .fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(early < 1e-6, "output before the latency: {early}");
        }
    }

    #[test]
    fn an_abrupt_gain_step_does_not_zipper() {
        // A 1 kHz tone whose bin gain steps between 0 and -18 dB at every frame: the overlap-add
        // cross-fades four frames, so no sample may jump like a hard gain change would.
        struct Steps {
            db: f32,
            frames: usize,
        }
        impl BinGain for Steps {
            fn gains_db(&mut self, frame: &Frame, gain_db: &mut [f32]) {
                self.frames += 1;
                let db = if (self.frames / 2) % 2 == 0 {
                    0.0
                } else {
                    self.db
                };
                for (k, out) in gain_db.iter_mut().enumerate() {
                    if k >= frame.bins {
                        break;
                    }
                    let hz = frame.bin_hz(k);
                    *out = if (800.0..=1_200.0).contains(&hz) {
                        db
                    } else {
                        0.0
                    };
                }
            }
        }
        let n = 2 * SR as usize;
        let input: Vec<f32> = (0..n).map(|i| 0.5 * sine(1_000.0, i)).collect();
        let mut gain = Steps {
            db: -18.0,
            frames: 0,
        };
        let (processor, out) = run(Resolution::Medium, &input, &mut gain);
        let skip = processor.latency() + 2 * processor.size();
        // A hard switch between 0 and -18 dB would jump by 0.5 * (1 - 0.126) = 0.44 in one
        // sample if it happened at once. A sine of 0.5 at 1 kHz moves at most 0.065 per sample.
        let mut biggest_step = 0.0f32;
        for pair in out[skip..].windows(2) {
            biggest_step = biggest_step.max((pair[1] - pair[0]).abs());
        }
        let sine_step = 0.5 * TAU * 1_000.0 / SR;
        assert!(
            biggest_step < 6.0 * sine_step,
            "largest sample step {biggest_step:.4} looks like a zipper (sine step {sine_step:.4})"
        );
        // The tone itself is still there (the gain moves, it does not mute).
        assert!(rms(&out[skip..]) > 0.1, "the tone disappeared");
    }

    #[test]
    fn a_silent_input_stays_silent_and_finite() {
        for resolution in Resolution::ALL {
            let mut gain = BandGain {
                lo_hz: 100.0,
                hi_hz: 1_000.0,
                db: -30.0,
            };
            let (_, out) = run(resolution, &[0.0f32; 20_000], &mut gain);
            assert!(out.iter().all(|x| x.is_finite()));
            assert!(
                out.iter().all(|x| *x == 0.0),
                "{resolution:?}: silence made sound"
            );
        }
    }

    #[test]
    fn changing_the_resolution_restarts_cleanly_at_the_new_latency() {
        let n = SR as usize;
        let input: Vec<f32> = (0..n).map(|i| 0.5 * sine(1_000.0, i)).collect();
        let mut gain = BandGain {
            lo_hz: 0.0,
            hi_hz: 24_000.0,
            db: 0.0,
        };
        let mut processor = SpectralProcessor::new(SR);
        let mut out = Vec::with_capacity(n);
        for &x in &input {
            out.push(processor.process(x, x, &mut gain).0);
        }
        for resolution in Resolution::ALL {
            processor.set_resolution(resolution);
            assert_eq!(processor.resolution(), resolution);
            assert_eq!(processor.latency(), resolution.size() - 1);
            for (i, &x) in input.iter().enumerate() {
                let y = processor.process(x, x, &mut gain).0;
                assert!(y.is_finite(), "{resolution:?} went non-finite at {i}");
                out.push(y);
            }
        }
        // Steady state after the last change is the delayed input again.
        let tail = &out[out.len() - 2_000..];
        assert!(
            rms(tail) > 0.3,
            "the tone did not come back after a resolution change"
        );
    }

    #[test]
    fn the_audio_side_never_allocates() {
        let mut processor = SpectralProcessor::new(SR);
        // Prime every buffer and the pre-roll before the guard.
        let mut gain = BandGain {
            lo_hz: 800.0,
            hi_hz: 1_200.0,
            db: -9.0,
        };
        for i in 0..10_000 {
            processor.process(sine(1_000.0, i), sine(1_000.0, i), &mut gain);
        }
        assert_no_alloc::assert_no_alloc(|| {
            for i in 0..40_000 {
                let x = 0.5 * sine(1_000.0, i);
                processor.process(x, x, &mut gain);
                if i == 20_000 {
                    // A knob-driven resolution change mid-stream must be allocation-free too.
                    processor.set_resolution(Resolution::High);
                }
            }
            processor.reset();
            processor.set_resolution(Resolution::Low);
        });
    }

    #[test]
    fn the_bin_levels_read_a_sine_at_its_own_frequency() {
        // A struct that records the analysis: the 1 kHz bin must read about -6 dBFS for a
        // half-scale sine, and the neighbouring bins much less.
        struct Record {
            levels: Vec<f32>,
        }
        impl BinGain for Record {
            fn gains_db(&mut self, frame: &Frame, gain_db: &mut [f32]) {
                if self.levels.is_empty() {
                    self.levels = (0..frame.bins).map(|k| frame.bin_db(k)).collect();
                }
                for out in gain_db.iter_mut().take(frame.bins) {
                    *out = 0.0;
                }
            }
        }
        let n = SR as usize / 4;
        let mut processor = SpectralProcessor::new(SR);
        processor.set_resolution(Resolution::Medium);
        let mut recorder = Record { levels: Vec::new() };
        for i in 0..n {
            processor.process(
                0.5 * sine(1_000.0, i),
                0.5 * sine(1_000.0, i),
                &mut recorder,
            );
        }
        let bin = (1_000.0 * processor.size() as f32 / SR).round() as usize;
        let level = recorder.levels[bin];
        assert!(
            (level + 6.02).abs() < 1.0,
            "the 1 kHz bin reads {level:.2} dBFS, want about -6"
        );
        let neighbour = recorder.levels[bin + 4].max(recorder.levels[bin.saturating_sub(4)]);
        assert!(neighbour < level - 20.0, "window leakage is too high");
    }
}
