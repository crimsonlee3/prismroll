//! Auto Sampler: plays an instrument across a note and velocity range, records the result, and
//! builds a mapped Sampler instrument from it (Logic Pro: Auto Sampler).
//!
//! **The rendered samples belong to whoever owns the source instrument.** They are for the
//! owner's own personal use and must not be redistributed.
//!
//! Part A is the pure core: a [`Plan`], loop detection, silence trimming and the zones the
//! recorded samples make. It has no audio device, no files and no UI, so it is all testable.
//!
//! Part B is the thin driver: [`render_note`] renders one note through the app's existing
//! offline render path (`EngineCore` + [`crate::engine_sync::offline_song`]'s song shape), and
//! [`window`] is a plain-egui window that runs a plan into WAV files plus an SFZ instrument,
//! which it loads into a new Sampler track.
//!
//! The source instrument is rendered **dry**: no inserts, sends or master strip are applied, so
//! what lands in the Sampler is the instrument (or hosted plug-in) itself. A hosted instrument
//! is rendered through a fresh, private instance loaded from the source track's saved plug-in
//! state, so the live instance on the audio thread is never played from the UI thread.

use crate::model::{Project, SamplerUse, TrackKind};
use crate::sampler_load::SamplerSource;
use prowave_engine::{
    write_wav, Command, EngineCore, Garbage, NoteEvent, Shared, Song, TrackMix, PLUGIN_BLOCK,
};
use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

// ---------------------------------------------------------------------------------------------
// Part A: the plan
// ---------------------------------------------------------------------------------------------

/// What to record: a note span, a step, velocity layers, and how long each note is held.
///
/// `step` is in semitones, except for the special value 3, which means **white keys only**
/// (the piano-keyboard walk Logic's Auto Sampler offers). The default is a 5-octave white-key
/// walk at four velocity layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Lowest note of the span (MIDI key).
    pub low: u8,
    /// Highest note of the span (MIDI key).
    pub high: u8,
    /// Semitone step, or 3 for white keys only.
    pub step: u8,
    /// The velocity layers, each recorded once per key.
    pub velocities: Vec<u8>,
    /// How long each note is held down, in seconds.
    pub hold_secs: f32,
    /// How long to keep recording after the note is let go, in seconds.
    pub release_secs: f32,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            low: 36,
            high: 96,
            step: 3,
            velocities: vec![32, 64, 96, 127],
            hold_secs: 2.0,
            release_secs: 0.5,
        }
    }
}

/// Whether `note` is a white key (C D E F G A B).
pub fn is_white_key(note: u8) -> bool {
    matches!(note % 12, 0 | 2 | 4 | 5 | 7 | 9 | 11)
}

impl Plan {
    /// Every `(note, velocity)` pair to record, in a deterministic order: notes ascending, and
    /// within a note the velocity layers ascending. Keys and velocities are clamped to MIDI's
    /// 0..=127 / 1..=127, duplicates are removed, and a span with `low > high` is empty.
    pub fn notes(&self) -> Vec<(u8, u8)> {
        let low = self.low.min(127);
        let high = self.high.min(127);
        if low > high {
            return Vec::new();
        }
        let keys: Vec<u8> = if self.step == 3 {
            (low..=high).filter(|n| is_white_key(*n)).collect()
        } else {
            let step = u16::from(self.step.max(1));
            let mut keys = Vec::new();
            let mut n = u16::from(low);
            while n <= u16::from(high) {
                keys.push(n as u8);
                n += step;
            }
            keys
        };
        let mut velocities: Vec<u8> = self.velocities.iter().map(|v| (*v).clamp(1, 127)).collect();
        velocities.sort_unstable();
        velocities.dedup();
        let mut pairs = Vec::with_capacity(keys.len() * velocities.len());
        for key in keys {
            for &velocity in &velocities {
                pairs.push((key, velocity));
            }
        }
        pairs
    }

    /// The keys each recorded note covers, as `(root, key_low, key_high)`, in ascending root
    /// order. The first zone reaches down to [`Plan::low`], the last up to [`Plan::high`], and
    /// neighbours split the keys between them at their midpoint, so the ranges are contiguous,
    /// do not overlap, and leave no key in the span unplayable.
    pub fn key_ranges(&self) -> Vec<(u8, u8, u8)> {
        let mut keys: Vec<u8> = self.notes().into_iter().map(|(note, _)| note).collect();
        keys.dedup();
        if keys.is_empty() {
            return Vec::new();
        }
        let low = self.low.min(127);
        let high = self.high.min(127);
        let mut ranges = Vec::with_capacity(keys.len());
        for (i, &root) in keys.iter().enumerate() {
            let key_low = if i == 0 {
                low.min(root)
            } else {
                midpoint(keys[i - 1], root) + 1
            };
            let key_high = if i + 1 == keys.len() {
                high.max(root)
            } else {
                midpoint(root, keys[i + 1])
            };
            ranges.push((root, key_low, key_high));
        }
        ranges
    }

    /// The velocity layers and the 1..=127 ranges each one answers, as `(velocity, low, high)`.
    /// The first layer reaches down to 1, the last up to 127, and neighbours split at their
    /// midpoint, so no velocity in the span is left without a zone.
    pub fn velocity_ranges(&self) -> Vec<(u8, u8, u8)> {
        let mut velocities: Vec<u8> = self.notes().into_iter().map(|(_, v)| v).collect();
        velocities.sort_unstable();
        velocities.dedup();
        let mut ranges = Vec::with_capacity(velocities.len());
        for (i, &velocity) in velocities.iter().enumerate() {
            let low = if i == 0 {
                1
            } else {
                midpoint(velocities[i - 1], velocity) + 1
            };
            let high = if i + 1 == velocities.len() {
                127
            } else {
                midpoint(velocity, velocities[i + 1])
            };
            ranges.push((velocity, low, high));
        }
        ranges
    }

