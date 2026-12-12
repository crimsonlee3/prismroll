//! Device-independent engine core. `EngineCore::process` is the audio-thread entry point:
//! no allocation, no locks, no syscalls. Unit-testable without an audio device.
use crate::analyzer::{bank as analyzer_bank, Analyzer, AnalyzerTap};
use crate::clock::{song_position, tick_index, ClockMessage};
use crate::disk::{Block, ClipShared};
use crate::fx::{Chain, Pdc, MAX_FX_PARAMS};
use crate::gain_smoothing::GainRamp;
use crate::monitor::{InputFeed, MonitorTrack, MAX_MONITORS};
use crate::mtc::{MtcGenerator, MtcMessage};
use crate::plugin::PLUGIN_BLOCK;
#[cfg(test)]
use crate::routing::AutoPoint;
#[cfg(test)]
use crate::routing::SendSpec;
use crate::routing::{
    send_gain, AutoLane, AutoTarget, ChannelFormat, Route, MAX_BUSES, MAX_SENDS,
};
use crate::soundfont::SfPlayer;
use crate::synth::{kit_voice, leslie_hz, osc, Kit, Svf, SynthPatch, VoiceKind, DRAWBAR_RATIOS};
use crate::tempo_map::{SmpteRate, TempoMap};
use crate::triple::{triple_buffer, Reader, Writer};
use rtrb::{Consumer, Producer};
use std::cell::Cell;
use std::cell::UnsafeCell;
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering,
};
use std::sync::Arc;
use std::thread::{self, JoinHandle, Thread};

/// Tracks the engine mixes (Logic: 1000 tracks per project).
pub const MAX_TRACKS: usize = 1024;
/// How many 64-bit words a live-track mask ([`Command::SetLiveTracks`]) has.
pub const LIVE_TRACK_WORDS: usize = MAX_TRACKS.div_ceil(64);
/// One analyzer per strip, plus the master bus's analyzer at index [`MAX_TRACKS`].
const ANALYZER_SLOTS: usize = MAX_TRACKS + 1;
/// The `track` number that addresses the master bus (the Stereo Out strip) in
/// [`Command::SetFx`] and [`Command::SetConvolver`].
pub const MASTER_TRACK: u16 = u16::MAX;

/// The analyzer slot of a track number, or of [`MASTER_TRACK`] (the last slot).
fn analyzer_slot(track: u16) -> Option<usize> {
    if track == MASTER_TRACK {
        Some(MAX_TRACKS)
    } else if (track as usize) < MAX_TRACKS {
        Some(track as usize)
    } else {
        None
    }
}
const MAX_VOICES: usize = 48;
/// Samples between two readings of the automation (0.7 ms at 48 kHz).
const AUTO_BLOCK: u32 = 32;

/// Frames in one processing batch: the strip source buffers and the complex strips' chains
/// work a batch at a time (see `process`). It is `PLUGIN_BLOCK`, so a batch never splits a
/// background hosted plug-in's own block, and the Automation block (32) always divides it.
const BATCH_FRAMES: usize = 1024;

/// The most threads the strips run on, the audio thread included.
pub const MAX_PROCESSING_THREADS: usize = 8;

/// How long a strip's chain must have had silent input and silent output before it sleeps:
/// past any reverb or delay tail (measured on the output itself) and longer than a delay
/// compensation line, so nothing that is still sounding is cut.
const QUIET_FRAMES: u32 = 16_384;
/// Below this a sample counts as silence (-140 dBFS).
const SILENCE: f64 = 1e-7;

/// The smallest batch worth spreading over threads (below it the wake-ups cost more than the
/// work). Automation no longer splits a batch (its updates are marks inside it), so a 64- or
/// 128-frame device buffer runs its strips on every core, as Logic does.
const PARALLEL_MIN_FRAMES: usize = 64;

/// One automated effect-parameter change inside a batch: strip `t` gets `v` (0..1) on
/// `slot`/`param` from frame `frame` on. The chains split their block at these frames.
#[derive(Clone, Copy, Debug)]
struct AutoFx {
    t: u16,
    frame: u32,
    slot: u8,
    param: u8,
    v: f32,
}

/// One complex strip's block for a worker: its chain, its `before` compensation, and where its
/// rows of `src_l`/`src_r` are. Raw pointers into the engine, which holds still until the
/// worker is done.
struct ChainJob {
    chain: *mut Option<Box<Chain>>,
    pdc: *mut Option<Box<Pdc>>,
    src_l: *mut f64,
    src_r: *mut f64,
    base: usize,
    frames: usize,
    /// This strip's automated parameter changes in the batch, in frame order.
    events: *const AutoFx,
    n_events: usize,
}

// SAFETY: the pointers point into one `EngineCore`, each at a distinct strip; the engine waits
// for every worker (`PoolState::done`) before it touches those strips again.
unsafe impl Send for ChainJob {}

/// The strip workers' shared state: a batch of jobs, a generation that publishes them, and a
/// count of helpers that have finished. Lock-free: the audio thread never parks on a lock.
struct PoolState {
    /// Even: a batch is published (its jobs may be read); odd: the engine is writing the next.
    generation: AtomicU64,
    /// Jobs finished in the published batch. The engine waits for all of them, not for every
    /// helper: a helper that has not woken up yet is no reason to wait.
    done: AtomicUsize,
    /// Helpers inside a batch (between claiming and counting out). The engine writes the next
    /// batch only when this is 0.
    active: AtomicUsize,
    quit: AtomicBool,
    jobs: UnsafeCell<Vec<ChainJob>>,
    /// The next job nobody has claimed: the participants take work until it runs out, so a
    /// heavy strip never leaves its thread waiting while another is idle.
    next: AtomicUsize,
    /// The helpers spawned (the audio thread is the extra participant).
    workers: AtomicUsize,
}

// SAFETY: only the engine thread writes `jobs`, and it does so only while no worker is running
// (it waits for `done` after every batch). Workers read them only after seeing `generation`
// bumped with release ordering, and the engine bumps it with release after the writes.
unsafe impl Sync for PoolState {}

/// The helper threads that run complex strips' chains beside the audio thread.
struct StripPool {
    state: Arc<PoolState>,
    handles: Vec<JoinHandle<()>>,
    threads: Vec<Thread>,
}

impl StripPool {
    /// Spawns `threads - 1` helpers (the audio thread is the first participant). Best effort: a
    /// spawn that fails just leaves that share to the threads that did start.
    fn new(threads: usize) -> Self {
        let state = Arc::new(PoolState {
            generation: AtomicU64::new(0),
            done: AtomicUsize::new(0),
            active: AtomicUsize::new(0),
            quit: AtomicBool::new(false),
            jobs: UnsafeCell::new(Vec::with_capacity(MAX_TRACKS)),
            next: AtomicUsize::new(0),
            workers: AtomicUsize::new(threads.saturating_sub(1)),
        });
        let mut handles = Vec::with_capacity(threads.saturating_sub(1));
        for index in 0..threads.saturating_sub(1) {
            let state = state.clone();
            if let Ok(handle) = thread::Builder::new()
                .name(format!("prowave-strips-{index}"))
                .spawn(move || worker_loop(state, index + 1))
            {
                handles.push(handle);
            }
        }
        let threads = handles.iter().map(|h| h.thread().clone()).collect();
        // Only the helpers that really started take a share; an empty participant just waits
        // for the generation and counts in.
        state.workers.store(handles.len(), Ordering::Relaxed);
        Self {
            state,
            handles,
            threads,
        }
    }

    /// Tells the helpers to stop and waits for them. Called off the audio thread only.
    fn stop(self) {
        let Self {
            state,
            handles,
            threads,
        } = self;
        state.quit.store(true, Ordering::Relaxed);
        for thread in &threads {
            thread.unpark();
        }
        for handle in handles {
            let _ = handle.join();
        }
    }
}

/// A helper thread: park until the engine publishes a batch, run its share, count in, park.
fn worker_loop(state: Arc<PoolState>, _participant: usize) {
    // A helper the audio thread waits on must be scheduled like it: real-time, on the
    // performance cores (macOS; see `rt_thread`).
    let realtime = crate::rt_thread::make_current_thread_realtime(5_000_000);
    if cfg!(target_os = "macos") && !realtime {
        tracing::warn!("strip helper: the real-time policy was refused; it runs at normal priority");
    }
    let mut l = vec![0.0f32; BATCH_FRAMES];
    let mut r = vec![0.0f32; BATCH_FRAMES];
    let mut seen = 0u64;
    loop {
        let generation = state.generation.load(Ordering::SeqCst);
        if generation == seen || generation % 2 == 1 {
            if state.quit.load(Ordering::Relaxed) {
                return;
            }
            if generation % 2 == 1 {
                std::hint::spin_loop();
            } else {
                thread::park();
            }
            continue;
        }
        // Count in, then make sure the batch is still the published one: the engine writes the
        // next batch only once no helper is in, and marks the writing with an odd generation.
        state.active.fetch_add(1, Ordering::SeqCst);
        if state.generation.load(Ordering::SeqCst) != generation {
            state.active.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        seen = generation;
        // SAFETY: the jobs of `generation` stay as they are while `active` counts us in.
        let jobs = unsafe { &*state.jobs.get() };
        loop {
            let k = state.next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(k) else {
                break;
            };
            // A panicking plug-in must not strand the audio thread: its job still counts as
            // done (the strip plays what it had).
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // SAFETY: each job points at its own strip of a live engine, held still.
                unsafe { run_chain_job(job, &mut l, &mut r) };
            }));
            state.done.fetch_add(1, Ordering::Release);
        }
        state.active.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One strip's block: its chain, its `before` compensation, back into its row.
///
/// # Safety
/// Every pointer in `job` was taken from a live `EngineCore` and names this one strip; the
/// engine does not touch that strip's chain, delay line or rows until this returns.
unsafe fn run_chain_job(job: &ChainJob, l: &mut [f32], r: &mut [f32]) {
    let frames = job.frames;
    for i in 0..frames {
        l[i] = *job.src_l.add(job.base + i) as f32;
        r[i] = *job.src_r.add(job.base + i) as f32;
    }
    if let Some(chain) = (*job.chain).as_mut() {
        let events = if job.n_events == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(job.events, job.n_events)
        };
        process_segmented(chain, events, &mut l[..frames], &mut r[..frames]);
    }
    if let Some(pdc) = (*job.pdc).as_mut() {
        for i in 0..frames {
            let (a, b) = pdc.delay_before(l[i], r[i]);
            l[i] = a;
            r[i] = b;
        }
    }
    for i in 0..frames {
        *job.src_l.add(job.base + i) = l[i] as f64;
        *job.src_r.add(job.base + i) = r[i] as f64;
    }
}

/// A note scheduled on the timeline (beats are 0-based quarter notes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteEvent {
    pub start_beat: f64,
    pub end_beat: f64,
    pub pitch: u8,
    pub vel: u8,
    pub track: u16,
}

/// A MIDI note the engine sends out for a track that plays an external instrument (Logic:
/// External MIDI track). The app turns it into a MIDI message on the track's port and channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiOutEvent {
    pub track: u16,
    /// Note On (`true`) or Note Off. Not used by a controller.
    pub on: bool,
    /// The note, or for a controller its number.
    pub pitch: u8,
    /// The velocity, or for a controller its value.
    pub vel: u8,
    /// A controller change (such as the sustain pedal) instead of a note.
    pub controller: bool,
    /// For a controller: its value in full (0-16383 for pitch bend, see `Control`); 0 for notes.
    pub value: u16,
}

/// A controller change on a track's timeline (beats are 0-based quarter notes). Only tracks
/// that play an external instrument send them (as [`MidiOutEvent`]s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlEvent {
    pub beat: f64,
    pub track: u16,
    pub number: u8,
    /// 0-127 for a controller, 0-16383 for pitch bend.
    pub value: u16,
}

/// A note sent to an external instrument that has not been released yet.
#[derive(Clone, Copy)]
struct ExtNote {
    track: u16,
    pitch: u8,
    end_beat: f64,
    /// Played from the keyboard: it ends on Note Off, not at `end_beat`.
    live: bool,
}

/// External notes that can sound at once.
const MAX_EXT_NOTES: usize = 512;

#[derive(Clone, Copy, Debug)]
pub struct TrackMix {
    pub gain_db: f32,
    pub mute: bool,
    pub solo: bool,
    /// -1.0 (left) .. 1.0 (right), equal-power, unity at centre.
    pub pan: f32,
}

impl Default for TrackMix {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            mute: false,
            solo: false,
            pan: 0.0,
        }
    }
}

impl TrackMix {
    fn sanitized(self) -> Self {
        Self {
            gain_db: if self.gain_db.is_finite() {
                self.gain_db.clamp(-96.0, 6.0)
            } else {
                0.0
            },
            pan: if self.pan.is_finite() {
                self.pan.clamp(-1.0, 1.0)
            } else {
                0.0
            },
            ..self
        }
    }
}

/// A MIDI/instrument region's gain stage: the track's output is multiplied by `gain` for the
/// stretch `start_beat..end_beat` of the timeline (Logic Pro: a region's gain on playback).
/// This is a real gain on the track's sound, not a scaling of the notes' velocities: the
/// same notes render at half the level with `gain` 0.5 and their velocities unchanged. Audio
/// regions keep their gain in [`ClipEdit::gain_db`] instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionGain {
    /// The engine track whose output is gained.
    pub track: u16,
    /// The stretch's start, in quarter notes from the project start (inclusive).
    pub start_beat: f64,
    /// The stretch's end (exclusive).
    pub end_beat: f64,
    /// Linear gain: 0.5 is exactly −6.02 dB.
    pub gain: f32,
}

impl RegionGain {
    /// The gain with non-finite values tamed to unity.
    fn sanitized(self) -> Self {
        Self {
            gain: if self.gain.is_finite() && self.gain >= 0.0 {
                self.gain.min(16.0)
            } else {
                1.0
            },
            ..self
        }
    }
}

/// Immutable-by-the-audio-thread snapshot of the arrangement.
#[derive(Default)]
pub struct Song {
    /// Must be sorted by `start_beat`; use [`Song::new`].
    pub notes: Vec<NoteEvent>,
    pub tracks: Vec<TrackMix>,
    /// Streamed audio regions (create with `Engine::stream_clip`).
    pub clips: Vec<AudioClip>,
    /// Controller changes for external instruments, sorted by beat (see [`Song::with_controls`]).
    pub controls: Vec<ControlEvent>,
    /// MIDI/instrument regions' gain stages, sorted by `(track, start_beat)` and not
    /// overlapping on a track (see [`Song::with_region_gains`]).
    pub region_gains: Vec<RegionGain>,
}

impl Song {
    pub fn new(mut notes: Vec<NoteEvent>, tracks: Vec<TrackMix>) -> Self {
        notes.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        Self {
            notes,
            tracks,
            clips: Vec::new(),
            controls: Vec::new(),
            region_gains: Vec::new(),
        }
    }

    /// The song with these controller changes (sorted here).
    pub fn with_controls(mut self, mut controls: Vec<ControlEvent>) -> Self {
        controls.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        self.controls = controls;
        self
    }

    pub fn with_clips(mut self, clips: Vec<AudioClip>) -> Self {
        self.clips = clips;
        self
    }

    /// The song with these region gain stages: sorted by track and start, non-overlapping on
    /// each track (build them with the app's `region_gains`, which merges overlaps by
    /// multiplying them).
    pub fn with_region_gains(mut self, mut gains: Vec<RegionGain>) -> Self {
        for g in &mut gains {
            *g = g.sanitized();
        }
        gains.sort_by(|a, b| {
            a.track
                .cmp(&b.track)
                .then(a.start_beat.total_cmp(&b.start_beat))
        });
        self.region_gains = gains;
        self
    }
}

/// Audio-thread side of a streamed audio region (Logic Pro: audio region on an audio track).
/// Reads [`Block`]s produced by the disk thread; never allocates or blocks.
pub struct AudioClip {
    pub track: u16,
    pub start_beat: f64,
    end_beat: f64,
    /// Length in device-rate frames.
    pub len_frames: u64,
    edit: ClipEdit,
    gain_linear: f32,
    rx: Consumer<Block>,
    shared: Arc<ClipShared>,
    gen: u16,
    cur: Option<Block>,
    /// Next clip-relative frame to play (negative = before the region starts).
    pos: i64,
    underruns: u32,
    /// The clip frame where the current stretch of waiting for the disk began, if it is
    /// waiting: a gap of silence the listener hears as a click.
    gap_start: Option<u64>,
    /// The clip has played at least one frame since it was last repositioned. A gap before
    /// that is the read-ahead filling after a seek or the start of playback; a gap after it
    /// means the disk thread fell behind while the clip was playing.
    played_since_reposition: bool,
    gaps_mid_stream: u32,
    gaps_seek: u32,
    worst_gap_frames: u32,
    repositions: u32,
}

/// Non-destructive region edits (Logic Pro: Region Inspector Gain, Fade In/Out, Reverse).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipEdit {
    /// Region gain in dB, clamped to -96..=+24.
    pub gain_db: f32,
    /// Fade durations in quarter-note beats, following the project tempo map.
    pub fade_in_beats: f64,
    pub fade_out_beats: f64,
    pub fade_curve: FadeCurve,
    pub reverse: bool,
}

impl Default for ClipEdit {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            fade_in_beats: 0.0,
            fade_out_beats: 0.0,
            fade_curve: FadeCurve::EqualPower,
            reverse: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FadeCurve {
    Linear,
    #[default]
    EqualPower,
    SCurve,
}

impl ClipEdit {
    fn clean(self) -> Self {
        Self {
            gain_db: if self.gain_db.is_finite() {
                self.gain_db.clamp(-96.0, 24.0)
            } else {
                0.0
            },
            fade_in_beats: if self.fade_in_beats.is_finite() {
                self.fade_in_beats.max(0.0)
            } else {
                0.0
            },
            fade_out_beats: if self.fade_out_beats.is_finite() {
                self.fade_out_beats.max(0.0)
            } else {
                0.0
            },
            ..self
        }
    }
}

impl AudioClip {
    pub(crate) fn new(
        track: u16,
        start_beat: f64,
        len_frames: u64,
        edit: ClipEdit,
        rx: Consumer<Block>,
        shared: Arc<ClipShared>,
    ) -> Self {
        let edit = edit.clean();
        let gain_linear = 10.0f32.powf(edit.gain_db / 20.0);
        Self {
            track,
            start_beat,
            end_beat: start_beat,
            len_frames,
            edit,
            gain_linear,
            rx,
            shared,
            gen: 0,
            cur: None,
            pos: 0,
            underruns: 0,
            gap_start: None,
            played_since_reposition: false,
            gaps_mid_stream: 0,
            gaps_seek: 0,
            worst_gap_frames: 0,
            repositions: 0,
        }
    }

    /// Continue playback `offset` frames into the clip (negative: before it starts).
    fn reposition(&mut self, offset: i64) {
        self.pos = offset;
        self.gen = self.gen.wrapping_add(1);
        self.cur = None;
        self.played_since_reposition = false;
        self.repositions = self.repositions.wrapping_add(1);
        let want = self.pos.clamp(0, self.len_frames as i64) as u64;
        self.shared.request(self.gen, want);
    }

    /// A sample is being played again after a stretch with nothing to play: note how long
    /// the silence lasted and what caused it.
    fn close_gap(&mut self, at: u64) {
        if let Some(start) = self.gap_start.take() {
            let gap = at.saturating_sub(start).min(u32::MAX as u64) as u32;
            self.worst_gap_frames = self.worst_gap_frames.max(gap);
            if self.played_since_reposition {
                self.gaps_mid_stream = self.gaps_mid_stream.saturating_add(1);
            } else {
                self.gaps_seek = self.gaps_seek.saturating_add(1);
            }
        }
    }

    /// The gaps since the last call, for the counters the app and the bench read:
    /// (mid-stream, after-a-reposition, longest in frames, repositions).
    fn take_gap_report(&mut self) -> (u32, u32, u32, u32) {
        (
            std::mem::take(&mut self.gaps_mid_stream),
            std::mem::take(&mut self.gaps_seek),
            std::mem::take(&mut self.worst_gap_frames),
            std::mem::take(&mut self.repositions),
        )
    }

    /// Once per callback: drop stale blocks so the disk thread gets ring space back.
    fn service(&mut self) {
        while self.cur.as_ref().is_none_or(|b| b.gen != self.gen) {
            match self.rx.pop() {
                Ok(b) if b.gen == self.gen => self.cur = Some(b),
                Ok(_) => self.cur = None,
                Err(_) => break,
            }
        }
    }

    fn tick(&mut self) -> Option<(f32, f32)> {
        let p = self.pos;
        self.pos += 1;
        if p < 0 || p as u64 >= self.len_frames {
            return None;
        }
        let p = p as u64;
        loop {
            if let Some(b) = &self.cur {
                if b.gen == self.gen {
                    if p < b.start {
                        return None; // gap: data for later frames already queued
                    }
                    if p < b.start + b.frames as u64 {
                        let i = (p - b.start) as usize * 2;
                        let pair = (b.data[i], b.data[i + 1]);
                        self.close_gap(p);
                        self.played_since_reposition = true;
                        return Some(pair);
                    }
                }
                self.cur = None;
            }
            match self.rx.pop() {
                Ok(b) if b.gen == self.gen => self.cur = Some(b),
                Ok(_) => {}
                Err(_) => {
                    self.underruns += 1;
                    // Remember where the silence started, so the app can say how long it was
                    // and whether it interrupted a clip that was already playing.
                    self.gap_start.get_or_insert(p);
                    return None;
                }
            }
        }
    }

    fn envelope(&self, beat: f64, end_beat: f64) -> f32 {
        let curve = |x: f64| -> f32 {
            let x = x.clamp(0.0, 1.0);
            // Outside the fade, return its exact endpoint without evaluating sin.
            if x == 0.0 || x == 1.0 {
                return x as f32;
            }
            match self.edit.fade_curve {
                FadeCurve::Linear => x as f32,
                FadeCurve::EqualPower => (x * std::f64::consts::FRAC_PI_2).sin() as f32,
                FadeCurve::SCurve => (x * x * (3.0 - 2.0 * x)) as f32,
            }
        };
        let mut gain = self.gain_linear;
        if self.edit.fade_in_beats > 0.0 {
            gain *= curve((beat - self.start_beat) / self.edit.fade_in_beats);
        }
        if self.edit.fade_out_beats > 0.0 {
            gain *= curve((end_beat - beat) / self.edit.fade_out_beats);
        }
        gain
    }
}

/// UI -> engine messages. Heap payloads are boxed so the queue slot stays small; the old
/// payload travels back through the garbage queue so it is freed off the audio thread.
pub enum Command {
    Play,
    /// Clicks `clicks` times, `beats_per_click` quarter notes apart, then plays from where
    /// the playhead is (Logic: Count-in). Pause or Stop cancels it.
    CountIn {
        clicks: u8,
        beats_per_click: f64,
    },
    /// Every finished frame (the master mix, after the master fader) goes into this sink, for
    /// a bounce; a full ring drops the frame and counts it. `None` stops capturing.
    SetCapture(Option<CaptureSink>),
    /// The live input, for monitoring. Replaces the one before.
    SetInput(Option<Box<InputFeed>>),
    /// The tracks that hear their input now (the first `count` of `tracks`).
    SetMonitors {
        tracks: [MonitorTrack; MAX_MONITORS],
        count: u8,
    },
    Pause,
    /// Stop and return to the position the transport started from.
    Stop,
    SetPosition {
        beat: f64,
    },
    /// Tempo and time-signature changes (Logic: Tempo / Signature tracks). Build the map on
    /// the UI thread; the old one is sent back through the garbage queue.
    SetTempoMap(Box<TempoMap>),
    SetMetronome {
        on: bool,
    },
    /// Metronome settings (Logic: Project Settings > Metronome): the click's level in dB
    /// (clamped to -60..0) and whether the first beat of each bar has the higher accent click.
    /// Non-finite levels are ignored.
    SetClick {
        gain_db: f32,
        accent: bool,
    },
    /// Reference pitch of software instruments: the frequency of A4 in Hz (Logic: Project
    /// Settings > Tuning), clamped to 427..453 like Logic's. Non-finite values are ignored.
    SetTuning {
        a4_hz: f32,
    },
    /// Master fader (Logic: Stereo Out level), clamped to 0..2 linear. Changes ramp over
    /// 5 ms during playback/audition; silent stopped setup is immediate. Non-finite values
    /// are ignored so malformed commands cannot poison the output.
    SetMasterGain {
        linear: f32,
    },
    /// The Stereo Out strip's Mono / Stereo format (Q28): Mono folds the whole mix to the
    /// centre, `(L+R)*0.5` into both channels, at the output stage so the meters and the
    /// bounce carry what leaves the app. Takes effect at the next block boundary.
    SetMasterFormat {
        format: ChannelFormat,
    },
    /// Logic's cycle locators, in quarter-note beats. The end is exclusive; wrapping
    /// preserves fractional-sample elapsed time. Invalid or non-finite bounds disable cycle.
    SetCycle {
        on: bool,
        start_beat: f64,
        end_beat: f64,
    },
    /// Track fader/pan (Logic: channel strip). Gain and pan ramp over 5 ms while sounding;
    /// mute and solo retain immediate switching. New song snapshots initialize immediately.
    SetTrackMix {
        track: u16,
        mix: TrackMix,
    },
    SetSong(Box<Song>),
    /// Replaces only the song's notes (sorted by start; build with [`Command::set_notes`]).
    /// Streamed audio clips keep playing and sounding voices are not cut, so MIDI edits while
    /// playing cause no audio dropout. Use `SetSong` when clips or the track count change.
    SetNotes(Vec<NoteEvent>),
    /// Replaces the song's controller changes for external instruments (sorted by beat; build
    /// with [`Command::set_controls`]).
    SetControls(Vec<ControlEvent>),
    /// Replaces the MIDI/instrument region gain stages (sorted by track and start; build with
    /// [`Command::set_region_gains`]). A gain change while the transport plays ramps over the
    /// same 5 ms as a fader, so dragging the region's gain does not click.
    SetRegionGains(Vec<RegionGain>),
    /// Logic Pro "Test Oscillator": a sine on the output, independent of the transport.
    /// `hz <= 0` turns it off.
    SetTestTone {
        hz: f32,
        gain: f32,
    },
    /// Live note (clicking the Piano Roll keys, auditioning while editing). Works while the
    /// transport is stopped and is released by `NoteOff` (or automatically after 4 s).
    NoteOn {
        pitch: u8,
        vel: u8,
        track: u16,
    },
    /// Releases this live pitch on every track (legacy/global audition release).
    NoteOff {
        pitch: u8,
    },
    /// Releases a live pitch only on its instrument track, like Logic's per-track MIDI
    /// routing. Other tracks and timeline notes are unaffected; unknown tracks are ignored.
    /// A controller played live on `track` (computer keyboard, a bend or modulation control): a
    /// controller `number` 0-127 with a 7-bit `value`, or [`crate::PITCH_BEND_CONTROL`] with a
    /// 14-bit one. It reaches an external instrument as MIDI and a SoundFont instrument as the
    /// same message; the other instruments ignore it.
    LiveControl {
        track: u16,
        number: u8,
        value: u16,
    },
    NoteOffTrack {
        pitch: u8,
        track: u16,
    },
    /// Makes `track` play an external instrument: its notes go out as [`MidiOutEvent`]s
    /// instead of sounding in the engine.
    SetTrackExternal {
        track: u16,
        external: bool,
    },
    /// Turns the instrument of `track` off or on (Q18): off, its notes make no sound — the
    /// timeline's and the keyboard's alike — while the strip's effects keep running. A note
    /// already sounding is let go. The instrument itself is not destroyed here: the app gives
    /// up its player (see [`Command::SetTrackSoundFont`]) so a disabled instrument's memory
    /// goes back, and sends it again when the instrument comes back.
    SetTrackInstrument {
        track: u16,
        on: bool,
    },
    /// Sets the synth patch used by instrument notes on `track` (Library patch).
    SetTrackPatch {
        track: u16,
        patch: SynthPatch,
    },
    /// Makes `track` play its notes with a SoundFont instrument (`None`: back to its synth
    /// patch). The player is made off the audio thread; the one it replaces, and the notes
    /// sounding on it, go away with it.
    SetTrackSoundFont {
        track: u16,
        player: Option<Box<SfPlayer>>,
    },
    /// New settings for pad `pad` of the Drum Machine on `track` while it plays (no allocation).
    /// Ignored when the track's instrument is not a Drum Machine.
    SetDrumPad {
        track: u16,
        pad: u8,
        settings: crate::drum_machine::PadSettings,
    },
    /// Moves the dials of the Sampler on `track` while it plays (no allocation). Ignored when the
    /// track's instrument is not a Sampler.
    SetSamplerParams {
        track: u16,
        params: [f32; crate::sampler::PARAMS],
    },
    /// Moves the dials of the Electric Piano on `track` while it plays (no allocation). Ignored
    /// when the track's instrument is not an Electric Piano.
    SetPianoParams {
        track: u16,
        params: [f32; crate::epiano::PARAMS],
    },
    /// The effects of a channel strip (Logic: Audio FX slots), made off the audio thread. The
    /// strip's old effects come back through the garbage queue; their tails stop.
    SetInserts {
        track: u16,
        chain: Box<Chain>,
    },
    /// The effects of the master bus (Stereo Out): they process the whole mix before the master
    /// fader. The old chain goes back through the garbage queue.
    SetMasterInserts(Box<Chain>),
    /// Which tracks are **live**: the ones the user is playing through (record-armed,
    /// selected, input-monitored, or with a plug-in editor open). A live track's hosted
    /// plug-ins process at the device callback size (short latency, work spread over every
    /// callback); every other track keeps the larger [`PLUGIN_BLOCK`] (low per-block
    /// overhead). This is Logic's Process Buffer Range, per track. Bit `t` of word
    /// `t / 64` is track `t` (see [`LIVE_TRACK_WORDS`]); an empty mask makes every track a
    /// background track. The switch does not allocate: a hosted slot's buffers are sized for
    /// [`PLUGIN_BLOCK`] when the chain is built off the audio thread, so changing the block
    /// only re-points the slot.
    SetLiveTracks {
        mask: [u64; LIVE_TRACK_WORDS],
    },
    /// Space Designer: a new impulse response for the effect in `slot` of `track` (made with
    /// [`Convolver::for_params`]); the old one goes back through the garbage queue.
    SetConvolver {
        track: u16,
        slot: u8,
        conv: Box<crate::convolver::Convolver>,
    },
    /// New parameters and bypass for effect `slot` of a strip's chain (no allocation, so
    /// knobs can move while it plays). Ignored when the slot does not exist.
    SetFx {
        track: u16,
        slot: u8,
        params: [f32; MAX_FX_PARAMS],
        bypass: bool,
    },
    /// Delay compensation of a strip (see [`Pdc`]): every strip is delayed so that effects with
    /// a look-ahead do not put it out of time with the others. The old delay comes back
    /// through the garbage queue.
    SetPdc {
        track: u16,
        pdc: Box<Pdc>,
    },
    /// Where a strip's signal goes: its sends, and for an Aux strip the bus it listens to.
    SetRoute {
        track: u16,
        route: Route,
    },
    /// Replaces all automation lanes (build each with [`AutoLane::sanitized`]).
    SetAutomation(Vec<AutoLane>),
    /// Turns MIDI Time Code output on or off (Logic: Synchronization > MTC). While on, the
    /// engine sends the SMPTE time of the playhead as [`MtcMessage`]s: quarter frames while
    /// playing, a full frame when the position jumps. `offset_frames` is the SMPTE time of the
    /// project start, in frames.
    SetMtc {
        on: bool,
        rate: SmpteRate,
        offset_frames: i64,
    },
}

impl Command {
    pub(crate) fn retires_state(&self) -> bool {
        matches!(
            self,
            Self::SetSong(_)
                | Self::SetNotes(_)
                | Self::SetControls(_)
                | Self::SetRegionGains(_)
                | Self::SetTempoMap(_)
                | Self::SetInserts { .. }
                | Self::SetConvolver { .. }
                | Self::SetMasterInserts(_)
                | Self::SetPdc { .. }
                | Self::SetAutomation(_)
                | Self::SetInput(_)
        )
    }

    /// [`Command::SetControls`] with `controls` sorted as the engine requires.
    pub fn set_controls(mut controls: Vec<ControlEvent>) -> Self {
        controls.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        Command::SetControls(controls)
    }

    /// [`Command::SetNotes`] with `notes` sorted as the engine requires.
    pub fn set_notes(mut notes: Vec<NoteEvent>) -> Self {
        notes.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        Command::SetNotes(notes)
    }

