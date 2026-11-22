//! Audio → GUI analysis tap for the plug-in windows: **spectrum fill**, **level history**, the
//! **GR trace**, the EQ's **per-bin spectral gain** (Pro-Q 4's spectral-dynamics display), and
//! the time-based effects' **motion** (the Tape Delay's echo field, the Chorus' voices and the
//! Phaser's sweep — see [`Motion`]).
//!
//! The audio thread writes into preallocated triple buffers; the GUI thread reads the newest
//! complete snapshot. The audio side is wait-free: it never locks, waits for the GUI or
//! allocates. The GUI side ([`Spectrum`] and [`History`]) copies a published snapshot out of the
//! triple buffer; a reader that falls behind simply skips the frames it did not see, which is
//! exactly what a display driven at 30–60 Hz wants.
//!
//! [`AnalyzerTap`] owns every buffer it needs (FFT tables, window, sample ring, scratch and the
//! triple-buffer slots) from construction, so [`AnalyzerTap::push`] performs no allocation, no
//! syscall and no formatting.
//!
//! # Reading from the GUI
//!
//! [`Spectrum`] and [`History`] are snapshots, refreshed by [`Analyzer::update`] (or
//! [`Spectrum::update`] / [`History::update`] individually):
//!
//! ```ignore
//! // Once per frame, while the plug-in window is open:
//! analyzer.set_enabled(true);
//! analyzer.watch_slot(slot);          // this insert's post-insert signal
//! analyzer.update();
//! for (i, db) in analyzer.spectrum.bins().iter().enumerate() { /* spectrum fill */ }
//! let level = analyzer.history.peak();                       // level history
//! for &(seconds_ago, reduction_db) in analyzer.history.trace() { /* GR trace */ }
//! ```
//!
//! The `&mut self` on `update` matters: a `&[f32]` returned by `bins()` borrows the last
//! snapshot. Calling `update()` in place is what makes an update sound; it is deliberately not
//! hidden behind `&self`, because swapping a snapshot while a caller still holds a slice into
//! the old one would not be safe.
//!
//! # Audio-thread cost
//!
//! A 512-point FFT is run once per `sample_rate / 50` samples (about 50 Hz) over the newest 512
//! samples, only while the tap is enabled. The engine caches the enabled flag once per callback
//! and skips the tap entirely otherwise. The analyzer is disabled by default; the GUI enables the
//! tap while a plug-in window is open, so a closed window costs nothing.
#![forbid(unsafe_code)]

use crate::convolver::Fft;
use crate::fx::{FxMotion, MotionSource};
use crate::spectral::DISPLAY_BINS;
use crate::triple::{triple_buffer, Reader, Writer};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

/// FFT length: 512 points, as the plug-in display asks for.
pub const FFT_SIZE: usize = 512;
/// Magnitudes published to the GUI: 512 bins, the **display's log frequency axis** from
/// [`MIN_HZ`] to [`MAX_HZ`] (or Nyquist when the device runs lower). Every plug-in display
/// draws this axis across its full width, so the tap publishes bins already on it.
pub const BINS: usize = 512;
/// Lowest frequency of the audible range the spectrum display labels, in Hz.
pub const MIN_HZ: f32 = 20.0;
/// Highest frequency of the audible range the spectrum display labels, in Hz.
pub const MAX_HZ: f32 = 20_000.0;
/// Magnitudes at or below this are reported as the floor. Silence reads exactly this value.
pub const FLOOR_DB: f32 = -120.0;
/// Meter records per second in the level history and the GR trace.
pub const HISTORY_HZ: f32 = 60.0;
/// Seconds of level and gain-reduction history kept (about 2 s).
pub const HISTORY_SECONDS: f32 = 2.0;
/// Meter records in [`History`]: 120 at 60 Hz.
pub const HISTORY_LEN: usize = (HISTORY_HZ as usize) * (HISTORY_SECONDS as usize);

/// Publish rate of the motion frames the time-based displays animate from (the audio thread
/// runs this many times a second; a display at 60 or 120 Hz always sees a current frame).
pub const MOTION_HZ: f32 = 120.0;
/// The onset threshold the Tape Delay's echo field follows, in dBFS of the insert's input.
const ONSET_THRESHOLD_DB: f32 = -30.0;
/// How long after an onset before another one can be reported, in seconds.
const ONSET_HOLD_SECONDS: f32 = 0.08;
/// Attack and release time constants of the level envelopes the echo field brightens with, in
/// seconds (a 1 ms attack catches the transient; a 150 ms release decays like the echo does).
const LEVEL_ATTACK_SECONDS: f32 = 0.001;
const LEVEL_RELEASE_SECONDS: f32 = 0.15;

/// Target value meaning "analyze the whole insert chain", not one slot.
const NO_SLOT: usize = usize::MAX;
/// Target publish rate of the spectrum. Inside the 30–60 Hz the GUI runs at.
const TARGET_SPECTRUM_HZ: f32 = 50.0;
/// Hann window coherent gain is 1/2, so a full-scale sine leaves `N/4` in its FFT bin.
const WINDOW_SUM: f32 = FFT_SIZE as f32 * 0.5;
const SCALE: f32 = 2.0 / WINDOW_SUM;

/// A 512-bin spectrum snapshot, in dB.
#[derive(Clone, Copy)]
struct SpectrumFrame {
    bins: [f32; BINS],
    sample_rate: f32,
    revision: u64,
}

impl SpectrumFrame {
    fn silence(sample_rate: f32) -> Self {
        Self {
            bins: [FLOOR_DB; BINS],
            sample_rate,
            revision: 0,
        }
    }
}

/// One 60 Hz meter record: the input and output of the insert (or insert chain), plus the gain
/// reduction it took.
#[derive(Clone, Copy, Default)]
struct MeterSample {
    input_peak: f32,
    input_rms: f32,
    output_peak: f32,
    output_rms: f32,
    reduction_db: f32,
    /// An EQ's per-band dynamic gain change (dB, the largest move of each band in the record).
    band_dyn: [f32; crate::eq::BANDS],
    /// The watched insert's Auto Gain make-up in dB (0 while off or for an effect without it).
    auto_gain_db: f32,
    /// The watched Multi-Band Compressor's gain reduction per band in dB (0 elsewhere).
    multicomp: [f32; 3],
}

/// A published history snapshot: the ring in chronological order (oldest first), the number of
/// valid records, and the newest record for the one-line meters.
#[derive(Clone, Copy)]
struct HistoryFrame {
    samples: [MeterSample; HISTORY_LEN],
    len: usize,
    latest: MeterSample,
    revision: u64,
}

impl HistoryFrame {
    fn empty() -> Self {
        Self {
            samples: [MeterSample::default(); HISTORY_LEN],
            len: 0,
            latest: MeterSample::default(),
            revision: 0,
        }
    }
}

/// One published per-bin spectral gain curve: the moving part of an EQ's spectral band, in dB,
/// on the display's log axis ([`MIN_HZ`]..[`MAX_HZ`]). `active` is false while the watched EQ
/// has no spectral band with a dynamic range (nothing to shade).
#[derive(Clone, Copy)]
struct SpectralFrame {
    bins: [f32; DISPLAY_BINS],
    active: bool,
    revision: u64,
}

impl SpectralFrame {
    fn silent() -> Self {
        Self {
            bins: [0.0; DISPLAY_BINS],
            active: false,
            revision: 0,
        }
    }
}