    /// The [`ZoneSpec`] for one recorded sample, with the key and velocity ranges this plan
    /// gives it (see [`Plan::key_ranges`] and [`Plan::velocity_ranges`]).
    pub fn mapped_zone(
        &self,
        note: u8,
        velocity: u8,
        frames: usize,
        loop_: Option<(usize, usize)>,
        sample_rate: u32,
    ) -> ZoneSpec {
        let mut zone = zone_for(note, velocity, frames, loop_, sample_rate);
        if let Some(&(_, low, high)) = self.key_ranges().iter().find(|(root, _, _)| *root == note) {
            zone.key_low = low;
            zone.key_high = high;
        }
        if let Some(&(_, low, high)) = self
            .velocity_ranges()
            .iter()
            .find(|(layer, _, _)| *layer == velocity.clamp(1, 127))
        {
            zone.vel_low = low;
            zone.vel_high = high;
        }
        zone
    }
}

/// The middle key between two sampled notes (rounded down).
fn midpoint(a: u8, b: u8) -> u8 {
    ((u16::from(a) + u16::from(b)) / 2) as u8
}

// ---------------------------------------------------------------------------------------------
// Part A: loop detection
// ---------------------------------------------------------------------------------------------

/// Finds a loop for a sustained sample, as `(start, end)` frame indices.
///
/// The tail of the sample is compared with the sound one loop length earlier. A candidate is
/// accepted only when the two windows match closely (normalised mean-square difference),
/// their levels are alike, and the last 50 ms of the sample is steady (a decay or a fade is
/// not looped: without a crossfade it would click). A steady tone therefore loops; a decaying
/// percussive hit and noise return `None`.
pub fn detect_loop(samples: &[f32], sample_rate: u32) -> Option<(usize, usize)> {
    if sample_rate == 0 {
        return None;
    }
    let n = samples.len();
    // A 50 ms comparison window, between 256 and 4096 frames.
    let window = (sample_rate as usize / 20).clamp(256, 4096);
    if n < window * 4 {
        return None;
    }
    let tail = &samples[n - window..];
    let tail_rms = rms(tail);
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if tail_rms < 1e-4 || peak < 1e-3 {
        return None;
    }
    // The very end must be steady: a decaying hit or a fade-out is not a loop.
    let half = window / 2;
    let (early, late) = (rms(&tail[..half]), rms(&tail[half..]));
    if early < 1e-5 || late < 1e-5 || !(0.5..=2.0).contains(&(late / early)) {
        return None;
    }

    // A loop should be at least 250 ms long (and at least the comparison window), so that a
    // note does not repeat a handful of cycles. The sample must hold such a loop plus the
    // window before its start.
    let min_len = (sample_rate as usize / 4).max(window).min(n / 2);
    let max_lag = (sample_rate as usize).min(n - window);
    let low = window.max(n.saturating_sub(max_lag));
    let high = n.saturating_sub(min_len);
    if low >= high {
        return None;
    }

    // Coarse search over loop lengths, then a one-frame refinement around the best one.
    let stride = (window / 32).max(1);
    let mut best = (f32::INFINITY, low);
    let mut start = low;
    while start <= high {
        let score = normalised_difference(tail, &samples[start - window..start]);
        if score < best.0 {
            best = (score, start);
        }
        start += stride;
    }
    let from = best.1.saturating_sub(stride).max(low);
    let to = (best.1 + stride).min(high);
    for start in from..=to {
        let score = normalised_difference(tail, &samples[start - window..start]);
        if score < best.0 {
            best = (score, start);
        }
    }

    let (score, start) = best;
    if !score.is_finite() || score > 0.01 {
        return None;
    }
    // The two windows must also have the same level; a match between a loud and a quiet
    // stretch would jump in gain at the loop point.
    let earlier = rms(&samples[start - window..start]);
    if earlier < 1e-5 || !(0.85..=1.18).contains(&(tail_rms / earlier)) {
        return None;
    }
    Some((start, n))
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len() as f32).sqrt()
}

/// Mean-square difference of two equal windows, normalised by their energy: 0 is identical,
/// 1 is uncorrelated, 2 is inverted.
fn normalised_difference(a: &[f32], b: &[f32]) -> f32 {
    let mut difference = 0.0f64;
    let mut energy = 0.0f64;
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (f64::from(x), f64::from(y));
        let d = x - y;
        difference += d * d;
        energy += x * x + y * y;
    }
    if energy < 1e-12 {
        f32::INFINITY
    } else {
        (difference / energy) as f32
    }
}

// ---------------------------------------------------------------------------------------------
// Part A: trimming
// ---------------------------------------------------------------------------------------------

/// Removes leading and trailing silence, leaving a 5 ms guard of room on each side for a fade.
///
/// Returns `(start, end)` frame indices with `end` exclusive. A buffer that is silent all the
/// way through returns `(0, 0)` rather than a panic, and the range never leaves the input.
pub fn trim_silence(samples: &[f32], sample_rate: u32, threshold_db: f32) -> (usize, usize) {
    let n = samples.len();
    if n == 0 {
        return (0, 0);
    }
    let level = if threshold_db.is_finite() {
        10f32.powf(threshold_db / 20.0)
    } else {
        0.0
    };
    let Some(first) = samples.iter().position(|s| s.abs() > level) else {
        return (0, 0);
    };
    let Some(last) = samples.iter().rposition(|s| s.abs() > level) else {
        return (0, 0);
    };
    let guard = ((u64::from(sample_rate.max(1)) * 5) / 1000) as usize;
    let start = first.saturating_sub(guard);
    let end = (last.saturating_add(1).saturating_add(guard)).min(n);
    (start, end)
}

// ---------------------------------------------------------------------------------------------
// Part A: zones
// ---------------------------------------------------------------------------------------------

/// One sample mapped into the Sampler: its root, the keys and velocities it answers, the part
/// of the sample that plays, and its loop (an empty loop is `loop_start == loop_end`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneSpec {
    /// The key the sample was recorded at (SFZ `pitch_keycenter`).
    pub root: u8,
    pub key_low: u8,
    pub key_high: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    /// The played part of the sample, in frames (`end` exclusive).
    pub start: usize,
    pub end: usize,
    /// The loop, in frames (`loop_end` exclusive); empty when `loop_start == loop_end`.
    pub loop_start: usize,
    pub loop_end: usize,
    pub sample_rate: u32,
}

