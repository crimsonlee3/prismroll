//! `prowave --bench <file>`: measures the lightweight targets from LINUX-MACOS-LIGHTWEIGHT.md
//! in a release build and writes them to `<file>` as `key=value` lines, for `cargo xtask bench`:
//!
//! - `startup_ms`: from `main` to the first frame on screen
//! - `idle_rss_mb`: memory in use with an empty project, once the window has settled
//! - `dsp24_load`: time to render 24 playing software-instrument tracks, as a share of the
//!   audio's own length (0.15 = 15 % of one CPU core)
//! - `dsp24_rss_mb`: memory in use after that render
//!
//! `prowave --layout-shots <folder>`: opens the demo song, resizes the window to each size in
//! [`LAYOUT_SIZES`] and saves a picture of what it drew as `layout-<w>x<h>.png`, to check the
//! layout on small screens on any system (a build server included).
//!
//! `prowave --screenshot <file.png>`: opens the window without taking the focus, draws a few
//! frames, saves one picture of it as `<file.png>` and exits. Meant for tools that photograph
//! the app for comparison; nothing of the user's is changed.
//!
//! In bench mode the app touches none of the user's settings (recent projects,
//! interface size). When no window can be opened (a build server without a display), only the
//! DSP numbers are written, with `window_error`.
use crate::model::{Project, TrackKind};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const ARG: &str = "--bench";
/// `--bench-song <project>`: open a project, play it, and write what the audio callbacks and
/// the disk streaming did to the `--bench` report file. This is the measurement of a real
/// song, on the real device, at the real buffer size (see [`PlayProbe`]).
pub const SONG_ARG: &str = "--bench-song";
pub const SHOTS_ARG: &str = "--layout-shots";
pub const SCREENSHOT_ARG: &str = "--screenshot";

/// Frames to draw before `--screenshot` takes its picture: long enough for the layout, the
/// fonts and the first audio device to settle.
const SCREENSHOT_FRAMES: u32 = 120;
/// How long `--screenshot` waits for a picture before giving up: a script must not hang if the
/// window never draws.
const SCREENSHOT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Window sizes (inner, in points) for `--layout-shots`: a large display, a 13-inch MacBook
/// Air, a common laptop, and a small window.
pub const LAYOUT_SIZES: [(f32, f32); 4] = [
    (1920.0, 1080.0),
    (1470.0, 920.0),
    (1280.0, 800.0),
    (1024.0, 700.0),
];
/// Frames to let the layout settle at each size before taking its picture.
const SHOT_FRAMES: u32 = 20;

/// Frames per size for this run: `PROWAVE_SHOT_FRAMES=140` waits longer, which photographs a
/// moving display (the Tape Delay's now line, a chorus trail) at a chosen moment.
fn shot_frames() -> u32 {
    std::env::var("PROWAVE_SHOT_FRAMES")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .filter(|frames| *frames >= 2)
        .unwrap_or(SHOT_FRAMES)
}

/// Frames to wait after the first one before measuring idle memory (fonts, GPU buffers and the
/// audio device are all set up by then).
const SETTLE_FRAMES: u32 = 60;
/// Tracks, sample rate, callback size and length of the DSP measurement.
const DSP_TRACKS: usize = 24;
const SAMPLE_RATE: u32 = 48_000;
const BLOCK_FRAMES: usize = 256;
const RENDER_SECS: f64 = 20.0;
/// Tracks, length and effects of the parallel-chains measurement: enough heavy stock effects
/// that spreading the complex strips over the worker threads shows up in the numbers.
const CHAIN_TRACKS: usize = 8;
const CHAIN_SECS: f64 = 1.5;
/// The block the chain measurement renders at: the device buffer the BLOCK-STRIPS numbers
/// were taken with (1024), not the 256 the plain DSP measurement uses — the worker pool pays
/// its wake-up cost per batch, so the block size is part of what is being measured.
const CHAIN_BLOCK_FRAMES: usize = 1024;
const CHAIN_FX: [prowave_engine::FxKind; 4] = [
    prowave_engine::FxKind::ChannelEq,
    prowave_engine::FxKind::Compressor,
    prowave_engine::FxKind::Reverb,
    prowave_engine::FxKind::Delay,
];

static START: OnceLock<Instant> = OnceLock::new();

/// Time spent building the interface, summed over the frames since the app settled.
static UI_MICROS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static UI_FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Times the frame it lives in (what `ui_ms` in the bench report averages).
pub struct FrameTimer(Instant);

pub fn frame_timer() -> FrameTimer {
    FrameTimer(Instant::now())
}

impl Drop for FrameTimer {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        UI_MICROS.fetch_add(self.0.elapsed().as_micros() as u64, Relaxed);
        UI_FRAMES.fetch_add(1, Relaxed);
    }
}

/// A project of `n` tracks cloned from the demo's, each with its regions: to see how the
/// interface copes with a big song (`PROWAVE_BENCH_TRACKS=1000`).
pub fn many_tracks(n: usize) -> Project {
    let mut p = Project::demo();
    let base: Vec<_> = p
        .tracks
        .iter()
        .filter(|t| t.kind != TrackKind::Output)
        .cloned()
        .collect();
    p.tracks = (0..n)
        .map(|i| {
            let mut t = base[i % base.len()].clone();
            t.name = format!("Track {}", i + 1);
            t
        })
        .collect();
    p.position_beats = 0.0;
    p
}