/// The GUI's per-bin spectral dynamic gain for the watched EQ: the curve a spectral band draws
/// as a jagged, shaded area between the static response and the current one.
///
/// The audio side publishes a frame per STFT hop (about 20–50 Hz depending on the resolution
/// and sample rate); call [`SpectralGain::update`] once per GUI frame, then read
/// [`SpectralGain::bins`] or [`SpectralGain::at_hz`].
pub struct SpectralGain {
    reader: Reader<SpectralFrame>,
    frame: SpectralFrame,
}

impl SpectralGain {
    fn new(reader: Reader<SpectralFrame>) -> Self {
        Self {
            reader,
            frame: SpectralFrame::silent(),
        }
    }

    /// Takes the newest published curve. Wait-free. Returns whether a new frame arrived.
    pub fn update(&mut self) -> bool {
        let next = *self.reader.read();
        if next.revision == self.frame.revision {
            return false;
        }
        self.frame = next;
        true
    }

    /// Whether a spectral band is running in the watched EQ.
    pub fn active(&self) -> bool {
        self.frame.active
    }

    /// Whether anything has been published yet.
    pub fn revision(&self) -> u64 {
        self.frame.revision
    }

    /// The dynamic gain at each display bin, in dB (negative ducks, positive lifts). The bins
    /// are logarithmically spaced from [`MIN_HZ`] to [`MAX_HZ`].
    pub fn bins(&self) -> &[f32] {
        &self.frame.bins
    }

    /// The dynamic gain at `hz`, in dB, interpolated over the log axis; 0 outside the display
    /// range or when no spectral band is running.
    pub fn at_hz(&self, hz: f32) -> f32 {
        if !self.frame.active || !hz.is_finite() || hz <= 0.0 {
            return 0.0;
        }
        let top = MAX_HZ.min(self.frame_top()).max(MIN_HZ);
        if hz < MIN_HZ || hz > top {
            return 0.0;
        }
        let pos = (hz.ln() - MIN_HZ.ln()) / (top.ln() - MIN_HZ.ln()) * (DISPLAY_BINS - 1) as f32;
        let i = pos.floor().clamp(0.0, (DISPLAY_BINS - 1) as f32) as usize;
        let i1 = (i + 1).min(DISPLAY_BINS - 1);
        let t = (pos - i as f32).clamp(0.0, 1.0);
        self.frame.bins[i] + (self.frame.bins[i1] - self.frame.bins[i]) * t
    }

    /// The top of the published log axis. The engine publishes 20 Hz..20 kHz; the sample rate
    /// may make it 20 kHz at every rate the engine runs at.
    fn frame_top(&self) -> f32 {
        MAX_HZ
    }
}

/// The time-based effects' motion, as a plain copy the GUI can keep: the effect's own snapshot
/// ([`FxMotion`]) plus the per-side output level and the input onset counter the Tape Delay's
/// echo field draws from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MotionData {
    /// The watched insert's own motion (which effect, smoothed delay time or LFO phase).
    pub motion: FxMotion,
    /// The insert's output peak per side, in dBFS, envelope-followed (the echo brightness).
    pub level_db: [f32; 2],
    /// The insert's input peak, in dBFS, envelope-followed.
    pub input_db: f32,
    /// Rising edges of the input past -30 dBFS (with an 80 ms hold) since the tap reset: the
    /// display restarts its now line whenever this changes.
    pub onset_count: u32,
    /// The sample rate the motion was measured at, for the phaser's response curve.
    pub sample_rate: f32,
}

/// One published motion frame.
#[derive(Clone, Copy)]
struct MotionFrame {
    data: MotionData,
    revision: u64,
}

impl MotionFrame {
    fn silent(sample_rate: f32) -> Self {
        Self {
            data: MotionData {
                input_db: FLOOR_DB,
                level_db: [FLOOR_DB; 2],
                sample_rate: if sample_rate.is_finite() && sample_rate > 0.0 {
                    sample_rate
                } else {
                    48_000.0
                },
                ..MotionData::default()
            },
            revision: 0,
        }
    }
}

/// The GUI's motion handle for the watched insert: the Tape Delay echo field, the Chorus voice
/// field and the Phaser response read this once per frame ([`Motion::update`]), then
/// [`Motion::data`].
pub struct Motion {
    reader: Reader<MotionFrame>,
    frame: MotionFrame,
}

impl Motion {
    fn new(reader: Reader<MotionFrame>, sample_rate: f32) -> Self {
        Self {
            reader,
            frame: MotionFrame::silent(sample_rate),
        }
    }

    /// Takes the newest published frame. Wait-free. Returns whether a new frame arrived.
    pub fn update(&mut self) -> bool {
        let next = *self.reader.read();
        let changed = next.revision != self.frame.revision;
        if changed {
            self.frame = next;
        }
        changed
    }

    /// The newest motion data, by value. All zeros (and [`MotionSource::None`]) until an
    /// animated effect's window is open and the audio thread has published a frame.
    pub fn data(&self) -> MotionData {
        self.frame.data
    }

    /// Which time-based effect the watched insert is, if any.
    pub fn source(&self) -> MotionSource {
        self.frame.data.motion.source
    }

    /// Whether that effect is processing (false while it is bypassed).
    pub fn active(&self) -> bool {
        self.frame.data.motion.active
    }

    /// How many frames have been published (a cheap "is anything moving" check).
    pub fn revision(&self) -> u64 {
        self.frame.revision
    }
}

struct Kernel {
    fft: Fft,
    window: [f32; FFT_SIZE],
    sample_rate: f32,
    hop: usize,
    /// Fractional FFT bin of each published log display bin.
    bin_pos: [f32; BINS],
}

impl Kernel {
    fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let fft = Fft::new(FFT_SIZE);
        let window = std::array::from_fn(|n| 0.5 - 0.5 * (TAU * n as f32 / FFT_SIZE as f32).cos());
        // One FFT per 20 ms: 50 Hz at every sample rate, with a floor so very low rates do not
        // turn into a per-sample FFT.
        let hop = ((sample_rate / TARGET_SPECTRUM_HZ).round() as usize).clamp(FFT_SIZE / 8, 8192);
        // The published bins are the display's log axis from 20 Hz to 20 kHz (Nyquist when it
        // is lower). `bin_pos` is where each display bin sits in FFT bins, as a fraction so the
        // tap can interpolate between FFT bins instead of snapping to one.
        let top = top_hz(sample_rate);
        let fft_bin_hz = sample_rate / FFT_SIZE as f32;
        let bin_pos = std::array::from_fn(|i| {
            let t = i as f32 / (BINS - 1) as f32;
            MIN_HZ * (top / MIN_HZ).powf(t) / fft_bin_hz
        });
        Self {
            fft,
            window,
            sample_rate,
            hop,
            bin_pos,
        }
    }
}

/// The top of the display's log frequency axis: 20 kHz, or Nyquist when the device runs lower.
fn top_hz(sample_rate: f32) -> f32 {
    (sample_rate * 0.5).clamp(MIN_HZ, MAX_HZ)
}