/// The zone for one recorded sample: rooted at `note`, answering only `velocity` (a plan
/// widens the ranges with [`Plan::mapped_zone`]), playing `0..frames`, with `loop_` clamped to
/// the sample.
pub fn zone_for(
    note: u8,
    velocity: u8,
    frames: usize,
    loop_: Option<(usize, usize)>,
    sample_rate: u32,
) -> ZoneSpec {
    let (loop_start, loop_end) = match loop_ {
        Some((start, end)) if start < end && end <= frames => (start, end),
        _ => (0, 0),
    };
    let note = note.min(127);
    let velocity = velocity.clamp(1, 127);
    ZoneSpec {
        root: note,
        key_low: note,
        key_high: note,
        vel_low: velocity,
        vel_high: velocity,
        start: 0,
        end: frames,
        loop_start,
        loop_end,
        sample_rate,
    }
}

// ---------------------------------------------------------------------------------------------
// Part B: rendering one note offline
// ---------------------------------------------------------------------------------------------

/// Renders one note through the instrument track `track`, offline, and returns interleaved
/// stereo frames (left, right, left, right, …) at `sample_rate`.
///
/// This uses the same offline path as `bench::render`: a fresh [`EngineCore`] (no sound card),
/// a one-note [`Song`] built like [`crate::engine_sync::offline_song`]'s songs, and the track's
/// library patch. The note is held for `hold` seconds and then let go; recording continues for
/// `release` seconds plus a short tail.
///
/// A hosted instrument (`plugin_instrument`) is rendered through a private offline instance
/// loaded from the plug-in's saved state, not through the live instance on the audio thread.
/// Built-in samplers, SoundFonts, Electric Pianos and Drum Machines are not in the offline
/// path, so they return an error instead of silently recording the synth patch instead.
pub fn render_note(
    p: &Project,
    track: usize,
    note: u8,
    velocity: u8,
    hold: f32,
    release: f32,
    sample_rate: u32,
) -> Result<Vec<f32>, String> {
    let source = p
        .tracks
        .get(track)
        .ok_or_else(|| format!("track {} does not exist", track + 1))?;
    if source.kind != TrackKind::Instrument {
        return Err("Auto Sampler records a software instrument track".to_string());
    }
    if !(8_000..=384_000).contains(&sample_rate) {
        return Err(format!("{sample_rate} Hz is not a usable sample rate"));
    }
    if !hold.is_finite() || !release.is_finite() {
        return Err("the sample time must be a number".to_string());
    }
    let hold = hold.clamp(0.01, 60.0);
    let release = release.clamp(0.0, 60.0);
    let note = note.min(127);
    let velocity = velocity.clamp(1, 127);

    // One note, held for `hold` seconds at the project's start tempo. The engine takes note
    // lengths in quarter-note beats.
    let beats = f64::from(hold) * f64::from(p.tempo.clamp(1.0, 999.0)) / 60.0;
    let song = Song::new(
        vec![NoteEvent {
            start_beat: 0.0,
            end_beat: beats,
            pitch: note,
            vel: velocity,
            track: 0,
        }],
        vec![TrackMix::default()],
    );

    let mut commands = vec![
        Command::SetSong(Box::new(song)),
        Command::SetTempoMap(Box::new(p.tempo_map())),
        Command::SetTrackPatch {
            track: 0,
            patch: crate::patches::synth_patch(source),
        },
    ];
    let hosted = source.plugin_instrument.is_some();
    if let Some(plugin) = source.plugin_instrument {
        let player = hosted_player(plugin, sample_rate)?;
        commands.push(Command::SetTrackSoundFont {
            track: 0,
            player: Some(Box::new(player)),
        });
    } else if source.sampler.is_some()
        || source.soundfont.is_some()
        || source.epiano.is_some()
        || source.drums.is_some()
    {
        return Err(
            "this track plays a built-in Sampler, SoundFont, Electric Piano or Drum Machine; \
             the offline path only renders synth patches and hosted instrument plug-ins"
                .to_string(),
        );
    }
    commands.push(Command::SetPosition { beat: 0.0 });
    commands.push(Command::Play);

    let tail = 0.05 + PLUGIN_BLOCK as f64 / f64::from(sample_rate);
    let secs = f64::from(hold) + f64::from(release) + tail;
    // A hosted plug-in does its main-thread work in `idle`; call it as the offline engine runs
    // so a library that streams from disk (Kontakt) keeps up even though the render is faster
    // than realtime.
    render_commands(commands, sample_rate, secs, || {
        if hosted {
            OFFLINE_HOSTED.with(|cache| {
                if let Some(cached) = cache.borrow().as_ref() {
                    cached.instance.idle();
                }
            });
        }
    })
}

/// Plays `commands` through a fresh offline engine for `secs` seconds and returns the master
/// frames, interleaved. This is the loop `bench::render` runs; it lives here because that path
/// keeps the frames private (it measures them and drops them).
fn render_commands(
    commands: Vec<Command>,
    sample_rate: u32,
    secs: f64,
    mut on_block: impl FnMut(),
) -> Result<Vec<f32>, String> {
    let (mut commands_tx, commands_rx) = rtrb::RingBuffer::<Command>::new(64);
    let (trash_tx, mut trash_rx) = rtrb::RingBuffer::<Garbage>::new(64);
    let mut core = EngineCore::new(sample_rate, commands_rx, trash_tx, Arc::new(Shared::new()));
    for command in commands {
        commands_tx
            .push(command)
            .map_err(|_| "the offline engine's command queue is full".to_string())?;
    }
    let target = (secs.max(0.01) * f64::from(sample_rate)).ceil() as usize;
    let mut block = vec![0.0f32; 256 * 2];
    let mut frames = Vec::with_capacity(target * 2);
    while frames.len() / 2 < target {
        core.process(&mut block);
        on_block();
        frames.extend_from_slice(&block);
        while trash_rx.pop().is_ok() {}
    }
    frames.truncate(target * 2);
    Ok(frames)
}

/// A hosted instrument loaded for offline rendering. It is kept for the whole run so the
/// plug-in (and the library inside it) is loaded once, not once per note.
struct CachedHosted {
    plugin: u32,
    sample_rate: u32,
    instance: prowave_plugin_host::Instance,
}

thread_local! {
    /// The offline plug-in instance, reused across the notes of one run. `render_note` is
    /// called from the UI thread by [`Window`]; a caller on another thread gets its own.
    static OFFLINE_HOSTED: RefCell<Option<CachedHosted>> = const { RefCell::new(None) };
}