/// Marks the start of `main`; `startup_ms` counts from here.
pub fn mark_start() {
    let _ = START.set(Instant::now());
}

/// The report file given after `--bench`, when the app runs as a benchmark.
pub fn requested(args: &[std::ffi::OsString]) -> Option<PathBuf> {
    value_after(args, ARG)
}

/// The folder given after `--layout-shots`.
pub fn shots_requested(args: &[std::ffi::OsString]) -> Option<PathBuf> {
    value_after(args, SHOTS_ARG)
}

/// The project given after `--bench-song`.
pub fn song_requested(args: &[std::ffi::OsString]) -> Option<PathBuf> {
    value_after(args, SONG_ARG)
}

/// The picture file given after `--screenshot`.
pub fn screenshot_requested(args: &[std::ffi::OsString]) -> Option<PathBuf> {
    value_after(args, SCREENSHOT_ARG)
}

fn value_after(args: &[std::ffi::OsString], flag: &str) -> Option<PathBuf> {
    let at = args.iter().position(|a| a == flag)?;
    args.get(at + 1).map(PathBuf::from)
}

/// Resident memory of this process, in MiB.
pub fn rss_mb() -> Option<f64> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let pid = sysinfo::get_current_pid().ok()?;
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    Some(sys.process(pid)?.memory() as f64 / (1024.0 * 1024.0))
}

/// A project with [`DSP_TRACKS`] software-instrument tracks, each playing a 12-bar region of
/// the demo song's notes.
pub fn dsp_project() -> Project {
    let mut p = Project::demo();
    let midi: Vec<_> = p
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Instrument || t.kind == TrackKind::Drummer)
        .cloned()
        .collect();
    p.tracks = (0..DSP_TRACKS)
        .map(|i| {
            let mut t = midi[i % midi.len()].clone();
            t.name = format!("Track {}", i + 1);
            t
        })
        .collect();
    p.position_beats = 0.0;
    p
}

/// What an offline render produced.
pub struct Render {
    /// Time spent in the engine, and the length of the audio it made.
    pub busy: Duration,
    pub audio_secs: f64,
    /// Loudest output sample.
    pub peak: f32,
    /// Output samples that were NaN or infinite.
    pub non_finite: usize,
    /// Tracks whose peak meter went NaN or infinite at some point.
    pub bad_meters: Vec<usize>,
}

/// Plays `p` from the start for `secs` through the engine, offline (no sound card), with each
/// track's Library patch, the way the app sends them.
pub fn render(p: &Project, secs: f64) -> Render {
    render_engine(p, secs, 1, None, BLOCK_FRAMES)
}

/// [`render`] on `threads` strip threads, with every track's chain set to `effects` (the same
/// four stock effects, built fresh, when `Some`). Used by the multicore measurement: the
/// worker pool spreads a strip's chain, so a scene with chains is what scales.
fn render_engine(
    p: &Project,
    secs: f64,
    threads: usize,
    effects: Option<&[prowave_engine::FxKind]>,
    block_frames: usize,
) -> Render {
    use prowave_engine::{Command, EngineCore, Shared};
    use std::sync::Arc;

    let (mut tx, rx) = rtrb::RingBuffer::<Command>::new(1024);
    let (trash_tx, mut trash_rx) = rtrb::RingBuffer::new(64);
    let shared = Arc::new(Shared::new());
    let mut core =
        EngineCore::new_with_threads(SAMPLE_RATE, rx, trash_tx, shared.clone(), threads);
    let mut state = core.take_state_reader().expect("state reader");
    let mut commands = vec![
        Command::SetSong(Box::new(crate::engine_sync::offline_song(p))),
        Command::SetTempoMap(Box::new(p.tempo_map())),
        Command::SetCycle {
            on: true,
            start_beat: 0.0,
            end_beat: p.bar_to_beats(12.0),
        },
    ];
    for (i, t) in p.tracks.iter().enumerate() {
        commands.push(Command::SetTrackPatch {
            track: i as u16,
            patch: crate::patches::synth_patch(t),
        });
    }
    if let Some(effects) = effects {
        for i in 0..p.tracks.len() {
            let chain = prowave_engine::Chain::new(
                effects
                    .iter()
                    .map(|kind| {
                        prowave_engine::Fx::new(
                            *kind,
                            kind.defaults(),
                            false,
                            SAMPLE_RATE as f32,
                        )
                    })
                    .collect(),
            );
            commands.push(Command::SetInserts {
                track: i as u16,
                chain: Box::new(chain),
            });
        }
    }
    commands.push(Command::SetPosition { beat: 0.0 });
    commands.push(Command::Play);
    for cmd in commands {
        if tx.push(cmd).is_err() {
            tracing::warn!("bench: engine command queue full");
        }
    }

    let mut out = vec![0.0f32; block_frames * 2];
    let blocks = (secs * SAMPLE_RATE as f64 / block_frames as f64).ceil() as usize;
    let mut r = Render {
        busy: Duration::ZERO,
        audio_secs: (blocks * block_frames) as f64 / SAMPLE_RATE as f64,
        peak: 0.0,
        non_finite: 0,
        bad_meters: Vec::new(),
    };
    for _ in 0..blocks {
        let t0 = Instant::now();
        core.process(&mut out);
        r.busy += t0.elapsed();
        for s in &out {
            if s.is_finite() {
                r.peak = r.peak.max(s.abs());
            } else {
                r.non_finite += 1;
            }
        }
        for i in 0..p.tracks.len() {
            let (l, rr) = state.read().track_peaks(i);
            if !(l.is_finite() && rr.is_finite()) && !r.bad_meters.contains(&i) {
                r.bad_meters.push(i);
            }
        }
        while trash_rx.pop().is_ok() {}
    }
    r
}