/// The dB magnitude of the spectrum at fractional FFT bin `pos`, found by interpolating
/// between FFT bins. A tone rarely sits on an FFT bin, and on a log axis the bin edges are
/// tens of pixels apart, so snap-to-bin would put a 1 kHz sine up to a pixel or two off its
/// grid line: the three nearest bins are fitted with a parabola (in dB, where the window's
/// mainlobe is close to one) and read at `pos`. `last` is the highest one-sided FFT bin.
fn db_at(mags_db: &[f32; FFT_SIZE / 2 + 1], pos: f32, last: usize) -> f32 {
    if pos < 1.0 {
        // Below the first FFT bin there is nothing to interpolate between: ramp from DC.
        let t = pos.clamp(0.0, 1.0);
        return mags_db[0] + (mags_db[1] - mags_db[0]) * t;
    }
    if pos >= last as f32 - 1.0 {
        let t = (pos - (last - 1) as f32).clamp(0.0, 1.0);
        return mags_db[last - 1] + (mags_db[last] - mags_db[last - 1]) * t;
    }
    let k = pos as usize;
    let t = pos - k as f32;
    let (a, b, c) = (mags_db[k - 1], mags_db[k], mags_db[k + 1]);
    (b + 0.5 * t * (c - a) + 0.5 * t * t * (a - 2.0 * b + c)).clamp(FLOOR_DB, 0.0)
}

/// The GUI's spectrum fill: magnitudes in dB, 512 bins logarithmically spaced over the
/// display's 20 Hz–20 kHz range (Nyquist when the device runs lower) — the axis every plug-in
/// display draws across its full width.
///
/// Call [`Spectrum::update`] once per GUI frame (or use [`Analyzer::update`]), then read
/// [`Spectrum::bins`].
pub struct Spectrum {
    reader: Reader<SpectrumFrame>,
    frame: SpectrumFrame,
}

impl Spectrum {
    fn new(reader: Reader<SpectrumFrame>, sample_rate: f32) -> Self {
        Self {
            reader,
            frame: SpectrumFrame::silence(sample_rate),
        }
    }

    /// Takes the newest published spectrum. Wait-free. Returns whether a new frame arrived.
    pub fn update(&mut self) -> bool {
        let next = *self.reader.read();
        let changed = next.revision != self.frame.revision;
        if changed {
            self.frame = next;
        }
        changed
    }

    /// The newest 512 magnitudes in dB, lowest frequency first, on the display's log axis
    /// ([`MIN_HZ`] to [`MAX_HZ`], or Nyquist when it is lower). Feeds the plug-in window's
    /// spectrum fill. Silence is [`FLOOR_DB`] in every bin.
    pub fn bins(&self) -> &[f32] {
        &self.frame.bins
    }

    /// The sample rate the analysis ran at, for the frequency labels of the spectrum fill.
    pub fn sample_rate(&self) -> f32 {
        self.frame.sample_rate
    }

    /// Frequency of display bin `i`, in Hz: 20 Hz at the first bin, 20 kHz at the last (Nyquist
    /// when it is lower), evenly spaced in octaves — the log axis every display draws.
    pub fn bin_hz(&self, i: usize) -> f32 {
        let t = i.min(BINS - 1) as f32 / (BINS - 1) as f32;
        MIN_HZ * (top_hz(self.frame.sample_rate) / MIN_HZ).powf(t)
    }
}

/// The GUI's level history and GR trace for one insert (or insert chain).
///
/// [`History::peak`] and [`History::rms`] describe the signal **into** the insert; the output
/// pair is available from [`History::output_peak`] / [`History::output_rms`]. The
/// [`History::trace`] is what the dynamics windows draw as the GR history line; the
/// [`History::level_trace`] is the matching level history.
pub struct History {
    reader: Reader<HistoryFrame>,
    frame: HistoryFrame,
    trace: Vec<(f32, f32)>,
    levels: Vec<(f32, f32)>,
}

impl History {
    fn new(reader: Reader<HistoryFrame>) -> Self {
        Self {
            reader,
            frame: HistoryFrame::empty(),
            trace: Vec::with_capacity(HISTORY_LEN),
            levels: Vec::with_capacity(HISTORY_LEN),
        }
    }

    /// Takes the newest published meter history. Wait-free. Returns whether a new frame arrived.
    pub fn update(&mut self) -> bool {
        let next = *self.reader.read();
        if next.revision == self.frame.revision {
            return false;
        }
        self.frame = next;
        self.trace.clear();
        self.levels.clear();
        for i in 0..self.frame.len {
            let age = (self.frame.len - 1 - i) as f32 / HISTORY_HZ;
            let s = self.frame.samples[i];
            self.trace.push((age, s.reduction_db));
            self.levels.push((age, s.input_peak));
        }
        true
    }

    /// Newest input peak (linear), for the level meter above the display.
    pub fn peak(&self) -> f32 {
        self.frame.latest.input_peak
    }

    /// Newest input RMS (linear), for the level meter above the display.
    pub fn rms(&self) -> f32 {
        self.frame.latest.input_rms
    }

    /// Newest gain reduction in dB (0 or more), for the GR read-out.
    pub fn reduction_db(&self) -> f32 {
        self.frame.latest.reduction_db
    }

    /// Newest per-band dynamic gain change of a watched EQ (dB; negative while a band
    /// compresses, positive while it expands, 0 for a static band or another effect), for the
    /// EQ display's moving dynamic range.
    pub fn band_dynamics(&self) -> [f32; crate::eq::BANDS] {
        self.frame.latest.band_dyn
    }

    /// The watched insert's Auto Gain make-up in dB (0 while off or for an effect without it),
    /// for the read-out next to the switch.
    pub fn auto_gain_db(&self) -> f32 {
        self.frame.latest.auto_gain_db
    }

    /// The watched Multi-Band Compressor's gain reduction per band (low, mid, high) in dB, for
    /// its per-band GR bars; all zero for every other effect.
    pub fn multicomp_reduction(&self) -> [f32; 3] {
        self.frame.latest.multicomp
    }

    /// Newest output peak (linear), after the insert.
    pub fn output_peak(&self) -> f32 {
        self.frame.latest.output_peak
    }

    /// Newest output RMS (linear), after the insert.
    pub fn output_rms(&self) -> f32 {
        self.frame.latest.output_rms
    }

    /// The GR history: `(seconds ago, reduction dB)`, oldest first (largest age first) so a
    /// display can draw it left to right. Up to [`HISTORY_LEN`] points.
    pub fn trace(&self) -> &[(f32, f32)] {
        &self.trace
    }

    /// The matching level history: `(seconds ago, input peak)`, oldest first. Feeds the
    /// dynamics windows' level history.
    pub fn level_trace(&self) -> &[(f32, f32)] {
        &self.levels
    }

    /// How many seconds of history the trace currently holds.
    pub fn span_seconds(&self) -> f32 {
        self.frame.len as f32 / HISTORY_HZ
    }
}

/// GUI-side handles for one insert/track: the spectrum fill and the level/GR history.
///
/// The engine returns one per track (and one for the master strip); a plug-in window enables it
/// while it is open and calls [`Analyzer::update`] once per frame.
pub struct Analyzer {
    /// Spectrum fill.
    pub spectrum: Spectrum,
    /// Level history and GR trace.
    pub history: History,
    /// The watched EQ's per-bin spectral dynamic gain (all zeros while none runs).
    pub spectral: SpectralGain,
    /// The watched time-based effect's motion (the Tape Delay echo field, the chorus/phaser
    /// modulation), all default until one of those windows is open.
    pub motion: Motion,
    enabled: Arc<AtomicBool>,
    /// Which insert slot of the strip to watch, or [`NO_SLOT`] for the whole chain.
    slot: Arc<AtomicUsize>,
}

impl Analyzer {
    fn new(
        spectrum: Spectrum,
        history: History,
        spectral: SpectralGain,
        motion: Motion,
        enabled: Arc<AtomicBool>,
        slot: Arc<AtomicUsize>,
    ) -> Self {
        Self {
            spectrum,
            history,
            spectral,
            motion,
            enabled,
            slot,
        }
    }