/// Drops the offline plug-in instance, so the next note reloads the plug-in's current state.
/// Called when a run starts: the library loaded in Kontakt may have changed since the last run.
fn forget_hosted_cache() {
    OFFLINE_HOSTED.with(|cache| *cache.borrow_mut() = None);
}

/// The engine's [`prowave_engine::BlockInstrument`] over a private hosted plug-in instance.
struct OfflineHosted {
    processor: prowave_plugin_host::Processor,
    events: Vec<prowave_plugin_host::MidiEvent>,
}

impl prowave_engine::BlockInstrument for OfflineHosted {
    fn process(&mut self, events: &[(u32, [u8; 3])], out_l: &mut [f32], out_r: &mut [f32]) {
        self.events.clear();
        for &(frame, data) in events.iter().take(prowave_plugin_host::MAX_EVENTS) {
            self.events
                .push(prowave_plugin_host::MidiEvent { frame, data });
        }
        out_l.fill(0.0);
        out_r.fill(0.0);
        self.processor.process_events(out_l, out_r, &self.events);
    }

    fn reset(&mut self) {
        self.processor.reset();
    }
}

/// A private offline player of instrument plug-in `plugin`, with the state the live plug-in
/// has (its loaded library, its settings). One instance is loaded per run.
fn hosted_player(plugin: u32, sample_rate: u32) -> Result<prowave_engine::SfPlayer, String> {
    OFFLINE_HOSTED.with(|cache| {
        let mut cache = cache.borrow_mut();
        let reload = !cache
            .as_ref()
            .is_some_and(|c| c.plugin == plugin && c.sample_rate == sample_rate);
        if reload {
            // If the live instance has the plug-in's current state, copy it first. A plug-in
            // that has not been loaded yet (never played) is loaded once so that what the
            // owner set up in its window is in the state we record.
            let mut state = crate::hosted_plugins::state(plugin);
            if state.is_none() {
                let _ = crate::hosted_plugins::instrument(plugin, sample_rate as f32);
                state = crate::hosted_plugins::state(plugin);
            }
            let info = crate::hosted_plugins::info(plugin)
                .ok_or_else(|| "the instrument plug-in is no longer in the rack".to_string())?;
            let instance = prowave_plugin_host::load(&info, f64::from(sample_rate), PLUGIN_BLOCK)
                .map_err(|e| format!("{}: {e}", info.name))?;
            if let Some(state) = state {
                let _ = instance.load_state(&state);
            }
            *cache = Some(CachedHosted {
                plugin,
                sample_rate,
                instance,
            });
        }
        let Some(cached) = cache.as_ref() else {
            return Err("the offline plug-in instance is unavailable".to_string());
        };
        Ok(prowave_engine::SfPlayer::hosted(
            Box::new(OfflineHosted {
                processor: cached.instance.processor(),
                events: Vec::with_capacity(prowave_plugin_host::MAX_EVENTS),
            }),
            sample_rate as f32,
        ))
    })
}

// ---------------------------------------------------------------------------------------------
// Part B: the capture driver
// ---------------------------------------------------------------------------------------------

/// How quiet a frame must be to count as silence (below −60 dBFS).
const TRIM_DB: f32 = -60.0;

/// One captured sample written to disk, and the zone it becomes.
struct Captured {
    spec: ZoneSpec,
    file: String,
}

/// A run in progress: one note is rendered per [`Job::step`], so the UI stays responsive and
/// the progress counter moves. The source project is snapshotted at the start, so editing the
/// song while it runs cannot change what is being recorded.
pub struct Job {
    source: Project,
    source_name: String,
    track: usize,
    plan: Plan,
    sample_rate: u32,
    dir: PathBuf,
    sfz: PathBuf,
    pairs: Vec<(u8, u8)>,
    next: usize,
    captured: Vec<Captured>,
    skipped: usize,
    error: Option<String>,
}