/// Renders [`RENDER_SECS`] of [`dsp_project`] and returns the render time as a share of the
/// audio's length, and the loudest sample (to prove it played).
pub fn dsp_load() -> (f64, f32) {
    let r = render(&dsp_project(), RENDER_SECS);
    (r.busy.as_secs_f64() / r.audio_secs, r.peak)
}

/// The project the multicore measurement renders: [`CHAIN_TRACKS`] instrument tracks, each
/// with a heavy stock chain (EQ, compressor, Space D, tape delay).
fn chain_project() -> Project {
    let mut p = dsp_project();
    p.tracks.truncate(CHAIN_TRACKS);
    p
}

/// How long it takes to render [`CHAIN_SECS`] of [`chain_project`] on `threads` strip threads,
/// as a share of the audio's own length (below 1.0 means faster than real time on one core).
pub fn dsp_chains_load(threads: usize) -> f64 {
    let r = render_engine(
        &chain_project(),
        CHAIN_SECS,
        threads,
        Some(&CHAIN_FX),
        CHAIN_BLOCK_FRAMES,
    );
    r.busy.as_secs_f64() / r.audio_secs
}

/// Collects the numbers while the app runs and writes the report.
pub struct Probe {
    out: PathBuf,
    frames: u32,
    startup_ms: Option<f64>,
}

impl Probe {
    pub fn new(out: PathBuf) -> Self {
        Self {
            out,
            frames: 0,
            startup_ms: None,
        }
    }

    /// Call once per frame. Returns true when the report is written and the app should close.
    pub fn frame(&mut self, ctx: &egui::Context) -> bool {
        self.frames += 1;
        if self.startup_ms.is_none() {
            self.startup_ms = START.get().map(|s| s.elapsed().as_secs_f64() * 1000.0);
        }
        ctx.request_repaint();
        if self.frames < SETTLE_FRAMES {
            return false;
        }
        let mut report = String::new();
        if let Some(ms) = self.startup_ms {
            let _ = writeln!(report, "startup_ms={ms:.1}");
        }
        if let Some(mb) = rss_mb() {
            let _ = writeln!(report, "idle_rss_mb={mb:.1}");
        }
        {
            use std::sync::atomic::Ordering::Relaxed;
            let frames = UI_FRAMES.load(Relaxed).max(1);
            let _ = writeln!(
                report,
                "ui_ms={:.2}",
                UI_MICROS.load(Relaxed) as f64 / frames as f64 / 1000.0
            );
        }
        dsp_lines(&mut report);
        write_report(&self.out, &report);
        true
    }
}

fn dsp_lines(report: &mut String) {
    let (load, peak) = dsp_load();
    let _ = writeln!(report, "dsp24_load={load:.4}");
    let _ = writeln!(report, "dsp24_peak={peak:.3}");
    // The multicore measurement: the same heavy-chain scene on one strip thread and on the
    // engine's own default (one per core, capped). A speedup near the thread count means the
    // worker pool is carrying the chains; near 1 means it is not.
    let threads = prowave_engine::strip_threads();
    let one = dsp_chains_load(1);
    let many = dsp_chains_load(threads);
    let _ = writeln!(report, "strip_threads={threads}");
    let _ = writeln!(report, "dsp_chains_tracks={CHAIN_TRACKS}");
    let _ = writeln!(report, "dsp_chains_block={CHAIN_BLOCK_FRAMES}");
    let _ = writeln!(report, "dsp_chains_load_1={one:.4}");
    let _ = writeln!(report, "dsp_chains_load_parallel={many:.4}");
    let _ = writeln!(
        report,
        "dsp_chains_speedup={:.2}",
        if many > 0.0 { one / many } else { 0.0 }
    );
    if let Some(mb) = rss_mb() {
        let _ = writeln!(report, "dsp24_rss_mb={mb:.1}");
    }
}

fn write_report(out: &std::path::Path, report: &str) {
    if let Err(e) = std::fs::write(out, report) {
        tracing::error!("bench: cannot write {}: {e}", out.display());
    }
}

/// Seconds played before the steady-state numbers are kept: the samplers load their samples
/// and the disk read-ahead fills on the first callbacks, which is real but is not what the
/// song sounds like once it is running.
const WARMUP_SECS: f64 = 2.0;