    /// Turns the audio-side tap on or off. The audio thread checks it once per callback; a
    /// closed plug-in window costs nothing. Enabled is off initially.
    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    /// Whether the audio-side tap is on.
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Watches insert `slot` of this strip: the spectrum is the signal after that insert, and
    /// the level/GR history is that insert's input, output and gain reduction. Call this when a
    /// plug-in window opens on the slot. The audio thread reads it once per callback.
    pub fn watch_slot(&self, slot: usize) {
        self.slot.store(slot, Ordering::Relaxed);
    }

    /// Watches the whole insert chain (the default): the spectrum is the strip's post-insert
    /// signal and the reduction is the chain's largest.
    pub fn watch_chain(&self) {
        self.slot.store(NO_SLOT, Ordering::Relaxed);
    }

    /// The insert slot being watched, if any.
    pub fn watched_slot(&self) -> Option<usize> {
        let slot = self.slot.load(Ordering::Relaxed);
        if slot == NO_SLOT {
            None
        } else {
            Some(slot)
        }
    }

    /// Refreshes every snapshot. Call once per GUI frame; returns whether any changed.
    pub fn update(&mut self) -> bool {
        let spectrum = self.spectrum.update();
        let history = self.history.update();
        let spectral = self.spectral.update();
        let motion = self.motion.update();
        spectrum || history || spectral || motion
    }

    /// The watched time-based effect's motion handle.
    pub fn motion(&self) -> &Motion {
        &self.motion
    }

    /// The spectrum fill handle.
    pub fn spectrum(&self) -> &Spectrum {
        &self.spectrum
    }

    /// The level-history / GR-trace handle.
    pub fn history(&self) -> &History {
        &self.history
    }
}

/// The audio-thread side of one strip's analysis tap. A plug-in window selects which insert slot
/// of the strip it watches (or the whole chain).
///
/// Created (with its GUI half) by [`AnalyzerTap::new`] or [`bank`]. [`AnalyzerTap::push`] is the
/// only audio-thread call: it is wait-free, allocation-free, lock-free and syscall-free.
pub struct AnalyzerTap {
    kernel: Arc<Kernel>,
    enabled: Arc<AtomicBool>,
    slot: Arc<AtomicUsize>,
    spectrum: Writer<SpectrumFrame>,
    history_out: Writer<HistoryFrame>,
    spectral_out: Writer<SpectralFrame>,
    /// The watched EQ's revision the spectral output was last published for.
    spectral_revision: u64,
    /// Whether the watched insert last gave spectral data (an EQ); false for any other effect.
    spectral_source: bool,
    /// Newest 512 post-insert samples, circular.
    ring: [f32; FFT_SIZE],
    ring_pos: usize,
    since_fft: usize,
    /// FFT scratch.
    re: [f32; FFT_SIZE],
    im: [f32; FFT_SIZE],
    revision: u64,
    /// The watched insert's latest Auto Gain make-up (dB) and Multi-Band Compressor band
    /// reductions, carried into the next history record.
    auto_gain: f32,
    multicomp: [f32; 3],
    /// Meter accumulators since the previous 60 Hz record.
    input_peak: f32,
    input_sum: f32,
    output_peak: f32,
    output_sum: f32,
    reduction: f32,
    band_dyn: [f32; crate::eq::BANDS],
    frames: u32,
    history_hop: usize,
    history: [MeterSample; HISTORY_LEN],
    history_head: usize,
    history_len: usize,
    /// The watched time-based effect's motion, copied in every sample by [`AnalyzerTap::push_motion`].
    motion: FxMotion,
    motion_out: Writer<MotionFrame>,
    /// Per-side output level and input level envelopes (linear) for the motion frame.
    motion_level: [f32; 2],
    motion_input: f32,
    /// Onset detector: how many onsets have fired, how long the hold has left, and whether the
    /// input has fallen back below the threshold since the last one.
    onset_count: u32,
    onset_hold: usize,
    onset_armed: bool,
    /// One-pole envelope coefficients (computed here once, never on the audio path).
    level_attack: f32,
    level_release: f32,
    onset_threshold: f32,
    onset_hold_samples: usize,
    /// Samples between motion publications, and the countdown to the next one.
    motion_hop: usize,
    motion_countdown: usize,
    motion_revision: u64,
}

impl AnalyzerTap {
    /// Builds an audio-side tap and its GUI counterpart. All buffers, the FFT tables and the
    /// triple-buffer slots are allocated here, before the audio callback runs.
    pub fn new(sample_rate: f32) -> (Self, Analyzer) {
        Self::with_kernel(Arc::new(Kernel::new(sample_rate)))
    }

    fn with_kernel(kernel: Arc<Kernel>) -> (Self, Analyzer) {
        let sample_rate = kernel.sample_rate;
        let history_hop = ((sample_rate / HISTORY_HZ).round() as usize).max(1);
        let (spectrum_writer, spectrum_reader) = triple_buffer(SpectrumFrame::silence(sample_rate));
        let (history_writer, history_reader) = triple_buffer(HistoryFrame::empty());
        let (spectral_writer, spectral_reader) = triple_buffer(SpectralFrame::silent());
        let (motion_writer, motion_reader) = triple_buffer(MotionFrame::silent(sample_rate));
        let enabled = Arc::new(AtomicBool::new(false));
        let slot = Arc::new(AtomicUsize::new(NO_SLOT));
        let tap = Self {
            kernel,
            enabled: enabled.clone(),
            slot: slot.clone(),
            spectrum: spectrum_writer,
            history_out: history_writer,
            spectral_out: spectral_writer,
            spectral_revision: 0,
            spectral_source: false,
            ring: [0.0; FFT_SIZE],
            ring_pos: 0,
            since_fft: 0,
            re: [0.0; FFT_SIZE],
            im: [0.0; FFT_SIZE],
            revision: 1,
            input_peak: 0.0,
            input_sum: 0.0,
            output_peak: 0.0,
            output_sum: 0.0,
            reduction: 0.0,
            band_dyn: [0.0; crate::eq::BANDS],
            auto_gain: 0.0,
            multicomp: [0.0; 3],
            frames: 0,
            history_hop,
            history: [MeterSample::default(); HISTORY_LEN],
            history_head: 0,
            history_len: 0,
            motion: FxMotion::default(),
            motion_out: motion_writer,
            motion_level: [0.0; 2],
            motion_input: 0.0,
            onset_count: 0,
            onset_hold: 0,
            onset_armed: true,
            level_attack: 1.0 - (-1.0 / (LEVEL_ATTACK_SECONDS * sample_rate)).exp(),
            level_release: 1.0 - (-1.0 / (LEVEL_RELEASE_SECONDS * sample_rate)).exp(),
            onset_threshold: 10f32.powf(ONSET_THRESHOLD_DB / 20.0),
            onset_hold_samples: (ONSET_HOLD_SECONDS * sample_rate).round() as usize,
            motion_hop: ((sample_rate / MOTION_HZ).round() as usize).max(1),
            motion_countdown: ((sample_rate / MOTION_HZ).round() as usize).max(1),
            motion_revision: 0,
        };
        let analyzer = Analyzer::new(
            Spectrum::new(spectrum_reader, sample_rate),
            History::new(history_reader),
            SpectralGain::new(spectral_reader),
            Motion::new(motion_reader, sample_rate),
            enabled,
            slot,
        );
        (tap, analyzer)
    }

    /// The sample rate this tap analyzes at.
    pub fn sample_rate(&self) -> f32 {
        self.kernel.sample_rate
    }