impl Job {
    /// Prepares a run of `plan` on `track` into a new folder under `parent`.
    pub fn new(
        source: &Project,
        track: usize,
        plan: &Plan,
        sample_rate: u32,
        parent: &Path,
    ) -> Result<Self, String> {
        let t = source
            .tracks
            .get(track)
            .ok_or_else(|| format!("track {} does not exist", track + 1))?;
        if t.kind != TrackKind::Instrument {
            return Err("Auto Sampler records a software instrument track".to_string());
        }
        if !(8_000..=384_000).contains(&sample_rate) {
            return Err(format!("{sample_rate} Hz is not a usable sample rate"));
        }
        let pairs = plan.notes();
        if pairs.is_empty() {
            return Err(
                "the plan has no notes: check the low key, the high key and the step".to_string(),
            );
        }
        let source_name = clean_name(&t.name);
        let dir = free_dir(parent, &format!("Auto {source_name}"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self {
            source: source.clone(),
            source_name,
            track,
            plan: plan.clone(),
            sample_rate,
            sfz: dir.join("instrument.sfz"),
            dir,
            pairs,
            next: 0,
            captured: Vec::new(),
            skipped: 0,
            error: None,
        })
    }

    /// The number of notes and velocity layers to record.
    pub fn total(&self) -> usize {
        self.pairs.len()
    }

    /// How many have been attempted.
    pub fn done(&self) -> usize {
        self.next
    }

    /// The folder the samples are written into.
    pub fn folder(&self) -> &Path {
        &self.dir
    }

    /// Why the run stopped, if a render failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Renders the next note. Returns whether more work remains; call once a frame.
    pub fn step(&mut self) -> bool {
        if self.error.is_some() {
            return false;
        }
        let Some(&(note, velocity)) = self.pairs.get(self.next) else {
            return false;
        };
        self.next += 1;
        if let Err(e) = self.capture(note, velocity) {
            self.error = Some(e);
            return false;
        }
        self.next < self.pairs.len()
    }

    fn capture(&mut self, note: u8, velocity: u8) -> Result<(), String> {
        let stereo = render_note(
            &self.source,
            self.track,
            note,
            velocity,
            self.plan.hold_secs,
            self.plan.release_secs,
            self.sample_rate,
        )?;
        if stereo.len() < 2 {
            self.skipped += 1;
            return Ok(());
        }
        let mono: Vec<f32> = stereo
            .as_chunks::<2>()
            .0
            .iter()
            .map(|frame| (frame[0] + frame[1]) * 0.5)
            .collect();
        let (start, end) = trim_silence(&mono, self.sample_rate, TRIM_DB);
        if end <= start {
            self.skipped += 1;
            return Ok(());
        }
        let frames = end - start;
        let loop_ = detect_loop(&mono[start..end], self.sample_rate);
        let spec = self
            .plan
            .mapped_zone(note, velocity, frames, loop_, self.sample_rate);
        let file = format!("note{note:03}_vel{velocity:03}.wav");
        let path = self.dir.join(&file);
        write_wav(&path, &stereo[start * 2..end * 2], self.sample_rate)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.captured.push(Captured { spec, file });
        Ok(())
    }

    /// Writes the SFZ instrument and its README. Errors when nothing was captured.
    pub fn finish(&self) -> Result<PathBuf, String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        if self.captured.is_empty() {
            return Err(format!(
                "nothing was recorded: {} note(s) were silent. Is the instrument loaded and \
                 its track audible?",
                self.skipped
            ));
        }
        let mut sfz = String::new();
        // The samples are the owner's, not content for redistribution.
        let _ = writeln!(
            sfz,
            "// Rendered by Pro Wave's Auto Sampler from \"{}\".",
            self.source_name
        );
        let _ = writeln!(
            sfz,
            "// The rendered samples belong to whoever owns the source instrument."
        );
        let _ = writeln!(
            sfz,
            "// They are for the owner's personal use and not for redistribution."
        );
        let _ = writeln!(sfz);
        for sample in &self.captured {
            let zone = sample.spec;
            let _ = write!(
                sfz,
                "<region> sample={} pitch_keycenter={} lokey={} hikey={} lovel={} hivel={} \
                 ampeg_release=0.03",
                sample.file, zone.root, zone.key_low, zone.key_high, zone.vel_low, zone.vel_high
            );
            if zone.loop_end > zone.loop_start {
                let _ = write!(
                    sfz,
                    " loop_mode=loop_continuous loop_start={} loop_end={}",
                    zone.loop_start, zone.loop_end
                );
            } else {
                let _ = write!(sfz, " loop_mode=no_loop");
            }
            let _ = writeln!(sfz);
        }
        std::fs::write(&self.sfz, sfz).map_err(|e| format!("{}: {e}", self.sfz.display()))?;
        let readme = format!(
            "Auto Sampler — {}\n\n\
             The samples in this folder were rendered from an instrument owned by this \
             computer's user.\nThey belong to whoever owns that source instrument. They are for \
             personal use only and must not be redistributed.\n\n\
             instrument.sfz maps the WAV files into Pro Wave's Sampler; the folder can be moved \
             as a whole.\n",
            self.source_name
        );
        let _ = std::fs::write(self.dir.join("README.txt"), readme);
        Ok(self.sfz.clone())
    }

    /// Finishes the run and adds its SFZ instrument to `p` as a new Sampler track.
    pub fn finish_into(self, p: &mut Project) -> Result<usize, String> {
        let sfz = self.finish()?;
        let index = p.add_track(TrackKind::Instrument);
        let track = &mut p.tracks[index];
        track.name = format!("Auto {}", self.source_name);
        track.instrument = Some("Sampler");
        track.category = None;
        track.sampler = Some(SamplerUse::new(SamplerSource::Sfz(sfz)));
        Ok(index)
    }
}

/// A folder name that keeps only characters a file system and an SFZ file are happy with.
fn clean_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    out = out.trim().trim_matches('.').to_string();
    out.truncate(48);
    if out.is_empty() {
        "Instrument".to_string()
    } else {
        out
    }
}

/// `parent/stem`, or `parent/stem 2`, `parent/stem 3`… whichever does not exist.
fn free_dir(parent: &Path, stem: &str) -> PathBuf {
    let first = parent.join(stem);
    if !first.exists() {
        return first;
    }
    let mut n = 2u32;
    loop {
        let path = parent.join(format!("{stem} {n}"));
        if !path.exists() {
            return path;
        }
        n += 1;
    }
}

// ---------------------------------------------------------------------------------------------
// Part B: the window
// ---------------------------------------------------------------------------------------------

/// The Auto Sampler window's state (open it from the Instrument slot's menu).
pub struct Window {
    /// The source track in the project.
    pub track: usize,
    pub plan: Plan,
    /// The velocity-layer count the menu showed last (the plan's own list is authoritative).
    layers: usize,
    /// The sample rate the instrument is recorded at.
    sample_rate: u32,
    /// Where run folders are made.
    out_dir: PathBuf,
    job: Option<Job>,
    status: String,
}

impl Window {
    /// A window for `track`, ready to record.
    pub fn new(track: usize) -> Self {
        let plan = Plan::default();
        Self {
            track,
            layers: plan.velocities.len(),
            plan,
            sample_rate: 48_000,
            out_dir: default_output_dir(),
            job: None,
            status: String::new(),
        }
    }
}

/// The velocity layers the window offers.
const LAYER_CHOICES: [usize; 5] = [1, 3, 4, 5, 8];

fn velocities_for(layers: usize) -> Vec<u8> {
    match layers {
        1 => vec![100],
        3 => vec![40, 90, 127],
        4 => vec![32, 64, 96, 127],
        5 => vec![24, 56, 80, 104, 127],
        8 => vec![16, 32, 48, 64, 80, 96, 112, 127],
        _ => vec![100],
    }
}

fn default_output_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .map_or_else(
            || std::env::temp_dir().join("Pro Wave Auto Samples"),
            |home| home.join("Music").join("Pro Wave Auto Samples"),
        )
}