    /// [`Command::SetRegionGains`] with `gains` sorted as the engine requires.
    pub fn set_region_gains(mut gains: Vec<RegionGain>) -> Self {
        for g in &mut gains {
            *g = g.sanitized();
        }
        gains.sort_by(|a, b| {
            a.track
                .cmp(&b.track)
                .then(a.start_beat.total_cmp(&b.start_beat))
        });
        Command::SetRegionGains(gains)
    }
}

/// Where a bounce's master frames go: the ring the UI side reads, and how many frames the ring
/// had no room for (shared with the reader, so a lossy bounce can be refused).
pub struct CaptureSink {
    pub frames: Producer<[f32; 2]>,
    pub dropped: Arc<AtomicU64>,
}

pub enum Garbage {
    Song(Box<Song>),
    Notes(Vec<NoteEvent>),
    Controls(Vec<ControlEvent>),
    RegionGains(Vec<RegionGain>),
    TempoMap(Box<TempoMap>),
    Chain(Box<Chain>),
    Convolver(Box<crate::convolver::Convolver>),
    Pdc(Box<Pdc>),
    Automation(Vec<AutoLane>),
    Input(Box<InputFeed>),
    SoundFont(Box<SfPlayer>),
    /// A finished bounce's capture sink, handed back to the UI thread to be dropped there.
    Capture(Box<CaptureSink>),
    /// Nothing was replaced (the first chain, delay or input of a strip), but the command
    /// still reserved a return slot: this gives it back. Without it every first-time state
    /// leaked one of the 32 slots, and a project of more than a few tracks used them all up
    /// while it loaded; from then on every chain, delay, song and automation update was
    /// refused and retried every frame (the idle CPU and the "queue full" log, 7 Dec 2026).
    Empty,
}

/// What the engine shows the UI after each audio block: the playhead, the transport and the
/// meters, all from the same block. Read with [`StateReader::read`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineState {
    pub position_beats: f64,
    pub playing: bool,
    /// Master output peak (left, right), linear, falling back slowly like a meter.
    pub peaks: (f32, f32),
    /// Post-fader stereo peak per track, linear, for the mixer meters.
    pub track_peaks: [(f32, f32); MAX_TRACKS],
    /// Post-fader stereo **RMS** per track (linear), over the last block: the level the
    /// Auto Gain button turns into a gain change so a track sits at 0 VU (−18 dBFS).
    pub track_rms: [(f32, f32); MAX_TRACKS],
    /// Stereo width per track over the last block, 0 (mono: L and R the same signal, wherever
    /// it is panned) to 1 (unrelated or opposite L and R): one minus the L/R correlation. The
    /// mixer's pan scope draws a track's stereo image with it.
    pub track_width: [f32; MAX_TRACKS],
    /// Gain reduction in dB (0 or more) of the compressors of each strip, for the mixer's
    /// Gain Reduction meter.
    pub gain_reduction: [f32; MAX_TRACKS],
    /// Level (linear) going into the Space Designer of each strip, for its Input meter.
    pub fx_input: [f32; MAX_TRACKS],
    /// The same two for the master bus's effects: gain reduction in dB and Space Designer input.
    pub master_reduction: f32,
    pub master_fx_input: f32,
    /// Where each track's Sampler playhead is (0..1 of the played part of its sample), or −1
    /// when that track's Sampler is not sounding.
    pub sampler_playhead: [f32; MAX_TRACKS],
    /// Frames in the most recent device callback.
    pub block_frames: u32,
    /// Device-reported delay from callback to DAC, in microseconds (0 if unknown).
    pub output_latency_us: u32,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            position_beats: 0.0,
            playing: false,
            peaks: (0.0, 0.0),
            track_peaks: [(0.0, 0.0); MAX_TRACKS],
            track_rms: [(0.0, 0.0); MAX_TRACKS],
            track_width: [0.0; MAX_TRACKS],
            gain_reduction: [0.0; MAX_TRACKS],
            fx_input: [0.0; MAX_TRACKS],
            master_reduction: 0.0,
            master_fx_input: 0.0,
            sampler_playhead: [-1.0; MAX_TRACKS],
            block_frames: 0,
            output_latency_us: 0,
        }
    }
}

impl EngineState {
    /// Gain reduction in dB of the compressors of `track` (0 when there is none).
    pub fn gain_reduction(&self, track: usize) -> f32 {
        self.gain_reduction.get(track).copied().unwrap_or(0.0)
    }

    /// Where `track`'s Sampler playhead is (0..1 of the played part of its sample), or `None`
    /// when its Sampler is not sounding.
    pub fn sampler_playhead(&self, track: usize) -> Option<f32> {
        self.sampler_playhead
            .get(track)
            .copied()
            .filter(|f| *f >= 0.0)
    }

    /// The level going into the Space Designer of `track` (linear; 0 when it has none).
    pub fn fx_input(&self, track: usize) -> f32 {
        self.fx_input.get(track).copied().unwrap_or(0.0)
    }

    /// Post-fader (left, right) peak of `track`, linear; silence for a track out of range.
    pub fn track_peaks(&self, track: usize) -> (f32, f32) {
        self.track_peaks.get(track).copied().unwrap_or((0.0, 0.0))
    }

    /// Post-fader (left, right) RMS of `track` over the last block, linear; silence for a track
    /// out of range.
    pub fn track_rms(&self, track: usize) -> (f32, f32) {
        self.track_rms.get(track).copied().unwrap_or((0.0, 0.0))
    }

    /// Stereo width of `track` (0 mono … 1 wide), see [`EngineState::track_width`].
    pub fn track_width(&self, track: usize) -> f32 {
        self.track_width.get(track).copied().unwrap_or(0.0)
    }
}

/// UI side of the engine's state: the newest complete [`EngineState`], through a lock-free
/// triple buffer (the audio thread never waits for the UI, and the UI never sees a value made
/// of two different blocks).
pub struct StateReader(Reader<EngineState>);

impl StateReader {
    /// The state after the newest audio block. Wait-free.
    pub fn read(&mut self) -> &EngineState {
        self.0.read()
    }
}

/// How many load buckets [`CallbackStats`] keeps: bucket `i` holds callbacks that used
/// `[i/16, (i+1)/16)` of the real-time budget, and the last one everything at or above 2.0.
pub const LOAD_BUCKETS: usize = 33;

/// What the audio callback cost, against the time its frames take to play (Logic Pro: the CPU
/// meter, where above 100 % is "System Overload"). Collected on the audio thread, lock- and
/// allocation-free, and read (and reset) by the interface or by `--bench`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CallbackStats {
    pub callbacks: u64,
    /// Time spent rendering, in nanoseconds, and the same for the frames themselves.
    pub busy_nanos: u64,
    pub budget_nanos: u64,
    /// The longest single callback, in nanoseconds.
    pub max_nanos: u64,
    /// Callbacks that used more than the whole real-time budget.
    pub over_budget: u32,
    /// Callbacks per load bucket (see [`LOAD_BUCKETS`]).
    pub load_hist: [u32; LOAD_BUCKETS],
    /// Where the time went, in nanoseconds: the source pass, the complex strips' block chains
    /// (on the pool), the Aux strips inside the mix, the master effects, and the rest of the
    /// mix plus the write. Only measured to tell the stages apart; not used by the mixer.
    pub source_nanos: u64,
    pub chain_nanos: u64,
    pub aux_nanos: u64,
    pub master_nanos: u64,
    pub mix_nanos: u64,
}

impl Default for CallbackStats {
    fn default() -> Self {
        Self {
            callbacks: 0,
            busy_nanos: 0,
            budget_nanos: 0,
            max_nanos: 0,
            over_budget: 0,
            load_hist: [0; LOAD_BUCKETS],
            source_nanos: 0,
            chain_nanos: 0,
            aux_nanos: 0,
            master_nanos: 0,
            mix_nanos: 0,
        }
    }
}

impl CallbackStats {
    /// The share of the real-time budget the callbacks used on average (1.0 = the whole
    /// budget). 0.0 when no callback ran.
    pub fn mean_load(&self) -> f32 {
        if self.budget_nanos == 0 {
            return 0.0;
        }
        (self.busy_nanos as f64 / self.budget_nanos as f64) as f32
    }

    /// The longest callback as a share of one callback's budget.
    pub fn max_load(&self) -> f32 {
        if self.callbacks == 0 || self.budget_nanos == 0 {
            return 0.0;
        }
        let budget = self.budget_nanos as f64 / self.callbacks as f64;
        if budget <= 0.0 {
            return 0.0;
        }
        (self.max_nanos as f64 / budget) as f32
    }

    /// The load `percent` (0.0 to 1.0) of the callbacks stayed under, from the histogram: for
    /// example `percentile(0.99)` is the load only 1 % of callbacks went above. Bucket
    /// resolution is 1/16 of the budget.
    pub fn percentile(&self, percent: f32) -> f32 {
        let total: u32 = self.load_hist.iter().sum();
        if total == 0 {
            return 0.0;
        }
        let want = (percent.clamp(0.0, 1.0) * total as f32).ceil() as u32;
        let mut seen = 0u32;
        for (bucket, count) in self.load_hist.iter().enumerate() {
            seen = seen.saturating_add(*count);
            if seen >= want.max(1) {
                // The top of this bucket: an upper bound on the load of its callbacks.
                return (bucket + 1) as f32 / 16.0;
            }
        }
        LOAD_BUCKETS as f32 / 16.0
    }

    /// The buckets from load `load` upward, added together: the share of callbacks at or above
    /// that load.
    pub fn share_at_or_above(&self, load: f32) -> f32 {
        let total: u32 = self.load_hist.iter().sum();
        if total == 0 {
            return 0.0;
        }
        let from = ((load.max(0.0) * 16.0) as usize).min(LOAD_BUCKETS);
        let above: u32 = self.load_hist[from..].iter().sum();
        above as f32 / total as f32
    }
}

/// Engine -> UI counters, all lock-free. The per-block state is in [`EngineState`].
pub struct Shared {
    pub xruns: AtomicU32,
    /// Callbacks in which a streamed clip had no data ready (disk too slow).
    pub underruns: AtomicU32,
    /// Callbacks in which any streamed clip had no data to play: `underruns` counts one per
    /// clip, this counts the callback once.
    pub starve_callbacks: AtomicU32,
    /// Gaps that interrupted a clip that was already playing: the disk thread fell behind
    /// mid-stream. This is the number that means "the disk cannot keep up".
    pub mid_stream_gaps: AtomicU32,
    /// Gaps right after a clip was repositioned (the first play, a seek, a cycle wrap): the
    /// read-ahead refilling, silent until its first block arrives. Audible as a click at that
    /// moment, but not evidence that the disk is too slow.
    pub seek_gaps: AtomicU32,
    /// The longest stretch of silence while waiting for the disk, in frames.
    pub worst_gap_frames: AtomicU32,
    /// How many times a streamed clip was repositioned.
    pub repositions: AtomicU32,
    /// Highest DSP load (f32 bits, 1.0 = the whole callback budget) since the UI last read it.
    dsp_load_max: AtomicU32,
    /// The callback-time totals, in nanoseconds.
    callbacks: AtomicU64,
    busy_nanos: AtomicU64,
    budget_nanos: AtomicU64,
    max_busy_nanos: AtomicU64,
    over_budget: AtomicU32,
    load_hist: [AtomicU32; LOAD_BUCKETS],
    /// The stage timers (see [`CallbackStats`]), in nanoseconds.
    source_nanos: AtomicU64,
    chain_nanos: AtomicU64,
    aux_nanos: AtomicU64,
    master_nanos: AtomicU64,
    mix_nanos: AtomicU64,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            xruns: AtomicU32::new(0),
            underruns: AtomicU32::new(0),
            starve_callbacks: AtomicU32::new(0),
            mid_stream_gaps: AtomicU32::new(0),
            seek_gaps: AtomicU32::new(0),
            worst_gap_frames: AtomicU32::new(0),
            repositions: AtomicU32::new(0),
            dsp_load_max: AtomicU32::new(0),
            callbacks: AtomicU64::new(0),
            busy_nanos: AtomicU64::new(0),
            budget_nanos: AtomicU64::new(0),
            max_busy_nanos: AtomicU64::new(0),
            over_budget: AtomicU32::new(0),
            load_hist: std::array::from_fn(|_| AtomicU32::new(0)),
            source_nanos: AtomicU64::new(0),
            chain_nanos: AtomicU64::new(0),
            aux_nanos: AtomicU64::new(0),
            master_nanos: AtomicU64::new(0),
            mix_nanos: AtomicU64::new(0),
        }
    }

    /// Audio thread: report one callback's DSP load (see [`dsp_load`]). Lock- and alloc-free.
    pub fn record_dsp_load(&self, load: f32) {
        // Non-negative f32s order like their bit patterns, so an integer max works.
        self.dsp_load_max
            .fetch_max(load.max(0.0).to_bits(), Ordering::Relaxed);
    }

    /// Audio thread: one callback spent `busy` rendering `frames` frames at `sample_rate`.
    /// Feeds the histogram, the over-budget count and the worst callback the bench reads;
    /// five relaxed atomic adds and a max: no lock, no allocation, no system call. The CPU
    /// meter is [`Shared::record_dsp_load`] (the caller has the load already).
    pub fn record_callback(&self, busy: std::time::Duration, frames: usize, sample_rate: u32) {
        let nanos = busy.as_nanos().min(u64::MAX as u128) as u64;
        let budget = if frames > 0 && sample_rate > 0 {
            (frames as u128 * 1_000_000_000 / sample_rate as u128) as u64
        } else {
            0
        };
        self.callbacks.fetch_add(1, Ordering::Relaxed);
        self.busy_nanos.fetch_add(nanos, Ordering::Relaxed);
        self.budget_nanos.fetch_add(budget, Ordering::Relaxed);
        self.max_busy_nanos.fetch_max(nanos, Ordering::Relaxed);
        let load = if budget > 0 {
            nanos as f64 / budget as f64
        } else {
            0.0
        };
        if load > 1.0 {
            self.over_budget.fetch_add(1, Ordering::Relaxed);
        }
        let bucket = ((load * 16.0) as usize).min(LOAD_BUCKETS - 1);
        self.load_hist[bucket].fetch_add(1, Ordering::Relaxed);
    }

    /// UI thread: the highest DSP load since the previous call (Logic's CPU meter), then reset.
    pub fn take_dsp_load(&self) -> f32 {
        f32::from_bits(self.dsp_load_max.swap(0, Ordering::Relaxed))
    }

    /// UI thread: the callback statistics since the previous call, then reset.
    pub fn take_callback_stats(&self) -> CallbackStats {
        let mut load_hist = [0u32; LOAD_BUCKETS];
        for (slot, atom) in load_hist.iter_mut().zip(self.load_hist.iter()) {
            *slot = atom.swap(0, Ordering::Relaxed);
        }
        CallbackStats {
            callbacks: self.callbacks.swap(0, Ordering::Relaxed),
            busy_nanos: self.busy_nanos.swap(0, Ordering::Relaxed),
            budget_nanos: self.budget_nanos.swap(0, Ordering::Relaxed),
            max_nanos: self.max_busy_nanos.swap(0, Ordering::Relaxed),
            over_budget: self.over_budget.swap(0, Ordering::Relaxed),
            load_hist,
            source_nanos: self.source_nanos.swap(0, Ordering::Relaxed),
            chain_nanos: self.chain_nanos.swap(0, Ordering::Relaxed),
            aux_nanos: self.aux_nanos.swap(0, Ordering::Relaxed),
            master_nanos: self.master_nanos.swap(0, Ordering::Relaxed),
            mix_nanos: self.mix_nanos.swap(0, Ordering::Relaxed),
        }
    }
}

/// Share of the real-time budget a callback used: time spent rendering `frames` divided by
/// the time those frames take to play. Above 1.0 the device underruns (Logic: "System
/// Overload").
pub fn dsp_load(busy: std::time::Duration, frames: usize, sample_rate: u32) -> f32 {
    if frames == 0 || sample_rate == 0 {
        return 0.0;
    }
    (busy.as_secs_f64() * sample_rate as f64 / frames as f64) as f32
}

impl Default for Shared {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    active: bool,
    releasing: bool,
    phase_a: f32,
    phase_b: f32,
    base_hz: f32,
    amp: f32,
    env: f32,
    /// 0 attack, 1 decay, 2 sustain, 3 release.
    stage: u8,
    rel_step: f32,
    end_beat: f64,
    track: u16,
    /// Live note: ignores the transport and the timeline, ends on `NoteOff`.
    live: bool,
    pitch: u8,
    /// Safety net so a lost `NoteOff` cannot hang a note forever.
    live_left: u32,
    patch: SynthPatch,
    filter: Svf,
    vibrato: f32,
    noise: u32,
    pitch_env: f32,
    /// Drawbar phases for the organ voice, and its percussion, key click and Leslie state.
    phases: [f32; 9],
    perc_env: f32,
    perc_phase: f32,
    perc_ratio: f32,
    perc_block: f32,
    click_env: f32,
    click_block: f32,
    rotor_phase: f32,
    leslie_amp: f32,
    /// Oscillator B / A frequency ratio (fixed per note).
    ratio_b: f32,
    /// `pitch_env` decay over one control block.
    pitch_decay_block: f32,
    /// Samples until the control-rate values below are recomputed.
    ctrl_left: u32,
    dt_a: f32,
    dt_b: f32,
    filter_f: f32,
    filter_damping: f32,
    /// Envelope increments per sample for the attack and decay stages (fixed per note).
    attack_step: f32,
    decay_step: f32,
}

/// Modulation (vibrato, pitch drop, filter envelope) is recomputed every `CTRL_BLOCK` samples
/// (0.33 ms at 48 kHz) instead of every sample: it removes the per-sample `powf`/`sin` calls,
/// the bulk of the synth's cost, without audible stepping.
const CTRL_BLOCK: u32 = 16;

/// The most SoundFont notes sounding at once across all tracks. A note that finds no free
/// slot is not played.
const MAX_SF_NOTES: usize = 128;

/// A note played by a track's SoundFont instrument (see [`SfPlayer`]).
#[derive(Clone, Copy, Debug, Default)]
struct SfNote {
    active: bool,
    track: u16,
    pitch: u8,
    /// Timeline notes end at this beat; live notes end on their `NoteOff`.
    end_beat: f64,
    live: bool,
    /// Safety net so a live note whose `NoteOff` never came still ends.
    live_left: u32,
    /// The note's `NoteOff` was sent (or it must end at the next frame).
    released: bool,
}

/// The app's halves of the queues a core publishes to.
pub(crate) struct Readers {
    pub state: Option<StateReader>,
    pub midi: Option<Consumer<MidiOutEvent>>,
    pub mtc: Option<Consumer<MtcMessage>>,
    pub clock: Option<Consumer<ClockMessage>>,
    /// One GUI analyzer per strip, then the master's at index [`MAX_TRACKS`]. A slot is `None`
    /// once the app has taken it.
    pub analyzers: Vec<Option<Analyzer>>,
}

pub struct EngineCore {
    sr: f32,
    rx: Consumer<Command>,
    trash: Producer<Garbage>,
    shared: Arc<Shared>,
    /// What the UI was last shown; the meters fall back from it.
    shown: EngineState,
    state: Writer<EngineState>,
    state_reader: Option<StateReader>,
    song: Box<Song>,
    next_note: usize,
    next_control: usize,
    /// External tracks whose sustain pedal was last sent down.
    ext_sustain: Vec<bool>,
    beat: f64,
    start_beat: f64,
    playing: bool,
    tempo_map: Box<TempoMap>,
    metronome: bool,
    cycle: Option<(f64, f64)>,
    master: GainRamp,
    /// The Stereo Out's Mono / Stereo format (Q28); the fold is in the output stage.
    master_format: ChannelFormat,
    voices: [Voice; MAX_VOICES],
    click_remaining: u32,
    click_phase: f32,
    click_freq: f32,
    click_gain: f32,
    click_accent: bool,
    /// Frequency of A4 in Hz.
    tuning_hz: f32,
    /// A count-in is running: the clicks left, the frames to the next one, the frames
    /// between clicks and how many clicks it has.
    counting: bool,
    count_left: u8,
    count_wait: u32,
    count_step: u32,
    input: Option<Box<InputFeed>>,
    /// Where the finished master frames go while a bounce is running.
    capture: Option<CaptureSink>,
    monitors: [MonitorTrack; MAX_MONITORS],
    monitor_count: usize,
    track_gain_l: Vec<f32>,
    track_gain_r: Vec<f32>,
    track_ramp_l: Vec<GainRamp>,
    track_ramp_r: Vec<GainRamp>,
    mix_ramp_remaining: u32,
    track_pk_l: Vec<f32>,
    /// Sum of squared samples per track over the current block, for the RMS meters.
    track_sq_l: Vec<f64>,
    track_sq_r: Vec<f64>,
    /// Sum of L·R per track over the block, for the stereo width (correlation).
    track_lr: Vec<f64>,
    track_pk_r: Vec<f32>,
    track_audible: Vec<bool>,
    /// Frames a strip's chain has had silent input and given silent output, running total.
    /// Past [`QUIET_FRAMES`] its chain is not run while its input stays silent (Logic does not
    /// spend a plug-in's time on silence either); the first non-zero sample wakes it.
    quiet_frames: Vec<u32>,
    /// This batch: the strip was asleep (its row stays silent, its chain and mix are skipped).
    asleep: Vec<bool>,
    track_patch: Vec<SynthPatch>,
    track_external: Vec<bool>,
    /// Tracks whose instrument is **off** (Q18): their notes are not played, while their
    /// effects keep running (the strip is the same one).
    instrument_off: Vec<bool>,
    /// SoundFont instruments per track (`None`: the track plays its synth patch).
    sf: Vec<Option<Box<SfPlayer>>>,
    /// The tracks that have a SoundFont instrument, rendered every frame.
    sf_tracks: Vec<u16>,
    /// The SoundFont notes sounding now (a fixed table: nothing is allocated per note).
    sf_notes: [SfNote; MAX_SF_NOTES],
    /// Effects per strip (an empty box for none), sends and bus inputs.
    chains: Vec<Option<Box<Chain>>>,
    /// The effects of the master bus.
    master_chain: Option<Box<Chain>>,
    /// The tracks the user is playing through ([`Command::SetLiveTracks`]): their hosted
    /// plug-ins run at `live_block` frames. Empty until the app says otherwise, so a core
    /// driven by tests behaves exactly as before.
    live: [u64; LIVE_TRACK_WORDS],
    /// The block a live track's hosted plug-ins run at: the device callback size, kept from
    /// the last apply (0 before the first). A background track always uses [`PLUGIN_BLOCK`].
    live_block: usize,
    /// The live mask changed since the last apply (the blocks of existing chains must follow).
    live_dirty: bool,
    /// Audio-side spectrum / level-history taps, one per strip and one for the master.
    analyzers: Vec<AnalyzerTap>,
    /// The GUI halves of those taps, handed to the app by [`EngineCore::take_readers`].
    analyzer_readers: Option<Vec<Option<Analyzer>>>,
    /// Whether each tap was enabled at the start of this callback (the audio thread reads the
    /// atomic flag once per block, not once per sample).
    analyzer_on: Vec<bool>,
    /// Which insert slot each enabled tap watches this callback (`None`: the whole chain).
    analyzer_target: Vec<Option<usize>>,
    /// Delay compensation per strip.
    pdc: Vec<Option<Box<Pdc>>>,
    routes: Vec<Route>,
    /// Strips with effects or sends (processed in order), and Aux strips (processed after
    /// them, once the buses are full).
    complex: Vec<u16>,
    aux: Vec<u16>,
    /// 0 plain strip, 1 complex, 2 aux.
    strip_kind: Vec<u8>,
    /// The signal of each strip for the current sample, before effects and fader.
    /// The strips' signals and the buses are summed in 64 bits, so many strips (and the
    /// buses they feed) add up without losing the quiet ones to rounding.
    in_l: Vec<f64>,
    in_r: Vec<f64>,
    touched: Vec<bool>,
    /// The strips a unit test put into `in_l` for the one-frame compatibility path.
    #[cfg(test)]
    dirty: Vec<u16>,
    bus_l: [f64; MAX_BUSES],
    bus_r: [f64; MAX_BUSES],
    /// The highest bus number any strip's route names: the buses past it stay silent and are
    /// not cleared at every sample.
    bus_top: usize,

    /// Step 2 of `docs/engine/BLOCK-STRIPS.md`: one batch of each strip's source, before its
    /// effects. Sources still sum in `in_l`/`in_r` per frame (64-bit, as always), then land
    /// here at `src[t * BATCH_FRAMES + frame]`, so a complex strip's chain can run a whole
    /// block in one call. `rows_ready` says which rows have been cleared for this batch (the
    /// chains read every frame, so every row they see must start at zero).
    src_l: Vec<f64>,
    src_r: Vec<f64>,
    rows_ready: Vec<bool>,
    rows_used: Vec<u16>,
    /// The strips touched in each frame of the batch, in first-touch order, and where each
    /// frame's run begins: the plain strips mix in that order, as they always have.
    frame_dirty: Vec<u16>,
    frame_dirty_at: Vec<u32>,
    /// The test tone and the metronome click of each frame, made in the source pass (before
    /// the transport moves on) so the mix can run after it.
    tone: Vec<f64>,
    click: Vec<f64>,
    /// The mix of the batch after every strip and before the master chain: the master effects
    /// run a block at a time over this, then the fader and the capture run per frame.
    mix_l: Vec<f64>,
    mix_r: Vec<f64>,
    /// 32-bit scratch for one strip's block (the effects work in 32 bits).
    chain_l: Vec<f32>,
    chain_r: Vec<f32>,
    /// How many threads the complex strips' chains run on, the audio thread included, and the
    /// helper pool for the rest of them (none until the app asks for more than one).
    processing_threads: usize,
    pool: Option<StripPool>,
    /// Time spent in this batch's Aux strips, for the stage timers only.
    aux_batch_nanos: Cell<u64>,
    automation: Vec<AutoLane>,
    /// The value the automation gives each strip right now (None: its fader or knob rules).
    auto_vol: Vec<Option<f32>>,
    auto_pan: Vec<Option<f32>>,
    /// The send levels automation gives each strip right now, per send slot (None: the
    /// strip's own knob rules).
    auto_send: Vec<[Option<f32>; MAX_SENDS]>,
    auto_on: Vec<bool>,
    auto_tracks: Vec<u16>,
    /// The tracks a MIDI/instrument region gain applies to, and the stretch of
    /// `song.region_gains` each track's segments occupy (`rgn_lo..rgn_hi`).
    rgn_tracks: Vec<u16>,
    rgn_lo: Vec<usize>,
    rgn_hi: Vec<usize>,
    /// The smoothed gain each of those tracks' output is multiplied by right now.
    rgn_ramp: Vec<GainRamp>,
    /// Some lane is played.
    auto_any: bool,
    auto_left: u32,
    /// This batch's automation points: the frame and the beat each update happens at.
    auto_marks: Vec<(u32, f64)>,
    auto_mark_next: usize,
    /// This batch's automated effect-parameter changes, sorted by strip then frame.
    auto_fx: Vec<AutoFx>,
    midi_out: Producer<MidiOutEvent>,
    midi_out_reader: Option<Consumer<MidiOutEvent>>,
    mtc: MtcGenerator,
    mtc_rate: SmpteRate,
    mtc_offset_frames: i64,
    /// Seconds from the project start to the playhead, kept sample by sample while MTC is on.
    mtc_secs: f64,
    mtc_out: Producer<MtcMessage>,
    mtc_out_reader: Option<Consumer<MtcMessage>>,
    /// MIDI Clock messages (Timing Clock, Start, Stop, Song Position) for the app to send.
    clock_out: Producer<ClockMessage>,
    clock_out_reader: Option<Consumer<ClockMessage>>,
    /// The last Timing Clock index sent (see `clock::tick_index`).
    clock_tick: i64,
    ext_notes: Vec<ExtNote>,
    test_hz: f32,
    test_gain: f32,
    test_phase: f32,
}

/// Keeps an oscillator phase in 0..1. `fract` costs a `floorf` call per sample on baseline
/// x86-64; the phase only passes 1.0 once per period, so test first.
#[inline]
fn wrap_phase(p: f32) -> f32 {
    if p < 1.0 {
        p
    } else {
        p.fract()
    }
}

/// `x`, or 0 when it is NaN or infinite.
#[inline]
fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// A meter's new peak: this callback's peak, or the old one decayed. Never NaN or infinite, so
/// a bad value cannot stick (`inf * 0.85` is still `inf`).
#[inline]
fn decayed_peak(new: f32, old: f32) -> f32 {
    finite_or_zero(new.max(old * 0.85)).min(16.0)
}

/// A chain over a block, split where automation moves one of its parameters: each change takes
/// effect from its own frame, exactly as when the batch itself ended there.
fn process_segmented(chain: &mut Chain, events: &[AutoFx], l: &mut [f32], r: &mut [f32]) {
    let frames = l.len();
    let mut pos = 0usize;
    let mut k = 0usize;
    while k < events.len() {
        let f = (events[k].frame as usize).min(frames);
        if f > pos {
            chain.process_block(&mut l[pos..f], &mut r[pos..f]);
            pos = f;
        }
        while k < events.len() && (events[k].frame as usize).min(frames) == f {
            let e = events[k];
            chain.set_param_norm(e.slot as usize, e.param as usize, e.v);
            k += 1;
        }
    }
    if pos < frames {
        chain.process_block(&mut l[pos..frames], &mut r[pos..frames]);
    }
}

/// Runs one strip's insert chain. When `tap` is present it records the post-insert signal: if
/// `target` names a slot, the spectrum and meters are taken around that insert (the plug-in
/// window's own in/out); otherwise they are taken around the whole chain.
#[inline]
fn process_chain(
    chain: &mut Chain,
    l: f32,
    r: f32,
    target: Option<usize>,
    tap: Option<&mut AnalyzerTap>,
) -> (f32, f32) {
    let mut tap = tap;
    if let Some(slot) = target {
        if tap.is_some() && slot < chain.fx.len() {
            let (mut xl, mut xr) = (l, r);
            for (i, fx) in chain.fx.iter_mut().enumerate() {
                let pre = (xl, xr);
                (xl, xr) = fx.process(xl, xr);
                if i == slot {
                    if let Some(t) = tap.as_deref_mut() {
                        t.push(pre, (xl, xr), fx.reduction_db());
                        t.push_auto_gain(fx.auto_gain_db());
                        if let Some(bands) = fx.band_dynamics() {
                            t.push_bands(&bands);
                        }
                        if let Some(bands) = fx.multicomp_band_reduction() {
                            t.push_multicomp(&bands);
                        }
                        let trace = fx.spectral_gain();
                        t.push_spectral(trace.as_ref());
                        t.push_motion(fx.motion());
                    }
                    if let Some(m) = fx.pitch_meter() {
                        crate::pitch_correct::publish(&m);
                    }
                }
            }
            return (xl, xr);
        }
    }
    let out = chain.process(l, r);
    if let Some(t) = tap {
        t.push((l, r), out, chain.reduction_db());
    }
    out
}

/// Logic's range for the reference pitch (A4) in Hz.
pub const MIN_TUNING_HZ: f32 = 427.0;
pub const MAX_TUNING_HZ: f32 = 453.0;
/// The click's level before Project Settings > Metronome changes it (linear, about -10.5 dB).
const DEFAULT_CLICK_GAIN: f32 = 0.3;

fn midi_hz(p: u8, a4_hz: f32) -> f32 {
    a4_hz * 2f32.powf((p as f32 - 69.0) / 12.0)
}

impl EngineCore {
    /// A core that runs every strip on the audio thread, the way it always has.
    pub fn new(
        sample_rate: u32,
        rx: Consumer<Command>,
        trash: Producer<Garbage>,
        shared: Arc<Shared>,
    ) -> Self {
        Self::new_with_threads(sample_rate, rx, trash, shared, 1)
    }