/// `--bench-song <project> --bench <file>`: opens the project, presses play and writes what
/// the engine did — callback cost (mean, worst, over budget), streamed-audio gaps and device
/// xruns — so "glitchy" is a number on this machine rather than an impression.
///
/// It keeps the two things the app used to show as one apart: callbacks that ran over their
/// real-time budget (CPU, Logic's System Overload) and callbacks in which a streamed clip had
/// no audio to play (disk). The latter is also split into gaps that interrupted a clip that
/// was already playing, and the read-ahead filling after a seek or the start of playback.
pub struct PlayProbe {
    out: PathBuf,
    secs: f64,
    started: Option<std::time::Instant>,
    /// True once the warm-up is over, so the steady totals stop growing.
    past_warmup: bool,
    all_stats: prowave_engine::CallbackStats,
    steady_stats: prowave_engine::CallbackStats,
    last_gaps: Gaps,
    all_gaps: Gaps,
    steady_gaps: Gaps,
    /// The last second written to the log, so a long run shows progress.
    logged_at: f64,
    /// The song has been started; it is started only once.
    measuring: bool,
    /// Kept from the first frame: what the project is made of.
    shape: Option<SongShape>,
    /// Where playback starts, in beats (`PROWAVE_BENCH_START_BEAT`), to measure a dense part.
    start_beat: f64,
    /// Seconds into the run at which to move the playhead (`PROWAVE_BENCH_SEEK_AT`), so the
    /// refill after a seek is measured too, and where to move it (`PROWAVE_BENCH_SEEK_BEAT`).
    seek_at: Option<f64>,
    seek_beat: f64,
    seeks: u32,
    /// `PROWAVE_BENCH_CAPTURE=<file>`: the master output as the engine rendered it, raw stereo
    /// f32 at the device rate, for timing measurements (onsets against the grid).
    capture: Option<(std::path::PathBuf, rtrb::Consumer<[f32; 2]>, Vec<[f32; 2]>)>,
}

struct SongShape {
    tracks: usize,
    audio_regions: usize,
    audio_files: usize,
    notes: usize,
}

/// The streaming and device counters, which only grow: read them, and subtract two readings
/// to get what happened between them.
#[derive(Clone, Copy, Default)]
struct Gaps {
    starve_callbacks: u32,
    clip_underruns: u32,
    mid_stream_gaps: u32,
    seek_gaps: u32,
    repositions: u32,
    device_xruns: u32,
    /// The longest gap since the engine opened (a maximum, so a window cannot be read from it).
    worst_gap_frames: u32,
}

impl Gaps {
    fn read(sync: &crate::engine_sync::EngineSync) -> Self {
        Self {
            starve_callbacks: sync.starve_callbacks(),
            clip_underruns: sync.underruns(),
            mid_stream_gaps: sync.mid_stream_gaps(),
            seek_gaps: sync.seek_gaps(),
            repositions: sync.repositions(),
            device_xruns: sync.xruns(),
            worst_gap_frames: sync.worst_gap_frames(),
        }
    }

    /// What happened between `earlier` and this reading.
    fn since(&self, earlier: &Self) -> Self {
        Self {
            starve_callbacks: self.starve_callbacks.saturating_sub(earlier.starve_callbacks),
            clip_underruns: self.clip_underruns.saturating_sub(earlier.clip_underruns),
            mid_stream_gaps: self.mid_stream_gaps.saturating_sub(earlier.mid_stream_gaps),
            seek_gaps: self.seek_gaps.saturating_sub(earlier.seek_gaps),
            repositions: self.repositions.saturating_sub(earlier.repositions),
            device_xruns: self.device_xruns.saturating_sub(earlier.device_xruns),
            worst_gap_frames: self.worst_gap_frames,
        }
    }

    fn add(&mut self, other: &Self) {
        self.starve_callbacks += other.starve_callbacks;
        self.clip_underruns += other.clip_underruns;
        self.mid_stream_gaps += other.mid_stream_gaps;
        self.seek_gaps += other.seek_gaps;
        self.repositions += other.repositions;
        self.device_xruns += other.device_xruns;
        self.worst_gap_frames = self.worst_gap_frames.max(other.worst_gap_frames);
    }
}

/// Folds one reading of the callback statistics into a running total.
fn add_stats(into: &mut prowave_engine::CallbackStats, from: &prowave_engine::CallbackStats) {
    into.callbacks += from.callbacks;
    into.busy_nanos += from.busy_nanos;
    into.budget_nanos += from.budget_nanos;
    into.max_nanos = into.max_nanos.max(from.max_nanos);
    into.over_budget += from.over_budget;
    into.source_nanos += from.source_nanos;
    into.chain_nanos += from.chain_nanos;
    into.aux_nanos += from.aux_nanos;
    into.master_nanos += from.master_nanos;
    into.mix_nanos += from.mix_nanos;
    for (total, one) in into.load_hist.iter_mut().zip(from.load_hist.iter()) {
        *total += *one;
    }
}