    /// Whether the GUI has this tap enabled. Called once per audio callback by the engine.
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// The insert slot the GUI wants watched, or `None` for the whole chain. Called once per
    /// audio callback by the engine.
    pub fn target_slot(&self) -> Option<usize> {
        let slot = self.slot.load(Ordering::Relaxed);
        if slot == NO_SLOT {
            None
        } else {
            Some(slot)
        }
    }

    /// Clears the sample ring and the published history. Called by the engine when the GUI
    /// reopens the window, so the display starts from silence instead of old data. Wait-free.
    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.ring_pos = 0;
        self.since_fft = 0;
        self.re.fill(0.0);
        self.im.fill(0.0);
        self.input_peak = 0.0;
        self.input_sum = 0.0;
        self.output_peak = 0.0;
        self.output_sum = 0.0;
        self.reduction = 0.0;
        self.band_dyn = [0.0; crate::eq::BANDS];
        self.auto_gain = 0.0;
        self.multicomp = [0.0; 3];
        self.frames = 0;
        self.history = [MeterSample::default(); HISTORY_LEN];
        self.history_head = 0;
        self.history_len = 0;
        self.publish_spectrum(&[FLOOR_DB; BINS]);
        self.publish_history();
        self.spectral_revision = 0;
        self.spectral_source = false;
        let fresh = SpectralFrame::silent();
        *self.spectral_out.input() = fresh;
        self.spectral_out.publish();
        self.motion = FxMotion::default();
        self.motion_level = [0.0; 2];
        self.motion_input = 0.0;
        self.onset_count = 0;
        self.onset_hold = 0;
        self.onset_armed = true;
        self.motion_countdown = self.motion_hop;
        self.motion_revision = 0;
        let fresh = MotionFrame::silent(self.kernel.sample_rate);
        *self.motion_out.input() = fresh;
        self.motion_out.publish();
    }

    /// One audio frame: `input` is the signal going into the insert, `output` the signal coming
    /// out of it (the post-insert signal the spectrum shows), and `reduction_db` the insert's
    /// current gain reduction. Wait-free and allocation-free.
    #[inline]
    pub fn push(&mut self, input: (f32, f32), output: (f32, f32), reduction_db: f32) {
        let (il, ir) = (finite(input.0), finite(input.1));
        let (ol, or) = (finite(output.0), finite(output.1));

        self.input_peak = self.input_peak.max(il.abs().max(ir.abs()));
        self.input_sum += il * il + ir * ir;
        self.output_peak = self.output_peak.max(ol.abs().max(or.abs()));
        self.output_sum += ol * ol + or * or;
        let reduction = if reduction_db.is_finite() {
            reduction_db.max(0.0)
        } else {
            0.0
        };
        self.reduction = self.reduction.max(reduction);
        self.frames = self.frames.saturating_add(1);

        // The spectrum is of the post-insert signal: mono-summed for a single trace, which is
        // what the plug-in displays show for a stereo strip.
        self.ring[self.ring_pos] = (ol + or) * 0.5;
        self.ring_pos += 1;
        if self.ring_pos == FFT_SIZE {
            self.ring_pos = 0;
        }
        self.since_fft += 1;
        if self.since_fft >= self.kernel.hop {
            self.since_fft = 0;
            self.analyze();
        }

        if self.frames as usize >= self.history_hop {
            self.finish_history_tick();
        }

        self.push_motion_envelopes(il, ir, ol, or);
    }

    /// Copies the watched effect's motion snapshot in for the sample just pushed (call right
    /// after [`AnalyzerTap::push`]). The tap publishes the newest one about 120 times a second;
    /// between publications the copy only costs a few moves. Wait-free and allocation-free.
    #[inline]
    pub fn push_motion(&mut self, motion: FxMotion) {
        self.motion = motion;
    }

    /// The per-side output and input level envelopes, and the input onset detector, for the
    /// motion frame: a 1 ms attack catches transients, a 150 ms release decays them, and an
    /// onset is a rising edge past -30 dBFS with an 80 ms hold (the echo field's now line).
    #[inline]
    fn push_motion_envelopes(&mut self, il: f32, ir: f32, ol: f32, or: f32) {
        let input = il.abs().max(ir.abs());
        let k = if input > self.motion_input {
            self.level_attack
        } else {
            self.level_release
        };
        self.motion_input += (input - self.motion_input) * k;
        for (env, out) in self.motion_level.iter_mut().zip([ol.abs(), or.abs()]) {
            let k = if out > *env {
                self.level_attack
            } else {
                self.level_release
            };
            *env += (out - *env) * k;
        }

        if self.onset_hold > 0 {
            self.onset_hold -= 1;
        }
        if !self.onset_armed {
            // A sustained sound gives one onset per note, not one every hold period: the input
            // has to fall back below the threshold (with some room) before another can fire.
            if self.onset_hold == 0 && self.motion_input < self.onset_threshold * 0.5 {
                self.onset_armed = true;
            }
        } else if self.motion_input >= self.onset_threshold {
            self.onset_count = self.onset_count.wrapping_add(1);
            self.onset_hold = self.onset_hold_samples;
            self.onset_armed = false;
        }

        if self.motion_countdown > 0 {
            self.motion_countdown -= 1;
            if self.motion_countdown > 0 {
                return;
            }
        }
        self.motion_countdown = self.motion_hop;
        self.motion_revision = self.motion_revision.wrapping_add(1);
        let data = MotionData {
            motion: self.motion,
            level_db: [
                linear_to_db(self.motion_level[0]),
                linear_to_db(self.motion_level[1]),
            ],
            input_db: linear_to_db(self.motion_input),
            onset_count: self.onset_count,
            sample_rate: self.kernel.sample_rate,
        };
        let frame = MotionFrame {
            data,
            revision: self.motion_revision,
        };
        *self.motion_out.input() = frame;
        self.motion_out.publish();
    }

    /// The watched effect's output level per side in dBFS (the echo field's brightness) and the
    /// input level in dBFS, from the newest motion frame.
    #[inline]
    pub fn motion_levels_db(&self) -> ([f32; 2], f32) {
        // The envelope is in the tap, not the last published frame, so a display asking between
        // publications still gets the newest; the published frame carries the same values.
        (
            [
                linear_to_db(self.motion_level[0]),
                linear_to_db(self.motion_level[1]),
            ],
            linear_to_db(self.motion_input),
        )
    }

    /// The watched EQ's per-band dynamic gain change for the frame just pushed (call right
    /// after [`AnalyzerTap::push`]). Each band keeps its largest move until the next 60 Hz
    /// record. Wait-free and allocation-free.
    #[inline]
    pub fn push_bands(&mut self, bands: &[f32; crate::eq::BANDS]) {
        for (held, now) in self.band_dyn.iter_mut().zip(bands) {
            if now.is_finite() && now.abs() > held.abs() {
                *held = *now;
            }
        }
    }

    /// The watched insert's Auto Gain make-up in dB for the frame just pushed (call right after
    /// [`AnalyzerTap::push`]): the latest value, since it moves over seconds.
    #[inline]
    pub fn push_auto_gain(&mut self, db: f32) {
        self.auto_gain = if db.is_finite() {
            db.clamp(
                -crate::fx::AUTO_GAIN_LIMIT_DB,
                crate::fx::AUTO_GAIN_LIMIT_DB,
            )
        } else {
            0.0
        };
    }

    /// The watched Multi-Band Compressor's gain reduction per band in dB for the frame just
    /// pushed (call right after [`AnalyzerTap::push`]): the latest values, for the display's
    /// per-band GR bars.
    #[inline]
    pub fn push_multicomp(&mut self, bands: &[f32; 3]) {
        for (held, now) in self.multicomp.iter_mut().zip(bands) {
            *held = if now.is_finite() {
                (*now).clamp(0.0, 60.0)
            } else {
                0.0
            };
        }
    }

    /// The watched insert's per-bin spectral dynamic gain for the frame just pushed (call
    /// right after [`AnalyzerTap::push`]). `None` means the watched insert has no spectral
    /// dynamics (it is not an EQ, or the window watches the whole chain): the display is told
    /// once that nothing is running. A new curve is published once per STFT frame, not once per
    /// sample. Wait-free and allocation-free.
    #[inline]
    pub fn push_spectral(&mut self, trace: Option<&crate::eq::SpectralTrace<'_>>) {
        let Some(trace) = trace else {
            // Only tell the GUI once that the watched insert has no spectral data.
            if self.spectral_source {
                self.spectral_source = false;
                self.spectral_revision = 0;
                self.publish_spectral(&SpectralFrame::silent());
            }
            return;
        };
        self.spectral_source = true;
        if trace.revision == self.spectral_revision {
            return;
        }
        self.spectral_revision = trace.revision;
        let mut frame = SpectralFrame::silent();
        frame.bins.copy_from_slice(trace.bins);
        frame.active = trace.active;
        self.publish_spectral(&frame);
    }

    /// Publishes one per-bin spectral gain frame, stamping it with the tap's revision.
    fn publish_spectral(&mut self, frame: &SpectralFrame) {
        let mut frame = *frame;
        frame.revision = self.revision;
        self.revision = self.revision.wrapping_add(1);
        *self.spectral_out.input() = frame;
        self.spectral_out.publish();
    }

    /// Runs the windowed 512-point FFT over the newest samples and publishes the dB bins.
    fn analyze(&mut self) {
        let n = FFT_SIZE;
        let start = self.ring_pos;
        for i in 0..n {
            self.re[i] = self.ring[(start + i) % n] * self.kernel.window[i];
            self.im[i] = 0.0;
        }
        self.kernel.fft.run(&mut self.re, &mut self.im, false);

        // One-sided magnitude of each FFT bin, scaled so a full-scale sine reads 0 dB, in dB
        // for the interpolation onto the display's log axis below.
        let last = FFT_SIZE / 2;
        let mut mags_db = [FLOOR_DB; FFT_SIZE / 2 + 1];
        for (k, db) in mags_db.iter_mut().enumerate() {
            let m = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * SCALE;
            *db = if m > 0.0 {
                (20.0 * m.log10()).max(FLOOR_DB)
            } else {
                FLOOR_DB
            };
        }

        // Read the spectrum at the frequency of each published display bin. The bins are the
        // display's log axis (20 Hz–20 kHz across the width), so a 1 kHz sine lands on the
        // 1 kHz line no matter where the FFT bins fall.
        let mut bins = [FLOOR_DB; BINS];
        for (i, db) in bins.iter_mut().enumerate() {
            *db = db_at(&mags_db, self.kernel.bin_pos[i], last);
        }
        self.publish_spectrum(&bins);
    }

    fn publish_spectrum(&mut self, bins: &[f32; BINS]) {
        let frame = SpectrumFrame {
            bins: *bins,
            sample_rate: self.kernel.sample_rate,
            revision: self.revision,
        };
        self.revision = self.revision.wrapping_add(1);
        *self.spectrum.input() = frame;
        self.spectrum.publish();
    }

    fn finish_history_tick(&mut self) {
        let frames = self.frames.max(1) as f32;
        let sample = MeterSample {
            input_peak: self.input_peak,
            input_rms: (self.input_sum / (2.0 * frames)).sqrt(),
            output_peak: self.output_peak,
            output_rms: (self.output_sum / (2.0 * frames)).sqrt(),
            reduction_db: self.reduction,
            band_dyn: self.band_dyn,
            auto_gain_db: self.auto_gain,
            multicomp: self.multicomp,
        };
        self.history[self.history_head] = sample;
        self.history_head += 1;
        if self.history_head == HISTORY_LEN {
            self.history_head = 0;
        }
        self.history_len = (self.history_len + 1).min(HISTORY_LEN);
        self.input_peak = 0.0;
        self.input_sum = 0.0;
        self.output_peak = 0.0;
        self.output_sum = 0.0;
        self.reduction = 0.0;
        self.band_dyn = [0.0; crate::eq::BANDS];
        self.auto_gain = 0.0;
        self.multicomp = [0.0; 3];
        self.frames = 0;
        self.publish_history();
    }

    fn publish_history(&mut self) {
        let mut frame = HistoryFrame {
            samples: [MeterSample::default(); HISTORY_LEN],
            len: self.history_len,
            latest: self.history[(self.history_head + HISTORY_LEN - 1) % HISTORY_LEN],
            revision: self.revision,
        };
        self.revision = self.revision.wrapping_add(1);
        let first = (self.history_head + HISTORY_LEN - self.history_len) % HISTORY_LEN;
        for (i, sample) in frame.samples.iter_mut().enumerate().take(self.history_len) {
            *sample = self.history[(first + i) % HISTORY_LEN];
        }
        *self.history_out.input() = frame;
        self.history_out.publish();
    }
}