    /// A core whose complex strips' chains run on `threads` threads (the audio thread
    /// included; 1 keeps everything on it). Makes threads here, so call it off the audio
    /// thread, before the stream starts.
    pub fn new_with_threads(
        sample_rate: u32,
        rx: Consumer<Command>,
        trash: Producer<Garbage>,
        shared: Arc<Shared>,
        threads: usize,
    ) -> Self {
        let (state, reader) = triple_buffer(EngineState::default());
        let (midi_out, midi_out_reader) = rtrb::RingBuffer::new(1024);
        let (mtc_out, mtc_out_reader) = rtrb::RingBuffer::new(256);
        let (clock_out, clock_out_reader) = rtrb::RingBuffer::new(1024);
        let sample_rate = sample_rate.max(1);
        // All analysis buffers (FFT tables, windows, sample rings, triple-buffer slots) are
        // allocated here, once, before the audio callback can run.
        let (analyzers, analyzer_readers) = analyzer_bank(sample_rate as f32, ANALYZER_SLOTS);
        let mut core = Self {
            sr: sample_rate as f32,
            rx,
            trash,
            shared,
            shown: EngineState::default(),
            state,
            state_reader: Some(StateReader(reader)),
            song: Box::new(Song::default()),
            next_note: 0,
            next_control: 0,
            ext_sustain: vec![false; MAX_TRACKS],
            beat: 0.0,
            start_beat: 0.0,
            playing: false,
            tempo_map: Box::default(),
            metronome: false,
            cycle: None,
            master: GainRamp::new(0.8),
            master_format: ChannelFormat::Stereo,
            voices: [Voice::default(); MAX_VOICES],
            click_remaining: 0,
            click_phase: 0.0,
            click_freq: 1000.0,
            click_gain: DEFAULT_CLICK_GAIN,
            click_accent: true,
            tuning_hz: 440.0,
            counting: false,
            count_left: 0,
            count_wait: 0,
            count_step: 1,
            input: None,
            capture: None,
            monitors: [MonitorTrack::default(); MAX_MONITORS],
            monitor_count: 0,
            track_gain_l: vec![1.0; MAX_TRACKS],
            track_gain_r: vec![1.0; MAX_TRACKS],
            track_ramp_l: vec![GainRamp::new(1.0); MAX_TRACKS],
            track_ramp_r: vec![GainRamp::new(1.0); MAX_TRACKS],
            mix_ramp_remaining: 0,
            track_pk_l: vec![0.0; MAX_TRACKS],
            track_sq_l: vec![0.0; MAX_TRACKS],
            track_sq_r: vec![0.0; MAX_TRACKS],
            track_lr: vec![0.0; MAX_TRACKS],
            track_pk_r: vec![0.0; MAX_TRACKS],
            track_audible: vec![true; MAX_TRACKS],
            quiet_frames: vec![0; MAX_TRACKS],
            asleep: vec![false; MAX_TRACKS],
            instrument_off: vec![false; MAX_TRACKS],
            track_patch: vec![SynthPatch::default(); MAX_TRACKS],
            track_external: vec![false; MAX_TRACKS],
            sf: (0..MAX_TRACKS).map(|_| None).collect(),
            sf_tracks: Vec::with_capacity(MAX_TRACKS),
            sf_notes: [SfNote::default(); MAX_SF_NOTES],
            chains: (0..MAX_TRACKS).map(|_| None).collect(),
            master_chain: None,
            live: [0; LIVE_TRACK_WORDS],
            live_block: 0,
            live_dirty: false,
            analyzers,
            analyzer_readers: Some(analyzer_readers.into_iter().map(Some).collect()),
            analyzer_on: vec![false; ANALYZER_SLOTS],
            analyzer_target: vec![None; ANALYZER_SLOTS],
            pdc: (0..MAX_TRACKS).map(|_| None).collect(),
            routes: vec![Route::default(); MAX_TRACKS],
            complex: Vec::with_capacity(MAX_TRACKS),
            aux: Vec::with_capacity(MAX_TRACKS),
            strip_kind: vec![0; MAX_TRACKS],
            in_l: vec![0.0; MAX_TRACKS],
            in_r: vec![0.0; MAX_TRACKS],
            touched: vec![false; MAX_TRACKS],
            #[cfg(test)]
            dirty: Vec::with_capacity(MAX_TRACKS),
            bus_l: [0.0; MAX_BUSES],
            bus_r: [0.0; MAX_BUSES],
            bus_top: 0,
            src_l: vec![0.0; MAX_TRACKS * BATCH_FRAMES],
            src_r: vec![0.0; MAX_TRACKS * BATCH_FRAMES],
            rows_ready: vec![false; MAX_TRACKS],
            rows_used: Vec::with_capacity(MAX_TRACKS),
            // One entry per frame per strip in the worst case: a project that fills every
            // frame must not allocate on the audio thread.
            frame_dirty: Vec::with_capacity(MAX_TRACKS * BATCH_FRAMES),
            frame_dirty_at: vec![0; BATCH_FRAMES + 1],
            tone: vec![0.0; BATCH_FRAMES],
            click: vec![0.0; BATCH_FRAMES],
            mix_l: vec![0.0; BATCH_FRAMES],
            mix_r: vec![0.0; BATCH_FRAMES],
            chain_l: vec![0.0; BATCH_FRAMES],
            chain_r: vec![0.0; BATCH_FRAMES],
            processing_threads: 1,
            pool: None,
            aux_batch_nanos: Cell::new(0),
            auto_any: false,
            automation: Vec::new(),
            auto_vol: vec![None; MAX_TRACKS],
            auto_pan: vec![None; MAX_TRACKS],
            auto_send: vec![[None; MAX_SENDS]; MAX_TRACKS],
            auto_on: vec![false; MAX_TRACKS],
            auto_tracks: Vec::with_capacity(MAX_TRACKS),
            rgn_tracks: Vec::with_capacity(MAX_TRACKS),
            rgn_lo: vec![0; MAX_TRACKS],
            rgn_hi: vec![0; MAX_TRACKS],
            rgn_ramp: vec![GainRamp::new(1.0); MAX_TRACKS],
            auto_left: 0,
            auto_marks: Vec::with_capacity(BATCH_FRAMES / AUTO_BLOCK as usize + 2),
            auto_mark_next: 0,
            auto_fx: Vec::with_capacity(16_384),
            midi_out,
            midi_out_reader: Some(midi_out_reader),
            mtc: MtcGenerator::default(),
            mtc_rate: SmpteRate::Fps25,
            mtc_offset_frames: 0,
            mtc_secs: 0.0,
            mtc_out,
            mtc_out_reader: Some(mtc_out_reader),
            clock_out,
            clock_out_reader: Some(clock_out_reader),
            clock_tick: 0,
            ext_notes: Vec::with_capacity(MAX_EXT_NOTES),
            test_hz: 0.0,
            test_gain: 0.0,
            test_phase: 0.0,
        };
        core.set_processing_threads(threads);
        core
    }

    /// Runs the complex strips' chains on `threads` threads, the audio thread included (1 keeps
    /// everything on it). Makes and joins threads, so call it off the audio thread, before the
    /// stream starts (the app does this from `Engine::start`).
    pub fn set_processing_threads(&mut self, threads: usize) {
        let threads = threads.clamp(1, MAX_PROCESSING_THREADS);
        if threads == self.processing_threads && (threads == 1 || self.pool.is_some()) {
            return;
        }
        self.stop_workers();
        self.processing_threads = threads;
        if threads > 1 {
            self.pool = Some(StripPool::new(threads));
        }
    }

    /// The strip thread count this core was made with (the audio callback included). The
    /// device engine takes it from the setting or one per core; a benchmark reports it so a
    /// multicore number can be read.
    pub fn processing_threads(&self) -> usize {
        self.processing_threads
    }

    /// Stops and joins the helpers. Off the audio thread only (creation and teardown do this).
    fn stop_workers(&mut self) {
        if let Some(pool) = self.pool.take() {
            pool.stop();
        }
    }

    /// Splits the complex strips over the pool for one batch. The audio thread takes the first
    /// share itself, so a small batch does not wait on a wake-up for nothing.
    fn chain_pass_parallel(&mut self, frames: usize) {
        let Some(pool) = self.pool.as_ref() else {
            return;
        };
        let state = pool.state.clone();
        let total = state.workers.load(Ordering::Relaxed) + 1;
        let n = self.complex.len();
        // Mark the batch as being written (odd), wait for any helper still inside the last
        // one (only one that woke late and found nothing left), then write.
        state.generation.fetch_add(1, Ordering::SeqCst);
        while state.active.load(Ordering::SeqCst) != 0 {
            std::hint::spin_loop();
        }
        {
            // SAFETY: no worker runs now: the engine waited for `done` after the last batch.
            let jobs = unsafe { &mut *state.jobs.get() };
            jobs.clear();
            for k in 0..n {
                let t = self.complex[k] as usize;
                if self.analyzer_on[t] || !self.track_audible[t] || self.asleep[t] {
                    // Done on the audio thread already (`chain_pass`), or not heard (muted, or
                    // another track soloed): its row stays silent and its chain is not run.
                    continue;
                }
                let (lo, hi) = if self.auto_fx.is_empty() {
                    (0, 0)
                } else {
                    (
                        self.auto_fx.partition_point(|e| (e.t as usize) < t),
                        self.auto_fx.partition_point(|e| (e.t as usize) <= t),
                    )
                };
                jobs.push(ChainJob {
                    chain: &mut self.chains[t] as *mut Option<Box<Chain>>,
                    pdc: &mut self.pdc[t] as *mut Option<Box<Pdc>>,
                    src_l: self.src_l.as_mut_ptr(),
                    src_r: self.src_r.as_mut_ptr(),
                    base: t * BATCH_FRAMES,
                    frames,
                    events: self.auto_fx.as_ptr().wrapping_add(lo),
                    n_events: hi - lo,
                });
            }
        }
        let _ = total;
        let n_jobs = unsafe { (*state.jobs.get()).len() };
        state.done.store(0, Ordering::Relaxed);
        state.next.store(0, Ordering::Relaxed);
        state.generation.fetch_add(1, Ordering::SeqCst);
        for thread in &pool.threads {
            thread.unpark();
        }
        // The audio thread takes jobs too, until none is left: it never sits waiting for a
        // helper that has not been scheduled yet; it only waits for jobs already running.
        {
            // SAFETY: the job list is published; claimed jobs name strips nobody else touches.
            let jobs = unsafe { &*state.jobs.get() };
            loop {
                let k = state.next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(k) else {
                    break;
                };
                unsafe { run_chain_job(job, &mut self.chain_l, &mut self.chain_r) };
                state.done.fetch_add(1, Ordering::Release);
            }
        }
        while state.done.load(Ordering::Acquire) < n_jobs {
            std::hint::spin_loop();
        }
    }

    /// The UI's half of the state this core publishes after every block. There is one;
    /// it is `None` once taken.
    pub fn take_state_reader(&mut self) -> Option<StateReader> {
        self.state_reader.take()
    }

    /// The app's half of the MIDI the engine sends to external instruments. There is one; it
    /// is `None` once taken.
    pub fn take_midi_out_reader(&mut self) -> Option<Consumer<MidiOutEvent>> {
        self.midi_out_reader.take()
    }

    /// The app's half of the MIDI Time Code the engine sends. There is one; it is `None` once
    /// taken.
    pub fn take_mtc_reader(&mut self) -> Option<Consumer<MtcMessage>> {
        self.mtc_out_reader.take()
    }

    /// The app's half of the MIDI Clock the engine sends. There is one; it is `None` once taken.
    pub fn take_clock_reader(&mut self) -> Option<Consumer<ClockMessage>> {
        self.clock_out_reader.take()
    }

    /// The GUI analyzer for `track` (`MASTER_TRACK` addresses the Stereo Out strip): its
    /// spectrum fill and level/GR history. There is one per strip; `None` once taken. The
    /// engine's output takes them all in one go; tests and standalone users can take one.
    pub fn take_analyzer(&mut self, track: u16) -> Option<Analyzer> {
        let slot = analyzer_slot(track)?;
        self.analyzer_readers.as_mut()?.get_mut(slot)?.take()
    }

    fn clock_send(&mut self, m: ClockMessage) {
        let _ = self.clock_out.push(m);
    }

    /// Starts the MIDI clock where the playhead is: Start at the beginning of the song, otherwise
    /// the Song Position and Continue.
    fn clock_start(&mut self) {
        if self.beat <= 1e-9 {
            self.clock_send(ClockMessage::Start);
        } else {
            self.clock_send(ClockMessage::SongPosition(song_position(self.beat)));
            self.clock_send(ClockMessage::Continue);
        }
        self.clock_tick = tick_index(self.beat);
    }

    /// The playhead jumped while the song plays: the device is told where it is now.
    fn clock_resync(&mut self) {
        self.clock_send(ClockMessage::SongPosition(song_position(self.beat)));
        self.clock_tick = tick_index(self.beat);
    }

    /// Every reader the app takes from the core, together.
    pub(crate) fn take_readers(&mut self) -> Readers {
        Readers {
            state: self.take_state_reader(),
            midi: self.take_midi_out_reader(),
            mtc: self.take_mtc_reader(),
            clock: self.take_clock_reader(),
            analyzers: self.analyzer_readers.take().unwrap_or_default(),
        }
    }

    /// SMPTE frames of the playhead as MTC counts them.
    fn mtc_frames(&self) -> f64 {
        self.mtc_secs * self.mtc_rate.frames_per_second() + self.mtc_offset_frames as f64
    }

    /// The playhead moved or the tempo map changed: tell MTC receivers where it is.
    fn mtc_locate(&mut self) {
        if !self.mtc.is_on() {
            return;
        }
        self.mtc_secs = self.tempo_map.seconds_at(self.beat);
        let frames = self.mtc_frames();
        let tx = &mut self.mtc_out;
        self.mtc.locate(frames, |m| {
            let _ = tx.push(m);
        });
    }

    /// Sends a Note On or Off to the external instrument of `track`. Lost when the queue is
    /// full (nobody is listening), never blocks.
    fn send_midi(&mut self, track: u16, on: bool, pitch: u8, vel: u8) {
        let _ = self.midi_out.push(MidiOutEvent {
            track,
            on,
            pitch,
            vel,
            controller: false,
            value: 0,
        });
    }

    /// A note for an external instrument starts.
    fn ext_note_on(&mut self, n: NoteEvent, live: bool) {
        // A note that is still sounding is released first, as a keyboard would.
        if let Some(i) = self
            .ext_notes
            .iter()
            .position(|e| e.track == n.track && e.pitch == n.pitch)
        {
            let old = self.ext_notes.swap_remove(i);
            self.send_midi(old.track, false, old.pitch, 0);
        }
        if self.ext_notes.len() < MAX_EXT_NOTES {
            self.ext_notes.push(ExtNote {
                track: n.track,
                pitch: n.pitch,
                end_beat: n.end_beat,
                live,
            });
            self.send_midi(n.track, true, n.pitch, n.vel.max(1));
        }
    }

    /// Releases external notes that are due: those of the timeline once their end is reached
    /// or the transport stopped, all of them when `all`.
    fn release_ext_notes(&mut self, all: bool) {
        let mut i = 0;
        while i < self.ext_notes.len() {
            let e = self.ext_notes[i];
            let due = all || (!e.live && (self.beat >= e.end_beat || !self.playing));
            if due {
                self.ext_notes.swap_remove(i);
                self.send_midi(e.track, false, e.pitch, 0);
            } else {
                i += 1;
            }
        }
    }

    /// The device callback's size and output delay, published with the next block's state.
    pub fn set_device_info(&mut self, block_frames: u32, output_latency_us: u32) {
        self.shown.block_frames = block_frames;
        self.shown.output_latency_us = output_latency_us;
    }

    /// Sends a controller change to the external instrument of its track (once; the sustain
    /// pedal is remembered so a stop can let it up).
    fn send_control(&mut self, c: ControlEvent) {
        if !self
            .track_external
            .get(c.track as usize)
            .copied()
            .unwrap_or(false)
        {
            return;
        }
        if c.number == 64 {
            if let Some(down) = self.ext_sustain.get_mut(c.track as usize) {
                *down = c.value >= 64;
            }
        }
        let _ = self.midi_out.push(MidiOutEvent {
            track: c.track,
            on: false,
            pitch: c.number,
            vel: c.value.min(127) as u8,
            controller: true,
            value: c.value,
        });
    }

    /// Lets up the sustain pedal of every external instrument it is down on.
    fn release_ext_sustain(&mut self) {
        for track in 0..self.ext_sustain.len() {
            if std::mem::replace(&mut self.ext_sustain[track], false) {
                let _ = self.midi_out.push(MidiOutEvent {
                    track: track as u16,
                    on: false,
                    pitch: 64,
                    vel: 0,
                    controller: true,
                    value: 0,
                });
            }
        }
    }

    /// Silences timeline voices (seek, pause). Live notes keep playing until `NoteOff`.
    fn kill_voices(&mut self) {
        self.release_ext_sustain();
        for v in self.voices.iter_mut().filter(|v| !v.live) {
            v.active = false;
        }
        for n in self.sf_notes.iter_mut().filter(|n| n.active && !n.live) {
            n.released = true;
        }
        // The external instruments' timeline notes stop as well (live ones are kept).
        let mut i = 0;
        while i < self.ext_notes.len() {
            if self.ext_notes[i].live {
                i += 1;
            } else {
                let e = self.ext_notes.swap_remove(i);
                self.send_midi(e.track, false, e.pitch, 0);
            }
        }
    }

    fn seek(&mut self, beat: f64) {
        self.beat = if beat.is_finite() { beat.max(0.0) } else { 0.0 };
        self.kill_voices();
        if self.playing {
            self.clock_resync();
        }
        self.next_note = self
            .song
            .notes
            .partition_point(|n| n.start_beat < self.beat);
        self.next_control = self.song.controls.partition_point(|c| c.beat < self.beat);
        self.reposition_clips();
        self.settle_region_gains();
        self.mtc_locate();
    }

    fn reposition_clips(&mut self) {
        // Clips play in real time, so their offset is the time since the region start.
        let map = &self.tempo_map;
        let now = map.seconds_at(self.beat);
        for c in self.song.clips.iter_mut() {
            let start = map.seconds_at(c.start_beat);
            // Refresh on song/map changes and seeks. The region's end is constant
            // between these events, including while transport is stopped.
            c.end_beat = map.beat_at(start + c.len_frames as f64 / self.sr as f64);
            let since = now - start;
            c.reposition((since * self.sr as f64).round() as i64);
        }
    }

    /// Rebuilds the per-track index of `song.region_gains` after the song or its gains changed.
    /// The list is sorted by track and start and does not overlap per track (the app merges
    /// overlaps by multiplying them), so each track's segments are one contiguous run. No
    /// allocation: the index vectors are as large as a project can be.
    fn rebuild_region_gains(&mut self) {
        for &t in &self.rgn_tracks {
            self.rgn_lo[t as usize] = 0;
            self.rgn_hi[t as usize] = 0;
        }
        self.rgn_tracks.clear();
        let gains = &self.song.region_gains;
        let mut i = 0;
        while i < gains.len() {
            let track = gains[i].track;
            let lo = i;
            while i < gains.len() && gains[i].track == track {
                i += 1;
            }
            let t = track as usize;
            if t < MAX_TRACKS {
                self.rgn_tracks.push(track);
                self.rgn_lo[t] = lo;
                self.rgn_hi[t] = i;
            }
        }
    }

    /// The region gain a track's output has at `beat`: the gain of the segment that covers it,
    /// or unity outside every gain region.
    fn region_gain_at(&self, t: usize, beat: f64) -> f32 {
        let (lo, hi) = (self.rgn_lo[t], self.rgn_hi[t]);
        if lo >= hi {
            return 1.0;
        }
        let gains = &self.song.region_gains[lo..hi];
        let i = gains.partition_point(|g| g.end_beat <= beat);
        match gains.get(i) {
            // Validated here as well: a `SetRegionGains` built by hand could hold anything.
            Some(g) if beat >= g.start_beat && g.gain.is_finite() && g.gain >= 0.0 => {
                g.gain.min(16.0)
            }
            _ => 1.0,
        }
    }

    /// Points the region gain ramps at their value for the playhead at once (a seek or a jump):
    /// nothing ramps that the listener has not heard yet, and playback from inside a region
    /// starts at its exact gain.
    fn settle_region_gains(&mut self) {
        let beat = self.beat;
        for k in 0..self.rgn_tracks.len() {
            let t = self.rgn_tracks[k] as usize;
            let target = self.region_gain_at(t, beat);
            self.rgn_ramp[t].set(target, 0);
        }
    }

    /// Multiplies each gained track's output by its region gain, with the same 5 ms smoothing
    /// a fader uses when the gain changes (moving the start of a region in real time).
    fn apply_region_gains(&mut self, beat: f64, ramp_samples: u32) {
        for k in 0..self.rgn_tracks.len() {
            let t = self.rgn_tracks[k] as usize;
            let target = self.region_gain_at(t, beat);
            self.rgn_ramp[t].set(target, ramp_samples);
            let gain = self.rgn_ramp[t].next();
            if gain != 1.0 {
                self.in_l[t] *= f64::from(gain);
                self.in_r[t] *= f64::from(gain);
            }
        }
    }

    fn smoothing_samples(&self) -> u32 {
        let sounding = self.playing
            || self.voices.iter().any(|v| v.active)
            || self.click_remaining > 0
            || self.counting
            || (self.test_hz > 0.0 && self.test_gain > 0.0);
        if sounding {
            (self.sr * 0.005).round().max(1.0) as u32
        } else {
            0
        }
    }

    fn rebuild_mix(&mut self, smooth: bool, changed_track: Option<usize>) {
        let samples = if smooth { self.smoothing_samples() } else { 0 };
        self.mix_ramp_remaining = samples;
        let any_solo = self.song.tracks.iter().any(|t| t.solo);
        for i in 0..MAX_TRACKS {
            match self.song.tracks.get(i) {
                Some(t) => {
                    // Solo affects every channel, but another channel's gain/pan
                    // target is unchanged. Preserve full immediate resets when silent.
                    // An Aux strip stays audible under solo: it carries the sends of the
                    // soloed strips (the others have no signal to send).
                    let aux = self.routes[i].bus_in > 0;
                    self.track_audible[i] = !t.mute && (!any_solo || t.solo || aux);
                    if samples > 0 && changed_track.is_some_and(|track| track != i) {
                        continue;
                    }
                    let t = t.sanitized();
                    self.set_strip_gain(
                        i,
                        self.auto_vol[i].unwrap_or(t.gain_db),
                        self.auto_pan[i].unwrap_or(t.pan),
                        samples,
                    );
                }
                None => {
                    self.track_ramp_l[i].set(1.0, 0);
                    self.track_ramp_r[i].set(1.0, 0);
                    self.track_audible[i] = true;
                }
            }
            if samples == 0 {
                self.track_gain_l[i] = self.track_ramp_l[i].next();
                self.track_gain_r[i] = self.track_ramp_r[i].next();
            }
        }
    }

    /// Aims strip `i`'s left and right gains at a fader (dB) and pan, over `samples`.
    fn set_strip_gain(&mut self, i: usize, gain_db: f32, pan: f32, samples: u32) {
        let g = 10f32.powf(gain_db / 20.0);
        // Equal-power pan law, normalised so the centre is unity gain.
        let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        self.track_ramp_l[i].set(g * a.cos() * std::f32::consts::SQRT_2, samples);
        self.track_ramp_r[i].set(g * a.sin() * std::f32::consts::SQRT_2, samples);
    }

    /// Sorts the strips into plain, complex (effects or sends) and Aux after any of them changed.
    /// The Aux strips are ordered so one that plays into a bus runs before the Aux that listens
    /// to it: `run_strip` adds a strip's post-fader signal to its output bus, and reading that
    /// bus in the same block is only possible when the feeding strip ran first. Track index is
    /// the stable tiebreak. A loop (no remaining Aux can start) is broken by clearing
    /// the onward output **and** the input of the remaining Aux strips: the output alone would
    /// still play the looped strip into Stereo Out, while clearing both keeps the loop silent
    /// and stops a bus feeding back on itself.
    fn sort_strips(&mut self) {
        self.complex.clear();
        self.aux.clear();
        for i in 0..MAX_TRACKS {
            let has_chain = self.chains[i].as_ref().is_some_and(|c| !c.fx.is_empty());
            let has_pdc = self.pdc[i].as_ref().is_some_and(|p| !p.is_empty());
            let to_bus = self.routes[i].output > 0;
            self.strip_kind[i] = if self.routes[i].bus_in > 0 {
                self.aux.push(i as u16);
                2
            } else if has_chain || has_pdc || to_bus || self.routes[i].has_sends() {
                self.complex.push(i as u16);
                1
            } else {
                0
            };
        }
        let n = self.aux.len();
        if n > 1 {
            for k in 0..n {
                // Which buses the strips still to place play into.
                let mut fed = [false; MAX_BUSES + 1];
                for m in k..n {
                    let strip = usize::from(self.aux[m]);
                    let output = self.routes[strip].output;
                    if (1..=MAX_BUSES as u16).contains(&output) {
                        fed[usize::from(output)] = true;
                    }
                }
                let mut chosen = None;
                for j in k..n {
                    let strip = usize::from(self.aux[j]);
                    let bus_in = self.routes[strip].bus_in;
                    // Ready when nothing still to place feeds the bus it listens to. An Aux
                    // whose own output is its input blocks itself here: that is a loop.
                    if bus_in == 0 || !fed[usize::from(bus_in)] {
                        chosen = Some(j);
                        break;
                    }
                }
                match chosen {
                    Some(j) => self.aux.swap(k, j),
                    None => {
                        // Clearing the output alone would send a looped Aux to Stereo Out
                        // instead of its bus; clearing the input as well keeps the loop silent
                        // as well as finite.
                        for m in k..n {
                            let strip = usize::from(self.aux[m]);
                            self.routes[strip].output = 0;
                            self.routes[strip].bus_in = 0;
                        }
                        break;
                    }
                }
            }
        }
    }

    /// Reads the automation lanes at the playhead and aims the strips they move.
    /// An automation point at `frame` of this batch (the source pass, at that frame's beat):
    /// the effect parameters are queued for the chains, which split their block there; the
    /// fader, pan and sends are read again by the mix pass when it reaches the frame.
    fn mark_automation(&mut self, frame: usize) {
        let beat = self.beat;
        self.auto_marks.push((frame as u32, beat));
        for k in 0..self.automation.len() {
            let lane = &self.automation[k];
            if !lane.follow {
                continue;
            }
            let t = lane.track as usize;
            if t >= MAX_TRACKS {
                continue;
            }
            let AutoTarget::Fx { slot, param } = lane.target else {
                continue;
            };
            let Some(v) = lane.value_at(beat) else {
                continue;
            };
            if self.chains[t].is_none() {
                continue;
            }
            if self.auto_fx.len() < self.auto_fx.capacity() {
                self.auto_fx.push(AutoFx {
                    t: t as u16,
                    frame: frame as u32,
                    slot,
                    param,
                    v,
                });
            }
        }
    }

    /// The fader, pan and send half of an automation point, at its beat (the mix pass).
    fn update_automation(&mut self, beat: f64) {
        let samples = AUTO_BLOCK;
        for k in 0..self.automation.len() {
            let lane = &self.automation[k];
            if !lane.follow {
                continue;
            }
            let t = lane.track as usize;
            if t >= MAX_TRACKS {
                continue;
            }
            let Some(v) = lane.value_at(beat) else {
                continue;
            };
            match lane.target {
                AutoTarget::Volume => {
                    self.auto_vol[t] = Some((v + lane.offset_db).clamp(-96.0, 6.0))
                }
                AutoTarget::Pan => self.auto_pan[t] = Some(v.clamp(-1.0, 1.0)),
                AutoTarget::Send { slot } => {
                    if let Some(level) = self.auto_send[t].get_mut(slot as usize) {
                        *level = Some(v.clamp(0.0, 1.0));
                    }
                }
                AutoTarget::Fx { .. } => {}
            }
        }
        for k in 0..self.auto_tracks.len() {
            let t = self.auto_tracks[k] as usize;
            let own = self.song.tracks.get(t).copied().unwrap_or_default();
            self.set_strip_gain(
                t,
                self.auto_vol[t].unwrap_or(own.gain_db),
                self.auto_pan[t].unwrap_or(own.pan),
                samples,
            );
        }
    }

    /// Runs one strip from its source (`xl0`, `xr0`): the bus an Aux strip takes in, its
    /// effects, the delay compensation, and then the fold, the sends and the fader.
    #[inline]
    fn run_strip(&mut self, t: usize, xl0: f64, xr0: f64, out: &mut (f64, f64)) {
        let route = self.routes[t];
        let audible = self.track_audible[t];
        let (mut xl, mut xr) = (xl0, xr0);
        if route.bus_in > 0 {
            let b = route.bus_in as usize - 1;
            xl += self.bus_l[b];
            xr += self.bus_r[b];
        }
        if !audible {
            xl = 0.0;
            xr = 0.0;
        }
        // Asleep: silent input, and its tail died long ago. Nothing to run or mix.
        let silent_in = xl.abs() < SILENCE && xr.abs() < SILENCE;
        if silent_in && self.quiet_frames[t] >= QUIET_FRAMES && !self.analyzer_on[t] {
            return;
        }
        // The effects work in 32 bits.
        let (mut xl, mut xr) = (xl as f32, xr as f32);
        let target = self.analyzer_target[t];
        let tap = if self.analyzer_on[t] {
            Some(&mut self.analyzers[t])
        } else {
            None
        };
        if audible {
            if let Some(chain) = self.chains[t].as_mut() {
                (xl, xr) = process_chain(chain, xl, xr, target, tap);
            }
        }
        if let Some(pdc) = self.pdc[t].as_mut() {
            (xl, xr) = pdc.delay_before(xl, xr);
        }
        if silent_in && f64::from(xl.abs()) < SILENCE && f64::from(xr.abs()) < SILENCE {
            self.quiet_frames[t] = self.quiet_frames[t].saturating_add(1);
        } else {
            self.quiet_frames[t] = 0;
        }
        self.mix_after(t, xl as f64, xr as f64, out);
    }

    /// The rest of a strip, from the pair that leaves its effects and `before` compensation:
    /// the Mono fold, the pre-fader sends, the fader and pan, the post-fader sends, the meters,
    /// the `after` compensation and the route into the mix.
    #[inline]
    fn mix_after(&mut self, t: usize, xl: f64, xr: f64, out: &mut (f64, f64)) {
        let route = self.routes[t];
        let audible = self.track_audible[t];
        // A Mono strip sums here, before its sends, fader and output, so everything the strip
        // contributes is centred; the effects still see the pair they were given.
        let (xl, xr) = fold_mono(route.format, xl, xr);
        if audible && route.bus_in == 0 {
            for (slot, s) in route.sends.iter().enumerate() {
                if s.bus > 0 && s.pre {
                    let level = self.auto_send[t][slot].unwrap_or(s.level);
                    let g = send_gain(level) as f64;
                    self.bus_l[s.bus as usize - 1] += xl * g;
                    self.bus_r[s.bus as usize - 1] += xr * g;
                }
            }
        }
        let (yl, yr) = (
            xl * self.track_gain_l[t] as f64,
            xr * self.track_gain_r[t] as f64,
        );
        if audible {
            if route.bus_in == 0 {
                for (slot, s) in route.sends.iter().enumerate() {
                    if s.bus > 0 && !s.pre {
                        let level = self.auto_send[t][slot].unwrap_or(s.level);
                        let g = send_gain(level) as f64;
                        self.bus_l[s.bus as usize - 1] += yl * g;
                        self.bus_r[s.bus as usize - 1] += yr * g;
                    }
                }
            }
            self.track_pk_l[t] = self.track_pk_l[t].max(yl.abs() as f32);
            self.track_pk_r[t] = self.track_pk_r[t].max(yr.abs() as f32);
            self.track_sq_l[t] += yl * yl;
            self.track_sq_r[t] += yr * yr;
            self.track_lr[t] += yl * yr;
        }
        // The compensation after the fader keeps running while the strip is silent, so its
        // timing is right the moment it is heard.
        let (yl, yr) = match self.pdc[t].as_mut() {
            Some(pdc) => {
                let (a, b) = pdc.delay_after(yl as f32, yr as f32);
                (a as f64, b as f64)
            }
            None => (yl, yr),
        };
        if audible {
            if route.output > 0 {
                self.bus_l[route.output as usize - 1] += yl;
                self.bus_r[route.output as usize - 1] += yr;
            } else {
                out.0 += yl;
                out.1 += yr;
            }
        }
    }

    /// One frame of a count-in: a click on each beat, then the transport starts.
    fn tick_count_in(&mut self) {
        if self.count_wait == 0 {
            if self.count_left == 0 {
                self.counting = false;
                self.start_beat = self.beat;
                self.clock_start();
                self.playing = true;
                self.mtc_locate();
                return;
            }
            self.click_remaining = (0.03 * self.sr) as u32;
            self.click_phase = 0.0;
            self.click_freq = 1000.0;
            self.count_left -= 1;
            self.count_wait = self.count_step;
        }
        self.count_wait -= 1;
    }

    /// One frame of the live input into the strips of the tracks that monitor it.
    fn hear_input(&mut self) {
        let Some(feed) = self.input.as_mut() else {
            return;
        };
        feed.advance();
        for m in &self.monitors[..self.monitor_count] {
            let t = m.track as usize;
            if t >= MAX_TRACKS || !self.track_audible[t] {
                continue;
            }
            let l = feed.value(m.channel as usize);
            let r = if m.stereo {
                feed.value(m.channel as usize + 1)
            } else {
                l
            };
            self.in_l[t] += l as f64;
            self.in_r[t] += r as f64;
            if !self.touched[t] {
                self.touched[t] = true;
                self.frame_dirty.push(t as u16);
            }
        }
    }

    /// One frame from `in_l`, the way the engine mixed before the block pipeline: the unit
    /// tests drive a single frame through this, while production goes through
    /// [`EngineCore::process`]'s batches. Plain strips fold straight from `in_l`; complex and
    /// Aux strips run their chains per sample, one frame at a time.
    #[cfg(test)]
    fn mix_strips(&mut self) -> (f64, f64) {
        let mut out = (0f64, 0f64);
        for k in 0..self.dirty.len() {
            let t = self.dirty[k] as usize;
            self.touched[t] = false;
            if self.strip_kind[t] != 0 {
                continue;
            }
            let (yl, yr) = fold_mono(
                self.routes[t].format,
                self.in_l[t] * self.track_gain_l[t] as f64,
                self.in_r[t] * self.track_gain_r[t] as f64,
            );
            self.in_l[t] = 0.0;
            self.in_r[t] = 0.0;
            out.0 += yl;
            out.1 += yr;
            self.track_pk_l[t] = self.track_pk_l[t].max(yl.abs() as f32);
            self.track_pk_r[t] = self.track_pk_r[t].max(yr.abs() as f32);
            self.track_sq_l[t] += yl * yl;
            self.track_sq_r[t] += yr * yr;
            self.track_lr[t] += yl * yr;
        }
        self.dirty.clear();
        for k in 0..self.complex.len() {
            let t = self.complex[k] as usize;
            let (xl, xr) = (self.in_l[t], self.in_r[t]);
            self.in_l[t] = 0.0;
            self.in_r[t] = 0.0;
            self.run_strip(t, xl, xr, &mut out);
        }
        for k in 0..self.aux.len() {
            let t = self.aux[k] as usize;
            let (xl, xr) = (self.in_l[t], self.in_r[t]);
            self.in_l[t] = 0.0;
            self.in_r[t] = 0.0;
            self.run_strip(t, xl, xr, &mut out);
        }
        if !self.aux.is_empty() || !self.complex.is_empty() {
            self.bus_l[..self.bus_top].fill(0.0);
            self.bus_r[..self.bus_top].fill(0.0);
        }
        out
    }