/// A number from an environment variable, or `None` when it is not set or is not a number.
fn number_from_env(name: &str) -> Option<f64> {
    std::env::var(name)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

impl PlayProbe {
    pub fn new(out: PathBuf) -> Self {
        let secs = std::env::var("PROWAVE_BENCH_SECS")
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|s| *s > 0.0)
            .unwrap_or(20.0);
        Self {
            out,
            secs,
            started: None,
            past_warmup: false,
            all_stats: prowave_engine::CallbackStats::default(),
            steady_stats: prowave_engine::CallbackStats::default(),
            last_gaps: Gaps::default(),
            all_gaps: Gaps::default(),
            steady_gaps: Gaps::default(),
            logged_at: 0.0,
            measuring: false,
            shape: None,
            start_beat: number_from_env("PROWAVE_BENCH_START_BEAT").unwrap_or(0.0),
            seek_at: number_from_env("PROWAVE_BENCH_SEEK_AT"),
            seek_beat: number_from_env("PROWAVE_BENCH_SEEK_BEAT").unwrap_or(32.0),
            seeks: 0,
            capture: None,
        }
    }

    /// Starts the song the first time it is called and, every frame, folds the engine's
    /// counters into the running totals. Returns true when the run is over and the report is
    /// written.
    pub fn frame(
        &mut self,
        ctx: &egui::Context,
        p: &mut crate::model::Project,
        sync: Option<&mut crate::engine_sync::EngineSync>,
    ) -> bool {
        ctx.request_repaint();
        let Some(sync) = sync else {
            tracing::error!("bench-song: there is no audio output; nothing to measure");
            write_report(&self.out, "window_error=no audio output\n");
            return true;
        };
        if !self.measuring {
            self.measuring = true;
            self.shape = Some(SongShape {
                tracks: p.tracks.len(),
                audio_regions: p
                    .tracks
                    .iter()
                    .flat_map(|t| t.regions.iter())
                    .filter(|r| r.audio.is_some() && !r.params.mute)
                    .count(),
                audio_files: {
                    let mut files: Vec<&std::path::Path> = p
                        .tracks
                        .iter()
                        .flat_map(|t| t.regions.iter())
                        .filter_map(|r| r.audio.as_ref())
                        .map(|a| a.file.path.as_path())
                        .collect();
                    files.sort_unstable();
                    files.dedup();
                    files.len()
                },
                notes: p
                    .tracks
                    .iter()
                    .flat_map(|t| t.regions.iter())
                    .map(|r| r.notes.len())
                    .sum(),
            });
            p.position_beats = self.start_beat;
            p.counting_in = false;
            p.playing = true;
            if let Ok(path) = std::env::var("PROWAVE_BENCH_CAPTURE") {
                let (frames, rx) = rtrb::RingBuffer::<[f32; 2]>::new(1 << 20);
                let sink = prowave_engine::CaptureSink {
                    frames,
                    dropped: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
                };
                if sync.engine.send(prowave_engine::Command::SetCapture(Some(sink))) {
                    self.capture = Some((path.into(), rx, Vec::new()));
                }
            }
            self.started = Some(std::time::Instant::now());
            self.last_gaps = Gaps::read(sync);
            return false;
        }
        let Some(started) = self.started else {
            return false;
        };
        let elapsed = started.elapsed().as_secs_f64();
        // A playhead move during the run (`PROWAVE_BENCH_SEEK_AT`): every streamed clip drops
        // its read-ahead and asks the disk for the new position, which is the moment the app
        // used to report as "disk too slow".
        if self.seeks == 0 && self.seek_at.is_some_and(|at| elapsed >= at) {
            self.seeks = 1;
            p.position_beats = self.seek_beat;
            tracing::info!(
                "bench-song: moving the playhead to beat {} at {elapsed:.1}s",
                self.seek_beat
            );
        }
        if let Some((_, rx, got)) = self.capture.as_mut() {
            while let Ok(f) = rx.pop() {
                got.push(f);
            }
        }
        // Fold this frame's counters in, whole-run and (after the warm-up) steady.
        let stats = sync.take_callback_stats();
        let gaps = Gaps::read(sync);
        let delta = gaps.since(&self.last_gaps);
        self.last_gaps = gaps;
        add_stats(&mut self.all_stats, &stats);
        self.all_gaps.add(&delta);
        if elapsed >= WARMUP_SECS {
            self.past_warmup = true;
            add_stats(&mut self.steady_stats, &stats);
            self.steady_gaps.add(&delta);
        }
        if elapsed - self.logged_at >= 1.0 {
            self.logged_at = elapsed;
            let s = &self.steady_stats;
            tracing::info!(
                "bench-song: {elapsed:.1}s load mean {:.1}% p99 {:.1}% max {:.1}%, over budget {}, clip gaps {} ({} mid-stream, {} after seek), worst gap {:.1} ms, device xruns {}",
                s.mean_load() * 100.0,
                s.percentile(0.99) * 100.0,
                s.max_load() * 100.0,
                self.steady_stats.over_budget,
                self.steady_gaps.clip_underruns,
                self.steady_gaps.mid_stream_gaps,
                self.steady_gaps.seek_gaps,
                self.steady_gaps.worst_gap_frames as f32 * 1000.0 / sync.audio_info().sample_rate.max(1) as f32,
                self.steady_gaps.device_xruns
            );
        }
        if elapsed < self.secs {
            return false;
        }
        if let Some((path, _, got)) = self.capture.take() {
            let bytes: Vec<u8> = got.iter().flat_map(|f| f.iter().flat_map(|x| x.to_le_bytes())).collect();
            let _ = std::fs::write(path, bytes);
        }
        let info = sync.audio_info();
        let mut report = String::new();
        let shape = self.shape.take().unwrap_or(SongShape {
            tracks: 0,
            audio_regions: 0,
            audio_files: 0,
            notes: 0,
        });
        let _ = writeln!(report, "device={}", info.device.replace('\n', " "));
        let _ = writeln!(report, "sample_rate={}", info.sample_rate);
        // The thread count the device engine is actually running (setting, PROWAVE_STRIP_THREADS
        // or one per core): the multicore measurement says nothing without it.
        let _ = writeln!(report, "strip_threads={}", prowave_engine::strip_threads());
        let _ = writeln!(
            report,
            "buffer_asked={}",
            sync.buffer_asked().map_or(0, |b| b)
        );
        let _ = writeln!(
            report,
            "buffer_frames={}",
            info.buffer_frames.map_or(0, |b| b)
        );
        let _ = writeln!(report, "start_beat={:.2}", self.start_beat);
        let _ = writeln!(report, "seek_beat={:.2}", self.seek_beat);
        let _ = writeln!(report, "seeks={}", self.seeks);
        if let (Some(asked), Some(got)) = (sync.buffer_asked(), info.buffer_frames) {
            if asked != got {
                tracing::warn!(
                    "bench-song: asked for {asked} frames per callback, the device hands out {got}"
                );
            }
        }
        let _ = writeln!(report, "tracks={}", shape.tracks);
        let _ = writeln!(report, "audio_regions={}", shape.audio_regions);
        let _ = writeln!(report, "audio_files={}", shape.audio_files);
        let _ = writeln!(report, "notes={}", shape.notes);
        for line in sync.pdc_lines(p) {
            let _ = writeln!(report, "track_delay={line}");
        }
        let _ = writeln!(report, "play_seconds={elapsed:.2}");
        let _ = writeln!(report, "warmup_seconds={WARMUP_SECS:.2}");
        write_numbers(
            &mut report,
            "steady",
            &self.steady_stats,
            &self.steady_gaps,
            info.sample_rate,
        );
        write_numbers(
            &mut report,
            "all",
            &self.all_stats,
            &self.all_gaps,
            info.sample_rate,
        );
        // Where the callback time went: each stage as a share of the time spent rendering.
        let busy = self.steady_stats.busy_nanos.max(1) as f64;
        let s = &self.steady_stats;
        let rest = (s.busy_nanos as f64
            - (s.source_nanos + s.chain_nanos + s.aux_nanos + s.master_nanos + s.mix_nanos) as f64)
            .max(0.0);
        for (name, nanos) in [
            ("source", s.source_nanos),
            ("chain", s.chain_nanos),
            ("aux", s.aux_nanos),
            ("mix", s.mix_nanos),
            ("master", s.master_nanos),
        ] {
            let _ = writeln!(
                report,
                "steady_{name}_share={:.3}",
                nanos as f64 / busy
            );
        }
        let _ = writeln!(report, "steady_write_share={:.3}", rest / busy);
        let _ = writeln!(report, "disk_load={:.4}", sync.disk_load());
        {
            use std::sync::atomic::Ordering::Relaxed;
            let frames = UI_FRAMES.load(Relaxed).max(1);
            let _ = writeln!(
                report,
                "ui_ms={:.2}",
                UI_MICROS.load(Relaxed) as f64 / frames as f64 / 1000.0
            );
            let _ = writeln!(report, "ui_frames={frames}");
        }
        write_report(&self.out, &report);
        true
    }
}