/// A preallocated bank of `count` taps for one engine (the engine uses one per track and one
/// for the master strip), sharing one set of FFT tables and one Hann window. Called once before
/// the audio thread starts.
pub fn bank(sample_rate: f32, count: usize) -> (Vec<AnalyzerTap>, Vec<Analyzer>) {
    let kernel = Arc::new(Kernel::new(sample_rate));
    let mut taps = Vec::with_capacity(count);
    let mut readers = Vec::with_capacity(count);
    for _ in 0..count {
        let (tap, reader) = AnalyzerTap::with_kernel(kernel.clone());
        taps.push(tap);
        readers.push(reader);
    }
    (taps, readers)
}

/// A linear level as dBFS, with a floor instead of -infinity on silence.
#[inline]
fn linear_to_db(x: f32) -> f32 {
    if x.is_finite() && x > 1.0e-6 {
        (20.0 * x.log10()).clamp(FLOOR_DB, 24.0)
    } else {
        FLOOR_DB
    }
}

#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use std::sync::{Arc, Barrier};

    fn sine(sample_rate: f32, hz: f32, n: usize) -> f32 {
        (TAU * hz * n as f32 / sample_rate).sin()
    }

    fn loudest_bin(spectrum: &Spectrum) -> (usize, f32) {
        let mut best = (0usize, f32::NEG_INFINITY);
        for (i, &db) in spectrum.bins().iter().enumerate() {
            if db > best.1 {
                best = (i, db);
            }
        }
        best
    }

    #[test]
    fn the_spectrum_axis_is_the_log_display_range() {
        for rate in [44_100.0f32, 48_000.0] {
            let (_tap, gui) = AnalyzerTap::new(rate);
            assert_eq!(gui.spectrum.bins().len(), BINS);
            assert_eq!(gui.spectrum.sample_rate(), rate);
            assert!((gui.spectrum.bin_hz(0) - MIN_HZ).abs() < 0.01);
            // The axis ends at 20 kHz, or at Nyquist when the device runs lower.
            let top = (rate * 0.5).min(MAX_HZ);
            assert!((gui.spectrum.bin_hz(BINS - 1) - top).abs() < 1.0);
            for i in 1..BINS {
                assert!(
                    gui.spectrum.bin_hz(i) > gui.spectrum.bin_hz(i - 1),
                    "bin {i} at {rate} Hz runs backwards"
                );
            }
        }
    }

    fn tone_peak(rate: f32, hz: f32) -> (f32, f32) {
        let (mut tap, mut gui) = AnalyzerTap::new(rate);
        for n in 0..(rate as usize / 4) {
            let s = 0.5 * sine(rate, hz, n);
            tap.push((s, s), (s, s), 0.0);
        }
        gui.update();
        let (bin, db) = loudest_bin(&gui.spectrum);
        (gui.spectrum.bin_hz(bin), db)
    }

    #[test]
    fn a_kilohertz_sine_lands_in_the_expected_spectrum_bin() {
        let rate = 48_000.0;
        let (hz, db) = tone_peak(rate, 1000.0);
        // The published bins are the display's log axis: one bin at 1 kHz is 13.5 Hz, and the
        // parabolic bin interpolation puts a tone between two FFT bins on its own axis line.
        assert!((hz - 1000.0).abs() < 20.0, "1 kHz peak landed at {hz} Hz");
        assert!(
            (db - (-6.02)).abs() < 2.0,
            "a half-scale sine should read about -6 dB, got {db} dB"
        );
    }

    #[test]
    fn sine_tones_land_on_their_display_bin_at_44_and_48_khz() {
        for rate in [44_100.0f32, 48_000.0] {
            for hz in [1_000.0f32, 10_000.0, 15_000.0] {
                let (found, db) = tone_peak(rate, hz);
                assert!(
                    (found / hz - 1.0).abs() < 0.01,
                    "a {hz} Hz sine at {rate} Hz peaks at {found} Hz ({db:.1} dB)"
                );
            }
        }
    }

    #[test]
    fn silence_reads_as_the_floor_in_every_bin() {
        let (mut tap, mut gui) = AnalyzerTap::new(48_000.0);
        for _ in 0..20_000 {
            tap.push((0.0, 0.0), (0.0, 0.0), 0.0);
        }
        gui.update();
        assert!(gui.spectrum.bins().iter().all(|&db| db == FLOOR_DB));
        assert_eq!(gui.history.peak(), 0.0);
        assert_eq!(gui.history.rms(), 0.0);
        assert_eq!(gui.history.reduction_db(), 0.0);
    }

    #[test]
    fn the_history_ring_wraps_and_keeps_the_newest_two_seconds() {
        let rate = 48_000.0;
        let hop = (rate / HISTORY_HZ).round() as usize; // 800 samples per meter record
        let (mut tap, mut gui) = AnalyzerTap::new(rate);
        let ticks = HISTORY_LEN + 30;
        let total = ticks * hop;
        for n in 0..total {
            let tick = n / hop;
            let s = 0.5 * sine(rate, 1000.0, n);
            tap.push((s, s), (s, s), tick as f32);
        }
        gui.update();
        let trace = gui.history.trace();
        assert_eq!(trace.len(), HISTORY_LEN, "the ring keeps 2 s and no more");
        // Oldest first, ages falling from just under 2 s to zero.
        assert!(trace[0].0 > 1.9 && trace[0].0 <= 2.0, "{}", trace[0].0);
        assert_eq!(trace.last().copied(), Some((0.0, (ticks - 1) as f32)));
        for pair in trace.windows(2) {
            assert!(pair[0].0 > pair[1].0, "ages run backwards");
        }
        // The first 30 records were overwritten: the oldest age is (HISTORY_LEN - 1) / 60.
        let expected_age = (HISTORY_LEN - 1) as f32 / HISTORY_HZ;
        assert!((trace[0].0 - expected_age).abs() < 1e-4);
        assert!((gui.history.peak() - 0.5).abs() < 0.01);
        assert!((gui.history.rms() - 0.5 / 2f32.sqrt()).abs() < 0.01);
        assert!(gui.history.level_trace().len() == HISTORY_LEN);
    }

    #[test]
    fn the_audio_side_never_allocates() {
        let (mut tap, _gui) = AnalyzerTap::new(48_000.0);
        // Prime every code path (including the first FFT publish) before the guard.
        for n in 0..2048 {
            let s = 0.5 * sine(48_000.0, 1000.0, n);
            tap.push((s, s), (s, s), 3.0);
        }
        assert_no_alloc::assert_no_alloc(|| {
            for n in 0..20_000 {
                let s = 0.5 * sine(48_000.0, 1000.0, n);
                tap.push((s, s), (s, s), 3.0);
                let mut bands = [0.0; crate::eq::BANDS];
                bands[2] = -4.0 * s.abs();
                tap.push_bands(&bands);
                // A spectral EQ publishes a curve per hop; the tap only copies it when the
                // equaliser has a new frame.
                let bins = [(-4.0 * s.abs()); DISPLAY_BINS];
                let trace = crate::eq::SpectralTrace {
                    revision: (n / 512) as u64,
                    active: true,
                    bins: &bins,
                };
                tap.push_spectral(Some(&trace));
                // The Tape Delay / chorus / phaser displays' motion, published every sample.
                tap.push_motion(FxMotion {
                    source: MotionSource::Delay,
                    active: true,
                    delay_ms: [375.0 + s.abs(), 375.0 - s.abs()],
                    feedback: 0.35,
                    ping_pong: 1.0,
                    ..FxMotion::default()
                });
            }
            tap.push_spectral(None);
            tap.reset();
        });
    }

    #[test]
    fn the_history_carries_each_eq_bands_largest_dynamic_move() {
        let (mut tap, mut gui) = AnalyzerTap::new(48_000.0);
        // One 60 Hz record: band 1 dips to -6 dB and comes back, band 4 expands by 3 dB.
        for n in 0..800 {
            tap.push((0.1, 0.1), (0.1, 0.1), 0.0);
            let mut bands = [0.0; crate::eq::BANDS];
            bands[1] = if n == 400 { -6.0 } else { -1.0 };
            bands[4] = 3.0;
            tap.push_bands(&bands);
        }
        assert!(gui.update());
        let moved = gui.history.band_dynamics();
        assert_eq!(moved[1], -6.0);
        assert_eq!(moved[4], 3.0);
        assert_eq!(moved[0], 0.0);
        tap.reset();
        gui.update();
        assert_eq!(gui.history.band_dynamics(), [0.0; crate::eq::BANDS]);
    }

    #[test]
    fn the_spectral_gain_curve_is_published_once_per_frame_and_clears() {
        let (mut tap, mut gui) = AnalyzerTap::new(48_000.0);
        let mut bins = [0.0f32; DISPLAY_BINS];
        for (i, db) in bins.iter_mut().enumerate() {
            *db = -12.0 * (i as f32 / DISPLAY_BINS as f32);
        }
        let trace = crate::eq::SpectralTrace {
            revision: 7,
            active: true,
            bins: &bins,
        };
        // Many samples with the same equaliser frame: one publish, same data.
        for _ in 0..1_000 {
            tap.push((0.1, 0.1), (0.1, 0.1), 0.0);
            tap.push_spectral(Some(&trace));
        }
        assert!(gui.update());
        assert!(gui.spectral.active());
        assert_eq!(gui.spectral.bins().len(), DISPLAY_BINS);
        assert_eq!(gui.spectral.bins()[0], 0.0);
        assert!((gui.spectral.bins()[DISPLAY_BINS / 2] + 6.0).abs() < 0.2);
        // at_hz interpolates: 1 kHz sits between display bins.
        let db_1k = gui.spectral.at_hz(1_000.0);
        assert!((-9.0..-3.0).contains(&db_1k), "1 kHz curve is {db_1k} dB");
        assert_eq!(
            gui.spectral.at_hz(10.0),
            0.0,
            "below 20 Hz nothing is shaded"
        );

        // The watched insert stops being an EQ: the display is told it is inactive.
        tap.push_spectral(None);
        assert!(gui.update());
        assert!(!gui.spectral.active());
        assert!(gui.spectral.bins().iter().all(|db| *db == 0.0));

        // A reset clears the published curve too.
        let trace = crate::eq::SpectralTrace {
            revision: 9,
            active: true,
            bins: &bins,
        };
        tap.push_spectral(Some(&trace));
        assert!(gui.update());
        assert!(gui.spectral.active());
        tap.reset();
        assert!(gui.update());
        assert!(!gui.spectral.active());
    }

    #[test]
    fn the_gui_read_side_makes_progress_against_a_running_writer() {
        let (mut tap, mut gui) = AnalyzerTap::new(48_000.0);
        let done = Arc::new(AtomicBool::new(false));
        let reads = Arc::new(AtomicU64::new(0));
        let barrier = Arc::new(Barrier::new(2));

        let writer_done = done.clone();
        let writer_barrier = barrier.clone();
        let writer = std::thread::spawn(move || {
            writer_barrier.wait();
            for n in 0..200_000 {
                let s = 0.5 * sine(48_000.0, 1000.0, n);
                tap.push((s, s), (s, s), 0.0);
                if n % 256 == 0 {
                    std::thread::yield_now();
                }
            }
            writer_done.store(true, Ordering::Release);
        });

        let reader_done = done.clone();
        let reader_reads = reads.clone();
        let reader = std::thread::spawn(move || {
            barrier.wait();
            let mut revision = 0;
            while !reader_done.load(Ordering::Acquire) {
                gui.update();
                revision = gui.spectrum.frame.revision;
                reader_reads.fetch_add(1, Ordering::Relaxed);
                std::thread::yield_now();
            }
            gui.update();
            (reader_reads.load(Ordering::Relaxed), revision)
        });

        match writer.join() {
            Ok(()) => {}
            Err(_) => panic!("writer thread panicked"),
        }
        let (updates, revision) = match reader.join() {
            Ok(result) => result,
            Err(_) => panic!("reader thread panicked"),
        };
        assert!(updates > 0, "the reader never progressed");
        assert!(revision > 0, "the reader never saw a published spectrum");
    }
    #[test]
    fn the_motion_frame_carries_the_delay_time_levels_and_onsets() {
        let (mut tap, mut gui) = AnalyzerTap::new(48_000.0);
        // A 100 ms burst of a loud tone into the insert, then silence: the motion frame must
        // carry the effect's own state (the smoothed delay time and its flags), the per-side
        // output level the echo brightness is drawn from, and one onset for the burst.
        let motion = FxMotion {
            source: MotionSource::Delay,
            active: true,
            delay_ms: [375.0, 410.0],
            feedback: 0.42,
            ping_pong: 1.0,
            mix: 0.35,
            ..FxMotion::default()
        };
        for n in 0..(0.1 * 48_000.0) as usize {
            let s = 0.5 * sine(48_000.0, 220.0, n);
            tap.push((s, 0.25 * s), (s, 0.5 * s), 0.0);
            tap.push_motion(motion);
        }
        assert!(gui.update());
        let d = gui.motion.data();
        assert_eq!(d.motion.source, MotionSource::Delay);
        assert!(d.motion.active);
        assert!((d.motion.delay_ms[0] - 375.0).abs() < 1e-3);
        assert!((d.motion.delay_ms[1] - 410.0).abs() < 1e-3);
        assert!((d.motion.feedback - 0.42).abs() < 1e-6);
        assert!(d.onset_count > 0, "a loud burst makes an onset");
        let onsets_before = d.onset_count;
        assert!(d.level_db[0] > -20.0, "the left level: {}", d.level_db[0]);
        assert!(d.level_db[1] > -30.0, "the right level: {}", d.level_db[1]);
        assert!(
            (d.input_db - (-6.0)).abs() < 1.0,
            "the burst's input: {}",
            d.input_db
        );
        assert!((d.sample_rate - 48_000.0).abs() < 1e-3);
        // Silence for half a second: the envelope falls to the floor, a sustained sound gives
        // no further onsets, and the delay tail is still reported while it rings out.
        for _ in 0..24_000 {
            tap.push((0.0, 0.0), (0.0, 0.0), 0.0);
            tap.push_motion(motion);
        }
        assert!(gui.update());
        let quiet = gui.motion.data();
        assert_eq!(quiet.onset_count, onsets_before, "silence makes no onset");
        assert!(
            quiet.level_db[0] < d.level_db[0] - 12.0,
            "the level falls on silence: {} then {}",
            d.level_db[0],
            quiet.level_db[0]
        );
        // The GUI handle reads the effect's own state, which the display uses to fall back to
        // the parameter values while no audio has been pushed at all.
        tap.reset();
        assert!(gui.update());
        assert_eq!(gui.motion.source(), MotionSource::None);
        assert_eq!(gui.motion.revision(), 0);
    }

    #[test]
    fn motion_is_published_at_120_frames_a_second() {
        let (mut tap, mut gui) = AnalyzerTap::new(48_000.0);
        let motion = FxMotion {
            source: MotionSource::Chorus,
            active: true,
            phase: 0.25,
            rate_hz: 0.6,
            depth: 3.0,
            voices: 2,
            voice_delay_ms: [12.0, 9.0, 0.0, 0.0],
            voice_pan: [-1.0, 1.0, 0.0, 0.0],
            ..FxMotion::default()
        };
        let mut frames = 0;
        for _ in 0..48_000 {
            tap.push((0.0, 0.0), (0.0, 0.0), 0.0);
            tap.push_motion(motion);
            if gui.motion.update() {
                frames += 1;
            }
        }
        assert!(
            (frames as f32 - MOTION_HZ).abs() <= 2.0,
            "a second of audio publishes about {MOTION_HZ} frames, got {frames}"
        );
        let d = gui.motion.data();
        assert_eq!(d.motion.source, MotionSource::Chorus);
        assert!((d.motion.phase - 0.25).abs() < 1e-6);
        assert_eq!(d.motion.voices, 2);
        assert!((d.motion.voice_delay_ms[0] - 12.0).abs() < 1e-6);
        assert!((d.motion.voice_pan[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_motion_frame_starts_silent_and_resets_with_the_window() {
        let (mut tap, mut gui) = AnalyzerTap::new(44_100.0);
        // Before the audio thread publishes anything, the GUI reads silence.
        assert!(!gui.update());
        assert_eq!(gui.motion.data().motion.source, MotionSource::None);
        assert_eq!(gui.motion.data().level_db, [FLOOR_DB; 2]);
        // A delay's motion publishes a frame...
        let motion = FxMotion {
            source: MotionSource::Delay,
            active: true,
            delay_ms: [240.0, 240.0],
            ..FxMotion::default()
        };
        for _ in 0..500 {
            tap.push((0.5, 0.5), (0.5, 0.5), 0.0);
            tap.push_motion(motion);
        }
        assert!(gui.update());
        assert_eq!(gui.motion.source(), MotionSource::Delay);
        assert!(gui.motion.data().level_db[0] > -20.0);
        // ...and the window's reset clears it, so a reopened window starts from silence.
        tap.reset();
        assert!(gui.update());
        assert_eq!(gui.motion.source(), MotionSource::None);
        assert_eq!(gui.motion.data().level_db, [FLOOR_DB; 2]);
    }
}