/// Draws the Auto Sampler window, if it is open.
///
/// Plain egui on purpose: the shared window chrome is the design system's job.
/// TODO(ui-look): use `fx_look`'s tokens and window chrome for this window once the shared
/// window API is available; do not add a private style here.
pub fn window(ctx: &egui::Context, p: &mut Project, state: &mut Option<Window>) {
    let Some(win) = state.as_mut() else {
        return;
    };
    if win.track >= p.tracks.len() {
        *state = None;
        return;
    }

    let mut open = true;
    let mut finished: Option<Job> = None;
    egui::Window::new("Auto Sampler")
        .id(egui::Id::unique("auto_sampler_window"))
        .open(&mut open)
        .resizable(false)
        .default_pos({
            let r = ctx.input(|i| i.content_rect());
            egui::pos2(
                r.center().x - 220.0,
                (r.center().y - 180.0).max(r.top() + 40.0),
            )
        })
        .default_width(460.0)
        .show(ctx, |ui| {
            ui.label(format!(
                "Source: {}",
                p.tracks[win.track]
                    .instrument
                    .unwrap_or("software instrument")
            ));
            ui.separator();

            ui.horizontal(|ui| {
                ui.label("Low key");
                ui.add(egui::DragValue::new(&mut win.plan.low).range(0..=127));
                ui.label("High key");
                ui.add(egui::DragValue::new(&mut win.plan.high).range(0..=127));
            });
            ui.horizontal(|ui| {
                ui.label("Step");
                ui.selectable_value(&mut win.plan.step, 3, "White keys");
                ui.selectable_value(&mut win.plan.step, 1, "Every semitone");
            });
            ui.horizontal(|ui| {
                ui.label("Velocity layers");
                let selected = win.layers;
                egui::ComboBox::from_id_salt("auto_sampler_layers")
                    .selected_text(format!("{selected}"))
                    .show_ui(ui, |ui| {
                        for count in LAYER_CHOICES {
                            if ui
                                .selectable_label(win.layers == count, format!("{count}"))
                                .clicked()
                            {
                                win.layers = count;
                                win.plan.velocities = velocities_for(count);
                            }
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Sample time");
                ui.add(
                    egui::DragValue::new(&mut win.plan.hold_secs)
                        .range(0.1..=20.0)
                        .speed(0.05)
                        .suffix(" s"),
                );
                ui.label("Release");
                ui.add(
                    egui::DragValue::new(&mut win.plan.release_secs)
                        .range(0.0..=10.0)
                        .speed(0.05)
                        .suffix(" s"),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Rate");
                egui::ComboBox::from_id_salt("auto_sampler_rate")
                    .selected_text(format!("{} Hz", win.sample_rate))
                    .show_ui(ui, |ui| {
                        for rate in [44_100u32, 48_000, 88_200, 96_000] {
                            ui.selectable_value(&mut win.sample_rate, rate, format!("{rate} Hz"));
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Save to");
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(win.out_dir.display().to_string()).size(10.0),
                    )
                    .truncate(),
                );
                if ui.button("Choose…").clicked() {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_directory(&win.out_dir)
                        .pick_folder()
                    {
                        win.out_dir = dir;
                    }
                }
            });

            let pairs = win.plan.notes();
            ui.add_space(4.0);
            ui.label(format!(
                "{} notes × {} velocity layers = {} samples",
                win.plan.key_ranges().len(),
                win.plan.velocities.len(),
                pairs.len()
            ));

            ui.separator();
            ui.horizontal(|ui| {
                let idle = win.job.is_none();
                if ui
                    .add_enabled(idle, egui::Button::new("Run"))
                    .on_hover_text("Render the plan and add it as a new Sampler track")
                    .clicked()
                {
                    match Job::new(p, win.track, &win.plan, win.sample_rate, &win.out_dir) {
                        Ok(job) => {
                            forget_hosted_cache();
                            win.status = format!("Recording to {}", job.folder().display());
                            win.job = Some(job);
                        }
                        Err(e) => win.status = e,
                    }
                }
                if win.job.is_some() && ui.button("Cancel").clicked() {
                    win.job = None;
                    win.status =
                        "Cancelled; the samples already written stayed in the folder".to_string();
                }
                if let Some(job) = win.job.as_ref() {
                    ui.label(format!("{} / {}", job.done(), job.total()));
                }
            });
            if !win.status.is_empty() {
                ui.label(egui::RichText::new(&win.status).size(10.0).weak());
            }

            // One note a frame: the window repaints while the run is in progress, so the
            // counter moves and Cancel stays reachable.
            if let Some(job) = win.job.as_mut() {
                if job.step() {
                    ctx.request_repaint();
                } else {
                    finished = win.job.take();
                }
            }
        });

    if let Some(job) = finished {
        let error = job.error().map(str::to_string);
        if let Some(error) = error {
            win.status = error;
        } else {
            let folder = job.folder().to_path_buf();
            match job.finish_into(p) {
                Ok(index) => {
                    win.status = format!(
                        "Added a Sampler track from {} (track {})",
                        folder.display(),
                        index + 1
                    );
                }
                Err(e) => win.status = e,
            }
        }
    }

    if !open {
        *state = None;
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, TrackKind};

    // ---- the plan ---------------------------------------------------------------------------

    #[test]
    fn default_plan_matches_the_documented_defaults() {
        let plan = Plan::default();
        assert_eq!((plan.low, plan.high, plan.step), (36, 96, 3));
        assert_eq!(plan.velocities, vec![32, 64, 96, 127]);
        assert_eq!((plan.hold_secs, plan.release_secs), (2.0, 0.5));
    }

    #[test]
    fn notes_are_deterministic_and_cover_every_velocity_per_key() {
        let plan = Plan::default();
        let pairs = plan.notes();
        // Five octaves of white keys from C2 to C7 (36..=96) = 36 keys, at four layers.
        assert_eq!(pairs.len(), 36 * 4);
        assert_eq!(pairs, plan.notes(), "the same plan gives the same order");
        assert_eq!(&pairs[..4], &[(36, 32), (36, 64), (36, 96), (36, 127)]);
        for window in pairs.windows(2) {
            assert!(
                window[0].0 < window[1].0
                    || (window[0].0 == window[1].0 && window[0].1 < window[1].1),
                "notes ascend and a note's velocities ascend: {window:?}"
            );
        }
        for (note, velocity) in pairs {
            assert!((36..=96).contains(&note));
            assert!(is_white_key(note));
            assert!(matches!(velocity, 32 | 64 | 96 | 127));
        }
    }

    #[test]
    fn step_three_skips_black_keys() {
        let plan = Plan {
            low: 60,
            high: 72,
            step: 3,
            velocities: vec![100],
            ..Plan::default()
        };
        let notes: Vec<u8> = plan.notes().into_iter().map(|(n, _)| n).collect();
        assert_eq!(notes, vec![60, 62, 64, 65, 67, 69, 71, 72]);
        assert!(notes.iter().all(|n| is_white_key(*n)));
    }

    #[test]
    fn every_semitone_step_plays_every_key() {
        let plan = Plan {
            low: 60,
            high: 64,
            step: 1,
            velocities: vec![64, 100],
            ..Plan::default()
        };
        let notes: Vec<u8> = plan.notes().into_iter().map(|(n, _)| n).collect();
        assert_eq!(notes, vec![60, 60, 61, 61, 62, 62, 63, 63, 64, 64]);
    }

    #[test]
    fn a_plan_with_no_keys_or_low_above_high_has_no_notes() {
        let low_after_high = Plan {
            low: 80,
            high: 70,
            ..Plan::default()
        };
        assert!(low_after_high.notes().is_empty());
        assert!(low_after_high.key_ranges().is_empty());

        let no_white_key = Plan {
            low: 61,
            high: 61,
            step: 3,
            ..Plan::default()
        };
        assert!(no_white_key.notes().is_empty());
    }

    #[test]
    fn white_key_zones_are_contiguous_and_cover_the_span() {
        let plan = Plan::default();
        let ranges = plan.key_ranges();
        assert_eq!(ranges.first().map(|r| r.1), Some(plan.low));
        assert_eq!(ranges.last().map(|r| r.2), Some(plan.high));
        for pair in ranges.windows(2) {
            assert_eq!(
                pair[0].2 + 1,
                pair[1].1,
                "no gap between {:?} and {:?}",
                pair[0],
                pair[1]
            );
        }
        let mut covered = [false; 128];
        for &(root, low, high) in &ranges {
            assert!(low <= root && root <= high, "the root is inside its range");
            for key in low..=high {
                assert!(!covered[usize::from(key)], "key {key} is covered twice");
                covered[usize::from(key)] = true;
            }
        }
        assert!(
            covered[usize::from(plan.low)..=usize::from(plan.high)]
                .iter()
                .all(|c| *c),
            "every key in the span is covered"
        );
    }

    #[test]
    fn velocity_layers_cover_one_to_127_without_gaps() {
        let plan = Plan::default();
        let ranges = plan.velocity_ranges();
        assert_eq!(ranges.first().map(|r| r.1), Some(1));
        assert_eq!(ranges.last().map(|r| r.2), Some(127));
        for pair in ranges.windows(2) {
            assert_eq!(pair[0].2 + 1, pair[1].1);
        }
        for &(velocity, low, high) in &ranges {
            assert!(low <= velocity && velocity <= high);
        }
    }

    // ---- loop detection ---------------------------------------------------------------------

    fn sine(hz: f32, secs: f32, sample_rate: u32) -> Vec<f32> {
        let n = (secs * sample_rate as f32) as usize;
        (0..n)
            .map(|i| (std::f32::consts::TAU * hz * i as f32 / sample_rate as f32).sin() * 0.5)
            .collect()
    }

    #[test]
    fn a_steady_sine_yields_a_loop() {
        let sample = sine(220.0, 2.0, 48_000);
        let (start, end) = detect_loop(&sample, 48_000).expect("a steady tone must loop");
        assert_eq!(end, sample.len());
        assert!(start > 0 && start < end);
        assert!(end - start >= 12_000, "at least 250 ms");
        // The loop seam continues the waveform: the sample after the jump is close to the
        // one that would have followed the last sample.
        let expected = 2.0 * sample[end - 1] - sample[end - 2];
        assert!(
            (sample[start] - expected).abs() < 0.25,
            "the loop seam must not click: {} vs {}",
            sample[start],
            expected
        );
    }

    #[test]
    fn a_decaying_percussive_hit_has_no_loop() {
        let sample_rate = 48_000;
        let n = sample_rate as usize; // one second
        let mut sample = Vec::with_capacity(n);
        let mut seed = 0x1234_5678u32;
        for i in 0..n {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = ((seed >> 8) as f32 / 16_777_215.0) - 0.5;
            let t = i as f32 / sample_rate as f32;
            // A short noise attack, then an exponential decay that is still audible at the end.
            let attack = (t * 400.0).min(1.0);
            let envelope = attack * (-t / 0.3).exp();
            sample.push(0.8 * envelope * ((std::f32::consts::TAU * 180.0 * t).sin() + 0.4 * noise));
        }
        assert!(
            detect_loop(&sample, sample_rate).is_none(),
            "a decay is not a loop: it would jump in level and click"
        );
    }

    #[test]
    fn noise_does_not_produce_a_clicking_loop() {
        let mut seed = 0xdead_beefu32;
        let sample: Vec<f32> = (0..96_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / 16_777_215.0 - 0.5) * 0.8
            })
            .collect();
        match detect_loop(&sample, 48_000) {
            None => {}
            Some((start, end)) => {
                // If a noise sample ever is accepted, its seam must not click either.
                let step = sample[end - 1] - sample[end - 2];
                let seam = sample[start] - sample[end - 1];
                assert!(
                    (seam - step).abs() < 0.2,
                    "an accepted loop must not click ({start}..{end})"
                );
            }
        }
    }

    #[test]
    fn a_silent_tail_or_a_tiny_sample_has_no_loop() {
        assert!(detect_loop(&[], 48_000).is_none());
        assert!(detect_loop(&vec![0.0; 96_000], 48_000).is_none());
        assert!(detect_loop(&sine(220.0, 0.01, 48_000), 48_000).is_none());
    }

    // ---- trimming ---------------------------------------------------------------------------

    fn with_silence(leading: usize, tone: usize, trailing: usize) -> Vec<f32> {
        let mut s = vec![0.0f32; leading];
        s.extend((0..tone).map(|i| (1.0 + i as f32 * 0.3).sin() * 0.5));
        s.extend(std::iter::repeat_n(0.0f32, trailing));
        s
    }

    #[test]
    fn leading_and_trailing_silence_are_trimmed_with_five_ms_guards() {
        let sample = with_silence(500, 1000, 500);
        let (start, end) = trim_silence(&sample, 1_000, -60.0);
        assert_eq!(start, 495, "5 ms of silence is kept as a fade guard");
        assert_eq!(end, 1_505);
        assert!(start > 0 && end < sample.len(), "the silence was trimmed");
    }

    #[test]
    fn a_silent_buffer_returns_an_empty_range() {
        assert_eq!(trim_silence(&[], 48_000, -60.0), (0, 0));
        assert_eq!(trim_silence(&vec![0.0; 1_000], 48_000, -60.0), (0, 0));
        assert_eq!(trim_silence(&vec![0.0; 1_000], 0, -60.0), (0, 0));
    }

    #[test]
    fn the_trimmed_region_never_exceeds_the_input() {
        for len in [0usize, 1, 5, 100, 1_000] {
            let sample: Vec<f32> = (0..len).map(|i| ((i as f32) * 0.1).sin()).collect();
            for threshold in [-120.0, -60.0, -20.0, 0.0, -f32::INFINITY, f32::NAN] {
                let (start, end) = trim_silence(&sample, 48_000, threshold);
                assert!(start <= end, "start {start} end {end} for len {len}");
                assert!(end <= sample.len(), "end {end} for len {len}");
            }
        }
    }

    // ---- zones ------------------------------------------------------------------------------

    #[test]
    fn one_note_zone_has_its_root_velocity_and_bounds() {
        let zone = zone_for(60, 100, 10_000, Some((4_000, 9_000)), 48_000);
        assert_eq!(zone.root, 60);
        assert_eq!((zone.key_low, zone.key_high), (60, 60));
        assert_eq!((zone.vel_low, zone.vel_high), (100, 100));
        assert_eq!((zone.start, zone.end), (0, 10_000));
        assert_eq!((zone.loop_start, zone.loop_end), (4_000, 9_000));
        assert_eq!(zone.sample_rate, 48_000);
    }

    #[test]
    fn a_bad_or_empty_loop_is_no_loop() {
        assert_eq!(zone_for(60, 100, 100, None, 48_000).loop_start, 0);
        assert_eq!(zone_for(60, 100, 100, None, 48_000).loop_end, 0);
        assert_eq!(
            (zone_for(60, 100, 100, Some((50, 50)), 48_000).loop_start),
            0
        );
        assert_eq!(zone_for(60, 100, 100, Some((20, 200)), 48_000).loop_end, 0);
    }

    #[test]
    fn a_mapped_zone_takes_its_key_and_velocity_ranges_from_the_plan() {
        let plan = Plan::default();
        let zone = plan.mapped_zone(60, 64, 1_000, None, 48_000);
        assert_eq!(zone.root, 60);
        assert_eq!((zone.key_low, zone.key_high), (60, 61));
        assert_eq!((zone.vel_low, zone.vel_high), (49, 80));
    }

    // ---- the offline render and the driver --------------------------------------------------

    fn bass_project() -> Project {
        let mut p = Project::empty();
        let t = &mut p.tracks[0];
        t.name = "Sub Synth Bass".to_string();
        t.category = Some("Bass");
        t.kind = TrackKind::Instrument;
        p
    }

    #[test]
    fn render_note_plays_the_source_instrument_offline() {
        let p = bass_project();
        let audio = render_note(&p, 0, 48, 100, 0.25, 0.1, 48_000).unwrap();
        assert_eq!(audio.len() % 2, 0, "interleaved stereo frames");
        assert!(
            audio.len() / 2 >= (0.35 * 48_000.0) as usize,
            "the held note and its release are in the capture"
        );
        let peak = audio.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 1e-3, "the render was silent (peak {peak})");
        assert!(audio.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn render_note_reports_a_track_that_is_not_there() {
        let p = bass_project();
        let error = render_note(&p, 99, 60, 100, 0.1, 0.1, 48_000).unwrap_err();
        assert!(error.contains("track 100"), "{error}");
    }

    #[test]
    fn render_note_refuses_a_plan_rate_that_cannot_work() {
        let p = bass_project();
        assert!(render_note(&p, 0, 60, 100, 0.1, 0.1, 0).is_err());
        assert!(render_note(&p, 0, 60, 100, f32::NAN, 0.1, 48_000).is_err());
    }

    #[test]
    fn a_run_writes_wavs_and_an_sfz_the_sampler_can_load() {
        let p = bass_project();
        let plan = Plan {
            low: 48,
            high: 49,
            step: 1,
            velocities: vec![100],
            hold_secs: 0.2,
            release_secs: 0.1,
        };
        let dir =
            std::env::temp_dir().join(format!("prowave-auto-sampler-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut job = Job::new(&p, 0, &plan, 48_000, &dir).unwrap();
        assert_eq!(job.total(), 2);
        while job.step() {}
        assert!(job.error().is_none(), "{:?}", job.error());
        let sfz = job.finish().unwrap();

        let instrument = prowave_sfz::load(&sfz).unwrap();
        assert_eq!(instrument.regions.len(), 2, "one region per recorded key");
        for region in &instrument.regions {
            let wav = sfz.parent().unwrap().join(&region.sample);
            assert!(wav.is_file(), "{} is missing", wav.display());
            assert_eq!(region.vel_low, 1);
            assert_eq!(region.vel_high, 127);
        }
        assert_eq!(instrument.regions[0].key_low, 48);
        assert_eq!(instrument.regions[1].key_low, 49);

        // And the Sampler can actually build zones from what the run wrote.
        let zones = crate::sampler_load::build_zones(&SamplerSource::Sfz(sfz.clone())).unwrap();
        assert_eq!(zones.len(), 2);
        assert_eq!(zones[0].root_key, 48);
        assert!(!zones[0].sample.frames.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_run_into_a_project_adds_a_sampler_track() {
        let mut p = bass_project();
        let plan = Plan {
            low: 60,
            high: 60,
            step: 1,
            velocities: vec![100],
            hold_secs: 0.2,
            release_secs: 0.1,
        };
        let dir = std::env::temp_dir().join(format!(
            "prowave-auto-sampler-track-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut job = Job::new(&p, 0, &plan, 48_000, &dir).unwrap();
        while job.step() {}
        let index = job.finish_into(&mut p).unwrap();
        assert_eq!(index, p.tracks.len() - 1);
        let track = &p.tracks[index];
        assert_eq!(track.kind, TrackKind::Instrument);
        assert_eq!(track.instrument, Some("Sampler"));
        assert!(matches!(
            track.sampler.as_ref().map(|s| &s.source),
            Some(SamplerSource::Sfz(path)) if path.is_file()
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