/// Writes one set of callbacks and streaming counters as `key=value` lines under `prefix`.
fn write_numbers(
    report: &mut String,
    prefix: &str,
    stats: &prowave_engine::CallbackStats,
    gaps: &Gaps,
    sample_rate: u32,
) {
    let budget_ms = if stats.callbacks > 0 {
        stats.budget_nanos as f64 / stats.callbacks as f64 / 1e6
    } else {
        0.0
    };
    let _ = writeln!(report, "{prefix}_callbacks={}", stats.callbacks);
    let _ = writeln!(report, "{prefix}_budget_ms={budget_ms:.2}");
    let _ = writeln!(report, "{prefix}_load_mean={:.4}", stats.mean_load());
    let _ = writeln!(report, "{prefix}_load_p50={:.4}", stats.percentile(0.50));
    let _ = writeln!(report, "{prefix}_load_p99={:.4}", stats.percentile(0.99));
    let _ = writeln!(report, "{prefix}_load_max={:.4}", stats.max_load());
    let _ = writeln!(
        report,
        "{prefix}_max_callback_ms={:.3}",
        stats.max_nanos as f64 / 1e6
    );
    let _ = writeln!(report, "{prefix}_over_budget={}", stats.over_budget);
    let _ = writeln!(
        report,
        "{prefix}_share_over_50pct={:.3}",
        stats.share_at_or_above(0.5)
    );
    let _ = writeln!(report, "{prefix}_starve_callbacks={}", gaps.starve_callbacks);
    let _ = writeln!(report, "{prefix}_clip_underruns={}", gaps.clip_underruns);
    let _ = writeln!(report, "{prefix}_mid_stream_gaps={}", gaps.mid_stream_gaps);
    let _ = writeln!(report, "{prefix}_seek_gaps={}", gaps.seek_gaps);
    let _ = writeln!(report, "{prefix}_repositions={}", gaps.repositions);
    let _ = writeln!(
        report,
        "{prefix}_worst_gap_ms={:.1}",
        gaps.worst_gap_frames as f32 * 1000.0 / sample_rate.max(1) as f32
    );
    let _ = writeln!(report, "{prefix}_device_xruns={}", gaps.device_xruns);
}