    /// Whether track `t` is one the user is playing through now.
    fn is_live(&self, t: usize) -> bool {
        t < MAX_TRACKS && self.live[t / 64] & (1u64 << (t % 64)) != 0
    }

    /// The device callback size a live track's hosted plug-ins run at: the last one reported,
    /// or `frames` of the current callback when the device has not said yet, or 128.
    fn device_live_block(&self, frames: usize) -> usize {
        let device = if self.shown.block_frames == 0 {
            frames
        } else {
            self.shown.block_frames as usize
        };
        if device == 0 {
            128
        } else {
            device.clamp(1, PLUGIN_BLOCK)
        }
    }

    /// The block a hosted plug-in of track `t` gets: the device callback size on a live track,
    /// [`PLUGIN_BLOCK`] everywhere else.
    fn block_for(&self, t: usize) -> usize {
        if self.is_live(t) {
            if self.live_block > 0 {
                self.live_block
            } else {
                self.device_live_block(0)
            }
        } else {
            PLUGIN_BLOCK
        }
    }

    /// Puts every hosted plug-in on the block its track's live state calls for. Called once per
    /// callback: it does nothing (one comparison) unless the live mask changed or the device
    /// callback size changed, so a steady project pays for one branch. Allocation free: the
    /// slots hold [`PLUGIN_BLOCK`]-long buffers that were made with the chain.
    fn apply_live_blocks(&mut self, frames: usize) {
        let live_block = self.device_live_block(frames);
        if !self.live_dirty && live_block == self.live_block {
            return;
        }
        self.live_dirty = false;
        if live_block != self.live_block {
            self.live_block = live_block;
        }
        for t in 0..MAX_TRACKS {
            let block = self.block_for(t);
            if let Some(chain) = self.chains[t].as_mut() {
                chain.set_plugin_block(block);
            }
            // A hosted instrument on the live track renders in place; elsewhere ahead.
            let live = self.is_live(t);
            if let Some(Some(player)) = self.sf.get_mut(t) {
                player.set_live(live);
            }
        }
        if let Some(chain) = self.master_chain.as_mut() {
            chain.set_plugin_block(PLUGIN_BLOCK);
        }
    }