/// Steps through [`LAYOUT_SIZES`], saving a picture at each (see the module docs).
pub struct LayoutShots {
    dir: PathBuf,
    size: usize,
    frames: u32,
    /// Set by the screenshot callback once the picture of the current size is saved.
    saved: std::sync::Arc<std::sync::atomic::AtomicBool>,
    requested: bool,
    /// `PROWAVE_SHOT_AT_BEAT`: take the picture when the transport reaches this beat instead of
    /// after a fixed number of frames. A display that reacts to real audio (the analyzer, the
    /// motion fields) then gets photographed at a chosen moment whatever the frame rate.
    at_beat: Option<f64>,
}

impl LayoutShots {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            size: 0,
            frames: 0,
            saved: Default::default(),
            requested: false,
            at_beat: std::env::var("PROWAVE_SHOT_AT_BEAT")
                .ok()
                .and_then(|v| v.trim().parse().ok()),
        }
    }

    /// `PROWAVE_SHOT_SIZE=800x520`: one picture at that window size instead of the four standard
    /// ones (how a team photographs a layout at the smallest window the app allows).
    fn sizes() -> Vec<(f32, f32)> {
        std::env::var("PROWAVE_SHOT_SIZE")
            .ok()
            .and_then(|t| {
                let (w, h) = t.split_once(['x', 'X'])?;
                Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
            })
            .map_or_else(|| LAYOUT_SIZES.to_vec(), |one| vec![one])
    }

    /// Call once per frame, with the transport's position in beats. Returns true when every
    /// picture is saved and the app should close.
    pub fn frame(&mut self, ctx: &egui::Context, position_beats: f64) -> bool {
        use std::sync::atomic::Ordering;
        ctx.request_repaint();
        let sizes = Self::sizes();
        let Some(&(w, h)) = sizes.get(self.size) else {
            return true;
        };
        if self.frames == 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
        }
        self.frames += 1;
        // A chosen transport position: wait for it (the app keeps repainting), but give up after
        // a long while if the transport never gets there.
        let at_beat = self
            .at_beat
            .is_some_and(|beat| position_beats + 1e-9 >= beat);
        let patience = if self.at_beat.is_some() {
            u32::MAX
        } else {
            shot_frames()
        };
        if !self.requested && (at_beat || self.frames >= patience) {
            self.requested = true;
            let file = self.dir.join(format!("layout-{w}x{h}.png"));
            let saved = self.saved.clone();
            ctx.request_screenshot(move |image| {
                save_png(&file, &image);
                saved.store(true, Ordering::Release);
            });
        }
        if self.saved.swap(false, Ordering::Acquire) {
            self.size += 1;
            self.frames = 0;
            self.requested = false;
        }
        false
    }
}

/// How a `--screenshot` run ended.
#[derive(Debug, PartialEq, Eq)]
pub enum ShotOutcome {
    Saved,
    /// The picture could not be written; the message says why.
    Failed(String),
    /// The window never handed out a picture before the deadline.
    TimedOut,
}

/// One picture of the whole window at its current size (see the module docs).
pub struct Screenshot {
    file: PathBuf,
    frames: u32,
    /// Set by the screenshot callback once it has an outcome.
    outcome: std::sync::Arc<std::sync::Mutex<Option<ShotOutcome>>>,
    requested: bool,
    started: std::time::Instant,
    /// Set once the run is over. A watchdog thread reads it: if the event loop stops calling
    /// back altogether (a deadlock, a hung driver), the frame deadline never runs, and the
    /// watchdog ends the process so a script does not hang. It holds an `Arc` rather than a
    /// borrow, so it outlives this struct safely for the whole process.
    finished: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Screenshot {
    pub fn new(file: PathBuf) -> Self {
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watchdog = finished.clone();
        // The frame deadline cannot fire if frames stop; this can. A failure to spawn leaves
        // the in-frame deadline as the only guard, which is still correct for a live loop.
        let _ = std::thread::Builder::new()
            .name("prowave-screenshot-watchdog".into())
            .spawn(move || {
                std::thread::sleep(SCREENSHOT_TIMEOUT);
                if !watchdog.load(std::sync::atomic::Ordering::Acquire) {
                    eprintln!("the window stopped drawing before the picture; giving up");
                    std::process::exit(1);
                }
            });
        Self {
            file,
            frames: 0,
            outcome: Default::default(),
            requested: false,
            started: std::time::Instant::now(),
            finished,
        }
    }

    /// Call once per frame. `Some` when the run is over: the picture is saved, the save
    /// failed, or the deadline passed, and the app should close.
    pub fn frame(&mut self, ctx: &egui::Context) -> Option<ShotOutcome> {
        ctx.request_repaint();
        if self.frames == 0 {
            // The picture should be the same size on every screen (see `with_inner_size`).
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        }
        self.frames += 1;
        if self.frames == SCREENSHOT_FRAMES && !self.requested {
            self.requested = true;
            let file = self.file.clone();
            let outcome = self.outcome.clone();
            ctx.request_screenshot(move |image| {
                let result = save_png(&file, &image);
                if let Ok(mut slot) = outcome.lock() {
                    *slot = Some(result);
                }
            });
        }
        let done = match self.outcome.lock() {
            Ok(mut slot) => slot.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        if let Some(outcome) = done {
            self.finished
                .store(true, std::sync::atomic::Ordering::Release);
            return Some(outcome);
        }
        if self.started.elapsed() > SCREENSHOT_TIMEOUT {
            self.finished
                .store(true, std::sync::atomic::Ordering::Release);
            return Some(ShotOutcome::TimedOut);
        }
        None
    }
}

/// Writes `image` to `file` as PNG, or says why it could not.
fn save_png(file: &std::path::Path, image: &egui::ColorImage) -> ShotOutcome {
    let [w, h] = image.size;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let result = std::fs::create_dir_all(file.parent().unwrap_or(std::path::Path::new(".")))
        .map_err(|e| e.to_string())
        .and_then(|_| {
            image::save_buffer(file, &bytes, w as u32, h as u32, image::ColorType::Rgba8)
                .map_err(|e| e.to_string())
        });
    match result {
        Ok(()) => {
            tracing::info!("picture saved: {}", file.display());
            ShotOutcome::Saved
        }
        Err(e) => {
            tracing::error!("cannot save {}: {e}", file.display());
            ShotOutcome::Failed(e)
        }
    }
}

/// The window could not be opened: report the DSP numbers and why there are no others.
pub fn report_without_window(out: &std::path::Path, error: &str) {
    let mut report = format!("window_error={}\n", error.replace('\n', " "));
    dsp_lines(&mut report);
    write_report(out, &report);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_song_flag_takes_the_project_to_play() {
        let args: Vec<std::ffi::OsString> = vec![
            ARG.into(),
            "out.txt".into(),
            SONG_ARG.into(),
            "song.logicx".into(),
        ];
        assert_eq!(song_requested(&args), Some(PathBuf::from("song.logicx")));
        assert_eq!(song_requested(&[SONG_ARG.into()]), None, "no project, no run");
        assert_eq!(requested(&args), Some(PathBuf::from("out.txt")));
    }

    /// The run reports what happened *between* two readings, so the steady part of a song is
    /// not mixed with its first two seconds.
    #[test]
    fn the_counters_are_read_as_what_changed_since_the_last_reading() {
        let earlier = Gaps {
            mid_stream_gaps: 3,
            seek_gaps: 30,
            repositions: 30,
            device_xruns: 1,
            ..Gaps::default()
        };
        let now = Gaps {
            mid_stream_gaps: 5,
            seek_gaps: 30,
            repositions: 30,
            device_xruns: 4,
            ..Gaps::default()
        };
        let delta = now.since(&earlier);
        assert_eq!(delta.mid_stream_gaps, 2);
        assert_eq!(delta.seek_gaps, 0, "the refilling before the window is not in it");
        assert_eq!(delta.device_xruns, 3);
        // Reading the same moment twice adds nothing.
        delta.since(&now);
        assert_eq!(now.since(&now).mid_stream_gaps, 0);
    }

    #[test]
    fn the_bench_flag_takes_the_report_file() {
        let args: Vec<std::ffi::OsString> = vec!["--play".into(), ARG.into(), "out.txt".into()];
        assert_eq!(requested(&args), Some(PathBuf::from("out.txt")));
        assert_eq!(requested(&[ARG.into()]), None, "no file, no bench");
        assert_eq!(requested(&[]), None);
        let args: Vec<std::ffi::OsString> = vec![SHOTS_ARG.into(), "shots".into()];
        assert_eq!(shots_requested(&args), Some(PathBuf::from("shots")));
        assert_eq!(requested(&args), None);
        let args: Vec<std::ffi::OsString> = vec![SCREENSHOT_ARG.into(), "shot.png".into()];
        assert_eq!(screenshot_requested(&args), Some(PathBuf::from("shot.png")));
        assert_eq!(
            screenshot_requested(&[SCREENSHOT_ARG.into()]),
            None,
            "no file, no picture"
        );
        assert_eq!(screenshot_requested(&[]), None);
    }

    #[test]
    fn the_dsp_project_has_24_playing_instrument_tracks() {
        let p = dsp_project();
        assert_eq!(p.tracks.len(), DSP_TRACKS);
        assert!(p
            .tracks
            .iter()
            .all(|t| t.kind != TrackKind::Audio && !t.regions.is_empty()));
        assert!(!crate::engine_sync::offline_song(&p).notes.is_empty());
    }
}