    fn drain_commands(&mut self) {
        while let Ok(next) = self.rx.peek() {
            // Leave owning commands in the queue until their old state can be returned.
            // This is the only garbage producer; the consumer can only free more slots,
            // so the single push below is guaranteed to fit after this check.
            if next.retires_state() && self.trash.is_full() {
                break;
            }
            let Ok(cmd) = self.rx.pop() else { break };
            match cmd {
                Command::CountIn {
                    clicks,
                    beats_per_click,
                } => {
                    if self.playing {
                        continue;
                    }
                    let span = if beats_per_click.is_finite() && beats_per_click > 0.0 {
                        self.tempo_map.seconds_at(self.beat + beats_per_click)
                            - self.tempo_map.seconds_at(self.beat)
                    } else {
                        0.0
                    };
                    self.count_step = ((span * self.sr as f64).round() as u32).max(1);
                    self.count_left = clicks;
                    self.count_wait = 0;
                    self.counting = true;
                }
                Command::SetInput(feed) => {
                    let mut feed = feed;
                    if let Some(f) = feed.as_mut() {
                        f.set_output_rate(self.sr);
                    }
                    let _ = self.trash.push(match std::mem::replace(&mut self.input, feed) {
                        Some(old) => Garbage::Input(old),
                        None => Garbage::Empty,
                    });
                }
                Command::SetMonitors { tracks, count } => {
                    self.monitors = tracks;
                    self.monitor_count = (count as usize).min(MAX_MONITORS);
                }
                Command::Play => {
                    self.counting = false;
                    if !self.playing {
                        self.start_beat = self.beat;
                        self.clock_start();
                    }
                    self.playing = true;
                    self.mtc_locate();
                }
                Command::Pause => {
                    self.counting = false;
                    if self.playing {
                        self.clock_send(ClockMessage::Stop);
                    }
                    self.playing = false;
                    self.kill_voices();
                    self.mtc_locate();
                }
                Command::Stop => {
                    self.counting = false;
                    if self.playing {
                        self.clock_send(ClockMessage::Stop);
                    }
                    self.playing = false;
                    let b = self.start_beat;
                    self.seek(b);
                }
                Command::SetPosition { beat } => self.seek(beat),
                Command::SetTempoMap(map) => {
                    let old = std::mem::replace(&mut self.tempo_map, map);
                    let _ = self.trash.push(Garbage::TempoMap(old));
                    self.reposition_clips();
                    // A tempo edit after the playhead leaves the time where it was.
                    if (self.tempo_map.seconds_at(self.beat) - self.mtc_secs).abs() > 0.001 {
                        self.mtc_locate();
                    }
                }
                Command::SetMtc {
                    on,
                    rate,
                    offset_frames,
                } => {
                    self.mtc.configure(on, rate);
                    self.mtc_rate = rate;
                    self.mtc_offset_frames = offset_frames;
                    self.mtc_locate();
                }
                Command::SetMetronome { on } => self.metronome = on,
                Command::SetClick { gain_db, accent } => {
                    if gain_db.is_finite() {
                        self.click_gain = 10f32.powf(gain_db.clamp(-60.0, 0.0) / 20.0);
                    }
                    self.click_accent = accent;
                }
                Command::SetTuning { a4_hz } => {
                    if a4_hz.is_finite() {
                        self.tuning_hz = a4_hz.clamp(MIN_TUNING_HZ, MAX_TUNING_HZ);
                    }
                }
                Command::SetMasterGain { linear } => {
                    if linear.is_finite() {
                        let samples = self.smoothing_samples();
                        self.master.set(linear.clamp(0.0, 2.0), samples);
                    }
                }
                // Q28: the Stereo Out's format, at the next block boundary like the other
                // format changes (the whole block uses the new value).
                Command::SetMasterFormat { format } => self.master_format = format,
                Command::SetCapture(sink) => {
                    if let Some(old) = std::mem::replace(&mut self.capture, sink) {
                        let _ = self.trash.push(Garbage::Capture(Box::new(old)));
                    }
                }
                Command::SetCycle {
                    on,
                    start_beat,
                    end_beat,
                } => {
                    self.cycle = (on
                        && start_beat.is_finite()
                        && end_beat.is_finite()
                        && start_beat >= 0.0
                        && end_beat > start_beat)
                        .then_some((start_beat, end_beat));
                }
                Command::SetTrackMix { track, mix } => {
                    if let Some(t) = self.song.tracks.get_mut(track as usize) {
                        *t = mix.sanitized();
                        self.rebuild_mix(true, Some(track as usize));
                    }
                }
                Command::NoteOn { pitch, vel, track } => {
                    self.live_note_on(pitch.min(127), vel.clamp(1, 127), track)
                }
                Command::NoteOff { pitch } => self.live_note_off(pitch, None),
                Command::NoteOffTrack { pitch, track } => self.live_note_off(pitch, Some(track)),
                Command::LiveControl {
                    track,
                    number,
                    value,
                } => {
                    if self
                        .track_external
                        .get(track as usize)
                        .copied()
                        .unwrap_or(false)
                    {
                        // The pitch bend is event number 128 on the timeline too.
                        self.send_control(ControlEvent {
                            beat: 0.0,
                            track,
                            number,
                            value,
                        });
                    } else if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.control(number, value);
                    }
                }
                Command::SetTrackExternal { track, external } => {
                    if let Some(slot) = self.track_external.get_mut(track as usize) {
                        let was = std::mem::replace(slot, external);
                        // Notes already out to the instrument end when the track stops using it.
                        if was && !external {
                            let mut i = 0;
                            while i < self.ext_notes.len() {
                                if self.ext_notes[i].track == track {
                                    let e = self.ext_notes.swap_remove(i);
                                    self.send_midi(e.track, false, e.pitch, 0);
                                } else {
                                    i += 1;
                                }
                            }
                        }
                    }
                }
                Command::SetTrackInstrument { track, on } => {
                    let t = track as usize;
                    if let Some(slot) = self.instrument_off.get_mut(t) {
                        *slot = !on;
                    }
                    if !on && t < MAX_TRACKS {
                        // Q18: a note already sounding on that instrument is let go; new ones
                        // are not started (see `trigger` and `live_note_on`).
                        for v in self
                            .voices
                            .iter_mut()
                            .filter(|v| v.active && usize::from(v.track) == t)
                        {
                            v.releasing = true;
                        }
                        for n in self.sf_notes.iter_mut().filter(|n| n.active && n.track == track) {
                            n.released = true;
                        }
                        let mut i = 0;
                        while i < self.ext_notes.len() {
                            if self.ext_notes[i].track == track {
                                let e = self.ext_notes.swap_remove(i);
                                self.send_midi(e.track, false, e.pitch, 0);
                            } else {
                                i += 1;
                            }
                        }
                    }
                }
                Command::SetTrackPatch { track, patch } => {
                    if let Some(slot) = self.track_patch.get_mut(track as usize) {
                        *slot = patch.sanitized();
                    }
                }
                Command::SetTrackSoundFont { track, player } => {
                    let t = track as usize;
                    if t < MAX_TRACKS {
                        self.sf_stop_track(track);
                        let old = std::mem::replace(&mut self.sf[t], player);
                        if let Some(mut old) = old {
                            old.all_notes_off();
                            let _ = self.trash.push(Garbage::SoundFont(old));
                        }
                        self.sf_tracks.retain(|&x| x as usize != t);
                        let live = self.is_live(t);
                        if let Some(p) = self.sf[t].as_mut() {
                            p.set_live(live);
                            self.sf_tracks.push(track);
                        }
                    } else if let Some(p) = player {
                        let _ = self.trash.push(Garbage::SoundFont(p));
                    }
                }
                Command::SetDrumPad {
                    track,
                    pad,
                    settings,
                } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_drum_pad(usize::from(pad), settings);
                    }
                }
                Command::SetSamplerParams { track, params } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_sampler_params(params);
                    }
                }
                Command::SetPianoParams { track, params } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_piano_params(params);
                    }
                }
                Command::SetInserts { track, mut chain } => {
                    let t = track as usize;
                    if t < MAX_TRACKS {
                        chain.set_plugin_block(self.block_for(t));
                        let old = self.chains[t].replace(chain);
                        let _ = self.trash.push(match old {
                            Some(old) => Garbage::Chain(old),
                            None => Garbage::Empty,
                        });
                        self.shown.gain_reduction[t] = 0.0;
                        self.sort_strips();
                    } else {
                        let _ = self.trash.push(Garbage::Chain(chain));
                    }
                }
                Command::SetPdc { track, pdc } => {
                    let t = track as usize;
                    if t < MAX_TRACKS {
                        let _ = self.trash.push(match self.pdc[t].replace(pdc) {
                            Some(old) => Garbage::Pdc(old),
                            None => Garbage::Empty,
                        });
                        self.sort_strips();
                    } else {
                        let _ = self.trash.push(Garbage::Pdc(pdc));
                    }
                }
                Command::SetMasterInserts(mut chain) => {
                    chain.set_plugin_block(PLUGIN_BLOCK);
                    let _ = self.trash.push(match self.master_chain.replace(chain) {
                        Some(old) => Garbage::Chain(old),
                        None => Garbage::Empty,
                    });
                }
                Command::SetConvolver { track, slot, conv } => {
                    let chain = if track == MASTER_TRACK {
                        self.master_chain.as_mut()
                    } else {
                        self.chains.get_mut(track as usize).and_then(|c| c.as_mut())
                    };
                    let fx = chain.and_then(|c| c.fx.get_mut(slot as usize));
                    let old = match fx {
                        Some(fx) => fx.set_convolver(conv),
                        None => conv,
                    };
                    let _ = self.trash.push(Garbage::Convolver(old));
                }
                Command::SetFx {
                    track,
                    slot,
                    params,
                    bypass,
                } => {
                    let chain = if track == MASTER_TRACK {
                        self.master_chain.as_mut()
                    } else {
                        self.chains.get_mut(track as usize).and_then(|c| c.as_mut())
                    };
                    if let Some(fx) = chain.and_then(|c| c.fx.get_mut(slot as usize)) {
                        fx.set(params, bypass);
                    }
                }
                Command::SetLiveTracks { mask } => {
                    if mask != self.live {
                        self.live = mask;
                        self.live_dirty = true;
                    }
                }
                Command::SetRoute { track, route } => {
                    let t = track as usize;
                    if t < MAX_TRACKS {
                        self.routes[t] = route.sanitized();
                        self.bus_top = self.routes.iter().map(Route::top_bus).max().unwrap_or(0);
                        self.sort_strips();
                        self.rebuild_mix(true, Some(t));
                    }
                }
                Command::SetAutomation(lanes) => {
                    let old = std::mem::replace(&mut self.automation, lanes);
                    let _ = self.trash.push(Garbage::Automation(old));
                    self.auto_vol.fill(None);
                    self.auto_pan.fill(None);
                    self.auto_send.fill([None; MAX_SENDS]);
                    self.auto_on.fill(false);
                    self.auto_tracks.clear();
                    // Effect parameters go back to what the user set; the lanes that are
                    // played move them again from the next block.
                    for chain in self.chains.iter_mut().flatten() {
                        chain.restore();
                    }
                    self.auto_any = self.automation.iter().any(|l| l.follow);
                    for lane in self.automation.iter().filter(|l| {
                        l.follow
                            && !matches!(l.target, AutoTarget::Fx { .. } | AutoTarget::Send { .. })
                    }) {
                        let t = lane.track as usize;
                        if t < MAX_TRACKS && !self.auto_on[t] {
                            self.auto_on[t] = true;
                            self.auto_tracks.push(lane.track);
                        }
                    }
                    self.auto_left = 0;
                    self.rebuild_mix(true, None);
                }
                Command::SetTestTone { hz, gain } => {
                    self.test_hz = if hz.is_finite() {
                        hz.clamp(0.0, self.sr * 0.45)
                    } else {
                        0.0
                    };
                    self.test_gain = if gain.is_finite() {
                        gain.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                }
                Command::SetSong(new) => {
                    let old = std::mem::replace(&mut self.song, new);
                    let _ = self.trash.push(Garbage::Song(old));
                    self.rebuild_mix(false, None);
                    self.rebuild_region_gains();
                    let b = self.beat;
                    self.seek(b);
                }
                Command::SetControls(controls) => {
                    let old = std::mem::replace(&mut self.song.controls, controls);
                    let _ = self.trash.push(Garbage::Controls(old));
                    self.next_control = self.song.controls.partition_point(|c| c.beat < self.beat);
                }
                Command::SetNotes(notes) => {
                    let old = std::mem::replace(&mut self.song.notes, notes);
                    let _ = self.trash.push(Garbage::Notes(old));
                    self.next_note = self
                        .song
                        .notes
                        .partition_point(|n| n.start_beat < self.beat);
                }
                Command::SetRegionGains(gains) => {
                    let old = std::mem::replace(&mut self.song.region_gains, gains);
                    let _ = self.trash.push(Garbage::RegionGains(old));
                    self.rebuild_region_gains();
                    if !self.playing {
                        // Set while stopped: the next playback starts at the exact gain.
                        self.settle_region_gains();
                    }
                }
            }
        }
    }

    fn trigger(&mut self, n: NoteEvent) -> usize {
        // Q18: an instrument that is off plays nothing, and the strip's effects still run.
        if self
            .instrument_off
            .get(n.track as usize)
            .copied()
            .unwrap_or(false)
        {
            return 0;
        }
        if self
            .track_external
            .get(n.track as usize)
            .copied()
            .unwrap_or(false)
        {
            // An external instrument makes its own sound.
            self.ext_note_on(n, false);
            return 0;
        }
        let sf_track = n.track.min(MAX_TRACKS as u16 - 1);
        if self.sf.get(sf_track as usize).is_some_and(Option::is_some) {
            self.sf_note_on(sf_track, n.pitch, n.vel, n.end_beat, false);
            return 0;
        }
        // No free voice: steal the first one.
        let idx = self
            .voices
            .iter()
            .position(|v| !v.active)
            .unwrap_or_default();
        let track = n.track.min(MAX_TRACKS as u16 - 1);
        let mut patch = self.track_patch[track as usize];
        let mut base_hz = midi_hz(n.pitch, self.tuning_hz);
        if patch.kit != Kit::None {
            (patch, base_hz) = kit_voice(&patch, n.pitch);
        }
        self.voices[idx] = Voice {
            active: true,
            releasing: false,
            phase_a: 0.0,
            phase_b: 0.0,
            base_hz,
            amp: (n.vel as f32 / 127.0) * 0.18 * patch.gain,
            env: 0.0,
            stage: 0,
            rel_step: 0.0,
            end_beat: n.end_beat,
            track,
            live: false,
            pitch: n.pitch,
            live_left: 0,
            patch,
            filter: Svf::default(),
            vibrato: 0.0,
            noise: 0x9E37_79B9 ^ (n.pitch as u32).wrapping_mul(2_654_435_761) | 1,
            pitch_env: patch.pitch_drop,
            phases: [0.0; 9],
            perc_env: if patch.voice == VoiceKind::DrawbarOrgan && patch.percussion != 0 {
                1.0
            } else {
                0.0
            },
            perc_phase: 0.0,
            perc_ratio: match patch.percussion {
                2 => 2.0,
                3 => 3.0,
                _ => 0.0,
            },
            perc_block: (-(CTRL_BLOCK as f32) / (patch.percussion_decay.max(0.02) * self.sr)).exp(),
            click_env: if patch.voice == VoiceKind::DrawbarOrgan {
                patch.key_click
            } else {
                0.0
            },
            click_block: (-(CTRL_BLOCK as f32) / (0.004 * self.sr)).exp(),
            rotor_phase: 0.0,
            leslie_amp: 1.0,
            ratio_b: 2f32.powf((patch.semi_b + patch.detune_b / 100.0) / 12.0),
            pitch_decay_block: (-(CTRL_BLOCK as f32) / (patch.pitch_decay.max(0.001) * self.sr))
                .exp(),
            ctrl_left: 0,
            dt_a: 0.0,
            dt_b: 0.0,
            filter_f: 0.0,
            filter_damping: Svf::damping(patch.resonance),
            attack_step: 1.0 / (patch.attack.max(0.001) * self.sr),
            decay_step: (1.0 - patch.sustain).max(0.0) / (patch.decay.max(0.001) * self.sr),
        };
        idx
    }

    fn live_note_on(&mut self, pitch: u8, vel: u8, track: u16) {
        // Q18: the keyboard plays nothing on an instrument that is off.
        if self
            .instrument_off
            .get(track as usize)
            .copied()
            .unwrap_or(false)
        {
            return;
        }
        if self
            .track_external
            .get(track as usize)
            .copied()
            .unwrap_or(false)
        {
            self.ext_note_on(
                NoteEvent {
                    start_beat: 0.0,
                    end_beat: f64::MAX,
                    pitch,
                    vel,
                    track,
                },
                true,
            );
            return;
        }
        let sf_track = track.min(MAX_TRACKS as u16 - 1);
        if self.sf.get(sf_track as usize).is_some_and(Option::is_some) {
            self.sf_note_on(sf_track, pitch, vel, f64::MAX, true);
            return;
        }
        let idx = self.trigger(NoteEvent {
            start_beat: 0.0,
            end_beat: f64::MAX,
            pitch,
            vel,
            track,
        });
        // Use the exact slot allocated or stolen, including same-pitch timeline voices.
        let live_left = (4.0 * self.sr) as u32;
        let v = &mut self.voices[idx];
        v.live = true;
        v.live_left = live_left;
    }

    fn live_note_off(&mut self, pitch: u8, track: Option<u16>) {
        let mut i = 0;
        while i < self.ext_notes.len() {
            let e = self.ext_notes[i];
            if e.live && e.pitch == pitch && track.is_none_or(|t| e.track == t) {
                self.ext_notes.swap_remove(i);
                self.send_midi(e.track, false, e.pitch, 0);
            } else {
                i += 1;
            }
        }
        for v in self.voices.iter_mut().filter(|v| {
            v.active && v.live && v.pitch == pitch && track.is_none_or(|t| v.track == t)
        }) {
            v.releasing = true;
        }
        for n in self.sf_notes.iter_mut().filter(|n| {
            n.active && n.live && n.pitch == pitch && track.is_none_or(|t| n.track == t)
        }) {
            n.released = true;
        }
    }

    /// Starts a SoundFont note on `track`, which has a player. A note that finds no free slot
    /// is not played.
    fn sf_note_on(&mut self, track: u16, pitch: u8, vel: u8, end_beat: f64, live: bool) {
        let Some(slot) = self.sf_notes.iter().position(|n| !n.active) else {
            return;
        };
        if let Some(Some(player)) = self.sf.get_mut(track as usize) {
            player.note_on(pitch, vel);
        }
        self.sf_notes[slot] = SfNote {
            active: true,
            track,
            pitch,
            end_beat,
            live,
            live_left: (4.0 * self.sr) as u32,
            released: false,
        };
    }

    /// Ends the SoundFont notes that are due: a timeline note at its end beat (or when the
    /// transport stops), a live note on its `NoteOff` (or after the safety time).
    fn sf_release_due(&mut self) {
        for n in self.sf_notes.iter_mut().filter(|n| n.active) {
            let due = if n.live {
                n.live_left = n.live_left.saturating_sub(1);
                n.live_left == 0 || n.released
            } else {
                n.released || !self.playing || self.beat >= n.end_beat
            };
            if due {
                n.active = false;
                if let Some(Some(player)) = self.sf.get_mut(n.track as usize) {
                    player.note_off(n.pitch);
                }
            }
        }
    }

    /// Stops the SoundFont notes of `track` at once (its instrument is being replaced).
    fn sf_stop_track(&mut self, track: u16) {
        for n in self
            .sf_notes
            .iter_mut()
            .filter(|n| n.active && n.track == track)
        {
            n.active = false;
        }
    }

    /// Adds one frame of every SoundFont instrument to its track's strip.
    fn sf_render(&mut self) {
        for k in 0..self.sf_tracks.len() {
            let t = self.sf_tracks[k] as usize;
            // An instrument nobody can hear is not rendered (its notes are still sent, so it
            // picks up where the song is when it is heard again).
            if !self.track_audible[t] {
                continue;
            }
            let Some(Some(player)) = self.sf.get_mut(t) else {
                continue;
            };
            let (x, y) = player.render();
            // The Quick Sampler window draws this as a playhead over its waveform.
            self.shown.sampler_playhead[t] = player.sampler_playhead().unwrap_or(-1.0);
            if self.track_audible[t] {
                self.in_l[t] += finite_or_zero(x) as f64;
                self.in_r[t] += finite_or_zero(y) as f64;
                if !self.touched[t] {
                    self.touched[t] = true;
                    self.frame_dirty.push(t as u16);
                }
            }
        }
    }

    /// Reads each tap's enabled flag once per callback. A tap that the GUI just opened starts
    /// from a clean ring, so the window shows live audio instead of the previous session's.
    fn refresh_analyzer_taps(&mut self) {
        for slot in 0..self.analyzers.len() {
            let on = self.analyzers[slot].is_enabled();
            let target = if on {
                self.analyzers[slot].target_slot()
            } else {
                None
            };
            if on && (!self.analyzer_on[slot] || target != self.analyzer_target[slot]) {
                self.analyzers[slot].reset();
            }
            self.analyzer_on[slot] = on;
            self.analyzer_target[slot] = target;
        }
    }

    /// How many effects strip `track` has, as the audio thread built them: 0 when the strip
    /// takes the no-chain path (a strip with nothing to run). For tests and diagnostics.
    pub fn strip_fx_len(&self, track: usize) -> usize {
        self.chains
            .get(track)
            .and_then(|c| c.as_ref())
            .map_or(0, |c| c.fx.len())
    }

    /// Whether strip `track` has an instrument player (SoundFont, hosted plug-in, Electric
    /// Piano, Sampler...): what the audio thread actually built. For tests and diagnostics.
    pub fn strip_has_player(&self, track: usize) -> bool {
        self.sf.get(track).is_some_and(|p| p.is_some())
    }

    /// Whether `track`'s instrument is turned on (Q18). For tests and diagnostics.
    pub fn instrument_on(&self, track: usize) -> bool {
        !self.instrument_off.get(track).copied().unwrap_or(false)
    }

    /// Render interleaved stereo (`out.len() == frames * 2`).
    pub fn process(&mut self, out: &mut [f32]) {
        flush_denormals();
        self.drain_commands();
        self.apply_live_blocks(out.len() / 2);
        self.refresh_analyzer_taps();
        // The tempo at the playhead goes to the effects that follow it (the Tape Delay's sync)
        // once per block; a tempo-map change reaches them on the next callback and they glide
        // to the new delay time, so nothing clicks. This is the same `TempoMap` the transport
        // advances by, not a second tempo source.
        let bpm = self.tempo_map.tempo_at(self.beat);
        // The transport every hosted block runs with: the same tempo map and playhead the
        // mixer uses, so a plug-in that follows the host is in time with the song.
        let position = self.tempo_map.position(self.beat);
        crate::plugin::set_transport(crate::plugin::Transport {
            tempo: f64::from(bpm),
            ppq: self.beat,
            bar_start: self.tempo_map.beat_of_bar(position.bar),
            signature_num: position.num,
            signature_den: position.den,
            playing: self.playing,
        });
        for chain in self.chains.iter_mut().flatten() {
            chain.set_tempo(bpm);
        }
        if let Some(chain) = self.master_chain.as_mut() {
            chain.set_tempo(bpm);
        }
        let mut peaks = (0f32, 0f32);
        for c in self.song.clips.iter_mut() {
            c.service();
        }
        self.track_pk_l.fill(0.0);
        self.track_pk_r.fill(0.0);
        self.track_sq_l.fill(0.0);
        self.track_sq_r.fill(0.0);
        self.track_lr.fill(0.0);
        if let Some(feed) = self.input.as_mut() {
            feed.trim(self.monitor_count > 0);
        }

        let frames = out.len() / 2;
        let mut at = 0;
        while at < frames {
            let n = self.next_batch(frames - at);
            self.process_batch(&mut out[at * 2..(at + n) * 2], &mut peaks);
            at += n;
        }
        let (pk_l, pk_r) = peaks;
        let mut underruns = 0;
        let (mut mid_gaps, mut seek_gaps, mut worst_gap, mut repositions) = (0, 0, 0, 0);
        for c in self.song.clips.iter_mut() {
            underruns += std::mem::take(&mut c.underruns).min(1);
            let (mid, seek, worst, reps) = c.take_gap_report();
            mid_gaps += mid;
            seek_gaps += seek;
            worst_gap = worst_gap.max(worst);
            repositions += reps;
        }
        if underruns > 0 {
            self.shared
                .underruns
                .fetch_add(underruns, Ordering::Relaxed);
            self.shared.starve_callbacks.fetch_add(1, Ordering::Relaxed);
        }
        if mid_gaps > 0 {
            self.shared
                .mid_stream_gaps
                .fetch_add(mid_gaps, Ordering::Relaxed);
        }
        if seek_gaps > 0 {
            self.shared
                .seek_gaps
                .fetch_add(seek_gaps, Ordering::Relaxed);
        }
        if worst_gap > 0 {
            self.shared
                .worst_gap_frames
                .fetch_max(worst_gap, Ordering::Relaxed);
        }
        if repositions > 0 {
            self.shared
                .repositions
                .fetch_add(repositions, Ordering::Relaxed);
        }
        let shown = &mut self.shown;
        shown.position_beats = self.beat;
        shown.playing = self.playing;
        // Peak with simple decay so the UI meter does not flicker between callbacks.
        let (ol, or) = shown.peaks;
        shown.peaks = (decayed_peak(pk_l, ol), decayed_peak(pk_r, or));
        let rms_frames = (out.len() / 2).max(1) as f64;
        for (t, (l, r)) in shown.track_peaks.iter_mut().enumerate() {
            *l = decayed_peak(self.track_pk_l[t], *l);
            *r = decayed_peak(self.track_pk_r[t], *r);
            shown.track_rms[t] = (
                (self.track_sq_l[t] / rms_frames).sqrt() as f32,
                (self.track_sq_r[t] / rms_frames).sqrt() as f32,
            );
            // Width = 1 - correlation; a side that is silent (hard-panned mono) counts as mono.
            let (sl, sr) = (self.track_sq_l[t], self.track_sq_r[t]);
            let width = if sl > 1e-12 && sr > 1e-12 {
                (1.0 - self.track_lr[t] / (sl * sr).sqrt()).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            // Smoothed a little, as the peaks are, so the picture does not flicker.
            shown.track_width[t] = shown.track_width[t] * 0.8 + width * 0.2;
        }
        for &t in self.complex.iter().chain(self.aux.iter()) {
            let t = t as usize;
            shown.gain_reduction[t] = self.chains[t].as_ref().map_or(0.0, |c| c.reduction_db());
            shown.fx_input[t] = self.chains[t].as_ref().map_or(0.0, |c| c.input_level());
        }
        shown.master_reduction = self.master_chain.as_ref().map_or(0.0, |c| c.reduction_db());
        shown.master_fx_input = self.master_chain.as_ref().map_or(0.0, |c| c.input_level());
        *self.state.input() = *shown;
        self.state.publish();
    }

    /// How many frames the next batch takes: the rest of the callback, never more than
    /// [`BATCH_FRAMES`], and never across an Automation update, so a whole batch sees one set
    /// of automated parameter values, exactly as the per-sample loop did between two updates.
    fn next_batch(&self, remaining: usize) -> usize {
        // Automation does not end a batch: its updates are marks inside it (`auto_marks`), so the
        // chains still get the whole block (and the strip pool can take it).
        remaining.min(BATCH_FRAMES).max(1)
    }

    /// One batch: sources per frame, the complex strips' effects a block at a time, the mix per
    /// frame, the master effects a block at a time, then the fader, the meters and the bounce.
    fn process_batch(&mut self, out: &mut [f32], peaks: &mut (f32, f32)) {
        let frames = out.len() / 2;
        debug_assert!(frames > 0 && frames <= BATCH_FRAMES);
        self.aux_batch_nanos.set(0);
        let started = std::time::Instant::now();
        self.source_pass(frames);
        if self.auto_fx.len() > 1 {
            self.auto_fx.sort_unstable_by_key(|e| (e.t, e.frame));
        }
        let source_nanos = started.elapsed().as_nanos() as u64;
        self.chain_pass(frames);
        let chain_nanos = started.elapsed().as_nanos() as u64 - source_nanos;
        self.mix_pass(frames);
        let mix_nanos = started.elapsed().as_nanos() as u64 - source_nanos - chain_nanos;
        self.master_pass(frames);
        let master_nanos =
            started.elapsed().as_nanos() as u64 - source_nanos - chain_nanos - mix_nanos;
        self.write_pass(out, peaks);
        let _ = started;
        self.shared
            .source_nanos
            .fetch_add(source_nanos, Ordering::Relaxed);
        self.shared
            .chain_nanos
            .fetch_add(chain_nanos, Ordering::Relaxed);
        self.shared
            .mix_nanos
            .fetch_add(mix_nanos.saturating_sub(self.aux_batch_nanos.get()), Ordering::Relaxed);
        self.shared
            .aux_nanos
            .fetch_add(self.aux_batch_nanos.get(), Ordering::Relaxed);
        self.shared
            .master_nanos
            .fetch_add(master_nanos, Ordering::Relaxed);
        for k in 0..self.rows_used.len() {
            let t = self.rows_used[k] as usize;
            self.rows_ready[t] = false;
        }
        self.rows_used.clear();
    }

    /// Zeroes strip `t`'s whole row for this batch and remembers that it was done.
    fn clear_row(&mut self, t: usize, frames: usize) {
        let base = t * BATCH_FRAMES;
        self.src_l[base..base + frames].fill(0.0);
        self.src_r[base..base + frames].fill(0.0);
        self.rows_ready[t] = true;
        self.rows_used.push(t as u16);
    }

    /// The per-sample half of the old frame loop: transport, notes, voices, clips, the live
    /// input, region gains, the test tone, the click. Each frame's strip sources land in the
    /// strips' rows of `src_l`/`src_r`; the effects and the mix run over the batch afterwards.
    fn source_pass(&mut self, frames: usize) {
        self.frame_dirty.clear();
        self.frame_dirty_at[0] = 0;
        // The chains read every frame of their rows, so those rows start at zero.
        for k in 0..self.complex.len() {
            let t = self.complex[k] as usize;
            self.clear_row(t, frames);
        }
        for k in 0..self.aux.len() {
            let t = self.aux[k] as usize;
            self.clear_row(t, frames);
        }
        self.auto_marks.clear();
        self.auto_mark_next = 0;
        self.auto_fx.clear();
        let frame_secs = 1.0 / self.sr as f64;
        // A region gain that changes (dragging it, or the playhead crossing into a region)
        // ramps over 5 ms like a fader; a seek settles the ramps instead (see `seek`).
        let rgn_ramp_samples = (self.sr * 0.005).round().max(1.0) as u32;
        for i in 0..frames {
            if self.auto_any {
                if self.auto_left == 0 {
                    self.mark_automation(i);
                    self.auto_left = AUTO_BLOCK;
                }
                self.auto_left -= 1;
            }
            if self.counting {
                self.tick_count_in();
            }
            let sample_beat = self.beat;
            if self.playing {
                while let Some(n) = self.song.notes.get(self.next_note).copied() {
                    if n.start_beat > self.beat {
                        break;
                    }
                    self.next_note += 1;
                    if n.end_beat > self.beat {
                        self.trigger(n);
                    }
                }
                while let Some(c) = self.song.controls.get(self.next_control).copied() {
                    if c.beat > self.beat {
                        break;
                    }
                    self.next_control += 1;
                    self.send_control(c);
                }
                for c in self.song.clips.iter_mut() {
                    if let Some((cl, cr)) = c.tick() {
                        let t = (c.track as usize).min(MAX_TRACKS - 1);
                        if self.track_audible[t] {
                            let edit_gain = c.envelope(sample_beat, c.end_beat);
                            self.in_l[t] += (cl * edit_gain) as f64;
                            self.in_r[t] += (cr * edit_gain) as f64;
                            if !self.touched[t] {
                                self.touched[t] = true;
                                self.frame_dirty.push(t as u16);
                            }
                        }
                    }
                }
            }
            if !self.ext_notes.is_empty() {
                self.release_ext_notes(false);
            }
            if self.monitor_count > 0 {
                self.hear_input();
            }
            if !self.sf_tracks.is_empty() {
                self.sf_release_due();
            }
            for v in self.voices.iter_mut().filter(|v| v.active) {
                if v.live {
                    v.live_left = v.live_left.saturating_sub(1);
                    if v.live_left == 0 {
                        v.releasing = true;
                    }
                } else if self.beat >= v.end_beat || !self.playing {
                    v.releasing = true;
                }
                let sr = self.sr;
                if v.releasing && v.stage != 3 {
                    v.stage = 3;
                    v.rel_step = v.env / (v.patch.release.max(0.002) * sr);
                }
                let pt = &v.patch;
                match v.stage {
                    0 => {
                        v.env += v.attack_step;
                        if v.env >= 1.0 {
                            v.env = 1.0;
                            v.stage = 1;
                        }
                    }
                    1 => {
                        v.env -= v.decay_step;
                        if v.env <= pt.sustain {
                            v.env = pt.sustain;
                            v.stage = 2;
                        }
                    }
                    2 => {}
                    _ => {
                        v.env -= v.rel_step;
                        if v.env <= 0.0 {
                            v.active = false;
                            continue;
                        }
                    }
                }
                let organ = pt.voice == VoiceKind::DrawbarOrgan;
                let filtered = !organ && (pt.cutoff < 19_000.0 || pt.highpass);
                if v.ctrl_left == 0 {
                    v.ctrl_left = CTRL_BLOCK;
                    let vib = if pt.vibrato_cents != 0.0 {
                        v.vibrato = (v.vibrato + pt.vibrato_hz * CTRL_BLOCK as f32 / sr).fract();
                        (v.vibrato * std::f32::consts::TAU).sin() * pt.vibrato_cents / 1200.0
                    } else {
                        0.0
                    };
                    // The Leslie is an amplitude and pitch modulation of the organ; it is
                    // computed with the other control-rate values and held for the block.
                    let leslie = if organ && pt.leslie > 0 {
                        v.rotor_phase = wrap_phase(
                            v.rotor_phase + leslie_hz(pt.leslie) * CTRL_BLOCK as f32 / sr,
                        );
                        let s = (v.rotor_phase * std::f32::consts::TAU).sin();
                        v.leslie_amp = 1.0 + pt.leslie_depth * 0.25 * s;
                        pt.leslie_depth * 12.0 * s / 1200.0
                    } else {
                        v.leslie_amp = 1.0;
                        0.0
                    };
                    // Percussion and key click fade out; at control rate that is smooth.
                    v.perc_env *= v.perc_block;
                    v.click_env *= v.click_block;
                    if v.perc_env < 1e-6 {
                        v.perc_env = 0.0;
                    }
                    if v.click_env < 1e-6 {
                        v.click_env = 0.0;
                    }
                    let bend = v.pitch_env / 12.0 + vib + leslie;
                    let mul = if bend == 0.0 { 1.0 } else { 2f32.powf(bend) };
                    if pt.pitch_drop != 0.0 {
                        v.pitch_env *= v.pitch_decay_block;
                    }
                    v.dt_a = v.base_hz * mul / sr;
                    v.dt_b = v.dt_a * v.ratio_b;
                    if filtered {
                        let fc = if pt.filter_env == 0.0 {
                            pt.cutoff
                        } else {
                            pt.cutoff * 2f32.powf(pt.filter_env * v.env * 4.0)
                        };
                        v.filter_f =
                            Svf::coefficient(fc, sr).min(Svf::max_coefficient(v.filter_damping));
                    }
                }
                v.ctrl_left -= 1;
                let (dt_a, dt_b) = (v.dt_a, v.dt_b);
                v.phase_a = wrap_phase(v.phase_a + dt_a);
                v.phase_b = wrap_phase(v.phase_b + dt_b);
                let mut x = if organ {
                    // Nine sine drawbars at their harmonic ratios.
                    let mut sum = 0.0;
                    for (i, phase) in v.phases.iter_mut().enumerate() {
                        *phase = wrap_phase(*phase + dt_a * DRAWBAR_RATIOS[i]);
                        sum += (*phase * std::f32::consts::TAU).sin()
                            * (pt.drawbars[i].min(8) as f32 / 8.0);
                    }
                    let mut x = sum * 0.2;
                    if v.perc_env > 0.0 {
                        v.perc_phase = wrap_phase(v.perc_phase + dt_a * v.perc_ratio);
                        x += (v.perc_phase * std::f32::consts::TAU).sin()
                            * v.perc_env
                            * pt.percussion_level;
                    }
                    if v.click_env > 0.0 {
                        v.noise ^= v.noise << 13;
                        v.noise ^= v.noise >> 17;
                        v.noise ^= v.noise << 5;
                        x += ((v.noise as f32 / u32::MAX as f32) * 2.0 - 1.0) * v.click_env * 0.3;
                    }
                    x * v.leslie_amp
                } else {
                    let mut x = osc(pt.wave_a, v.phase_a, dt_a, pt.pulse_width) * pt.level_a
                        + osc(pt.wave_b, v.phase_b, dt_b, pt.pulse_width) * pt.level_b;
                    if pt.noise > 0.0 {
                        v.noise ^= v.noise << 13;
                        v.noise ^= v.noise >> 17;
                        v.noise ^= v.noise << 5;
                        x += ((v.noise as f32 / u32::MAX as f32) * 2.0 - 1.0) * pt.noise;
                    }
                    x
                };
                if filtered {
                    let (low, high) = v.filter.tick(x, v.filter_f, v.filter_damping);
                    x = if pt.highpass { high } else { low };
                }
                // Last line of defence: a voice that ever goes NaN or infinite is silenced for
                // that sample and its filter reset, instead of poisoning the mix and meters.
                if !x.is_finite() {
                    v.filter = Svf::default();
                    x = 0.0;
                }
                let t = v.track as usize;
                if self.track_audible[t] {
                    let x = finite_or_zero(x * v.amp * v.env);
                    self.in_l[t] += x as f64;
                    self.in_r[t] += x as f64;
                    if !self.touched[t] {
                        self.touched[t] = true;
                        self.frame_dirty.push(t as u16);
                    }
                }
            }
            self.sf_render();
            // A MIDI/instrument region's gain is a gain on the track's sound for the region's
            // span: applied to the summed instrument output, before the inserts and fader.
            if !self.rgn_tracks.is_empty() {
                self.apply_region_gains(sample_beat, rgn_ramp_samples);
            }
            // This frame's strip sources, then the per-frame sums are free again. The
            // buffers hold one batch, so a strip's chain can run a block in one call.
            let start = self.frame_dirty_at[i] as usize;
            let end = self.frame_dirty.len();
            for k in start..end {
                let t = self.frame_dirty[k] as usize;
                if !self.rows_ready[t] {
                    self.clear_row(t, frames);
                }
                let at = t * BATCH_FRAMES + i;
                self.src_l[at] = self.in_l[t];
                self.src_r[at] = self.in_r[t];
                self.in_l[t] = 0.0;
                self.in_r[t] = 0.0;
                self.touched[t] = false;
            }
            self.frame_dirty_at[i + 1] = self.frame_dirty.len() as u32;
            // The test tone and the click belong to this frame, but are added after every
            // strip (as they always were), so they are made here and mixed later.
            let mut tone = 0.0f32;
            if self.test_hz > 0.0 {
                self.test_phase += self.test_hz / self.sr;
                if self.test_phase >= 1.0 {
                    self.test_phase -= 1.0;
                }
                tone = (self.test_phase * std::f32::consts::TAU).sin() * self.test_gain;
            }
            let mut click = 0.0f32;
            if self.click_remaining > 0 {
                self.click_remaining -= 1;
                self.click_phase += self.click_freq / self.sr;
                let env = self.click_remaining as f32 / (0.03 * self.sr);
                click = (self.click_phase * std::f32::consts::TAU).sin() * env * self.click_gain;
            }
            self.tone[i] = tone as f64;
            self.click[i] = click as f64;
            // Render events at the current sample position, then advance to the next one.
            if self.playing {
                let prev = self.beat;
                self.beat = self.tempo_map.advance(prev, frame_secs);
                if self.mtc.is_on() {
                    self.mtc_secs += frame_secs;
                    let frames = self.mtc_frames();
                    let tx = &mut self.mtc_out;
                    self.mtc.tick(frames, |m| {
                        let _ = tx.push(m);
                    });
                }
                if let Some((s, e)) = self.cycle {
                    if self.beat >= e {
                        let start = self.tempo_map.seconds_at(s);
                        let end = self.tempo_map.seconds_at(e);
                        let duration = end - start;
                        if duration > 0.0 {
                            let excess = self.tempo_map.seconds_at(self.beat) - end;
                            let wrapped =
                                self.tempo_map.beat_at(start + excess.rem_euclid(duration));
                            self.seek(wrapped);
                            // A fractional-sample wrap must still trigger notes at cycle start.
                            self.next_note = self.song.notes.partition_point(|n| n.start_beat < s);
                            self.next_control = self.song.controls.partition_point(|c| c.beat < s);
                        }
                    }
                }
                // MIDI Clock: a Timing Clock message for every 1/24 of a beat the playhead crosses
                // (a jump is resynced by `seek`).
                let now = tick_index(self.beat);
                let mut sent = 0;
                while self.clock_tick < now && sent < 24 {
                    self.clock_tick += 1;
                    sent += 1;
                    self.clock_send(ClockMessage::Tick);
                }
                if self.clock_tick < now {
                    self.clock_tick = now;
                }
                if self.metronome {
                    let (a, b) = (
                        self.tempo_map.position(prev),
                        self.tempo_map.position(self.beat),
                    );
                    if (a.bar, a.beat) != (b.bar, b.beat) {
                        self.click_remaining = (0.03 * self.sr) as u32;
                        self.click_phase = 0.0;
                        self.click_freq = if b.beat == 0 && self.click_accent {
                            1500.0
                        } else {
                            1000.0
                        };
                    }
                }
            }
            self.frame_dirty_at[frames] = self.frame_dirty.len() as u32;
        }
    }

    /// Strip `t`'s automated parameter changes in this batch (`auto_fx` is sorted by strip).
    fn strip_events(&self, t: usize) -> (usize, usize) {
        if self.auto_fx.is_empty() {
            return (0, 0);
        }
        let lo = self.auto_fx.partition_point(|e| (e.t as usize) < t);
        let hi = self.auto_fx.partition_point(|e| (e.t as usize) <= t);
        (lo, hi)
    }

    /// The complex strips' effects a block at a time. The chain already works on blocks
    /// ([`Chain::process_block`]); the delay compensation `before` the fader is a per-sample
    /// line and runs here in sample order, then the result is what the mix folds.
    /// Which complex strips sleep this batch: silent input and long-silent output.
    fn plan_sleep(&mut self, frames: usize) {
        for k in 0..self.complex.len() {
            let t = self.complex[k] as usize;
            let base = t * BATCH_FRAMES;
            let silent_in = self.src_l[base..base + frames]
                .iter()
                .chain(self.src_r[base..base + frames].iter())
                .all(|x| x.abs() < SILENCE);
            self.asleep[t] = silent_in && self.quiet_frames[t] >= QUIET_FRAMES && !self.analyzer_on[t];
            if !silent_in {
                self.quiet_frames[t] = 0;
            }
        }
    }

    /// After the chains ran: a strip whose input was silent and whose output was silent this
    /// batch counts towards sleeping.
    fn note_quiet(&mut self, frames: usize) {
        for k in 0..self.complex.len() {
            let t = self.complex[k] as usize;
            if self.asleep[t] {
                continue;
            }
            let base = t * BATCH_FRAMES;
            let silent_out = self.src_l[base..base + frames]
                .iter()
                .chain(self.src_r[base..base + frames].iter())
                .all(|x| x.abs() < SILENCE);
            // `plan_sleep` zeroed the count on loud input; silent output keeps counting.
            if silent_out {
                self.quiet_frames[t] = self.quiet_frames[t].saturating_add(frames as u32);
            } else {
                self.quiet_frames[t] = 0;
            }
        }
    }

    fn chain_pass(&mut self, frames: usize) {
        self.plan_sleep(frames);
        self.chain_pass_inner(frames);
        self.note_quiet(frames);
    }

    fn chain_pass_inner(&mut self, frames: usize) {
        // An open analyzer taps its strip per sample on the audio thread; every other strip
        // still goes to the pool (a plug-in window open no longer makes the mix single-core).
        if self.pool.is_some() && frames >= PARALLEL_MIN_FRAMES && self.complex.len() >= 2 {
            for k in 0..self.complex.len() {
                let t = self.complex[k] as usize;
                if self.analyzer_on[t] {
                    self.chain_strip(t, frames);
                }
            }
            self.chain_pass_parallel(frames);
            return;
        }
        for k in 0..self.complex.len() {
            let t = self.complex[k] as usize;
            // A strip nobody can hear (muted, or another track soloed) costs nothing: its
            // chain is not run. That is what makes Solo light, as in Logic.
            if self.track_audible[t] && !self.asleep[t] {
                self.chain_strip(t, frames);
            }
        }
    }

    /// One complex strip's block on this thread: its chain (per sample with an open analyzer),
    /// its `before` compensation, back into its row.
    fn chain_strip(&mut self, t: usize, frames: usize) {
        let base = t * BATCH_FRAMES;
        for i in 0..frames {
            self.chain_l[i] = self.src_l[base + i] as f32;
            self.chain_r[i] = self.src_r[base + i] as f32;
        }
        let (lo, hi) = self.strip_events(t);
        if let Some(chain) = self.chains[t].as_mut() {
            let events = &self.auto_fx[lo..hi];
            if self.analyzer_on[t] {
                // An open analyzer needs the effect's own input and output per sample.
                let target = self.analyzer_target[t];
                let mut k = 0;
                for i in 0..frames {
                    while k < events.len() && events[k].frame as usize <= i {
                        let e = events[k];
                        chain.set_param_norm(e.slot as usize, e.param as usize, e.v);
                        k += 1;
                    }
                    let tap = Some(&mut self.analyzers[t]);
                    let (l, r) = process_chain(chain, self.chain_l[i], self.chain_r[i], target, tap);
                    self.chain_l[i] = l;
                    self.chain_r[i] = r;
                }
            } else {
                process_segmented(chain, events, &mut self.chain_l[..frames], &mut self.chain_r[..frames]);
            }
        }
        if let Some(pdc) = self.pdc[t].as_mut() {
            for i in 0..frames {
                let (l, r) = pdc.delay_before(self.chain_l[i], self.chain_r[i]);
                self.chain_l[i] = l;
                self.chain_r[i] = r;
            }
        }
        for i in 0..frames {
            self.src_l[base + i] = self.chain_l[i] as f64;
            self.src_r[base + i] = self.chain_r[i] as f64;
        }
    }

    /// The strips, in the order the mix has always summed them: the plain strips in touch
    /// order, then the complex strips, then the Aux strips (now that the buses are full).
    fn mix_pass(&mut self, frames: usize) {
        for i in 0..frames {
            // An automation point at this frame: where a batch used to start.
            if let Some(&(f, beat)) = self.auto_marks.get(self.auto_mark_next) {
                if f as usize == i {
                    self.auto_mark_next += 1;
                    self.update_automation(beat);
                    // The Aux strips run their chains here, per frame: their parameter
                    // changes land at the same frame.
                    if !self.aux.is_empty() {
                        for k in 0..self.auto_fx.len() {
                            let e = self.auto_fx[k];
                            let t = e.t as usize;
                            if e.frame as usize == i && self.strip_kind[t] == 2 {
                                if let Some(chain) = self.chains[t].as_mut() {
                                    chain.set_param_norm(e.slot as usize, e.param as usize, e.v);
                                }
                            }
                        }
                    }
                }
            }
            // Advance once per track/sample, not once per voice or overlapping audio clip.
            if self.mix_ramp_remaining > 0 {
                for t in 0..MAX_TRACKS {
                    if !self.auto_on[t] {
                        self.track_gain_l[t] = self.track_ramp_l[t].next();
                        self.track_gain_r[t] = self.track_ramp_r[t].next();
                    }
                }
                self.mix_ramp_remaining -= 1;
            }
            if self.auto_any {
                for k in 0..self.auto_tracks.len() {
                    let t = self.auto_tracks[k] as usize;
                    self.track_gain_l[t] = self.track_ramp_l[t].next();
                    self.track_gain_r[t] = self.track_ramp_r[t].next();
                }
            }
            let mut out = (0f64, 0f64);
            let start = self.frame_dirty_at[i] as usize;
            let end = self.frame_dirty_at[i + 1] as usize;
            for k in start..end {
                let t = self.frame_dirty[k] as usize;
                if self.strip_kind[t] == 0 {
                    self.mix_plain(t, i, &mut out);
                }
            }
            for k in 0..self.complex.len() {
                let t = self.complex[k] as usize;
                // An asleep strip's row is silent and its tails have died: nothing to mix.
                if !self.asleep[t] {
                    self.mix_complex(t, i, &mut out);
                }
            }
            if !self.aux.is_empty() {
                let aux_started = std::time::Instant::now();
                for k in 0..self.aux.len() {
                    let t = self.aux[k] as usize;
                    let at = t * BATCH_FRAMES + i;
                    let (xl, xr) = (self.src_l[at], self.src_r[at]);
                    self.run_strip(t, xl, xr, &mut out);
                }
                let spent = aux_started.elapsed().as_nanos() as u64;
                self.aux_batch_nanos.set(self.aux_batch_nanos.get() + spent);
            }
            if !self.aux.is_empty() || !self.complex.is_empty() {
                self.bus_l[..self.bus_top].fill(0.0);
                self.bus_r[..self.bus_top].fill(0.0);
            }
            let (mut l, mut r) = out;
            l += self.tone[i];
            r += self.tone[i];
            l += self.click[i];
            r += self.click[i];
            self.mix_l[i] = l;
            self.mix_r[i] = r;
        }
    }

    /// A strip with no effects, its fader and meters in the mix. Its source is already 64-bit.
    #[inline]
    fn mix_plain(&mut self, t: usize, i: usize, out: &mut (f64, f64)) {
        let at = t * BATCH_FRAMES + i;
        let (yl, yr) = fold_mono(
            self.routes[t].format,
            self.src_l[at] * self.track_gain_l[t] as f64,
            self.src_r[at] * self.track_gain_r[t] as f64,
        );
        out.0 += yl;
        out.1 += yr;
        self.track_pk_l[t] = self.track_pk_l[t].max(yl.abs() as f32);
        self.track_pk_r[t] = self.track_pk_r[t].max(yr.abs() as f32);
        self.track_sq_l[t] += yl * yl;
        self.track_sq_r[t] += yr * yr;
        self.track_lr[t] += yl * yr;
    }

    /// A complex strip at one frame: its chain output is already in its row (and delay
    /// compensated `before`), so the fold, the sends, the fader, the meters and the `after`
    /// compensation are all that is left.
    #[inline]
    fn mix_complex(&mut self, t: usize, i: usize, out: &mut (f64, f64)) {
        let at = t * BATCH_FRAMES + i;
        let (xl, xr) = (self.src_l[at], self.src_r[at]);
        self.mix_after(t, xl, xr, out);
    }

    /// The master effects a block at a time over the batch's mix. Without a master chain the
    /// mix stays 64-bit, as it always did.
    fn master_pass(&mut self, frames: usize) {
        let Some(chain) = self.master_chain.as_mut() else {
            return;
        };
        for i in 0..frames {
            self.chain_l[i] = finite_or_zero(self.mix_l[i] as f32);
            self.chain_r[i] = finite_or_zero(self.mix_r[i] as f32);
        }
        if self.analyzer_on[MAX_TRACKS] {
            let target = self.analyzer_target[MAX_TRACKS];
            for i in 0..frames {
                let tap = if self.analyzer_on[MAX_TRACKS] {
                    Some(&mut self.analyzers[MAX_TRACKS])
                } else {
                    None
                };
                let (l, r) = process_chain(chain, self.chain_l[i], self.chain_r[i], target, tap);
                self.chain_l[i] = l;
                self.chain_r[i] = r;
            }
        } else {
            chain.process_block(&mut self.chain_l[..frames], &mut self.chain_r[..frames]);
        }
        for i in 0..frames {
            self.mix_l[i] = self.chain_l[i] as f64;
            self.mix_r[i] = self.chain_r[i] as f64;
        }
    }

    /// The master fader, the Stereo Out's format, the output clamp, the meters and the bounce.
    fn write_pass(&mut self, out: &mut [f32], peaks: &mut (f32, f32)) {
        for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let master = self.master.next() as f64;
            // The Stereo Out's format (Q28) folds the whole mix here, before the meters and the
            // bounce, so both carry what leaves the app; a track's own format is independent.
            let (l, r) = fold_mono(
                self.master_format,
                self.mix_l[i] * master,
                self.mix_r[i] * master,
            );
            // `clamp` lets NaN through, so a non-finite sum becomes silence first.
            let l = finite_or_zero(l as f32).clamp(-1.0, 1.0);
            let r = finite_or_zero(r as f32).clamp(-1.0, 1.0);
            peaks.0 = peaks.0.max(l.abs());
            peaks.1 = peaks.1.max(r.abs());
            frame[0] = l;
            frame[1] = r;
            // A bounce gets exactly what is heard: the mix after the master effects and fader.
            if let Some(capture) = self.capture.as_mut() {
                if capture.frames.push([l, r]).is_err() {
                    capture.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

}

impl Drop for EngineCore {
    fn drop(&mut self) {
        self.stop_workers();
    }
}

/// Treats the smallest floating-point numbers as zero on this thread. A decaying reverb or filter
/// tail would otherwise reach them, where every operation can take many times as long, and nobody
/// can hear them. Other processors keep their usual behaviour.
#[inline]
fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: only sets the flush-to-zero and denormals-are-zero bits of this thread's control word.
    #[allow(deprecated)]
    unsafe {
        use std::arch::x86_64::{_mm_getcsr, _mm_setcsr};
        _mm_setcsr(_mm_getcsr() | 0x8040);
    }
}

/// The Mono fold: both channels carry the mean of the strip's pair, so the signal sits centred.
/// Stereo passes the pair untouched.
fn fold_mono(format: ChannelFormat, l: f64, r: f64) -> (f64, f64) {
    match format {
        ChannelFormat::Mono => {
            let m = (l + r) * 0.5;
            (m, m)
        }
        ChannelFormat::Stereo => (l, r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind};

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn denormals_become_zero_on_the_audio_thread() {
        use std::hint::black_box;
        // Its own thread: the setting belongs to the thread and stays on it.
        let thread = std::thread::spawn(|| {
            let tiny = black_box(1e-40f32);
            assert!(tiny * black_box(1.0) != 0.0, "a denormal before");
            flush_denormals();
            assert_eq!(tiny * black_box(1.0), 0.0, "zero after");
        });
        assert!(thread.join().is_ok());
    }

    fn rig() -> (EngineCore, Producer<Command>, StateReader) {
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let (gtx, _grx) = rtrb::RingBuffer::new(8);
        let mut core = EngineCore::new(48_000, rx, gtx, Arc::new(Shared::new()));
        let Some(state) = core.take_state_reader() else {
            panic!("one reader");
        };
        (core, tx, state)
    }

    fn note(start: f64, end: f64) -> NoteEvent {
        NoteEvent {
            start_beat: start,
            end_beat: end,
            pitch: 69,
            vel: 100,
            track: 0,
        }
    }

    #[test]
    fn clip_fade_timing_refreshes_after_tempo_and_song_changes_without_allocating() {
        let (mut core, mut tx, _) = rig();
        let (mut producer, consumer) = rtrb::RingBuffer::new(8);
        let clip = AudioClip::new(
            0,
            4.0,
            48_000,
            ClipEdit {
                fade_out_beats: 1.0,
                fade_curve: FadeCurve::Linear,
                ..ClipEdit::default()
            },
            consumer,
            Arc::new(ClipShared::default()),
        );
        let song = Song::new(vec![], vec![TrackMix::default()]).with_clips(vec![clip]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());

        for (bpm, expected_end, expected_sample) in
            [(120.0, 6.0, 0.8), (60.0, 5.0, 0.4), (180.0, 7.0, 0.8)]
        {
            assert!(tx
                .push(Command::SetTempoMap(Box::new(TempoMap::constant(
                    bpm,
                    (4, 4)
                ))))
                .is_ok());
            assert!(tx.push(Command::SetPosition { beat: 4.5 }).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            assert_no_alloc::assert_no_alloc(|| core.process(&mut []));
            let clip = &core.song.clips[0];
            assert!((clip.end_beat - expected_end).abs() < 1e-12);
            assert!(producer
                .push(Block {
                    gen: clip.gen,
                    start: clip.pos as u64,
                    frames: 1024,
                    data: [1.0; 2048],
                })
                .is_ok());
            let mut out = [0.0; 2];
            assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
            assert!(out.iter().all(|s| (*s - expected_sample).abs() < 1e-6));
        }

        let (_producer, consumer) = rtrb::RingBuffer::new(8);
        let replacement = AudioClip::new(
            0,
            8.0,
            96_000,
            ClipEdit::default(),
            consumer,
            Arc::new(ClipShared::default()),
        );
        assert!(tx
            .push(Command::SetSong(Box::new(
                Song::default().with_clips(vec![replacement]),
            )))
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| core.process(&mut []));
        assert!((core.song.clips[0].end_beat - 14.0).abs() < 1e-12);
    }

    #[test]
    fn a_clip_gain_of_minus_six_db_halves_the_level_before_the_fades() {
        let (mut core, mut tx, _) = rig();
        let (mut producer, consumer) = rtrb::RingBuffer::new(8);
        // -6.0206 dB is exactly half the amplitude; a linear fade in over one beat is half
        // way through at beat 0.5, so the two together are a quarter of the sample.
        let clip = AudioClip::new(
            0,
            0.0,
            48_000,
            ClipEdit {
                gain_db: -6.0206,
                fade_in_beats: 1.0,
                fade_curve: FadeCurve::Linear,
                ..ClipEdit::default()
            },
            consumer,
            Arc::new(ClipShared::default()),
        );
        let song = Song::new(vec![], vec![TrackMix::default()]).with_clips(vec![clip]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        // The Stereo Out fader starts at 0.8; put it at unity so the clip is what is measured.
        assert!(tx.push(Command::SetMasterGain { linear: 1.0 }).is_ok());
        assert!(tx.push(Command::SetPosition { beat: 0.5 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        assert_no_alloc::assert_no_alloc(|| core.process(&mut []));
        let clip = &core.song.clips[0];
        assert!(producer
            .push(Block {
                gen: clip.gen,
                start: clip.pos as u64,
                frames: 1024,
                data: [1.0; 2048],
            })
            .is_ok());
        let mut out = [0.0; 2];
        assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
        for s in out {
            assert!(
                (s - 0.25).abs() < 2e-3,
                "sample {s}, not a quarter of full scale"
            );
        }
        // The same clip at 0 dB is half way through its fade: 0.5.
        let (mut producer, consumer) = rtrb::RingBuffer::new(8);
        let clip = AudioClip::new(
            0,
            0.0,
            48_000,
            ClipEdit {
                fade_in_beats: 1.0,
                fade_curve: FadeCurve::Linear,
                ..ClipEdit::default()
            },
            consumer,
            Arc::new(ClipShared::default()),
        );
        let song = Song::new(vec![], vec![TrackMix::default()]).with_clips(vec![clip]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert_no_alloc::assert_no_alloc(|| core.process(&mut []));
        let clip = &core.song.clips[0];
        assert!(producer
            .push(Block {
                gen: clip.gen,
                start: clip.pos as u64,
                frames: 1024,
                data: [1.0; 2048],
            })
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
        for s in out {
            assert!((s - 0.5).abs() < 2e-3, "sample {s} at unity gain");
        }
    }

    #[test]
    fn fade_curves_preserve_reference_gain_inside_outside_and_overlapping_fades() {
        let (_producer, consumer) = rtrb::RingBuffer::new(8);
        let mut clip = AudioClip::new(
            0,
            0.0,
            96_000,
            ClipEdit::default(),
            consumer,
            Arc::new(ClipShared::default()),
        );
        for curve in [FadeCurve::Linear, FadeCurve::EqualPower, FadeCurve::SCurve] {
            for duration in [1.0, 3.0] {
                clip.edit.fade_curve = curve;
                clip.edit.fade_in_beats = duration;
                clip.edit.fade_out_beats = duration;
                for beat in [-1.0_f64, 0.0, 0.5, 1.0, 2.0, 3.0, 3.5, 4.0, 5.0] {
                    let reference = |x: f64| {
                        let x = x.clamp(0.0, 1.0);
                        match curve {
                            FadeCurve::Linear => x as f32,
                            FadeCurve::EqualPower => (x * std::f64::consts::FRAC_PI_2).sin() as f32,
                            FadeCurve::SCurve => (x * x * (3.0 - 2.0 * x)) as f32,
                        }
                    };
                    let expected = reference(beat / duration) * reference((4.0 - beat) / duration);
                    assert_eq!(clip.envelope(beat, 4.0), expected);
                }
            }
        }
    }

    #[test]
    fn single_channel_mix_updates_match_full_rebuild_without_allocating() {
        let (mut changed, mut changed_tx, _) = rig();
        let (mut reference, mut reference_tx, _) = rig();
        for tx in [&mut changed_tx, &mut reference_tx] {
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    vec![],
                    vec![TrackMix::default(); 2],
                ))))
                .is_ok());
            for (track, pitch) in [(0, 60), (1, 67)] {
                assert!(tx
                    .push(Command::NoteOn {
                        track,
                        pitch,
                        vel: 80
                    })
                    .is_ok());
            }
        }
        let mut actual = [0.0; 128];
        let mut expected = [0.0; 128];
        changed.process(&mut actual);
        reference.process(&mut expected);
        assert_eq!(actual, expected);

        for (track, gain_db, pan, mute, solo) in [
            (0, -6.0, -0.5, false, false),
            (1, -9.0, 0.75, false, true),
            (0, -3.0, 0.5, true, false),
            (1, 0.0, 0.0, false, false),
        ] {
            let mix = TrackMix {
                gain_db,
                pan,
                mute,
                solo,
            };
            assert!(changed_tx.push(Command::SetTrackMix { track, mix }).is_ok());
            reference.song.tracks[track as usize] = mix;
            reference.rebuild_mix(true, None);
            // Retarget while earlier 240-sample ramps are still running.
            for _ in 0..2 {
                assert_no_alloc::assert_no_alloc(|| changed.process(&mut actual));
                assert_no_alloc::assert_no_alloc(|| reference.process(&mut expected));
                assert_eq!(actual, expected);
                assert_eq!(changed.track_audible, reference.track_audible);
            }
        }

        // A silent edit must still complete every pending ramp immediately.
        for core in [&mut changed, &mut reference] {
            for voice in &mut core.voices {
                voice.active = false;
            }
        }
        let mix = TrackMix::default();
        assert!(changed_tx
            .push(Command::SetTrackMix { track: 0, mix })
            .is_ok());
        reference.song.tracks[0] = mix;
        reference.rebuild_mix(false, None);
        assert_no_alloc::assert_no_alloc(|| changed.process(&mut []));
        assert_eq!(changed.track_gain_l, reference.track_gain_l);
        assert_eq!(changed.track_gain_r, reference.track_gain_r);
    }

    #[test]
    fn full_garbage_queue_defers_state_in_order_and_does_not_allocate() {
        let (mut tx, rx) = rtrb::RingBuffer::new(8);
        let (gtx, mut grx) = rtrb::RingBuffer::new(1);
        let shared = Arc::new(Shared::new());
        let mut e = EngineCore::new(48_000, rx, gtx, shared);
        let commands = [
            Command::SetSong(Box::new(Song::new(vec![note(0.0, 1.0)], vec![]))),
            Command::SetNotes(vec![note(2.0, 3.0)]),
            Command::SetTempoMap(Box::new(TempoMap::constant(90.0, (6, 8)))),
            Command::SetSong(Box::new(Song::new(vec![note(4.0, 5.0)], vec![]))),
            Command::Play,
        ];
        for cmd in commands {
            assert!(tx.push(cmd).is_ok());
        }
        let mut buf = [0.0; 256];
        for remaining in [4, 3, 2, 0] {
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
            assert_eq!(e.rx.slots(), remaining);
            assert!(buf.iter().all(|s| s.is_finite()));
            if remaining > 0 {
                // Repeated callbacks must neither consume nor destroy the blocked command.
                assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
                assert_eq!(e.rx.slots(), remaining);
                assert!(!e.playing);
            }
            assert!(grx.pop().is_ok()); // reclamation outside the audio callback
        }
        assert!(e.playing);
        assert_eq!(e.song.notes[0].start_beat, 4.0);
    }

    #[test]
    fn one_second_of_silence_is_finite_and_zero() {
        let (mut e, _tx, _s) = rig();
        let mut buf = vec![1.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite() && *x == 0.0));
    }

    #[test]
    fn invalid_public_parameters_cannot_poison_the_mix_or_transport() {
        let (mut e, mut tx, _) = rig();
        let tracks = vec![
            TrackMix {
                gain_db: f32::NAN,
                pan: f32::INFINITY,
                ..TrackMix::default()
            },
            TrackMix::default(),
        ];
        let song = Song::new(
            vec![
                note(0.0, 1.0),
                NoteEvent {
                    track: 1,
                    ..note(0.0, 1.0)
                },
            ],
            tracks,
        );
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx
            .push(Command::SetTrackPatch {
                track: 0,
                patch: SynthPatch {
                    gain: f32::INFINITY,
                    semi_b: f32::MAX,
                    ..SynthPatch::default()
                },
            })
            .is_ok());
        assert!(tx
            .push(Command::SetTestTone {
                hz: f32::NAN,
                gain: f32::NAN
            })
            .is_ok());
        assert!(tx
            .push(Command::SetPosition {
                beat: f64::INFINITY
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = [0.0; 1024];
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(buf.iter().all(|x| x.is_finite()));
        assert!(buf.iter().any(|x| x.abs() > 0.0));
        assert!(e.beat.is_finite());
    }

    #[test]
    fn transport_advances_one_beat_per_half_second_at_120() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        assert!(
            (s.read().position_beats - 1.0).abs() < 1e-3,
            "{}",
            s.read().position_beats
        );
        assert!(s.read().playing);
    }

    #[test]
    fn stop_returns_to_start_position() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx.push(Command::SetPosition { beat: 8.0 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4800 * 2];
        e.process(&mut buf);
        assert!(s.read().position_beats > 8.0);
        assert!(tx.push(Command::Stop).is_ok());
        e.process(&mut buf);
        assert_eq!(s.read().position_beats, 8.0);
    }

    #[test]
    fn note_makes_sound_and_never_nan() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(
            vec![note(0.0, 1.0), note(0.5, 2.0)],
            vec![TrackMix::default()],
        );
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        assert!(buf.iter().any(|x| x.abs() > 0.01));
    }

    /// A core with a garbage queue the test can read (to see the instruments it retires).
    fn rig_with_garbage() -> (EngineCore, Producer<Command>, rtrb::Consumer<Garbage>) {
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let (gtx, grx) = rtrb::RingBuffer::new(8);
        let core = EngineCore::new(48_000, rx, gtx, Arc::new(Shared::new()));
        (core, tx, grx)
    }

    fn sine_player(sr: f32) -> Box<SfPlayer> {
        let Ok(bank) =
            crate::soundfont::SoundFontBank::load(&crate::soundfont::test_font::sine_font())
        else {
            panic!("the test SoundFont loads");
        };
        let Some(preset) = bank.presets().first().cloned() else {
            panic!("a preset");
        };
        let Ok(player) = SfPlayer::new(&bank, &preset, sr) else {
            panic!("a player");
        };
        Box::new(player)
    }

    #[test]
    fn a_soundfont_track_plays_its_notes_through_its_strip_and_ends_them() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(sine_player(48_000.0)),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![note(0.0, 1.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        // 120 BPM: one beat is half a second. The note lasts one beat.
        let mut buf = vec![0.0f32; 48_000 * 2 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let first_half_second: f32 = buf[..48_000 * 2 / 2].iter().map(|x| x.abs()).sum();
        assert!(
            first_half_second > 1.0,
            "the note sounds: {first_half_second}"
        );
        assert!(s.read().track_peaks(0).0 > 0.01, "the track's meter moves");
        // The RMS meter reads the same material: positive, and below its peak (a sine's RMS is
        // 3 dB under its peak), which is what Auto Gain turns into a gain change.
        let rms = s.read().track_rms(0).0;
        let peak = s.read().track_peaks(0).0;
        assert!(rms > 0.005, "the RMS meter moves: {rms}");
        assert!(rms <= peak, "RMS {rms} is above the peak {peak}");
    }

    #[test]
    fn a_drum_machine_track_plays_its_pads_and_takes_new_pad_settings_while_playing() {
        use crate::drum_machine::{default_kit, DrumMachine, PadKind};
        let (mut e, mut tx, mut s) = rig();
        let machine = DrumMachine::new(default_kit(), std::array::from_fn(|_| None), 48_000.0);
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(Box::new(SfPlayer::drum_machine(machine))),
            })
            .is_ok());
        // The test song's note is middle C (60): no pad. Live notes on the kick's key sound.
        assert!(tx
            .push(Command::NoteOn {
                pitch: 36,
                vel: 127,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let heard: f32 = buf.iter().map(|x| x.abs()).sum();
        assert!(heard > 5.0, "the kick sounds: {heard}");
        assert!(s.read().track_peaks(0).0 > 0.01, "the track's meter moves");
        // A pad changes kind while it plays; a track with no drum machine ignores the command.
        let mut pad = PadKind::Clap.settings();
        pad.level_db = -3.0;
        assert!(tx
            .push(Command::SetDrumPad {
                track: 0,
                pad: 0,
                settings: pad
            })
            .is_ok());
        assert!(tx
            .push(Command::SetDrumPad {
                track: 7,
                pad: 0,
                settings: pad
            })
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 36,
                vel: 100,
                track: 0
            })
            .is_ok());
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_live_pitch_bend_changes_a_soundfont_note_and_other_controllers_are_accepted() {
        let crossings = |bend: Option<u16>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    vec![],
                    vec![TrackMix::default()]
                ))))
                .is_ok());
            assert!(tx
                .push(Command::SetTrackSoundFont {
                    track: 0,
                    player: Some(sine_player(48_000.0)),
                })
                .is_ok());
            if let Some(value) = bend {
                assert!(tx
                    .push(Command::LiveControl {
                        track: 0,
                        number: crate::PITCH_BEND_CONTROL,
                        value,
                    })
                    .is_ok());
            }
            // Modulation, the sustain pedal and a controller past the range are all accepted.
            for (number, value) in [(1u8, 100u16), (64, 127), (200, 5)] {
                assert!(tx
                    .push(Command::LiveControl {
                        track: 0,
                        number,
                        value
                    })
                    .is_ok());
            }
            assert!(tx
                .push(Command::NoteOn {
                    pitch: 69,
                    vel: 100,
                    track: 0
                })
                .is_ok());
            let mut buf = vec![0.0f32; 24_000 * 2];
            e.process(&mut buf);
            assert!(buf.iter().all(|x| x.is_finite()));
            let left: Vec<f32> = buf.chunks(2).map(|f| f[0]).collect();
            left[2_000..]
                .windows(2)
                .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
                .count()
        };
        let centre = crossings(None);
        let up = crossings(Some(16383));
        let down = crossings(Some(0));
        // A sine font's pitch bend range is two semitones: about 12 % up and 11 % down.
        assert!(up as f32 > centre as f32 * 1.08, "{up} vs {centre}");
        assert!((down as f32) < centre as f32 * 0.94, "{down} vs {centre}");
        // A track with no player, or one past the limit, ignores it.
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::LiveControl {
                track: 3,
                number: 1,
                value: 50
            })
            .is_ok());
        assert!(tx
            .push(Command::LiveControl {
                track: u16::MAX,
                number: 128,
                value: 9_000
            })
            .is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_live_controller_on_an_external_track_goes_out_as_midi() {
        let (mut e, mut tx, _s) = rig();
        let Some(mut out) = e.take_midi_out_reader() else {
            panic!("the MIDI out queue");
        };
        assert!(tx
            .push(Command::SetTrackExternal {
                track: 0,
                external: true
            })
            .is_ok());
        assert!(tx
            .push(Command::LiveControl {
                track: 0,
                number: crate::PITCH_BEND_CONTROL,
                value: 12_000
            })
            .is_ok());
        assert!(tx
            .push(Command::LiveControl {
                track: 0,
                number: 1,
                value: 90
            })
            .is_ok());
        assert!(tx
            .push(Command::LiveControl {
                track: 1,
                number: 1,
                value: 90
            })
            .is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        let Ok(first) = out.pop() else {
            panic!("the bend");
        };
        assert_eq!(
            (first.controller, first.pitch, first.value, first.track),
            (true, 128, 12_000, 0)
        );
        let Ok(second) = out.pop() else {
            panic!("the modulation");
        };
        assert_eq!(
            (second.controller, second.pitch, second.value),
            (true, 1, 90)
        );
        assert!(
            out.pop().is_err(),
            "track 1 is not external: nothing goes out"
        );
    }

    #[test]
    fn an_electric_piano_track_plays_its_notes_and_takes_new_dials_while_playing() {
        let (mut e, mut tx, mut s) = rig();
        let piano = SfPlayer::electric_piano(crate::epiano::defaults(), 48_000.0);
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(Box::new(piano)),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![note(0.0, 1.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let first: f32 = buf[..48_000].iter().map(|x| x.abs()).sum();
        assert!(first > 1.0, "the piano sounds: {first}");
        assert!(s.read().track_peaks(0).0 > 0.01, "the track's meter moves");
        // New dials arrive while it plays; a track with no piano ignores them.
        let mut dials = crate::epiano::defaults();
        dials[crate::epiano::dial::BARK] = 1.0;
        assert!(tx
            .push(Command::SetPianoParams {
                track: 0,
                params: dials
            })
            .is_ok());
        assert!(tx
            .push(Command::SetPianoParams {
                track: 5,
                params: dials
            })
            .is_ok());
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_live_soundfont_note_sounds_while_stopped_and_stops_on_note_off() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(sine_player(48_000.0)),
            })
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 69,
                vel: 100,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        // The test font is quiet (its peak is about 0.04 here); real banks are louder.
        assert!(
            buf.iter().any(|x| x.abs() > 0.02),
            "live note sounds while stopped"
        );
        assert!(tx.push(Command::NoteOff { pitch: 69 }).is_ok());
        // The note fades out after its NoteOff (the test sample alone would last a second).
        let mut peaks = [0f32; 8];
        for peak in peaks.iter_mut() {
            let mut tail = vec![0.0f32; 4_800 * 2];
            e.process(&mut tail);
            *peak = tail.iter().fold(0f32, |m, x| m.max(x.abs()));
        }
        assert!(peaks[3] < peaks[0] * 0.5, "the note fades: {peaks:?}");
        assert!(peaks[7] < 0.001, "the note is released: {peaks:?}");
    }

    /// Every command that retires state hands exactly one item back, even when there was no
    /// old state (the first chain or delay of a strip): the UI's 32 return slots are counted on
    /// that, and a project of many tracks used them all up while loading.
    #[test]
    fn first_time_state_still_returns_a_slot() {
        let (mut e, mut tx, mut garbage) = rig_with_garbage();
        let mut buf = vec![0.0f32; 64 * 2];
        let mut returned = 0;
        for round in 0..4 {
            for t in 0..8u16 {
                let track = round * 8 + t;
                assert!(tx
                    .push(Command::SetPdc {
                        track,
                        pdc: Box::new(Pdc::new(64, 0)),
                    })
                    .is_ok());
            }
            e.process(&mut buf);
            while garbage.pop().is_ok() {
                returned += 1;
            }
        }
        assert_eq!(returned, 32, "one item back per first-time delay");
        assert!(tx
            .push(Command::SetInserts {
                track: 40,
                chain: Box::new(Chain::new(Vec::new())),
            })
            .is_ok());
        e.process(&mut buf);
        assert!(matches!(garbage.pop(), Ok(Garbage::Empty)), "the first chain returns its slot");
    }

    #[test]
    fn replacing_a_soundfont_returns_the_old_player_and_stops_its_notes() {
        let (mut e, mut tx, mut garbage) = rig_with_garbage();
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 1,
                player: Some(sine_player(48_000.0)),
            })
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 60,
                vel: 100,
                track: 1
            })
            .is_ok());
        let mut buf = vec![0.0f32; 480 * 2];
        e.process(&mut buf);
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 1,
                player: None,
            })
            .is_ok());
        e.process(&mut buf);
        match garbage.pop() {
            Ok(Garbage::SoundFont(_)) => {}
            _ => panic!("the old player goes back to the UI thread"),
        }
        assert!(
            e.sf_notes.iter().all(|n| !(n.active && n.track == 1)),
            "its notes stopped"
        );
    }

    /// The General MIDI SoundFont named by `PROWAVE_TEST_SF2`, if set (it is not in the repo):
    /// a real piano note reaches the strip through the engine's own command path.
    #[test]
    fn a_general_midi_piano_plays_through_the_engine_if_a_soundfont_is_provided() {
        let Ok(path) = std::env::var("PROWAVE_TEST_SF2") else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            panic!("cannot read {path}");
        };
        let Ok(bank) = crate::soundfont::SoundFontBank::load(&bytes) else {
            panic!("the SoundFont loads");
        };
        let Some(piano) = bank.presets().first().cloned() else {
            panic!("a preset");
        };
        let Ok(player) = SfPlayer::new(&bank, &piano, 48_000.0) else {
            panic!("a player");
        };
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(Box::new(player)),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![note(0.0, 2.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let peak = s.read().track_peaks(0).0;
        assert!(peak > 0.05, "the piano is heard on its track: {peak}");
    }

    #[test]
    fn soundfont_notes_do_not_allocate_on_the_audio_thread() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(sine_player(48_000.0)),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![note(0.0, 2.0), note(0.5, 1.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(buf.iter().any(|x| x.abs() > 0.01));
    }

    #[test]
    fn muted_track_is_silent() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(
            vec![note(0.0, 1.0)],
            vec![TrackMix {
                gain_db: 0.0,
                mute: true,
                solo: false,
                pan: 0.0,
            }],
        );
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn a_count_in_clicks_each_beat_then_plays_from_the_same_place() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetPosition { beat: 8.0 }).is_ok());
        let (clicks, beats_per_click) = (2, 1.0);
        let cmd = Command::CountIn {
            clicks,
            beats_per_click,
        };
        assert!(tx.push(cmd).is_ok());
        // 120 BPM: 2 beats are 1 second at 48 kHz.
        let mut buf = vec![0.0f32; 47_000 * 2];
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(!e.playing && e.counting, "still counting");
        assert_eq!(e.beat, 8.0, "the playhead waits");
        assert!(buf[..960].iter().any(|x| x.abs() > 0.05), "first click");
        let second = 24_000 * 2;
        assert!(buf[second..second + 960].iter().any(|x| x.abs() > 0.05));
        let mut more = vec![0.0f32; 2_000 * 2];
        e.process(&mut more);
        assert!(e.playing && !e.counting);
        assert!(e.beat > 8.0 && e.beat < 8.1, "{}", e.beat);
    }

    #[test]
    fn stopping_cancels_a_count_in() {
        let (mut e, mut tx, _s) = rig();
        let cmd = Command::CountIn {
            clicks: 4,
            beats_per_click: 1.0,
        };
        assert!(tx.push(cmd).is_ok());
        let mut buf = vec![0.0f32; 256];
        e.process(&mut buf);
        assert!(tx.push(Command::Pause).is_ok());
        e.process(&mut buf);
        assert!(!e.counting && !e.playing);
    }

    #[test]
    fn a_monitored_track_hears_its_input_through_its_strip() {
        let (mut e, mut tx, mut s) = rig();
        let song = Song::new(Vec::new(), vec![TrackMix::default(), TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        let (mut input, rx) = rtrb::RingBuffer::new(8192);
        let feed = InputFeed::new(rx, 2, 48_000);
        assert!(tx.push(Command::SetInput(Some(Box::new(feed)))).is_ok());
        let mut tracks = [MonitorTrack::default(); MAX_MONITORS];
        tracks[0] = MonitorTrack {
            track: 1,
            channel: 1,
            stereo: false,
        };
        assert!(tx.push(Command::SetMonitors { tracks, count: 1 }).is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        for _ in 0..256 {
            assert!(input.push(0.0).is_ok());
            assert!(input.push(0.25).is_ok());
        }
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        let loudest = buf.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(loudest > 0.1, "input 2 is heard: {loudest}");
        assert!(s.read().track_peaks(1).0 > 0.2 && s.read().track_peaks(0).0 == 0.0);
        // No more tracks listening: silence, and the input does not pile up.
        assert!(tx.push(Command::SetMonitors { tracks, count: 0 }).is_ok());
        for _ in 0..256 {
            assert!(input.push(0.5).is_ok());
        }
        e.process(&mut buf);
        assert!(buf.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn a_strip_with_a_bus_output_is_heard_only_through_that_bus() {
        let play = |listen: bool| {
            let (mut e, mut tx, _s) = rig();
            let song = Song::new(
                vec![note(0.0, 4.0)],
                vec![TrackMix::default(), TrackMix::default()],
            );
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            let route = Route {
                output: 2,
                ..Route::default()
            };
            assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
            if listen {
                let route = Route {
                    bus_in: 2,
                    ..Route::default()
                };
                assert!(tx.push(Command::SetRoute { track: 1, route }).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            let mut buf = vec![0.0f32; 9_600];
            e.process(&mut buf);
            buf.iter().fold(0f32, |m, x| m.max(x.abs()))
        };
        assert!(play(false) < 1e-6, "nothing listens to the bus");
        assert!(play(true) > 0.01, "the Aux plays it");
    }

    #[test]
    fn metronome_clicks_on_beat() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetMetronome { on: true }).is_ok());
        assert!(tx.push(Command::SetPosition { beat: 0.99 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        assert!(buf.iter().any(|x| x.abs() > 0.05));
    }

    /// Everything on the MIDI clock queue so far.
    fn drain_clock(clock: &mut Consumer<ClockMessage>) -> Vec<ClockMessage> {
        let mut out = Vec::new();
        while let Ok(m) = clock.pop() {
            out.push(m);
        }
        out
    }

    #[test]
    fn midi_clock_starts_at_the_beginning_ticks_24_per_beat_and_stops() {
        let (mut e, mut tx, _s) = rig();
        let Some(mut clock) = e.take_clock_reader() else {
            panic!("the clock reader");
        };
        assert!(tx.push(Command::Play).is_ok());
        // 120 BPM at 48 kHz: one second is two beats, so 48 ticks.
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        let msgs = drain_clock(&mut clock);
        assert_eq!(msgs.first(), Some(&ClockMessage::Start));
        let ticks = msgs.iter().filter(|m| **m == ClockMessage::Tick).count();
        assert!((47..=49).contains(&ticks), "{ticks} ticks in two beats");
        assert!(tx.push(Command::Pause).is_ok());
        e.process(&mut buf[..2]);
        assert_eq!(drain_clock(&mut clock), vec![ClockMessage::Stop]);
    }

    #[test]
    fn midi_clock_from_the_middle_of_the_song_sends_the_position_then_continue() {
        let (mut e, mut tx, _s) = rig();
        let Some(mut clock) = e.take_clock_reader() else {
            panic!("the clock reader");
        };
        assert!(tx.push(Command::SetPosition { beat: 4.0 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        let msgs = drain_clock(&mut clock);
        assert_eq!(
            &msgs[..2],
            &[ClockMessage::SongPosition(16), ClockMessage::Continue],
            "bar 2 is sixteenth 16"
        );
        // The first tick comes after the first 1/24 of a beat, not before.
        assert!(msgs.iter().skip(2).all(|m| *m == ClockMessage::Tick));
    }

    #[test]
    fn midi_clock_resyncs_when_the_playhead_jumps_while_playing() {
        let (mut e, mut tx, _s) = rig();
        let Some(mut clock) = e.take_clock_reader() else {
            panic!("the clock reader");
        };
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        drain_clock(&mut clock);
        assert!(tx.push(Command::SetPosition { beat: 8.0 }).is_ok());
        e.process(&mut buf);
        let msgs = drain_clock(&mut clock);
        assert_eq!(msgs.first(), Some(&ClockMessage::SongPosition(32)));
        let ticks = msgs.iter().filter(|m| **m == ClockMessage::Tick).count();
        assert!(ticks <= 2, "no burst of ticks for the jump: {ticks}");
    }

    /// The loudest sample of one second of the click on a bar's first beat.
    fn click_peak(commands: Vec<Command>) -> f32 {
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetMetronome { on: true }).is_ok());
        for c in commands {
            assert!(tx.push(c).is_ok());
        }
        assert!(tx.push(Command::SetPosition { beat: 0.99 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        buf.iter().fold(0f32, |m, x| m.max(x.abs()))
    }

    #[test]
    fn click_volume_follows_the_setting() {
        let loud = click_peak(vec![]);
        let quiet = click_peak(vec![Command::SetClick {
            gain_db: -20.0,
            accent: true,
        }]);
        assert!(loud > 0.05, "{loud}");
        // The click starts at 0.3 (-10.5 dB), so -20 dB is a third of it.
        assert!((quiet / loud - 0.1 / 0.3).abs() < 0.03, "{quiet} / {loud}");
        // A level that is not a number leaves the last one.
        let kept = click_peak(vec![Command::SetClick {
            gain_db: f32::NAN,
            accent: true,
        }]);
        assert!((kept / loud - 1.0).abs() < 0.03, "{kept} / {loud}");
    }

    #[test]
    fn the_accent_can_be_switched_off() {
        for (accent, want) in [(true, 1500.0), (false, 1000.0)] {
            let (mut e, mut tx, _s) = rig();
            assert!(tx.push(Command::SetMetronome { on: true }).is_ok());
            assert!(tx
                .push(Command::SetClick {
                    gain_db: -10.0,
                    accent
                })
                .is_ok());
            // Just before the first beat of bar 2.
            assert!(tx.push(Command::SetPosition { beat: 3.999 }).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let mut buf = vec![0.0f32; 64 * 2];
            e.process(&mut buf);
            assert!(e.click_remaining > 0);
            assert_eq!(e.click_freq, want, "accent {accent}");
        }
    }

    /// Zero crossings of the left channel while an A4 note plays for half a second.
    fn crossings_of_a4(tuning: Option<f32>) -> usize {
        let (mut e, mut tx, _s) = rig();
        if let Some(a4_hz) = tuning {
            assert!(tx.push(Command::SetTuning { a4_hz }).is_ok());
        }
        let song = Song::new(vec![note(0.0, 4.0)], vec![TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        let left: Vec<f32> = buf.iter().step_by(2).copied().collect();
        left.windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count()
    }

    #[test]
    fn tuning_moves_the_pitch_of_an_instrument() {
        let default = crossings_of_a4(None);
        assert!(default > 100, "{default}");
        assert_eq!(crossings_of_a4(Some(440.0)), default);
        let high = crossings_of_a4(Some(453.0)) as f32;
        let low = crossings_of_a4(Some(427.0)) as f32;
        // 453 Hz over 427 Hz is 6.1 % higher.
        let ratio = high / low;
        assert!((ratio - 453.0 / 427.0).abs() < 0.02, "ratio {ratio}");
        // Out of Logic's range it is held at the range's end; not a number is ignored.
        assert_eq!(crossings_of_a4(Some(1000.0)) as f32, high);
        assert_eq!(crossings_of_a4(Some(f32::NAN)), default);
    }

    #[test]
    fn hard_left_pan_silences_right_and_meters_track() {
        let (mut e, mut tx, mut s) = rig();
        let mix = TrackMix {
            pan: -1.0,
            ..TrackMix::default()
        };
        let song = Song::new(vec![note(0.0, 2.0)], vec![mix]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4800 * 2];
        e.process(&mut buf);
        let right = buf
            .iter()
            .skip(1)
            .step_by(2)
            .fold(0f32, |m, x| m.max(x.abs()));
        let left = buf.iter().step_by(2).fold(0f32, |m, x| m.max(x.abs()));
        assert!(right < 1e-6, "right {right}");
        assert!(left > 0.05, "left {left}");
        let (tl, tr) = s.read().track_peaks(0);
        assert!(tl > 0.05 && tr < 1e-6, "meters {tl} {tr}");
    }

    #[test]
    fn live_note_sounds_while_stopped_and_stops_on_note_off() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 69,
                vel: 100,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 4800 * 2];
        e.process(&mut buf);
        assert!(buf.iter().any(|x| x.abs() > 0.05), "no sound while stopped");
        assert!(!s.read().playing);
        // A seek must not cut a live note.
        assert!(tx.push(Command::SetPosition { beat: 1.0 }).is_ok());
        e.process(&mut buf);
        assert!(
            buf.iter().any(|x| x.abs() > 0.05),
            "seek killed the live note"
        );
        assert!(tx.push(Command::NoteOff { pitch: 69 }).is_ok());
        e.process(&mut buf); // 100 ms: release is 90 ms
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.abs() < 1e-4), "note did not release");
    }

    #[test]
    fn live_note_releases_by_itself_after_four_seconds() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::NoteOn {
                pitch: 60,
                vel: 100,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        for _ in 0..3 {
            e.process(&mut buf);
        }
        assert!(
            buf.iter().any(|x| x.abs() > 0.05),
            "should still sound at 3 s"
        );
        // The safety release starts at 4.0 s and fades over 90 ms: silent from the 6th second.
        for _ in 0..3 {
            e.process(&mut buf);
        }
        assert!(
            buf.iter().all(|x| x.abs() < 1e-4),
            "should be silent after 6 s"
        );
    }

    #[test]
    fn live_note_marks_its_own_voice_and_preserves_timeline_voice() {
        let (mut e, _tx, _s) = rig();
        let timeline = e.trigger(note(0.0, 8.0));
        e.live_note_on(69, 100, 1);
        assert!(!e.voices[timeline].live);
        assert!(e.voices[1].live);
        assert_eq!(e.voices[1].track, 1);
        // Fill the remaining pool, then exercise the voice-stealing path.
        for _ in 2..MAX_VOICES {
            e.trigger(note(0.0, 8.0));
        }
        e.live_note_on(72, 100, 2);
        assert!(e.voices[0].live);
        assert_eq!((e.voices[0].pitch, e.voices[0].track), (72, 2));
        assert_eq!(e.voices.iter().filter(|v| v.active).count(), MAX_VOICES);
    }

    #[test]
    fn scoped_note_off_preserves_other_tracks_and_timeline_notes() {
        let (mut e, mut tx, _s) = rig();
        let timeline = e.trigger(note(0.0, 8.0));
        e.live_note_on(69, 100, 0);
        e.live_note_on(69, 100, 1);
        e.live_note_on(72, 100, 0);
        assert!(tx
            .push(Command::NoteOffTrack {
                pitch: 69,
                track: 0
            })
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut []));
        assert!(!e.voices[timeline].releasing);
        assert!(e.voices[1].releasing);
        assert!(!e.voices[2].releasing);
        assert!(!e.voices[3].releasing);
        assert!(tx
            .push(Command::NoteOffTrack {
                pitch: 69,
                track: 255
            })
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut []));
        assert!(!e.voices[2].releasing);
        // Existing callers retain the global-release behavior.
        assert!(tx.push(Command::NoteOff { pitch: 69 }).is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut []));
        assert!(e.voices[2].releasing);
        assert!(!e.voices[timeline].releasing);
        assert!(!e.voices[3].releasing);
    }

    fn play_note_with(patch: SynthPatch, pitch: u8, frames: usize) -> Vec<f32> {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::SetTrackPatch { track: 0, patch }).is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch,
                vel: 110,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; frames * 2];
        e.process(&mut buf);
        buf.iter().step_by(2).copied().collect()
    }

    #[test]
    fn slow_attack_patch_starts_quieter_than_the_default() {
        let slow = SynthPatch {
            attack: 0.4,
            ..SynthPatch::default()
        };
        let early = |x: &[f32]| x[..480].iter().map(|v| v * v).sum::<f32>();
        let fast = play_note_with(SynthPatch::default(), 69, 4800);
        let slow = play_note_with(slow, 69, 4800);
        assert!(
            early(&slow) < early(&fast) * 0.05,
            "{} vs {}",
            early(&slow),
            early(&fast)
        );
    }

    /// A GitHub report: piano patches (no resonance, a filter envelope that opens the cutoff
    /// to its limit) made the filter diverge, and the track's peak meter stuck at `inf`.
    #[test]
    fn a_fully_opened_filter_without_resonance_stays_finite() {
        use crate::synth::Wave;
        let patch = SynthPatch {
            wave_a: Wave::Saw,
            cutoff: 4000.0,
            resonance: 0.0,
            filter_env: 1.0,
            ..SynthPatch::default()
        };
        for pitch in [48, 72, 96] {
            let out = play_note_with(patch, pitch, 48_000);
            assert!(out.iter().all(|x| x.is_finite()), "pitch {pitch}");
            assert!(out.iter().any(|x| x.abs() > 0.01), "pitch {pitch} silent");
        }
    }

    #[test]
    fn stuck_or_bad_peaks_fall_back_to_finite_values() {
        assert_eq!(decayed_peak(f32::INFINITY, 0.5), 0.0);
        assert_eq!(decayed_peak(0.2, f32::INFINITY), 0.0);
        assert_eq!(
            decayed_peak(f32::NAN, 0.5),
            0.5 * 0.85,
            "NaN is ignored by max"
        );
        assert_eq!(decayed_peak(0.0, 1.0), 0.85, "decays");
        assert_eq!(finite_or_zero(f32::NAN), 0.0);
        assert_eq!(finite_or_zero(-0.25), -0.25);
    }

    #[test]
    fn the_stability_limit_holds_for_every_resonance() {
        for r in [0.0, 0.05, 0.3, 1.0] {
            let d = Svf::damping(r);
            let f = Svf::max_coefficient(d);
            assert!(f * f + 2.0 * f * d < 4.0, "resonance {r}");
            assert!(f > 0.9, "the limit leaves the filter bright: {f}");
        }
    }

    #[test]
    fn a_dark_filtered_saw_is_smoother_than_a_bright_one() {
        use crate::synth::Wave;
        let base = SynthPatch {
            wave_a: Wave::Saw,
            level_b: 0.0,
            ..SynthPatch::default()
        };
        let dark = SynthPatch {
            cutoff: 400.0,
            ..base
        };
        let rough = |x: &[f32]| {
            x.windows(3)
                .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
                .sum::<f32>()
        };
        let a = play_note_with(base, 57, 9600);
        let b = play_note_with(dark, 57, 9600);
        assert!(rough(&b[2400..]) < rough(&a[2400..]) * 0.6);
        assert!(b.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn drum_kit_notes_sound_different_and_decay() {
        let kit = SynthPatch {
            kit: Kit::Acoustic,
            ..SynthPatch::default()
        };
        let kick = play_note_with(kit, 36, 24_000);
        let hat = play_note_with(kit, 42, 24_000);
        assert!(kick.iter().any(|x| x.abs() > 0.05), "kick silent");
        assert!(hat.iter().any(|x| x.abs() > 0.02), "hat silent");
        // Both are short: the last quarter second is quiet.
        let tail = |x: &[f32]| x[18_000..].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(tail(&kick) < 0.02 && tail(&hat) < 0.02);
        assert!(kick != hat);
    }

    /// Roadmap §5 acceptance: zero allocations/frees on the audio thread.
    #[test]
    fn process_does_not_allocate() {
        let (mut e, mut tx, _s) = rig();
        let notes = (0..64)
            .map(|i| note(i as f64 * 0.25, i as f64 * 0.25 + 0.5))
            .collect();
        let song = Song::new(notes, vec![TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        let mut buf = vec![0.0f32; 512 * 2];
        let cmds = [
            Command::SetMetronome { on: true },
            Command::SetCycle {
                on: true,
                start_beat: 0.0,
                end_beat: 4.0,
            },
            Command::SetTestTone {
                hz: 440.0,
                gain: 0.1,
            },
            Command::SetTrackMix {
                track: 0,
                mix: TrackMix {
                    gain_db: -6.0,
                    mute: false,
                    solo: true,
                    pan: 0.0,
                },
            },
            Command::SetTempoMap(Box::new(TempoMap::constant(140.0, (3, 4)))),
            Command::NoteOn {
                pitch: 64,
                vel: 90,
                track: 0,
            },
            Command::SetTrackPatch {
                track: 0,
                patch: SynthPatch {
                    kit: Kit::Acoustic,
                    ..SynthPatch::default()
                },
            },
            Command::NoteOn {
                pitch: 42,
                vel: 90,
                track: 0,
            },
            Command::Play,
        ];
        for c in cmds {
            assert!(tx.push(c).is_ok());
        }
        for i in 0..400 {
            if i == 200 {
                assert!(tx.push(Command::SetPosition { beat: 2.0 }).is_ok());
            }
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        }
        assert!(tx.push(Command::Stop).is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn cycle_loops_back() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetCycle {
                on: true,
                start_beat: 0.0,
                end_beat: 1.0
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(s.read().position_beats < 1.0);
    }

    #[test]
    fn midi_note_does_not_start_one_sample_early() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(vec![note(1.0 / 24_000.0, 1.0)], vec![TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut frame = [0.0; 2];
        e.process(&mut frame);
        assert_eq!(frame, [0.0; 2]);
        assert_eq!(e.next_note, 0);
        e.process(&mut frame);
        assert_eq!(e.next_note, 1);
        assert!(frame[0].abs() > 0.0);
    }

    #[test]
    fn fractional_cycle_wrap_retriggers_note_at_cycle_start() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(vec![note(0.0, 1.0)], vec![TrackMix::default()]);
        for cmd in [
            Command::SetSong(Box::new(song)),
            Command::SetCycle {
                on: true,
                start_beat: 0.0,
                end_beat: 2.5 / 24_000.0,
            },
            Command::Play,
        ] {
            assert!(tx.push(cmd).is_ok());
        }
        e.process(&mut [0.0; 6]);
        assert!(e.beat > 0.0, "fractional remainder preserved");
        assert_eq!(e.next_note, 0, "cycle-start note must not be skipped");
        let mut frame = [0.0; 2];
        e.process(&mut frame);
        assert_eq!(e.next_note, 1);
        assert!(frame[0].abs() > 0.0);
    }

    #[test]
    fn invalid_cycle_bounds_are_ignored() {
        let (mut e, mut tx, _s) = rig();
        for (start, end) in [
            (0.0, f64::INFINITY),
            (f64::NAN, 1.0),
            (-1.0, 1.0),
            (1.0, 1.0),
        ] {
            assert!(tx
                .push(Command::SetCycle {
                    on: true,
                    start_beat: start,
                    end_beat: end
                })
                .is_ok());
            e.process(&mut []);
            assert!(e.cycle.is_none());
        }
    }

    #[test]
    fn dsp_load_is_busy_time_over_buffer_time() {
        use std::time::Duration;
        // 256 frames at 48 kHz play for 5.333 ms; 1.333 ms of work is a quarter of that.
        let load = dsp_load(Duration::from_micros(1_333), 256, 48_000);
        assert!((load - 0.25).abs() < 0.001, "{load}");
        assert_eq!(dsp_load(Duration::from_millis(1), 0, 48_000), 0.0);
    }

    #[test]
    fn the_callback_histogram_separates_a_busy_run_from_one_long_callback() {
        use std::time::Duration;
        let s = Shared::new();
        // Eleven callbacks of 10 ms each (480 frames at 48 kHz): ten at a quarter of the
        // budget, one at twice it. That is what "glitchy but mostly fine" looks like.
        assert_no_alloc::assert_no_alloc(|| {
            for _ in 0..10 {
                s.record_callback(Duration::from_micros(2_500), 480, 48_000);
            }
            s.record_callback(Duration::from_micros(20_000), 480, 48_000);
        });
        let stats = s.take_callback_stats();
        assert_eq!(stats.callbacks, 11);
        assert_eq!(stats.over_budget, 1, "one callback ran out of time");
        assert!((stats.mean_load() - 0.409).abs() < 0.01, "{}", stats.mean_load());
        assert!((stats.max_load() - 2.0).abs() < 0.02, "{}", stats.max_load());
        // Half the callbacks stayed under 5/16 of the budget; the one overload is the extreme.
        assert!((stats.percentile(0.50) - 5.0 / 16.0).abs() < 0.01);
        assert!((stats.percentile(0.99) - 33.0 / 16.0).abs() < 0.01);
        assert!((stats.share_at_or_above(1.0) - 1.0 / 11.0).abs() < 0.005);
        assert_eq!(
            s.take_callback_stats(),
            CallbackStats::default(),
            "reading resets"
        );
    }

    /// A clip whose read-ahead has not filled is silent; the difference between the start of
    /// playback and the disk falling behind is what the app now reports separately.
    #[test]
    fn a_gap_before_a_clip_played_is_the_read_ahead_and_after_it_is_the_disk() {
        let (mut tx, rx) = rtrb::RingBuffer::<Block>::new(2);
        let shared = Arc::new(ClipShared::default());
        let mut clip = AudioClip::new(0, 0.0, 10_000, ClipEdit::default(), rx, shared);
        // The read-ahead has not produced anything yet: the start of playback.
        for _ in 0..64 {
            assert_eq!(clip.tick(), None);
        }
        let mut block = Block {
            gen: 0,
            start: 64,
            frames: 8,
            data: [0.0; crate::disk::BLOCK_FRAMES * 2],
        };
        block.data.fill(0.5);
        assert!(tx.push(block).is_ok());
        assert_eq!(clip.tick(), Some((0.5, 0.5)), "the read-ahead arrived");
        let (mid, seek, worst, _) = clip.take_gap_report();
        assert_eq!((mid, seek), (0, 1), "not yet playing: the read-ahead filling");
        assert_eq!(worst, 64, "64 frames of silence");

        // It has played, so the ring running dry now is the disk thread falling behind.
        // The block covers 64..72 and frame 64 has just played.
        for _ in 0..7 {
            assert!(clip.tick().is_some());
        }
        for _ in 0..10 {
            assert_eq!(clip.tick(), None);
        }
        let mut block = Block {
            gen: 0,
            start: 82,
            frames: 8,
            data: [0.0; crate::disk::BLOCK_FRAMES * 2],
        };
        block.data.fill(0.25);
        assert!(tx.push(block).is_ok());
        assert_eq!(clip.tick(), Some((0.25, 0.25)));
        let (mid, seek, worst, _) = clip.take_gap_report();
        assert_eq!((mid, seek), (1, 0), "playing: the disk fell behind");
        assert_eq!(worst, 10, "10 frames of silence");

        // A new position refills from scratch: that gap is not the disk being slow either.
        clip.reposition(0);
        assert_eq!(clip.tick(), None);
        let mut block = Block {
            gen: 1,
            start: 0,
            frames: 8,
            data: [0.0; crate::disk::BLOCK_FRAMES * 2],
        };
        block.data.fill(0.75);
        assert!(tx.push(block).is_ok());
        assert_eq!(clip.tick(), Some((0.75, 0.75)));
        let (mid, seek, _, repositions) = clip.take_gap_report();
        assert_eq!((mid, seek), (0, 1), "after a seek: the read-ahead again");
        assert_eq!(repositions, 1);
    }

    #[test]
    fn dsp_load_meter_keeps_the_peak_until_read() {
        let s = Shared::new();
        for load in [0.2, 0.7, 0.3] {
            assert_no_alloc::assert_no_alloc(|| s.record_dsp_load(load));
        }
        assert_eq!(s.take_dsp_load(), 0.7);
        assert_eq!(s.take_dsp_load(), 0.0);
        s.record_dsp_load(1.5);
        assert_eq!(s.take_dsp_load(), 1.5, "overloads above 100% are reported");
    }

    #[test]
    fn transport_follows_tempo_changes() {
        use crate::tempo_map::TempoEvent;
        let (mut e, mut tx, mut s) = rig();
        // 120 BPM for the first beat (0.5 s), then 60 BPM.
        let map = TempoMap::new(
            vec![
                TempoEvent {
                    beat: 0.0,
                    bpm: 120.0,
                    curve: crate::tempo_map::TempoCurve::Step,
                },
                TempoEvent {
                    beat: 1.0,
                    bpm: 60.0,
                    curve: crate::tempo_map::TempoCurve::Step,
                },
            ],
            vec![],
        );
        assert!(tx.push(Command::SetTempoMap(Box::new(map))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(
            (s.read().position_beats - 1.5).abs() < 1e-6,
            "{}",
            s.read().position_beats
        );
    }

    #[test]
    fn metronome_accents_the_first_beat_of_each_bar_in_three_four() {
        let (mut e, mut tx, _s) = rig();
        let map = TempoMap::constant(120.0, (3, 4));
        assert!(tx.push(Command::SetTempoMap(Box::new(map))).is_ok());
        assert!(tx.push(Command::SetMetronome { on: true }).is_ok());
        let mut buf = vec![0.0f32; 64 * 2];
        let mut click_at = |e: &mut EngineCore, tx: &mut Producer<Command>, beat: f64| {
            assert!(tx.push(Command::SetPosition { beat: beat - 0.001 }).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            e.process(&mut buf);
            assert!(e.click_remaining > 0, "no click at beat {beat}");
            e.click_freq
        };
        assert_eq!(click_at(&mut e, &mut tx, 2.0), 1000.0);
        assert_eq!(
            click_at(&mut e, &mut tx, 3.0),
            1500.0,
            "bar 2 starts at beat 3"
        );
        assert_eq!(click_at(&mut e, &mut tx, 4.0), 1000.0, "not a 4/4 downbeat");
    }

    #[test]
    fn set_notes_swaps_notes_without_cutting_voices() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(vec![note(0.0, 8.0)], vec![TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        assert_eq!(e.voices.iter().filter(|v| v.active).count(), 1);
        // Unsorted on purpose: `set_notes` sorts.
        let notes = vec![note(1.0, 2.0), note(0.05, 0.5), note(0.5, 1.0)];
        assert!(tx.push(Command::set_notes(notes)).is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert_eq!(e.song.notes.len(), 3);
        assert!(e
            .song
            .notes
            .windows(2)
            .all(|w| w[0].start_beat <= w[1].start_beat));
        // The held note survives; the next note to play is the one at beat 0.5.
        assert!(e.voices.iter().any(|v| v.active && v.end_beat == 8.0));
        assert_eq!(e.song.notes[e.next_note].start_beat, 0.5);
    }

    #[test]
    fn solo_plays_only_soloed_tracks_until_released() {
        let (mut e, mut tx, mut s) = rig();
        let on = |track| NoteEvent {
            start_beat: 0.0,
            end_beat: 8.0,
            pitch: 60,
            vel: 100,
            track,
        };
        let soloed = TrackMix {
            solo: true,
            ..TrackMix::default()
        };
        let song = Song::new(vec![on(0), on(1)], vec![TrackMix::default(), soloed]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        assert_eq!(s.read().track_peaks(0), (0.0, 0.0), "not soloed: silent");
        assert!(s.read().track_peaks(1).0 > 0.0, "soloed: audible");

        // Releasing solo brings the other track back.
        let mix = TrackMix::default();
        assert!(tx.push(Command::SetTrackMix { track: 1, mix }).is_ok());
        e.process(&mut buf);
        assert!(s.read().track_peaks(0).0 > 0.0 && s.read().track_peaks(1).0 > 0.0);
    }

    fn two_tracks_song(notes: Vec<NoteEvent>) -> Box<Song> {
        Box::new(Song::new(
            notes,
            vec![TrackMix::default(), TrackMix::default()],
        ))
    }

    fn strip_note(track: u16, end: f64) -> NoteEvent {
        NoteEvent {
            track,
            ..note(0.0, end)
        }
    }

    fn render(e: &mut EngineCore, secs: f32) -> Vec<f32> {
        let mut buf = vec![0.0f32; (secs * 48_000.0) as usize * 2];
        for chunk in buf.chunks_mut(512 * 2) {
            e.process(chunk);
        }
        buf
    }

    fn energy(buf: &[f32], from: f32, to: f32) -> f32 {
        let (a, b) = ((from * 48_000.0) as usize * 2, (to * 48_000.0) as usize * 2);
        buf[a..b.min(buf.len())].iter().map(|x| x * x).sum()
    }

    fn effect(kind: crate::fx::FxKind, set: &[(usize, f32)]) -> Box<Chain> {
        let mut p = kind.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        Box::new(Chain::new(vec![crate::fx::Fx::new(
            kind, p, false, 48_000.0,
        )]))
    }

    /// Q18: an instrument that is off plays none of its notes, and on again it does.
    #[test]
    fn an_instrument_that_is_off_plays_nothing_until_it_is_on_again() {
        let play = |on: bool| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            assert!(tx
                .push(Command::SetTrackInstrument { track: 0, on })
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let out = render(&mut e, 0.3);
            (e.instrument_on(0), out)
        };
        let (off, silent) = play(false);
        assert!(!off, "the engine was told the instrument is off");
        assert!(
            silent.iter().all(|x| *x == 0.0),
            "not one sample came out of a track whose instrument is off"
        );
        let (on, heard) = play(true);
        assert!(on);
        assert!(
            energy(&heard, 0.0, 0.3) > 1.0,
            "on, the same note sounds"
        );
    }

    /// Q18: off, the instrument is silent but the strip's effects keep running — the delay's
    /// tail goes on after the instrument has been let go.
    #[test]
    fn the_effects_of_an_instrument_that_is_off_still_run() {
        use crate::fx::FxKind;
        let tail = |chain: Option<Box<Chain>>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            if let Some(chain) = chain {
                assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            render(&mut e, 0.1);
            assert!(tx
                .push(Command::SetTrackInstrument { track: 0, on: false })
                .is_ok());
            let after = render(&mut e, 0.6);
            energy(&after, 0.0, 0.6)
        };
        let clean = tail(None);
        // A long, loud delay: its repeats are the strip still working with no instrument.
        let delayed = tail(Some(effect(FxKind::Delay, &[(4, 0.9)])));
        assert!(
            delayed > clean * 4.0 + 1.0,
            "the delay tail is still there after the instrument is off: {delayed} vs {clean}"
        );
    }

    #[test]
    fn an_effect_on_a_strip_changes_what_is_heard() {
        use crate::fx::FxKind;
        let play = |chain: Option<Box<Chain>>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 0.25)])))
                .is_ok());
            if let Some(chain) = chain {
                assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            render(&mut e, 0.8)
        };
        let dry = play(None);
        // A 150 ms delay, all wet: the note comes back after it ended (0.125 s at 120 BPM).
        let wet = play(Some(effect(
            FxKind::Delay,
            &[(0, 150.0), (1, 0.0), (4, 1.0)],
        )));
        assert!(
            energy(&dry, 0.45, 0.8) < 1e-6,
            "{}",
            energy(&dry, 0.45, 0.8)
        );
        assert!(energy(&wet, 0.2, 0.5) > 0.05, "{}", energy(&wet, 0.2, 0.5));
        assert!(wet.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn the_engine_sends_the_project_tempo_to_a_synced_delay() {
        use crate::fx::FxKind;
        let (mut e, mut tx, _s) = rig();
        // A fully wet, no-feedback 1/4-note echo on the first track.
        let chain = effect(FxKind::Delay, &[(1, 0.0), (4, 1.0), (5, 1.0), (6, 2.0)]);
        assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
        // The engine's own tempo map is the source: no second tempo value is sent to effects.
        assert!(tx
            .push(Command::SetTempoMap(Box::new(TempoMap::constant(
                120.0,
                (4, 4)
            ))))
            .is_ok());
        let mut buf = vec![0.0f32; 256 * 2];
        e.process(&mut buf);
        let delay_samples = |e: &EngineCore| {
            e.chains[0].as_ref().expect("a chain").fx[0]
                .smoothed_delay_samples()
                .expect("a delay")
        };
        // 1/4 at 120 BPM is exactly 500 ms: 24000 samples at 48 kHz.
        assert!((delay_samples(&e) - 24_000.0).abs() < 1.0);
        println!(
            "H5 engine tempo: 1/4 at 120 BPM = {:.3} samples (500 ms)",
            delay_samples(&e)
        );
        // Changing the tempo map re-times the echo (1/4 at 140 BPM is 20571.4 samples) without
        // anyone sending the delay a tempo directly.
        assert!(tx
            .push(Command::SetTempoMap(Box::new(TempoMap::constant(
                140.0,
                (4, 4)
            ))))
            .is_ok());
        for _ in 0..200 {
            e.process(&mut buf);
        }
        let retimed = delay_samples(&e);
        println!("H5 engine tempo: 1/4 at 140 BPM = {retimed:.3} samples");
        assert!(
            (retimed - 60.0 / 140.0 * 48_000.0).abs() < 2.0,
            "the tempo map did not reach the delay: {retimed}"
        );
    }

    #[test]
    fn the_last_bus_works_and_a_bus_past_it_is_no_bus() {
        // Logic has 256 buses; bus 256 does not fit in a byte, which is why they are `u16`.
        let play = |bus: u16| {
            let (mut e, mut tx, _s) = rig();
            let mut mixes = vec![TrackMix::default(), TrackMix::default()];
            mixes[0].gain_db = -96.0;
            let song = Song::new(vec![strip_note(0, 2.0)], mixes);
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            let mut route = Route::default();
            route.sends[0] = SendSpec {
                bus,
                level: 0.7,
                pre: true,
            };
            assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
            let aux = Route {
                bus_in: bus,
                ..Route::default()
            };
            assert!(tx
                .push(Command::SetRoute {
                    track: 1,
                    route: aux
                })
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            energy(&render(&mut e, 0.3), 0.0, 0.3)
        };
        assert!(play(MAX_BUSES as u16) > 0.01, "bus 256 carries the send");
        assert!(play(MAX_BUSES as u16 + 1) < 1e-6, "bus 257 is no bus");
        let mut route = Route::default();
        assert_eq!(route.top_bus(), 0);
        route.sends[3].bus = 40;
        route.output = 12;
        assert_eq!(route.top_bus(), 40);
    }

    #[test]
    fn a_send_feeds_the_aux_strip_that_listens_to_the_bus() {
        use crate::fx::FxKind;
        let play = |send_pre: bool, aux_muted: bool, level: f32| {
            let (mut e, mut tx, mut s) = rig();
            let mut mixes = vec![TrackMix::default(), TrackMix::default()];
            // The note's own fader is all the way down: only a pre-fader send is heard.
            mixes[0].gain_db = -96.0;
            mixes[1].mute = aux_muted;
            let song = Song::new(vec![strip_note(0, 2.0)], mixes);
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            let mut route = Route::default();
            route.sends[0] = SendSpec {
                bus: 1,
                level,
                pre: send_pre,
            };
            assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
            let aux = Route {
                bus_in: 1,
                ..Route::default()
            };
            assert!(tx
                .push(Command::SetRoute {
                    track: 1,
                    route: aux
                })
                .is_ok());
            assert!(tx
                .push(Command::SetInserts {
                    track: 1,
                    chain: effect(FxKind::ChannelEq, &[]),
                })
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let buf = render(&mut e, 0.3);
            let (a0l, a0r) = s.read().track_peaks(0);
            let (a1l, a1r) = s.read().track_peaks(1);
            (energy(&buf, 0.0, 0.3), a0l.max(a0r), a1l.max(a1r))
        };
        let (pre, strip, aux) = play(true, false, 0.7);
        assert!(
            pre > 0.01 && strip < 1e-3 && aux > 0.05,
            "{pre} {strip} {aux}"
        );
        // After the fader the send carries nothing (the fader is down).
        let (post, _, aux_post) = play(false, false, 0.7);
        assert!(post < 1e-5 && aux_post < 1e-4, "{post} {aux_post}");
        // A muted Aux strip is silent; a send at zero sends nothing.
        assert!(play(true, true, 0.7).0 < 1e-5);
        assert!(play(true, false, 0.0).0 < 1e-5);
        // The send level counts: half the knob is about 6 dB under the top.
        let top = play(true, false, 1.0).0;
        let half = play(true, false, 0.5).0;
        assert!(half < top * 0.2 && half > top * 0.01, "{half} {top}");
    }

    /// Logic lets an Aux play into another bus (a nested bus, a stem bus). The strip that feeds
    /// the bus runs before the Aux listening to it, so the signal arrives once and in the same
    /// block; it must not also reach Stereo Out by its own path.
    #[test]
    fn an_aux_output_feeds_the_next_aux_on_a_bus() {
        let (mut e, mut tx, mut s) = rig();
        let mixes = vec![
            TrackMix {
                gain_db: -96.0,
                ..TrackMix::default()
            },
            TrackMix::default(),
            TrackMix::default(),
        ];
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![strip_note(0, 2.0)],
                mixes
            ))))
            .is_ok());
        // Track 0 sends pre-fader (the fader is down) to Bus 1 at unity.
        let mut source = Route::default();
        source.sends[0] = SendSpec {
            bus: 1,
            level: std::f32::consts::FRAC_1_SQRT_2,
            pre: true,
        };
        assert!(tx
            .push(Command::SetRoute {
                track: 0,
                route: source
            })
            .is_ok());
        // The listening Aux is on track 1, the feeding Aux on track 2: the reverse of the
        // dependency order, so only the mixer's ordering can make the chain work.
        assert!(tx
            .push(Command::SetRoute {
                track: 1,
                route: Route {
                    bus_in: 3,
                    ..Route::default()
                }
            })
            .is_ok());
        assert!(tx
            .push(Command::SetRoute {
                track: 2,
                route: Route {
                    bus_in: 1,
                    output: 3,
                    ..Route::default()
                }
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let buf = render(&mut e, 0.3);
        assert_eq!(e.aux, vec![2, 1], "the feeding Aux runs first");
        let (a_feeding, _) = s.read().track_peaks(2);
        let (a_listening, _) = s.read().track_peaks(1);
        let chained = energy(&buf, 0.0, 0.3);
        assert!(
            a_feeding > 0.05 && a_listening > 0.05,
            "both Aux strips carry the signal: {a_feeding} {a_listening}"
        );
        assert!(chained > 0.01, "the chain reaches the master: {chained}");
        // A direct path (the same note, fader up, no send) has the same energy: the signal
        // arrives once through the chain, it is not summed with a parallel copy.
        let (mut e2, mut tx2, _s2) = rig();
        assert!(tx2
            .push(Command::SetSong(Box::new(Song::new(
                vec![strip_note(0, 2.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx2.push(Command::Play).is_ok());
        let direct = energy(&render(&mut e2, 0.3), 0.0, 0.3);
        assert!(
            (chained / direct - 1.0).abs() < 0.02,
            "the chain adds no second copy: {chained} vs {direct}"
        );
    }

    /// Two Aux strips that feed each other's bus are a loop. It must never feed back: the mixer
    /// clears both the onward output and the input of the looped strips, so the project is
    /// silent and finite instead of running away.
    #[test]
    fn an_aux_bus_loop_is_cleared_and_stays_silent() {
        let (mut e, mut tx, _s) = rig();
        let mixes = vec![
            TrackMix {
                gain_db: -96.0,
                ..TrackMix::default()
            },
            TrackMix::default(),
            TrackMix::default(),
        ];
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![strip_note(0, 2.0)],
                mixes
            ))))
            .is_ok());
        let mut source = Route::default();
        source.sends[0] = SendSpec {
            bus: 1,
            level: 0.7,
            pre: true,
        };
        assert!(tx
            .push(Command::SetRoute {
                track: 0,
                route: source
            })
            .is_ok());
        assert!(tx
            .push(Command::SetRoute {
                track: 1,
                route: Route {
                    bus_in: 1,
                    output: 3,
                    ..Route::default()
                }
            })
            .is_ok());
        assert!(tx
            .push(Command::SetRoute {
                track: 2,
                route: Route {
                    bus_in: 3,
                    output: 1,
                    ..Route::default()
                }
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let buf = render(&mut e, 0.3);
        assert_eq!(e.routes[1].output, 0, "the loop's onward output is cleared");
        assert_eq!(e.routes[2].output, 0);
        assert_eq!(e.routes[1].bus_in, 0, "the loop's input is cleared too");
        assert_eq!(e.routes[2].bus_in, 0);
        assert!(buf.iter().all(|x| x.is_finite()), "a loop must stay finite");
        assert!(
            energy(&buf, 0.0, 0.3) < 1e-6,
            "a loop must be silent: {}",
            energy(&buf, 0.0, 0.3)
        );
    }

    /// A project where no Aux plays into a bus must keep exactly the old order: the strip list
    /// is track index order, so existing renders are unchanged by the dependency ordering.
    #[test]
    fn aux_strips_keep_track_order_when_none_plays_into_a_bus() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![],
                vec![TrackMix::default(); 4]
            ))))
            .is_ok());
        for (track, bus) in [(1u16, 1u16), (2, 2), (3, 3)] {
            assert!(tx
                .push(Command::SetRoute {
                    track,
                    route: Route {
                        bus_in: bus,
                        ..Route::default()
                    }
                })
                .is_ok());
        }
        let _ = render(&mut e, 0.01);
        assert_eq!(e.aux, vec![1, 2, 3]);
    }

    #[test]
    fn automation_plays_the_fader_and_stops_when_it_is_not_followed() {
        let level = |lane: Option<(bool, f32, f32)>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            if let Some((follow, db, offset)) = lane {
                let lane = AutoLane {
                    track: 0,
                    target: AutoTarget::Volume,
                    follow,
                    offset_db: offset,
                    points: vec![AutoPoint::new(0.0, db), AutoPoint::new(100.0, db)],
                };
                assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            let buf = render(&mut e, 0.4);
            energy(&buf, 0.2, 0.4)
        };
        let plain = level(None);
        let quiet = level(Some((true, -20.0, 0.0)));
        let ignored = level(Some((false, -20.0, 0.0)));
        // -20 dB is a tenth of the level, a hundredth of the energy.
        assert!((quiet / plain - 0.01).abs() < 0.004, "{}", quiet / plain);
        assert!((ignored / plain - 1.0).abs() < 1e-3);
        // The VCA's level is added to the lane's value.
        let with_vca = level(Some((true, -14.0, -6.0)));
        assert!(
            (with_vca / quiet - 1.0).abs() < 0.03,
            "{}",
            with_vca / quiet
        );
    }

    #[test]
    fn pan_automation_moves_the_sound_and_a_compressor_reports_its_reduction() {
        use crate::fx::FxKind;
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
            .is_ok());
        let lane = AutoLane {
            track: 0,
            target: AutoTarget::Pan,
            follow: true,
            offset_db: 0.0,
            points: vec![AutoPoint::new(0.0, 1.0)],
        };
        assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
        assert!(tx
            .push(Command::SetInserts {
                track: 0,
                chain: effect(FxKind::Compressor, &[(0, -40.0), (1, 10.0), (2, 1.0)]),
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let buf = render(&mut e, 0.3);
        let left: f32 = buf.iter().step_by(2).skip(2400).map(|x| x * x).sum();
        let right: f32 = buf
            .iter()
            .skip(1)
            .step_by(2)
            .skip(2400)
            .map(|x| x * x)
            .sum();
        assert!(left < right * 1e-4 && right > 0.01, "{left} {right}");
        assert!(
            s.read().gain_reduction(0) > 3.0,
            "{}",
            s.read().gain_reduction(0)
        );
        assert_eq!(s.read().gain_reduction(1), 0.0);
        // Taking the effects away clears the meter.
        assert!(tx
            .push(Command::SetInserts {
                track: 0,
                chain: Box::default(),
            })
            .is_ok());
        render(&mut e, 0.05);
        assert_eq!(s.read().gain_reduction(0), 0.0);
    }

    #[test]
    fn the_analog_compressors_report_their_reduction_to_the_meters() {
        use crate::fx::FxKind;
        for kind in [FxKind::Fet76, FxKind::Opto2a] {
            let (mut e, mut tx, mut s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            let chain = effect(kind, &[]);
            assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            render(&mut e, 0.5);
            let gr = s.read().gain_reduction(0);
            eprintln!("GRPROBE {kind:?} {gr}");
            assert!(gr > 0.3, "{kind:?}: {gr}");
        }
    }

    #[test]
    fn effects_sends_and_automation_do_not_allocate_and_survive_bad_commands() {
        use crate::fx::FxKind;
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 8.0)])))
            .is_ok());
        let aux = Route {
            bus_in: 2,
            ..Route::default()
        };
        let mut route = Route::default();
        route.sends[0] = SendSpec {
            bus: 2,
            level: 0.8,
            pre: false,
        };
        let lane = AutoLane {
            track: 0,
            target: AutoTarget::Volume,
            follow: true,
            offset_db: 0.0,
            points: vec![AutoPoint::new(0.0, 0.0), AutoPoint::new(4.0, -12.0)],
        };
        let cmds = vec![
            Command::SetInserts {
                track: 0,
                chain: effect(FxKind::Reverb, &[]),
            },
            Command::SetInserts {
                track: 1,
                chain: effect(FxKind::Phaser, &[]),
            },
            Command::SetRoute { track: 0, route },
            Command::SetRoute {
                track: 1,
                route: aux,
            },
            Command::SetAutomation(vec![lane.clone()]),
            Command::SetFx {
                track: 0,
                slot: 0,
                params: [f32::NAN; MAX_FX_PARAMS],
                bypass: false,
            },
            Command::SetFx {
                track: 700,
                slot: 9,
                params: [1.0; MAX_FX_PARAMS],
                bypass: true,
            },
            Command::SetRoute {
                track: 5000,
                route: Route::default(),
            },
            Command::SetAutomation(vec![AutoLane {
                track: 4000,
                ..lane
            }]),
            Command::Play,
        ];
        for c in cmds {
            assert!(tx.push(c).is_ok());
        }
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..300 {
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
            assert!(buf.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        }
    }

    #[test]
    fn an_effect_parameter_follows_its_lane_and_goes_back_when_the_lane_stops() {
        use crate::fx::FxKind;
        // A Channel EQ with its mid band at +12 dB: the lane (position 0 = -18 dB) pulls it
        // down while it is played.
        let level = |lane: Option<bool>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            // The new EQ's band 3 is a bell at 440 Hz, +12 dB.
            let gain = crate::eq::index(2, crate::eq::field::GAIN);
            let chain = effect(
                FxKind::MultiEq,
                &[
                    (crate::eq::index(2, crate::eq::field::FREQ), 440.0),
                    (gain, 12.0),
                    (crate::eq::index(2, crate::eq::field::Q), 0.5),
                ],
            );
            assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
            if let Some(follow) = lane {
                let lane = AutoLane {
                    track: 0,
                    target: AutoTarget::Fx {
                        slot: 0,
                        param: gain as u8,
                    },
                    follow,
                    offset_db: 0.0,
                    points: vec![AutoPoint::new(0.0, 0.0)],
                };
                assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            energy(&render(&mut e, 0.4), 0.2, 0.4)
        };
        let plain = level(None);
        let played = level(Some(true));
        let ignored = level(Some(false));
        assert!(played < plain * 0.5, "{played} {plain}");
        assert!((ignored / plain - 1.0).abs() < 1e-3, "{ignored} {plain}");

        // Stopping the lane puts the user's value back.
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 8.0)])))
            .is_ok());
        assert!(tx
            .push(Command::SetInserts {
                track: 0,
                chain: effect(
                    FxKind::MultiEq,
                    &[(crate::eq::index(2, crate::eq::field::GAIN), 12.0)],
                ),
            })
            .is_ok());
        let mut lane = AutoLane {
            track: 0,
            target: AutoTarget::Fx {
                slot: 0,
                param: crate::eq::index(2, crate::eq::field::GAIN) as u8,
            },
            follow: true,
            offset_db: 0.0,
            points: vec![AutoPoint::new(0.0, 0.0)],
        };
        assert!(tx.push(Command::SetAutomation(vec![lane.clone()])).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        render(&mut e, 0.1);
        let gain = crate::eq::index(2, crate::eq::field::GAIN);
        let moved = e.chains[0].as_ref().map(|c| c.fx[0].current()[gain]);
        // The lane point is 0 of the band gain's range, which is ±30 dB (Pro-Q 4's).
        assert_eq!(moved, Some(-30.0));
        lane.follow = false;
        assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
        render(&mut e, 0.1);
        let back = e.chains[0].as_ref().map(|c| c.fx[0].current()[gain]);
        assert_eq!(back, Some(12.0));
    }

    #[test]
    fn the_capture_ring_gets_the_master_output() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
            .is_ok());
        let (frames, mut received) = rtrb::RingBuffer::<[f32; 2]>::new(4096);
        let dropped = Arc::new(AtomicU64::new(0));
        let capture = CaptureSink {
            frames,
            dropped: dropped.clone(),
        };
        assert!(tx.push(Command::SetCapture(Some(capture))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut out = vec![0.0f32; 512 * 2];
        e.process(&mut out);
        let mut frames = Vec::new();
        while let Ok(frame) = received.pop() {
            frames.push(frame);
        }
        assert_eq!(frames.len(), 512);
        for (i, frame) in frames.iter().enumerate() {
            assert_eq!((frame[0], frame[1]), (out[2 * i], out[2 * i + 1]));
        }
        // Stopping the capture lets no more frames through.
        assert!(tx.push(Command::SetCapture(None)).is_ok());
        e.process(&mut out);
        let mut after = 0;
        while received.pop().is_ok() {
            after += 1;
        }
        assert_eq!(after, 0);
        assert_eq!(dropped.load(Ordering::Relaxed), 0, "nothing was lost");
    }

    #[test]
    fn a_full_capture_ring_counts_the_frames_it_loses() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
            .is_ok());
        let (frames, _received) = rtrb::RingBuffer::<[f32; 2]>::new(4);
        let dropped = Arc::new(AtomicU64::new(0));
        let capture = CaptureSink {
            frames,
            dropped: dropped.clone(),
        };
        assert!(tx.push(Command::SetCapture(Some(capture))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut out = vec![0.0f32; 512 * 2];
        e.process(&mut out);
        assert_eq!(
            dropped.load(Ordering::Relaxed),
            512 - 4,
            "a ring of 4 keeps 4"
        );
    }

    #[test]
    fn a_send_level_follows_its_lane_and_goes_back_when_the_lane_stops() {
        // Track 0 sends to bus 2 at half its fader; track 1 is the Aux that plays bus 2.
        let level = |follow: bool| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            let mut route = Route::default();
            route.sends[0] = SendSpec {
                bus: 2,
                level: 0.5,
                pre: false,
            };
            assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
            assert!(tx
                .push(Command::SetRoute {
                    track: 1,
                    route: Route {
                        bus_in: 2,
                        ..Route::default()
                    },
                })
                .is_ok());
            assert!(tx
                .push(Command::SetAutomation(vec![AutoLane {
                    track: 0,
                    target: AutoTarget::Send { slot: 0 },
                    follow,
                    offset_db: 0.0,
                    points: vec![AutoPoint::new(0.0, 1.0)],
                }]))
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            energy(&render(&mut e, 0.4), 0.2, 0.4)
        };
        let played = level(true);
        let ignored = level(false);
        // The lane opens the send to 1.0 (twice the fader) instead of the knob's 0.5.
        assert!(played > ignored * 2.0, "{played} {ignored}");

        // A lane that stops following no longer moves the send.
        let (mut e, mut tx, _s) = rig();
        let mut lane = AutoLane {
            track: 0,
            target: AutoTarget::Send { slot: 0 },
            follow: true,
            offset_db: 0.0,
            points: vec![AutoPoint::new(0.0, 0.9)],
        };
        assert!(tx.push(Command::SetAutomation(vec![lane.clone()])).is_ok());
        e.drain_commands();
        let beat = e.beat;
        e.update_automation(beat);
        assert_eq!(e.auto_send[0][0], Some(0.9));
        lane.follow = false;
        assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
        e.drain_commands();
        assert_eq!(e.auto_send[0][0], None);
    }

    #[test]
    fn compensation_delays_a_strip_and_the_sum_keeps_quiet_signals() {
        // A strip delayed by 100 samples before its fader and 50 after.
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetSong(two_tracks_song(vec![]))).is_ok());
        assert!(tx
            .push(Command::SetPdc {
                track: 0,
                pdc: Box::new(Pdc::new(100, 50)),
            })
            .is_ok());
        e.drain_commands();
        let mut first = None;
        for i in 0..400 {
            if i == 10 {
                e.in_l[0] = 0.5;
                e.in_r[0] = -0.5;
                e.touched[0] = true;
                e.dirty.push(0);
            }
            let (l, r) = e.mix_strips();
            if first.is_none() && l != 0.0 {
                assert!((l - 0.5).abs() < 1e-6 && (r + 0.5).abs() < 1e-6, "{l} {r}");
                first = Some(i);
            }
        }
        assert_eq!(first, Some(10 + 150));

        // 64-bit sums: 1000 and -1000 cancel and what was between them is still there (in
        // 32 bits the 0.00001 would be lost: the spacing of numbers near 1000 is 0.00006).
        let (mut e, _tx, _s) = rig();
        for (t, v) in [(0usize, 1000.0f64), (1, 0.00001), (2, -1000.0)] {
            e.in_l[t] = v;
            e.touched[t] = true;
            e.dirty.push(t as u16);
        }
        let (l, _) = e.mix_strips();
        assert!((l - 0.00001).abs() < 1e-12, "{l}");
        assert!(e.dirty.is_empty() && e.in_l[0] == 0.0);
        // Garbage: the old compensation comes back through the queue, and a track past the
        // end is ignored.
        let (mut e, mut tx, _s) = rig();
        for pdc in [Pdc::new(1, 1), Pdc::new(2, 2)] {
            assert!(tx
                .push(Command::SetPdc {
                    track: 3,
                    pdc: Box::new(pdc)
                })
                .is_ok());
        }
        assert!(tx
            .push(Command::SetPdc {
                track: 9000,
                pdc: Box::new(Pdc::new(5, 5))
            })
            .is_ok());
        render(&mut e, 0.01);
        assert_eq!(e.pdc[3].as_ref().map(|p| p.lengths()), Some((2, 2)));
    }

    /// One-bin DFT magnitude of `samples` at `hz` (the engine's 48 kHz rate).
    fn energy_at(samples: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (n, x) in samples.iter().enumerate() {
            let phase = std::f32::consts::TAU * hz * n as f32 / 48_000.0;
            re += x * phase.cos();
            im -= x * phase.sin();
        }
        (re * re + im * im).sqrt() / samples.len() as f32
    }

    /// Mean absolute first difference: grows with high-frequency content (key click, noise).
    fn roughness(samples: &[f32]) -> f32 {
        samples.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / samples.len() as f32
    }

    fn organ(drawbars: [u8; 9]) -> SynthPatch {
        SynthPatch {
            voice: VoiceKind::DrawbarOrgan,
            drawbars,
            ..SynthPatch::default()
        }
    }

    #[test]
    fn drawbar_organ_plays_the_selected_harmonics() {
        // A4: the 8' drawbar is the 440 Hz fundamental, the 16' drawbar the octave below.
        let eight = play_note_with(organ([0, 0, 8, 0, 0, 0, 0, 0, 0]), 69, 24_000);
        let base = energy_at(&eight, 440.0);
        assert!(base > 0.008, "fundamental {base}");
        assert!(energy_at(&eight, 220.0) < base * 0.1);
        assert!(energy_at(&eight, 880.0) < base * 0.1);

        let sixteen = play_note_with(organ([8, 0, 0, 0, 0, 0, 0, 0, 0]), 69, 24_000);
        let sub = energy_at(&sixteen, 220.0);
        assert!(sub > 0.008, "sub-octave {sub}");
        assert!(energy_at(&sixteen, 440.0) < sub * 0.1);
    }

    #[test]
    fn organ_percussion_decays_after_the_attack() {
        let patch = SynthPatch {
            percussion: 3,
            percussion_decay: 0.1,
            percussion_level: 1.0,
            ..organ([0, 0, 8, 0, 0, 0, 0, 0, 0])
        };
        let samples = play_note_with(patch, 69, 24_000);
        // The steady 8' drawbar has no third harmonic, so 1320 Hz is percussion only.
        let early = energy_at(&samples[..4_800], 1_320.0);
        let late = energy_at(&samples[19_200..], 1_320.0);
        assert!(early > late * 5.0, "early {early}, late {late}");
        assert!(late < early * 0.2);
    }

    #[test]
    fn organ_key_click_is_a_short_transient() {
        let without = play_note_with(organ([0, 0, 8, 0, 0, 0, 0, 0, 0]), 69, 24_000);
        let patch = SynthPatch {
            key_click: 1.0,
            ..organ([0, 0, 8, 0, 0, 0, 0, 0, 0])
        };
        let with = play_note_with(patch, 69, 24_000);
        // The click is high-frequency noise for a few milliseconds; the tone is a slow 440 Hz
        // sine. Compare the first two milliseconds with and without the click.
        let clicked = roughness(&with[..96]);
        let plain = roughness(&without[..96]);
        assert!(clicked > plain * 1.5, "clicked {clicked}, plain {plain}");
        // And it is gone by half a second.
        assert!(roughness(&with[19_200..]) < clicked * 0.5);
    }

    #[test]
    fn organ_leslie_modulates_the_amplitude() {
        fn swing(samples: &[f32]) -> f32 {
            // Ratio of the loudest 21 ms window to the quietest, over steady tone.
            let windows: Vec<f32> = samples[9_600..19_200]
                .chunks(1_024)
                .map(|w| (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt())
                .collect();
            let loud = windows.iter().copied().fold(0.0f32, f32::max);
            let quiet = windows.iter().copied().fold(f32::MAX, f32::min);
            loud / quiet.max(1e-9)
        }

        let still = play_note_with(organ([0, 0, 8, 0, 0, 0, 0, 0, 0]), 69, 24_000);
        let moving = play_note_with(
            SynthPatch {
                leslie: 2,
                leslie_depth: 1.0,
                ..organ([0, 0, 8, 0, 0, 0, 0, 0, 0])
            },
            69,
            24_000,
        );
        assert!(swing(&still) < 1.1, "still {}", swing(&still));
        assert!(
            swing(&moving) > swing(&still) * 1.3,
            "moving {} still {}",
            swing(&moving),
            swing(&still)
        );
    }

    // ---------------------------------------------------------------- MIDI region gain

    /// Renders one held note on track 0 with the given region gain stages, 0.4 s at 48 kHz.
    fn render_region_gain(gains: Vec<RegionGain>) -> Vec<f32> {
        let (mut e, mut tx, _s) = rig();
        let note = NoteEvent {
            start_beat: 0.0,
            end_beat: 8.0,
            pitch: 69,
            vel: 100,
            track: 0,
        };
        let song = Song::new(vec![note], vec![TrackMix::default()]).with_region_gains(gains);
        assert_eq!(song.notes[0].vel, 100, "the note's velocity is not touched");
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4 * 48_000 * 2];
        e.process(&mut buf);
        buf
    }

    #[test]
    fn a_region_gain_halves_the_track_output_without_rewriting_the_notes() {
        let dry = render_region_gain(Vec::new());
        let half = render_region_gain(vec![RegionGain {
            track: 0,
            start_beat: 0.0,
            end_beat: 8.0,
            gain: 0.5,
        }]);
        assert!(dry.iter().any(|x| x.abs() > 0.01), "the note sounds");
        for (i, (d, h)) in dry.iter().zip(&half).enumerate() {
            assert_eq!(*h, d * 0.5, "frame {i}: {h} is not half of {d}");
        }
    }

    #[test]
    fn a_region_gain_applies_only_inside_the_region_s_span() {
        let dry = render_region_gain(Vec::new());
        // The gain covers beats 2..4 (1 s..2 s at 120 BPM): the note plays before and after.
        let gated = render_region_gain(vec![RegionGain {
            track: 0,
            start_beat: 2.0,
            end_beat: 4.0,
            gain: 0.5,
        }]);
        // Sample positions are interleaved frames: `frame(secs) * 2` is a sample position.
        let frame = |secs: f64| (secs * 48_000.0) as usize;
        let (a, b) = (frame(0.2) * 2, frame(0.8) * 2);
        let diff = |x: &[f32], y: &[f32], a: usize, b: usize| {
            (a..b.min(x.len()).min(y.len()))
                .find(|&i| x[i] != y[i])
                .map(|i| (i, x[i], y[i]))
        };
        assert_eq!(diff(&gated, &dry, a, b), None, "outside the span the same");
        let (a, b) = (frame(2.2) * 2, frame(4.0) * 2);
        assert_eq!(diff(&gated, &dry, a, b), None, "past the span the same");
        // Inside it (past the 5 ms ramp) it is exactly half.
        let (a, b) = (frame(1.2) * 2, frame(1.8) * 2);
        let wrong = (a..b).find(|&i| gated[i] != dry[i] * 0.5);
        assert_eq!(
            wrong.map(|i| (i, gated[i], dry[i] * 0.5)),
            None,
            "inside the span every sample is exactly half"
        );
    }

    // ---- Live-track buffer (perf step 1) ------------------------------------------------
    //
    // The track the user is playing through (armed / selected / monitored / with a plug-in
    // editor open) runs its hosted plug-ins at the device callback size; every other track
    // keeps PLUGIN_BLOCK. These tests pin the three promises: same output, no added latency
    // on the live track, and background tracks at their old position.

    /// A hosted effect that reproduces the input and records the block lengths it was fed.
    struct BlockProbe(std::sync::Arc<std::sync::Mutex<Vec<usize>>>);

    impl crate::plugin::BlockEffect for BlockProbe {
        fn set_param(&mut self, _index: usize, _norm: f32) {}
        fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
            if let Ok(mut blocks) = self.0.lock() {
                blocks.push(in_l.len());
            }
            out_l.copy_from_slice(in_l);
            out_r.copy_from_slice(in_r);
        }
        fn reset(&mut self) {}
    }

    /// A hosted effect with a per-sample gain: block-size independent by construction, so the
    /// live track's block and a background track's block can be compared bit for bit.
    struct Gain(f32);

    impl crate::plugin::BlockEffect for Gain {
        fn set_param(&mut self, _index: usize, _norm: f32) {}
        fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
            for i in 0..in_l.len() {
                out_l[i] = in_l[i] * self.0;
                out_r[i] = in_r[i] * self.0;
            }
        }
        fn reset(&mut self) {}
    }

    /// A hosted effect that plays one impulse at the first frame of its first block; where the
    /// impulse comes out is the block latency.
    struct Impulse {
        fired: bool,
    }

    impl crate::plugin::BlockEffect for Impulse {
        fn set_param(&mut self, _index: usize, _norm: f32) {}
        fn process(&mut self, in_l: &[f32], _in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
            out_l.fill(0.0);
            out_r.fill(0.0);
            if !self.fired && !in_l.is_empty() {
                out_l[0] = 1.0;
                out_r[0] = 1.0;
                self.fired = true;
            }
        }
        fn reset(&mut self) {
            self.fired = false;
        }
    }

    /// A one-effect chain with `plugin` in slot 0.
    fn plugin_chain(plugin: Box<dyn crate::plugin::BlockEffect>) -> Box<Chain> {
        let mut fx = Fx::new(FxKind::Plugin, FxKind::Plugin.defaults(), false, 48_000.0);
        fx.set_plugin(plugin);
        Box::new(Chain::new(vec![fx]))
    }

    fn live_mask(tracks: &[usize]) -> [u64; LIVE_TRACK_WORDS] {
        let mut mask = [0u64; LIVE_TRACK_WORDS];
        for &t in tracks {
            mask[t / 64] |= 1u64 << (t % 64);
        }
        mask
    }

    /// Plays `callbacks` callbacks of `frames` frames and returns the interleaved output.
    fn render_callbacks(core: &mut EngineCore, callbacks: usize, frames: usize) -> Vec<f32> {
        let mut out = vec![0f32; callbacks * frames * 2];
        for c in 0..callbacks {
            let buf = &mut out[c * frames * 2..(c + 1) * frames * 2];
            core.process(buf);
        }
        out
    }

    #[test]
    fn the_live_track_buffer_does_not_change_the_project_output() {
        // A project of stock effects: the live flag may only change how hosted plug-ins are
        // scheduled, and there are none, so the samples must be identical to the old path.
        fn run(live: Option<[u64; LIVE_TRACK_WORDS]>) -> Vec<f32> {
            let (mut core, mut tx, _) = rig();
            let tracks = 5;
            let notes: Vec<NoteEvent> = (0..tracks)
                .flat_map(|t| {
                    (0..8).map(move |i| NoteEvent {
                        start_beat: i as f64 * 0.5,
                        end_beat: i as f64 * 0.5 + 1.0,
                        pitch: 48 + (t * 5 + i) as u8 % 24,
                        vel: 90,
                        track: t as u16,
                    })
                })
                .collect();
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    notes,
                    vec![TrackMix::default(); tracks]
                ))))
                .is_ok());
            assert!(tx
                .push(Command::SetTempoMap(Box::new(TempoMap::constant(
                    120.0,
                    (4, 4)
                ))))
                .is_ok());
            // Effects on four of the five tracks: EQ, compressor, delay, pult EQ.
            let chains: Vec<(u16, Vec<Fx>)> = vec![
                (
                    0,
                    vec![Fx::new(
                        FxKind::ChannelEq,
                        crate::eq::defaults(),
                        false,
                        48_000.0,
                    )],
                ),
                (
                    1,
                    vec![
                        Fx::new(
                            FxKind::Compressor,
                            FxKind::Compressor.defaults(),
                            false,
                            48_000.0,
                        ),
                        Fx::new(FxKind::PultEq, FxKind::PultEq.defaults(), false, 48_000.0),
                    ],
                ),
                (
                    2,
                    vec![Fx::new(
                        FxKind::Delay,
                        FxKind::Delay.defaults(),
                        false,
                        48_000.0,
                    )],
                ),
                (
                    3,
                    vec![Fx::new(
                        FxKind::ChannelEq,
                        crate::eq::defaults(),
                        false,
                        48_000.0,
                    )],
                ),
            ];
            for (track, fx) in chains {
                assert!(tx
                    .push(Command::SetInserts {
                        track,
                        chain: Box::new(Chain::new(fx)),
                    })
                    .is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            if let Some(mask) = live {
                assert!(tx.push(Command::SetLiveTracks { mask }).is_ok());
            }
            core.set_device_info(128, 0);
            render_callbacks(&mut core, 400, 128)
        }
        let before = run(None);
        let after = run(Some(live_mask(&[0, 1, 4])));
        assert_eq!(before.len(), after.len());
        assert_eq!(
            before, after,
            "the live-track buffer changed the project output"
        );
    }

    #[test]
    fn a_region_gain_can_change_while_the_transport_plays() {
        // Two identical engines play the same note; one gets the gain change after the first
        // callback, the other does not. Their instruments are in the same state, so the one
        // with the gain is exactly half the other once the 5 ms ramp is over.
        let play = || {
            let (e, mut tx, _s) = rig();
            let note = NoteEvent {
                start_beat: 0.0,
                end_beat: 64.0,
                pitch: 69,
                vel: 100,
                track: 0,
            };
            let song = Song::new(vec![note], vec![TrackMix::default()]);
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            (e, tx)
        };
        let (mut plain, mut ptx) = play();
        let (mut gained, mut gtx) = play();
        let mut first = vec![0.0f32; 4_800 * 2];
        plain.process(&mut first);
        gained.process(&mut first);
        assert!(ptx.push(Command::set_region_gains(Vec::new())).is_ok());
        assert!(gtx
            .push(Command::set_region_gains(vec![RegionGain {
                track: 0,
                start_beat: 0.0,
                end_beat: 64.0,
                gain: 0.5,
            }]))
            .is_ok());
        let mut dry = vec![0.0f32; 4_800 * 2];
        let mut half = vec![0.0f32; 4_800 * 2];
        plain.process(&mut dry);
        gained.process(&mut half);
        // The ramp is 5 ms = 240 frames: after that the two are exactly a factor of two apart.
        for i in (240..4_800).step_by(2) {
            let (l, r) = (dry[i * 2], dry[i * 2 + 1]);
            assert_eq!(half[i * 2], l * 0.5, "frame {i}");
            assert_eq!(half[i * 2 + 1], r * 0.5, "frame {i}");
        }
        // Inside the ramp the gain moves smoothly: every sample is between the two levels.
        for i in (0..240).step_by(2) {
            let dry = dry[i * 2];
            let half = half[i * 2];
            if dry.signum() != half.signum() {
                assert!(half.abs() <= dry.abs() + 1e-6, "no jump at frame {i}");
            } else {
                assert!(half.abs() <= dry.abs() + 1e-6, "no boost at frame {i}");
            }
        }
    }

    #[test]
    fn a_live_track_does_not_change_a_background_tracks_hosted_plug_in() {
        // The same hosted, block-size independent plug-in on a background track: its output is
        // bit for bit what the old path made, live tracks or not. That is the "background
        // tracks stay in sync" promise: nothing on them moves.
        fn run(live: Option<[u64; LIVE_TRACK_WORDS]>) -> Vec<f32> {
            let (mut core, mut tx, _) = rig();
            let notes: Vec<NoteEvent> = (0..2)
                .flat_map(|t| {
                    (0..4).map(move |i| NoteEvent {
                        start_beat: i as f64 * 0.5,
                        end_beat: i as f64 * 0.5 + 1.0,
                        pitch: 48 + (t * 7 + i) as u8 % 24,
                        vel: 90,
                        track: t as u16,
                    })
                })
                .collect();
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    notes,
                    vec![TrackMix::default(); 2]
                ))))
                .is_ok());
            // Track 1 is the background track with the hosted gain; track 0 gets stock effects.
            assert!(tx
                .push(Command::SetInserts {
                    track: 0,
                    chain: Box::new(Chain::new(vec![Fx::new(
                        FxKind::ChannelEq,
                        crate::eq::defaults(),
                        false,
                        48_000.0,
                    )])),
                })
                .is_ok());
            assert!(tx
                .push(Command::SetInserts {
                    track: 1,
                    chain: plugin_chain(Box::new(Gain(0.5))),
                })
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            if let Some(mask) = live {
                assert!(tx.push(Command::SetLiveTracks { mask }).is_ok());
            }
            core.set_device_info(128, 0);
            // Solo track 1 so the comparison is that track's hosted plug-in alone.
            assert!(tx
                .push(Command::SetTrackMix {
                    track: 1,
                    mix: TrackMix {
                        solo: true,
                        ..TrackMix::default()
                    },
                })
                .is_ok());
            render_callbacks(&mut core, 400, 128)
        }
        assert_eq!(run(None), run(Some(live_mask(&[0]))));
    }

    #[test]
    fn a_live_plugin_is_one_callback_late_not_one_plugin_block() {
        fn impulse_frame(live: Option<[u64; LIVE_TRACK_WORDS]>) -> usize {
            let (mut core, mut tx, _) = rig();
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    vec![],
                    vec![TrackMix::default()]
                ))))
                .is_ok());
            assert!(tx
                .push(Command::SetInserts {
                    track: 0,
                    chain: plugin_chain(Box::new(Impulse { fired: false })),
                })
                .is_ok());
            core.set_device_info(128, 0);
            if let Some(mask) = live {
                assert!(tx.push(Command::SetLiveTracks { mask }).is_ok());
            }
            let out = render_callbacks(&mut core, 32, 128);
            out.chunks_exact(2)
                .position(|frame| frame[0] != 0.0)
                .unwrap_or(usize::MAX)
        }
        // A background track's plug-in renders ahead on a helper: two PLUGIN_BLOCKs late
        // (`slot_delay`), which the delay compensation makes up for.
        assert_eq!(impulse_frame(None), crate::plugin::slot_delay(PLUGIN_BLOCK));
        // The live track: the device callback's size late, and not a sample more.
        assert_eq!(impulse_frame(Some(live_mask(&[0]))), 128);
    }

    #[test]
    fn a_live_plugin_processes_the_callback_block_and_a_background_plugin_the_plugin_block() {
        let live_blocks = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let background_blocks = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (mut core, mut tx, _) = rig();
        let notes: Vec<NoteEvent> = (0..2)
            .map(|t| NoteEvent {
                start_beat: 0.0,
                end_beat: 8.0,
                pitch: 60 + t as u8,
                vel: 90,
                track: t as u16,
            })
            .collect();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                notes,
                vec![TrackMix::default(); 2]
            ))))
            .is_ok());
        assert!(tx
            .push(Command::SetInserts {
                track: 0,
                chain: plugin_chain(Box::new(BlockProbe(live_blocks.clone()))),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetInserts {
                track: 1,
                chain: plugin_chain(Box::new(BlockProbe(background_blocks.clone()))),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetLiveTracks {
                mask: live_mask(&[0])
            })
            .is_ok());
        core.set_device_info(128, 0);
        render_callbacks(&mut core, 9, 128);
        let live = live_blocks.lock().map(|b| b.clone()).unwrap_or_default();
        let background = background_blocks
            .lock()
            .map(|b| b.clone())
            .unwrap_or_default();
        assert!(!live.is_empty(), "the live plug-in ran");
        assert!(live.iter().all(|&n| n == 128), "live blocks {live:?}");
        assert_eq!(
            background,
            vec![PLUGIN_BLOCK],
            "background blocks {background:?}"
        );
    }

    #[test]
    fn switching_the_live_track_does_not_allocate_on_the_audio_thread() {
        let (mut core, mut tx, _) = rig();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![],
                vec![TrackMix::default(); 2]
            ))))
            .is_ok());
        assert!(tx
            .push(Command::SetInserts {
                track: 0,
                chain: plugin_chain(Box::new(Gain(0.5))),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetInserts {
                track: 1,
                chain: plugin_chain(Box::new(Gain(0.5))),
            })
            .is_ok());
        core.set_device_info(128, 0);
        let mut buf = vec![0f32; 128 * 2];
        assert_no_alloc::assert_no_alloc(|| core.process(&mut buf));
        // Arming track 1, then going back to track 0: the mask arrives in a command the audio
        // thread drains, and the blocks switch without the callback allocating.
        assert!(tx
            .push(Command::SetLiveTracks {
                mask: live_mask(&[1])
            })
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| core.process(&mut buf));
        assert!(tx
            .push(Command::SetLiveTracks {
                mask: live_mask(&[0])
            })
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| core.process(&mut buf));
        // A device change (a new callback size) re-points the live blocks once, also in place.
        let mut big = vec![0f32; 256 * 2];
        core.set_device_info(256, 0);
        assert_no_alloc::assert_no_alloc(|| core.process(&mut big));
    }

    // ---------------------------------------------------------------- the channel format

    /// The fold itself: the Mono mean on both channels, Stereo untouched, and a centred
    /// signal unchanged (the pass-through case is exact).
    #[test]
    fn the_mono_fold_is_the_mean_and_stereo_is_untouched() {
        let (l, r) = fold_mono(ChannelFormat::Mono, 0.8, -0.2);
        assert!((l - 0.3).abs() < 1e-12 && (r - 0.3).abs() < 1e-12, "{l} {r}");
        assert_eq!(fold_mono(ChannelFormat::Stereo, 0.8, -0.2), (0.8, -0.2));
        assert_eq!(fold_mono(ChannelFormat::Mono, 0.25, 0.25), (0.25, 0.25));
    }

    /// A Mono route sums a simple strip to the centre; a Stereo route passes the pair, and
    /// setting the format back restores it (the change is not a one-way trip).
    #[test]
    fn a_mono_strip_sums_its_signal_to_the_centre_and_stereo_passes_it() {
        use crate::routing::{ChannelFormat, Route};
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetSong(two_tracks_song(vec![]))).is_ok());
        e.drain_commands();

        // Stereo (the default): both channels.
        e.in_l[0] = 0.8;
        e.in_r[0] = -0.2;
        e.touched[0] = true;
        e.dirty.push(0);
        let (l, r) = e.mix_strips();
        assert!((l - 0.8).abs() < 1e-6 && (r + 0.2).abs() < 1e-6, "{l} {r}");

        // Mono: the mean on both, and the meters read the same.
        assert!(tx
            .push(Command::SetRoute {
                track: 0,
                route: Route {
                    format: ChannelFormat::Mono,
                    ..Route::default()
                },
            })
            .is_ok());
        e.drain_commands();
        // Clear the peak-hold so the meters show this render, not the stereo one before it.
        e.track_pk_l[0] = 0.0;
        e.track_pk_r[0] = 0.0;
        e.in_l[0] = 0.8;
        e.in_r[0] = -0.2;
        e.touched[0] = true;
        e.dirty.push(0);
        let (l, r) = e.mix_strips();
        assert!((l - 0.3).abs() < 1e-6, "{l}");
        assert_eq!(l, r, "the Mono strip is centred");
        assert_eq!(e.track_pk_l[0], e.track_pk_r[0], "its meters read the same");

        // Back to Stereo: the pair returns.
        assert!(tx
            .push(Command::SetRoute {
                track: 0,
                route: Route::default(),
            })
            .is_ok());
        e.drain_commands();
        e.in_l[0] = 0.8;
        e.in_r[0] = -0.2;
        e.touched[0] = true;
        e.dirty.push(0);
        let (l, r) = e.mix_strips();
        assert!((l - 0.8).abs() < 1e-6 && (r + 0.2).abs() < 1e-6, "{l} {r}");
    }

    /// A complex strip (one with a send) folds too: its peak meters are centred although the
    /// input pair was not.
    #[test]
    fn a_mono_strip_with_a_send_still_folds_its_output() {
        use crate::routing::{ChannelFormat, Route, SendSpec};
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetSong(two_tracks_song(vec![]))).is_ok());
        let mut route = Route {
            format: ChannelFormat::Mono,
            ..Route::default()
        };
        route.sends[0] = SendSpec {
            bus: 1,
            level: 0.5,
            pre: false,
        };
        assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
        e.drain_commands();
        e.in_l[0] = 0.8;
        e.in_r[0] = -0.2;
        e.touched[0] = true;
        e.dirty.push(0);
        let _ = e.mix_strips();
        assert_eq!(
            e.track_pk_l[0], e.track_pk_r[0],
            "the complex strip folded its output"
        );
        assert!(e.track_pk_l[0] > 0.0, "and it is not silent");
    }

    /// The format rides on the route through `sanitized` and equality; it is not a bus number.
    #[test]
    fn the_route_carries_the_format_and_sanitizing_keeps_it() {
        use crate::routing::{ChannelFormat, Route};
        let mono = Route {
            format: ChannelFormat::Mono,
            ..Route::default()
        };
        assert_ne!(mono, Route::default(), "a format change is a different route");
        assert_eq!(mono.sanitized(), mono);
        assert_eq!(mono.sanitized().format, ChannelFormat::Mono);
        assert_eq!(mono.top_bus(), 0, "the format is not a bus");
        let wild = Route {
            bus_in: 900,
            output: 900,
            format: ChannelFormat::Mono,
            sends: [SendSpec {
                bus: 900,
                level: 2.0,
                pre: true,
            }; MAX_SENDS],
        };
        let fixed = wild.sanitized();
        assert_eq!(fixed.format, ChannelFormat::Mono);
        assert_eq!((fixed.bus_in, fixed.output), (0, 0));
    }

    /// Q28: the Stereo Out's Mono fold sums the whole mix at the output stage, so a hard-left
    /// signal leaves both channels equal (the meters and bounce see the folded output).
    #[test]
    fn the_stereo_out_mono_fold_sums_the_whole_mix_to_both_channels() {
        let (mut e, mut tx, _s) = rig();
        let mut mix = TrackMix::default();
        mix.pan = -1.0;
        let song = Song::new(vec![note(0.0, 4.0)], vec![mix]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::SetMasterGain { linear: 1.0 }).is_ok());
        assert!(tx.push(Command::SetMasterFormat {
            format: ChannelFormat::Mono
        })
        .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let buf = render(&mut e, 0.2);
        // The commands land in the first block; skip it and the gain ramp.
        let skip = 4096 * 2;
        let mut heard = false;
        for frame in buf[skip..].chunks_exact(2) {
            assert!(
                (frame[0] - frame[1]).abs() < 1e-6,
                "left and right are equal after the fold: {:?}",
                frame
            );
            heard |= frame[0].abs() > 1e-4;
        }
        assert!(heard, "there is sound");
    }

    /// The block pipeline over several threads must render exactly what one thread renders:
    /// the strips are independent, and the mix (buses, order) stays on the audio thread.
    #[test]
    fn parallel_strips_render_the_same_samples_as_one_thread() {
        use crate::routing::{Route, SendSpec};

        fn scene(threads: usize) -> Vec<f32> {
            let (mut tx, rx) = rtrb::RingBuffer::new(64);
            let (gtx, mut grx) = rtrb::RingBuffer::new(8);
            let mut core = EngineCore::new_with_threads(
                48_000,
                rx,
                gtx,
                Arc::new(Shared::new()),
                threads,
            );
            let notes = vec![
                NoteEvent {
                    track: 0,
                    ..note(0.0, 4.0)
                },
                NoteEvent {
                    track: 1,
                    ..note(0.5, 4.0)
                },
            ];
            let song = Song::new(notes, vec![TrackMix::default(); 3]);
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            for track in 0..2u16 {
                assert!(tx
                    .push(Command::SetTrackPatch {
                        track,
                        patch: SynthPatch::default(),
                    })
                    .is_ok());
            }
            assert!(tx
                .push(Command::SetInserts {
                    track: 0,
                    chain: Box::new(Chain::new(vec![
                        Fx::new(FxKind::ChannelEq, FxKind::ChannelEq.defaults(), false, 48_000.0),
                        Fx::new(FxKind::Compressor, FxKind::Compressor.defaults(), false, 48_000.0),
                    ])),
                })
                .is_ok());
            assert!(tx
                .push(Command::SetInserts {
                    track: 1,
                    chain: Box::new(Chain::new(vec![Fx::new(
                        FxKind::Delay,
                        FxKind::Delay.defaults(),
                        false,
                        48_000.0,
                    )])),
                })
                .is_ok());
            let mut sent = Route::default();
            sent.sends[0] = SendSpec {
                bus: 1,
                level: 0.5,
                pre: false,
            };
            assert!(tx.push(Command::SetRoute { track: 1, route: sent }).is_ok());
            let aux = Route {
                bus_in: 1,
                ..Route::default()
            };
            assert!(tx.push(Command::SetRoute { track: 2, route: aux }).is_ok());
            assert!(tx
                .push(Command::SetInserts {
                    track: 2,
                    chain: Box::new(Chain::new(vec![Fx::new(
                        FxKind::Reverb,
                        FxKind::Reverb.defaults(),
                        false,
                        48_000.0,
                    )])),
                })
                .is_ok());
            assert!(tx
                .push(Command::SetPdc {
                    track: 0,
                    pdc: Box::new(Pdc::new(64, 32)),
                })
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 300 * 2];
            for _ in 0..160 {
                core.process(&mut buf);
                out.extend_from_slice(&buf);
                while grx.pop().is_ok() {}
            }
            out
        }

        let one = scene(1);
        let many = scene(4);
        assert_eq!(one, many, "the strips' threads changed the samples");
    }


    #[test]
    fn the_strip_thread_count_is_what_the_engine_was_made_with() {
        // The device engine is built with one thread per core (capped); the offline renderer
        // with one. Reporting the count is what makes a multicore measurement attributable.
        let make = |threads: usize| {
            let (_tx, rx) = rtrb::RingBuffer::<Command>::new(8);
            let (gtx, _grx) = rtrb::RingBuffer::new(8);
            EngineCore::new_with_threads(48_000, rx, gtx, Arc::new(Shared::new()), threads)
        };
        assert_eq!(make(1).processing_threads(), 1);
        assert_eq!(make(4).processing_threads(), 4);
    }
}
