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
//! [`window`] is the Auto Sampler window on the shared design system (`fx_look`): the plan grid,
//! Logic's recording controls, a run you can watch and stop keeping the partial instrument, and
//! the result view. A run writes WAV files plus an SFZ instrument, which it loads into a new
//! Sampler track. The run column's IN meter is the source track's own meter, read through the
//! engine's per-track meters (the same values the mixer draws), so it shows what the source
//! instrument is putting out without a second audio path.
//!
//! The source instrument is rendered **dry**: no inserts, sends or master strip are applied, so
//! what lands in the Sampler is the instrument (or hosted plug-in) itself. A hosted instrument
//! is rendered through a fresh, private instance loaded from the source track's saved plug-in
//! state, so the live instance on the audio thread is never played from the UI thread.

use crate::fx_look;
use crate::i18n::{tr, trf};
use crate::model::{Project, SamplerUse, TrackKind};
use crate::sampler_load::SamplerSource;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, StrokeKind,
};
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

/// What to record: a note span, a step, velocity layers, round robins, and how long each note
/// is held.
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
    /// Semitone step between recorded notes (Logic's *Sample Every*).
    pub step: u8,
    /// Record the white keys only, whatever `step` says (Logic's keyboard walk).
    pub white_keys: bool,
    /// The velocity layers, each recorded once per key.
    pub velocities: Vec<u8>,
    /// How long each note is held down, in seconds (Logic's *Sustain*).
    pub hold_secs: f32,
    /// How long to keep recording after the note is let go, in seconds (Logic's *Release*).
    pub release_secs: f32,
    /// How long one note may take in all, release included (`Note length`). The hold and the
    /// release are capped by it, so a short note length always wins over a long sustain.
    pub note_length_secs: f32,
    /// How many times each note and layer is recorded: the takes become round-robin zones
    /// (Logic's *Round Robin*), so a repeated key does not repeat the same recording.
    pub round_robins: u8,
    /// Whether a sustained sample gets a loop when one is found (Logic's *Loop*).
    pub loop_detect: bool,
    /// The loop crossfade in milliseconds, applied when a loop is found.
    pub loop_crossfade_ms: f32,
    /// Trim the silence around each captured sample (Logic's *Auto-trim*).
    pub auto_trim: bool,
    /// Bring every captured sample to the same peak (Logic's *Normalise*).
    pub normalise: bool,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            low: 36,
            high: 96,
            step: 3,
            white_keys: true,
            velocities: vec![32, 64, 96, 127],
            hold_secs: 2.0,
            release_secs: 0.5,
            note_length_secs: 2.0,
            round_robins: 1,
            loop_detect: true,
            loop_crossfade_ms: 40.0,
            auto_trim: true,
            normalise: true,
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
        let keys: Vec<u8> = if self.white_keys {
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

    /// How many round robins the plan records per note and layer (1 to 4; anything else is 1).
    pub fn round_robins(&self) -> u8 {
        self.round_robins.clamp(1, 4)
    }

    /// Every take to record, as `(note, velocity, round_robin)`: the notes of [`Plan::notes`],
    /// each with its round robins in turn. One take becomes one WAV and one zone.
    pub fn takes(&self) -> Vec<(u8, u8, u8)> {
        let robins = self.round_robins();
        let mut takes = Vec::new();
        for (note, velocity) in self.notes() {
            for robin in 1..=robins {
                takes.push((note, velocity, robin));
            }
        }
        takes
    }

    /// The held time and the release time one note actually records, in seconds.
    ///
    /// `Note length` is the longest the note may be held; `Sustain` is the held time inside it;
    /// `Release tail` is recorded after the key comes up. A short note length therefore shortens
    /// a long sustain, and the release tail always plays out in full.
    pub fn capture_times(&self) -> (f32, f32) {
        let clamp = |v: f32, lo: f32, hi: f32, fallback: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                fallback
            }
        };
        let note = clamp(self.note_length_secs, 0.01, 60.0, 2.0);
        let hold = clamp(self.hold_secs, 0.01, 60.0, 0.01).min(note);
        let release = clamp(self.release_secs, 0.0, 60.0, 0.0);
        (hold, release)
    }

    /// What one take will take to record, in seconds (the render also runs a short block tail,
    /// which does not matter for the estimate shown to the user).
    pub fn take_seconds(&self) -> f32 {
        let (hold, release) = self.capture_times();
        hold + release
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
    /// Round robin: this take plays on turn `seq_position` of `seq_length` (both 1 when the
    /// plan records one take per note).
    pub seq_length: u8,
    pub seq_position: u8,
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
        seq_length: 1,
        seq_position: 1,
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
pub(crate) fn render_commands(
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
pub(crate) fn hosted_player(
    plugin: u32,
    sample_rate: u32,
) -> Result<prowave_engine::SfPlayer, String> {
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

/// How quiet a frame must be to count as silence (below −60 dBFS).
const TRIM_DB: f32 = -60.0;

/// The peak every captured sample is brought to when Normalise is on: −1 dBFS, so a summed
/// instrument never clips on the first chord.
const NORMALISE_PEAK: f32 = 0.891;

/// The number of points a plan cell's sparkline has (the little waveform in the grid).
pub const SPARK_POINTS: usize = 24;

/// One captured sample written to disk, and the zone it becomes.
struct Captured {
    spec: ZoneSpec,
    file: String,
    /// The amplitude envelope of the take, for the plan grid's sparkline.
    peaks: [f32; SPARK_POINTS],
    /// The take had no clean loop, so it plays one-shot (marked with a dot in the grid).
    one_shot: bool,
    /// The number of WAV bytes on disk, for the result view.
    bytes: u64,
}

/// A run in progress: one take is rendered per [`Job::step`], so the UI stays responsive and
/// the progress counter moves. The source project is snapshotted at the start, so editing the
/// song while it runs cannot change what is being recorded.
///
/// The run is *stoppable*: [`Job::stop_after_current`] lets the take that is being rendered
/// finish and then ends the run, so the notes already captured still become a usable instrument
/// (Logic's "Stop and keep"). [`Job::cancel`] does the same without building one.
pub struct Job {
    source: Project,
    source_name: String,
    /// The instrument's name (folder, SFZ comment, new track).
    name: String,
    track: usize,
    plan: Plan,
    sample_rate: u32,
    dir: PathBuf,
    sfz: PathBuf,
    /// Every take, in recording order: note, velocity, round-robin turn.
    takes: Vec<(u8, u8, u8)>,
    next: usize,
    /// The take being rendered (the grid lights it while the run is on).
    current: Option<(u8, u8)>,
    captured: Vec<Captured>,
    skipped: usize,
    /// How many captured zones loop and how many play one-shot.
    looped: usize,
    one_shot: usize,
    /// Seconds of real time spent rendering so far (the time-left estimate is built from it).
    spent: f32,
    stop_after_current: bool,
    error: Option<String>,
}

impl Job {
    /// Prepares a run of `plan` on `track` into a new folder under `parent`, named after the
    /// source track.
    #[allow(dead_code)]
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
        let name = clean_name(&t.name);
        Self::new_named(source, track, plan, sample_rate, parent, &name)
    }

    /// [`Job::new`] with the instrument's name chosen by the user.
    pub fn new_named(
        source: &Project,
        track: usize,
        plan: &Plan,
        sample_rate: u32,
        parent: &Path,
        name: &str,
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
        let takes = plan.takes();
        if takes.is_empty() {
            return Err(
                "the plan has no notes: check the low key, the high key and the step".to_string(),
            );
        }
        let source_name = clean_name(&t.name);
        let name = clean_name(name);
        let dir = free_dir(parent, &format!("Auto {name}"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self {
            source: source.clone(),
            source_name,
            name,
            track,
            plan: plan.clone(),
            sample_rate,
            sfz: dir.join("instrument.sfz"),
            dir,
            takes,
            next: 0,
            current: None,
            captured: Vec::new(),
            skipped: 0,
            looped: 0,
            one_shot: 0,
            spent: 0.0,
            stop_after_current: false,
            error: None,
        })
    }

    /// The number of takes (notes × layers × round robins) to record.
    pub fn total(&self) -> usize {
        self.takes.len()
    }

    /// How many have been attempted.
    pub fn done(&self) -> usize {
        self.next
    }

    /// The take being recorded, if any, for the plan grid's recording cell.
    pub fn current(&self) -> Option<(u8, u8)> {
        self.current
    }

    /// The folder the samples are written into.
    pub fn folder(&self) -> &Path {
        &self.dir
    }

    /// The instrument's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many zones were captured, and how many of them loop.
    pub fn captured_count(&self) -> usize {
        self.captured.len()
    }

    pub fn looped(&self) -> usize {
        self.looped
    }

    pub fn one_shot(&self) -> usize {
        self.one_shot
    }

    /// The WAV bytes written so far.
    pub fn bytes(&self) -> u64 {
        self.captured.iter().map(|c| c.bytes).sum()
    }

    /// The sparkline of the take at `note`/`velocity`, when it was captured.
    pub fn peaks(&self, note: u8, velocity: u8) -> Option<[f32; SPARK_POINTS]> {
        self.captured
            .iter()
            .find(|c| {
                c.spec.root == note && c.spec.vel_low <= velocity && velocity <= c.spec.vel_high
            })
            .map(|c| c.peaks)
    }

    /// Whether the take at `note`/`velocity` had no clean loop (drawn with a dot), or `None`
    /// when it has not been captured.
    pub fn is_one_shot(&self, note: u8, velocity: u8) -> Option<bool> {
        self.captured
            .iter()
            .find(|c| {
                c.spec.root == note && c.spec.vel_low <= velocity && velocity <= c.spec.vel_high
            })
            .map(|c| c.one_shot)
    }

    /// Stops the run after the take that is being rendered: everything captured so far still
    /// becomes an instrument (Logic's "Stop and keep N").
    pub fn stop_after_current(&mut self) {
        self.stop_after_current = true;
    }

    /// Why the run stopped, if a render failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Seconds since the first take started.
    pub fn elapsed(&self) -> f32 {
        self.spent
    }

    /// Estimated seconds left, from the average time a take has taken. `None` until a take has
    /// finished (there is nothing to average yet).
    pub fn remaining(&self) -> Option<f32> {
        remaining_seconds(self.spent, self.done(), self.total())
    }

    /// Renders the next take. Returns whether more work remains; call once a frame.
    pub fn step(&mut self) -> bool {
        if self.error.is_some() || self.stop_after_current {
            return false;
        }
        let Some(&(note, velocity, robin)) = self.takes.get(self.next) else {
            return false;
        };
        self.next += 1;
        self.current = Some((note, velocity));
        let started = std::time::Instant::now();
        if let Err(e) = self.capture(note, velocity, robin) {
            self.error = Some(e);
            self.current = None;
            return false;
        }
        self.spent += started.elapsed().as_secs_f32();
        if self.stop_after_current {
            self.current = None;
            return false;
        }
        if self.next < self.takes.len() {
            true
        } else {
            self.current = None;
            false
        }
    }

    fn capture(&mut self, note: u8, velocity: u8, robin: u8) -> Result<(), String> {
        let (hold, release) = self.plan.capture_times();
        let stereo = render_note(
            &self.source,
            self.track,
            note,
            velocity,
            hold,
            release,
            self.sample_rate,
        )?;
        if stereo.len() < 2 {
            self.skipped += 1;
            return Ok(());
        }
        let mut frames: Vec<[f32; 2]> = stereo
            .as_chunks::<2>()
            .0
            .iter()
            .map(|f| [f[0], f[1]])
            .collect();
        let mono = |frames: &[[f32; 2]]| -> Vec<f32> {
            frames.iter().map(|f| (f[0] + f[1]) * 0.5).collect()
        };
        let (start, end) = if self.plan.auto_trim {
            trim_silence(&mono(&frames), self.sample_rate, TRIM_DB)
        } else {
            (0, frames.len())
        };
        if end <= start {
            self.skipped += 1;
            return Ok(());
        }
        frames = frames[start..end].to_vec();
        let mono_frames = mono(&frames);
        let loop_ = if self.plan.loop_detect {
            detect_loop(&mono_frames, self.sample_rate)
        } else {
            None
        };
        let loop_ = loop_.filter(|&(ls, le)| {
            if le <= ls || le > frames.len() {
                return false;
            }
            // A loop with a crossfade has no step at its seam; a loop that cannot be faded
            // (it starts at the sample's first frame) still plays, it may just click.
            let fade = if self.plan.loop_crossfade_ms.is_finite() {
                ((self.plan.loop_crossfade_ms.clamp(0.0, 1000.0) * self.sample_rate as f32)
                    / 1000.0) as usize
            } else {
                0
            };
            let _ = prowave_engine::sampler::crossfade_loop(&mut frames, ls, le, fade);
            true
        });
        if self.plan.normalise {
            prowave_engine::sampler::normalise(&mut frames, NORMALISE_PEAK);
        }
        let mut spec = self
            .plan
            .mapped_zone(note, velocity, frames.len(), loop_, self.sample_rate);
        spec.seq_length = self.plan.round_robins();
        spec.seq_position = robin.clamp(1, spec.seq_length);
        if loop_.is_some() {
            self.looped += 1;
        } else {
            self.one_shot += 1;
        }
        let file = if self.plan.round_robins() > 1 {
            format!("note{note:03}_vel{velocity:03}_rr{robin}.wav")
        } else {
            format!("note{note:03}_vel{velocity:03}.wav")
        };
        let path = self.dir.join(&file);
        let interleaved: Vec<f32> = frames.iter().flat_map(|f| [f[0], f[1]]).collect();
        write_wav(&path, &interleaved, self.sample_rate)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.captured.push(Captured {
            spec,
            file,
            peaks: sparkline(&mono_frames),
            one_shot: loop_.is_none(),
            bytes: (frames.len() * 8) as u64,
        });
        Ok(())
    }

    /// Writes the SFZ instrument and its README. Errors when nothing was captured.
    pub fn finish(&self) -> Result<PathBuf, String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        if self.captured.is_empty() {
            return Err(format!(
                "nothing was recorded: {} take(s) were silent. Is the instrument loaded and \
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
            if zone.seq_length > 1 {
                let _ = write!(
                    sfz,
                    " seq_length={} seq_position={}",
                    zone.seq_length, zone.seq_position
                );
            }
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
            self.name
        );
        let _ = std::fs::write(self.dir.join("README.txt"), readme);
        Ok(self.sfz.clone())
    }

    /// Finishes the run and adds its SFZ instrument to `p` as a new Sampler track.
    pub fn finish_into(self, p: &mut Project) -> Result<usize, String> {
        let sfz = self.finish()?;
        let index = p.add_track(TrackKind::Instrument);
        let track = &mut p.tracks[index];
        track.name = format!("Auto {}", self.name);
        track.instrument = Some("Sampler");
        track.category = None;
        track.sampler = Some(SamplerUse::new(SamplerSource::Sfz(sfz)));
        Ok(index)
    }
}

/// The sparkline of a take: the peak of each of [`SPARK_POINTS`] equal slices.
fn sparkline(mono: &[f32]) -> [f32; SPARK_POINTS] {
    let mut peaks = [0.0f32; SPARK_POINTS];
    if mono.is_empty() {
        return peaks;
    }
    for (i, peak) in peaks.iter_mut().enumerate() {
        let from = i * mono.len() / SPARK_POINTS;
        let to = ((i + 1) * mono.len() / SPARK_POINTS)
            .max(from + 1)
            .min(mono.len());
        *peak = mono[from..to].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    }
    // Normalise the silhouette so every cell's drawing fills its box; the level itself is the
    // sample's, not the display's.
    let top = peaks.iter().fold(0.0f32, |m, p| m.max(*p));
    if top > 1e-6 {
        for p in &mut peaks {
            *p /= top;
        }
    }
    peaks
}

/// Seconds left in a run, from the average time a take has taken: `None` before the first take
/// finishes, or when there is nothing left.
pub fn remaining_seconds(elapsed: f32, done: usize, total: usize) -> Option<f32> {
    if done == 0 || done >= total || !elapsed.is_finite() || elapsed <= 0.0 {
        return None;
    }
    Some(elapsed / done as f32 * (total - done) as f32)
}

/// `m:ss` for the run's clocks.
pub fn clock(seconds: f32) -> String {
    let seconds = if seconds.is_finite() {
        seconds.max(0.0)
    } else {
        0.0
    };
    let total = seconds.round() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// What a finished run made, for the result view.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    /// The track the instrument was added as.
    pub track: usize,
    pub name: String,
    /// The zones the instrument has: the takes that were captured.
    pub zones: usize,
    /// How many of those takes the plan asked for (so a stopped run can say what was kept).
    pub planned: usize,
    pub looped: usize,
    pub one_shot: usize,
    pub bytes: u64,
    pub seconds: f32,
    pub folder: PathBuf,
}

/// Moved the built instrument's `bytes` into a short "312 MB" style size.
pub fn size_text(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let mb = bytes as f64 / MB;
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 10.0 {
        format!("{mb:.0} MB")
    } else if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{:.0} kB", bytes as f64 / 1024.0)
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

/// The window's own geometry: the Auto Sampler boards in `claude/plugin-design/round2`, at
/// 1080×660. Every number below is a board measurement in points.
const WIN_W: f32 = 1080.0;
const WIN_H: f32 = 660.0;
const TOP_BAR_H: f32 = 44.0;
const BOTTOM_BAR_H: f32 = 34.0;
const PANEL_X: f32 = 24.0;
const PANEL_TOP: f32 = 404.0;
const PANEL_H: f32 = 210.0;
const PANEL_PAD: f32 = 18.0;
const ROW_H: f32 = 24.0;
const GRID_LEFT: f32 = 56.0;
const GRID_TOP: f32 = 80.0;
const CELL_W: f32 = 43.7;
const CELL_H: f32 = 55.0;
const CELL_GAP: f32 = 4.0;
const ROW_PITCH: f32 = 59.0;
const KEYBOARD_TOP: f32 = 324.0;
const WHITE_KEY_H: f32 = 40.0;
const BLACK_KEY_H: f32 = 24.0;

/// The colours the boards use on top of the design system's palette.
fn board_orange() -> Color32 {
    Color32::from_rgb(0xff, 0xa1, 0x4a)
}
fn board_green() -> Color32 {
    Color32::from_rgb(0x5e, 0xe3, 0x9a)
}
fn board_red() -> Color32 {
    Color32::from_rgb(0xff, 0x4d, 0x4d)
}
fn win_bg() -> Color32 {
    fx_look::tokens::bg_bottom()
}
fn txt() -> Color32 {
    fx_look::tokens::text()
}
fn dim() -> Color32 {
    fx_look::tokens::label()
}
fn faint() -> Color32 {
    fx_look::tokens::faint()
}
fn accent() -> Color32 {
    fx_look::tokens::accent()
}

/// An absolutely placed layout: the board coordinates scaled to the window size.
#[derive(Clone, Copy)]
struct G {
    c: Pos2,
    s: f32,
}

impl G {
    fn p(self, x: f32, y: f32) -> Pos2 {
        self.c + vec2(x, y) * self.s
    }

    fn r(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), vec2(w, h) * self.s)
    }

    fn font(self, size: f32) -> FontId {
        FontId::proportional(size * self.s)
    }

    fn mono(self, size: f32) -> FontId {
        FontId::monospace(size * self.s)
    }

    /// Board points to screen points.
    fn d(self, points: f32) -> f32 {
        points * self.s
    }
}

fn text(p: &Painter, g: G, x: f32, y: f32, s: &str, size: f32, color: Color32, align: Align2) {
    p.text(g.p(x, y), align, s, g.font(size), color);
}

fn mono(p: &Painter, g: G, x: f32, y: f32, s: &str, size: f32, color: Color32, align: Align2) {
    p.text(g.p(x, y), align, s, g.mono(size), color);
}

fn caps(p: &Painter, g: G, x: f32, y: f32, s: &str, size: f32, color: Color32) {
    fx_look::tracked_text(
        p,
        g.p(x, y),
        s,
        g.font(size),
        color,
        fx_look::SECTION_TRACKING * g.s,
        fx_look::TrackAlign::Left,
    );
}

/// The five glass-panel rows start 45 points below the panel top (the board centres five 24 px
/// rows in the 210 px panel).
fn row_center(_g: G, row: usize) -> f32 {
    PANEL_TOP + 45.0 + 12.0 + row as f32 * ROW_H
}

/// What the window's drawing asked for this frame.
#[derive(Default)]
struct Actions {
    close: bool,
    run: bool,
    stop_keep: bool,
    cancel: bool,
    sample_again: bool,
    open: bool,
    reveal: bool,
}

/// What the run column shows: the take being recorded, the progress, the clocks and the IN
/// level. It comes from the live [`Job`], or from the layout picture's fixture (the board's
/// recording state) when there is no run to look at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RunView {
    note: u8,
    velocity: u8,
    /// Takes attempted, of the plan's total.
    done: usize,
    total: usize,
    /// Takes "Stop and keep" would keep: the captured ones (a silent take is skipped and kept
    /// out of the instrument, so this can trail `done`).
    kept: usize,
    elapsed: f32,
    remaining: Option<f32>,
    /// The IN meter's level in dB for the layout picture; `None` for a live run, whose level
    /// comes from the source track's own engine meter.
    demo_level_db: Option<f32>,
}

/// The Auto Sampler window's state (open it from the Instrument slot's menu).
pub struct Window {
    /// The source track in the project.
    pub track: usize,
    pub plan: Plan,
    /// The velocity-layer count the menu showed last (the plan's own list is authoritative).
    layers: usize,
    /// The sample rate the instrument is recorded at.
    pub sample_rate: u32,
    /// Where run folders are made.
    pub out_dir: PathBuf,
    /// The instrument's name: its folder, SFZ file and new track.
    pub name: String,
    job: Option<Job>,
    status: String,
    /// The built instrument, once a run has finished.
    result: Option<Built>,
    /// The run was stopped early: the result is a partial instrument.
    partial: bool,
    /// S, M, L or XL, as the other stock windows (the board is M).
    size: usize,
    /// The plan cell under the pointer, and the one being auditioned.
    hover_cell: Option<(u8, u8)>,
    auditioning: Option<(u8, u8)>,
    /// A cell the user clicked to keep auditioning while the pointer is elsewhere.
    pinned: Option<(u8, u8)>,
    /// Layout pictures: a run and a result drawn without recording anything (`--layout-shots`).
    demo_done: usize,
    demo_recording: Option<(u8, u8)>,
    demo_built: Option<Built>,
    /// The layout picture's run, drawn in the run column without a [`Job`].
    demo_run: Option<RunView>,
}

impl Window {
    /// A window for `track`, ready to record.
    pub fn new(track: usize) -> Self {
        let mut plan = Plan::default();
        // The board's plan: C1 – C6 every 3 semitones is 21 notes, four velocity layers, a
        // 1.6 s sustain, a 1.5 s release tail and a 2 s note length.
        plan.white_keys = false;
        plan.step = 3;
        plan.hold_secs = 1.6;
        plan.release_secs = 1.5;
        let layers = plan.velocities.len();
        Self {
            track,
            plan,
            layers,
            sample_rate: 48_000,
            out_dir: default_output_dir(),
            name: String::new(),
            job: None,
            status: String::new(),
            result: None,
            partial: false,
            size: shot_size_index(),
            hover_cell: None,
            auditioning: None,
            pinned: None,
            demo_done: 0,
            demo_recording: None,
            demo_built: None,
            demo_run: None,
        }
    }

    /// A window for the layout pictures: `kind` is `run`, `result` or `partial` (a run stopped
    /// early), and the plan grid and the run/result column are filled in without touching the
    /// source instrument.
    pub fn picture(kind: &str, track: usize) -> Self {
        let mut win = Self::new(track);
        win.name = "Juno Pad".to_string();
        if kind == "result" || kind == "partial" {
            let takes = win.plan.takes().len();
            let partial = kind == "partial";
            // The result picture is the board's 84-take run; the partial one is the same plan
            // stopped after 12 of its 21 notes.
            win.partial = partial;
            win.demo_done = if partial {
                12
            } else {
                win.plan.key_ranges().len()
            };
            win.demo_built = Some(Built {
                track,
                name: win.name.clone(),
                zones: if partial { 48 } else { takes },
                planned: takes,
                // The grid marks the one-shot takes it has captured: 5 of the board's 84,
                // 3 of the partial picture's 48.
                looped: if partial { 45 } else { takes.saturating_sub(5) },
                one_shot: if partial { 3 } else { 5 },
                bytes: if partial {
                    12 * 1024 * 1024
                } else {
                    312 * 1024 * 1024
                },
                seconds: if partial { 31.0 } else { 309.0 },
                folder: win.out_dir.clone(),
            });
        } else {
            // 12 of the 21 notes are done and the 13th is recording, as the board shows.
            win.demo_done = 12;
            let roots = win.plan.key_ranges();
            win.demo_recording = roots
                .get(win.demo_done)
                .map(|&(root, _, _)| (root, win.plan.velocities[0]));
            // The board's recording state: 48 takes of 84 done, 2:58 elapsed, 2:17 left,
            // "Stop and keep 47" and the IN meter at −9.1 dB.
            win.demo_run = Some(RunView {
                note: roots.get(win.demo_done).map_or(48, |r| r.0),
                velocity: win.plan.velocities[0],
                done: 12 * win.plan.velocities.len(),
                total: win.plan.takes().len(),
                kept: 12 * win.plan.velocities.len() - 1,
                elapsed: 178.0,
                remaining: Some(137.0),
                demo_level_db: Some(-9.1),
            });
        }
        win
    }

    /// The run column's values: the live run when one is on, else the layout picture's fixture.
    fn run_view(&self) -> Option<RunView> {
        if let Some(job) = self.job.as_ref() {
            let (note, velocity) = job.current().unwrap_or((job_plan_first(&self.plan), 0));
            return Some(RunView {
                note,
                velocity,
                done: job.done(),
                total: job.total(),
                kept: job.captured_count(),
                elapsed: job.elapsed(),
                remaining: job.remaining(),
                demo_level_db: None,
            });
        }
        self.demo_run
    }

    fn size_scale(&self) -> f32 {
        [0.82, 1.0, 1.16, 1.34][self.size.min(3)]
    }
}

/// `PROWAVE_FX_SIZE` chooses the window size a layout picture is taken at (the other stock
/// windows do the same).
#[cfg(not(test))]
fn shot_size_index() -> usize {
    match std::env::var("PROWAVE_FX_SIZE")
        .map(|v| v.trim().to_ascii_lowercase())
        .as_deref()
    {
        Ok("s") => 0,
        Ok("l") => 2,
        Ok("xl") => 3,
        _ => 1,
    }
}

#[cfg(test)]
fn shot_size_index() -> usize {
    1
}

/// The velocity layers the window offers, and their recording velocities.
const LAYER_CHOICES: [usize; 6] = [1, 2, 3, 4, 5, 8];

fn velocities_for(layers: usize) -> Vec<u8> {
    match layers {
        1 => vec![100],
        2 => vec![48, 110],
        3 => vec![40, 90, 127],
        4 => vec![32, 64, 96, 127],
        5 => vec![24, 56, 80, 104, 127],
        8 => vec![16, 32, 48, 64, 80, 96, 112, 127],
        _ => vec![100],
    }
}

/// The round robins the window offers.
const ROBIN_CHOICES: [u8; 4] = [1, 2, 3, 4];

/// The keyboard intervals the window offers (0 means the white keys only).
const INTERVALS: [u8; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 9, 12];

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
/// `audition` is the app's live-note queue (the plan grid previews the take under the pointer)
/// and `quick` is opened when the result's built instrument is a single sample.
///
/// `source_meter` is the source track's live post-fader stereo peaks (linear), read from the
/// engine's per-track meters — the same values the mixer's meter for that track draws. It feeds
/// the run column's IN meter, so the window shows what the source instrument is putting out
/// while the run plays it; the run itself renders offline, so the meter never touches the audio
/// thread beyond that lock-free read.
pub fn window(
    ctx: &egui::Context,
    p: &mut Project,
    state: &mut Option<Window>,
    audition: &mut Vec<crate::piano_roll::Audition>,
    quick: &mut Option<crate::quick_sampler_ui::QuickSamplerWindow>,
    view: &mut Option<crate::sampler_view::SamplerView>,
    source_meter: (f32, f32),
) {
    let Some(win) = state.as_mut() else {
        return;
    };
    if win.track >= p.tracks.len() {
        *state = None;
        return;
    }
    if win.name.is_empty() {
        win.name = clean_name(&p.tracks[win.track].name);
    }
    if win.layers == 0 {
        win.layers = win.plan.velocities.len().max(1);
    }
    let scale = win.size_scale();
    let mut open = true;
    let mut actions = Actions::default();
    let mut win_rect = Rect::NOTHING;
    egui::Window::new(tr("Auto Sampler"))
        .id(egui::Id::unique("auto_sampler_window"))
        .title_bar(false)
        .open(&mut open)
        .resizable(false)
        .frame(fx_look::window_chrome())
        .default_pos({
            let r = ctx.input(|i| i.content_rect());
            pos2(
                (r.center().x - WIN_W * scale / 2.0).max(r.left() + 8.0),
                (r.center().y - WIN_H * scale / 2.0).max(r.top() + 40.0),
            )
        })
        .show(ctx, |ui| {
            let body = fx_look::window_frame(ui);
            body.show(ui, |ui| {
                let (area, _) =
                    ui.allocate_exact_size(vec2(WIN_W * scale, WIN_H * scale), Sense::hover());
                win_rect = area;
                let g = G {
                    c: area.min,
                    s: scale,
                };
                actions = draw(ui, p, win, g, source_meter);
            });
            fx_look::finish_window(ui, win_rect);
        });

    // ---- the actions the drawing asked for
    if actions.sample_again {
        win.result = None;
        win.partial = false;
        win.status.clear();
    }
    if actions.cancel && win.job.is_some() {
        win.job = None;
        win.status = tr("Cancelled; the samples already written stayed in the folder").to_string();
    }
    if actions.stop_keep {
        if let Some(job) = win.job.as_mut() {
            job.stop_after_current();
            win.partial = true;
        }
    }
    if actions.run && win.job.is_none() && win.result.is_none() {
        match Job::new_named(
            p,
            win.track,
            &win.plan,
            win.sample_rate,
            &win.out_dir,
            &win.name,
        ) {
            Ok(job) => {
                forget_hosted_cache();
                win.status = format!("{}", job.folder().display());
                win.job = Some(job);
                win.partial = false;
            }
            Err(e) => win.status = e,
        }
    }
    if actions.reveal {
        if let Some(folder) = win
            .result
            .as_ref()
            .or(win.demo_built.as_ref())
            .map(|b| b.folder.clone())
        {
            let _ = crate::file_commands::reveal(&folder);
        }
    }
    if actions.open {
        open_built(p, win, quick, view);
    }

    // ---- one take a frame; the window repaints while a run is on, so the grid fills in
    let mut finished: Option<Job> = None;
    if let Some(job) = win.job.as_mut() {
        if job.step() {
            ctx.request_repaint();
        } else {
            finished = win.job.take();
        }
    }
    if let Some(job) = finished {
        if let Some(error) = job.error().map(str::to_string) {
            win.status = error;
        } else {
            let built = Built {
                track: 0,
                name: job.name().to_string(),
                zones: job.captured_count(),
                planned: job.total(),
                looped: job.looped(),
                one_shot: job.one_shot(),
                bytes: job.bytes(),
                seconds: job.elapsed(),
                folder: job.folder().to_path_buf(),
            };
            match job.finish_into(p) {
                Ok(index) => {
                    p.selected_track = index;
                    win.result = Some(Built {
                        track: index,
                        ..built
                    });
                    win.status.clear();
                }
                Err(e) => win.status = e,
            }
        }
    }

    // ---- the pointer previews the take it is over (click to pin it)
    let built_track = win
        .result
        .as_ref()
        .or(win.demo_built.as_ref())
        .map(|b| b.track);
    let preview_track = built_track.unwrap_or(win.track);
    let captured = |cell: (u8, u8)| win.cell_captured(cell.0, cell.1);
    let desired = win
        .hover_cell
        .filter(|c| captured(*c))
        .or_else(|| win.pinned.filter(|c| captured(*c)));
    if desired != win.auditioning {
        if let Some((pitch, _)) = win.auditioning {
            audition.push(crate::piano_roll::Audition::Off { pitch });
        }
        if let Some((pitch, vel)) = desired {
            audition.push(crate::piano_roll::Audition::On {
                pitch,
                vel,
                track: preview_track.min(usize::from(u16::MAX)) as u16,
            });
        }
        win.auditioning = desired;
    }

    if actions.close || !open {
        if let Some((pitch, _)) = win.auditioning.take() {
            audition.push(crate::piano_roll::Audition::Off { pitch });
        }
        *state = None;
    }
}

/// The result view's "Open in Sampler": select the built track and open the editor the app has
/// for it. A Quick Sampler instrument opens in its own window. The multi-zone Sampler the Auto
/// Sampler builds has no editor window in this build yet, so the result view says so instead of
/// the click doing nothing (the instrument is loaded on the selected track, and its folder sits
/// beside it).
fn open_built(
    p: &mut Project,
    win: &mut Window,
    quick: &mut Option<crate::quick_sampler_ui::QuickSamplerWindow>,
    view: &mut Option<crate::sampler_view::SamplerView>,
) {
    let Some(built) = win.result.clone().or_else(|| win.demo_built.clone()) else {
        return;
    };
    if built.track >= p.tracks.len() {
        return;
    }
    p.selected_track = built.track;
    if let Some(window) = crate::quick_sampler_ui::open_for(p, built.track) {
        *quick = Some(window);
        win.status.clear();
    } else if let Some(viewer) = crate::sampler_view::open_for(p, built.track) {
        // The built multi-zone Sampler opens in the read-only zone viewer: that is the editor
        // this build has for a mapped instrument.
        *view = Some(viewer);
        win.status.clear();
    } else {
        win.status = tr("The Sampler zone editor is not in this build yet.").to_string();
    }
}

impl Window {
    /// Whether the plan cell at `note`/`velocity` has a recorded take.
    fn cell_captured(&self, note: u8, velocity: u8) -> bool {
        if let Some(job) = self.job.as_ref() {
            return job.peaks(note, velocity).is_some();
        }
        if self.demo_done > 0 {
            let roots = self.plan.key_ranges();
            return roots
                .iter()
                .take(self.demo_done)
                .any(|&(root, _, _)| root == note);
        }
        false
    }

    /// The take the grid lights while the run is on.
    fn recording_cell(&self) -> Option<(u8, u8)> {
        self.job
            .as_ref()
            .and_then(Job::current)
            .or(self.demo_recording)
    }

    /// Whether the cell's take played one-shot (the result marks these with a dot).
    fn cell_one_shot(&self, note: u8, velocity: u8) -> bool {
        if let Some(job) = self.job.as_ref() {
            return job.is_one_shot(note, velocity).unwrap_or(false);
        }
        if self.cell_captured(note, velocity) {
            // The layout picture marks five of the 84 takes, as the board does.
            let roots = self.plan.key_ranges();
            let col = roots.iter().position(|r| r.0 == note).unwrap_or(0);
            let layer = self
                .plan
                .velocities
                .iter()
                .position(|v| *v == velocity)
                .unwrap_or(0);
            return (col * self.plan.velocities.len().max(1) + layer) % 17 == 0;
        }
        false
    }

    /// The sparkline of a captured cell, real or (in a layout picture) drawn from its note.
    fn spark(&self, note: u8, velocity: u8) -> Option<[f32; SPARK_POINTS]> {
        if let Some(job) = self.job.as_ref() {
            return job.peaks(note, velocity);
        }
        if self.cell_captured(note, velocity) {
            return Some(demo_spark(note, velocity));
        }
        None
    }
}

/// A deterministic little silhouette for the layout pictures' captured cells.
fn demo_spark(note: u8, velocity: u8) -> [f32; SPARK_POINTS] {
    let mut out = [0.0f32; SPARK_POINTS];
    let seed = f32::from(note) * 0.73 + f32::from(velocity) * 0.19;
    for (i, point) in out.iter_mut().enumerate() {
        let t = i as f32 / SPARK_POINTS as f32;
        // An attack, a fast decay and a slow tail, with a little wobble: the shape of the
        // board's sampled instrument.
        let attack = (t * 14.0).min(1.0);
        let decay = (-t * 2.4).exp();
        let wobble = 1.0 + 0.22 * (seed + t * 21.0).sin() + 0.1 * (seed * 2.1 + t * 47.0).sin();
        *point = (attack * decay * wobble).clamp(0.04, 1.0);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The drawing
// ---------------------------------------------------------------------------------------------

fn draw(
    ui: &mut egui::Ui,
    p: &Project,
    win: &mut Window,
    g: G,
    source_meter: (f32, f32),
) -> Actions {
    let mut actions = Actions::default();
    let painter = ui.painter_at(g.r(0.0, 0.0, WIN_W, WIN_H));
    top_bar(ui, p, win, g, &mut actions);
    plan_grid(ui, p, win, g, &mut actions);
    keyboard(&painter, win, g);
    panel(ui, p, win, g, &mut actions, source_meter);
    bottom_bar(ui, p, win, g, &mut actions);
    actions
}

fn top_bar(ui: &mut egui::Ui, p: &Project, win: &mut Window, g: G, actions: &mut Actions) {
    let painter = ui.painter_at(g.r(0.0, 0.0, WIN_W, TOP_BAR_H));
    fx_look::paint_bar(&painter, g.r(0.0, 0.0, WIN_W, TOP_BAR_H), true);
    fx_look::logo(&painter, g.r(12.0, 11.0, 22.0, 22.0));
    text(
        &painter,
        g,
        43.0,
        22.0,
        tr("Auto Sampler"),
        14.0,
        txt(),
        Align2::LEFT_CENTER,
    );

    // The instrument's name, centred in the recessed field of the board.
    let field = g.r(WIN_W / 2.0 - 150.0, 8.0, 300.0, 28.0);
    painter.rect_filled(
        field,
        CornerRadius::same((g.d(9.0) as u8).max(2)),
        Color32::from_rgba_unmultiplied(0, 0, 0, 82),
    );
    text(
        &painter,
        g,
        WIN_W / 2.0,
        22.0,
        &win.name,
        12.0,
        txt(),
        Align2::CENTER_CENTER,
    );

    // Help mode, the theme, and the close button: the board's two round buttons plus a close.
    let help = g.r(WIN_W - 118.0, 9.0, 26.0, 26.0);
    let help_resp = fx_look::icon_button(ui, help, ui.scope_id().with("auto_sampler_help"));
    if help_resp.clicked() {
        let on = !fx_look::help_mode(ui.ctx());
        fx_look::set_help_mode(ui.ctx(), on);
    }
    let help_on = fx_look::help_mode(ui.ctx());
    let ink = if help_on { accent() } else { dim() };
    text(
        &painter,
        g,
        WIN_W - 105.0,
        22.0,
        "?",
        12.0,
        ink,
        Align2::CENTER_CENTER,
    );
    let theme_rect = g.r(WIN_W - 84.0, 9.0, 26.0, 26.0);
    let theme_resp = fx_look::icon_button(ui, theme_rect, ui.scope_id().with("auto_sampler_theme"));
    if theme_resp.clicked() {
        fx_look::theme::set(fx_look::theme::current().toggled());
        ui.ctx().request_repaint();
    }
    let centre = theme_rect.center();
    painter.circle_stroke(centre, g.d(4.5), Stroke::new(g.d(1.4), dim()));
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        painter.line_segment(
            [
                centre + vec2(a.cos(), a.sin()) * g.d(6.0),
                centre + vec2(a.cos(), a.sin()) * g.d(8.5),
            ],
            Stroke::new(g.d(1.3), dim()),
        );
    }
    let close = g.r(WIN_W - 50.0, 9.0, 26.0, 26.0);
    let close_resp = fx_look::icon_button(ui, close, ui.scope_id().with("auto_sampler_close"));
    if close_resp.clicked() {
        actions.close = true;
    }
    let c = close.center();
    let r = g.d(4.0);
    painter.line_segment(
        [c + vec2(-r, -r), c + vec2(r, r)],
        Stroke::new(g.d(1.5), dim()),
    );
    painter.line_segment(
        [c + vec2(-r, r), c + vec2(r, -r)],
        Stroke::new(g.d(1.5), dim()),
    );
    fx_look::help_hover(help_resp, ui.ctx(), tr("Help mode"));
    fx_look::help_hover(theme_resp, ui.ctx(), tr("Theme"));
    let _ = p;
}

/// The PLAN line: the summary on the left and the three-state legend on the right.
fn plan_header(painter: &Painter, win: &Window, g: G) {
    caps(
        painter,
        g,
        54.0,
        56.0,
        &tr("Plan").to_uppercase(),
        9.0,
        dim(),
    );
    let notes = win.plan.key_ranges().len();
    let layers = win.plan.velocities.len();
    let robins = win.plan.round_robins();
    let takes = win.plan.takes().len();
    let est = win.plan.take_seconds() * takes as f32;
    let summary = trf(
        "{} notes × {} layers × {}: {} samples · ≈ {}",
        &[&notes, &layers, &robins, &takes, &clock(est)],
    );
    mono(
        painter,
        g,
        86.0,
        56.0,
        &summary,
        11.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    let mut x = WIN_W - 24.0;
    for (label, color, dashed) in [
        (tr("To do"), faint(), true),
        (tr("Recording"), board_orange(), false),
        (tr("Captured"), accent(), false),
    ] {
        let width = 9.0 + 5.0;
        let label_width = painter
            .layout_no_wrap(label.to_string(), g.font(10.5), dim())
            .size()
            .x
            / g.s;
        x -= label_width;
        painter.text(
            g.p(x, 56.0),
            Align2::LEFT_CENTER,
            label,
            g.font(10.5),
            dim(),
        );
        x -= width;
        if dashed {
            dashed_rect(
                painter,
                g.r(x, 52.5, 9.0, 9.0),
                g.d(2.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 77),
                g.d(1.0),
                g.d(2.0),
                g.d(1.5),
            );
        } else {
            painter.rect_filled(
                g.r(x, 52.5, 9.0, 9.0),
                CornerRadius::same((g.d(3.0) as u8).max(1)),
                if color == accent() {
                    color.gamma_multiply(0.45)
                } else {
                    color
                },
            );
        }
        x -= 12.0;
    }
}

fn plan_grid(ui: &mut egui::Ui, _p: &Project, win: &mut Window, g: G, _actions: &mut Actions) {
    let painter = ui.painter_at(g.r(0.0, 0.0, WIN_W, WIN_H));
    plan_header(&painter, win, g);
    let roots: Vec<u8> = win
        .plan
        .key_ranges()
        .into_iter()
        .map(|(r, _, _)| r)
        .collect();
    let layers = win.plan.velocities.len().max(1);
    let cols = roots.len().max(1);
    let pitch = ((WIN_W - 24.0 - GRID_LEFT) / cols as f32).min(CELL_W + CELL_GAP);
    let cell_w = (pitch - CELL_GAP).max(6.0);
    let row_pitch = if layers <= 4 {
        ROW_PITCH
    } else {
        ((KEYBOARD_TOP - 12.0 - GRID_TOP) / layers as f32).min(ROW_PITCH)
    };
    let cell_h = (row_pitch - CELL_GAP).min(CELL_H);
    let velocities: Vec<u8> = win.plan.velocities.iter().rev().copied().collect();
    win.hover_cell = None;
    for (row, &velocity) in velocities.iter().enumerate() {
        let y = GRID_TOP + row as f32 * row_pitch;
        mono(
            &painter,
            g,
            46.0,
            y + cell_h / 2.0,
            &format!("{velocity}"),
            9.5,
            faint(),
            Align2::RIGHT_CENTER,
        );
        for (col, &note) in roots.iter().enumerate() {
            let x = GRID_LEFT + col as f32 * pitch;
            let rect = g.r(x, y, cell_w, cell_h);
            let captured = win.cell_captured(note, velocity);
            let recording = win.recording_cell() == Some((note, velocity));
            let spark = win.spark(note, velocity);
            let resp = ui.interact(
                rect,
                ui.scope_id().with(("auto_sampler_cell", note, velocity)),
                Sense::click(),
            );
            let hovered = resp.hovered();
            if hovered {
                win.hover_cell = Some((note, velocity));
            }
            if recording {
                // Recording: a warm glow, the orange border and the red record dot.
                painter.rect_filled(
                    rect.expand(g.d(3.0)),
                    CornerRadius::same((g.d(8.0) as u8).max(2)),
                    Color32::from_rgba_unmultiplied(255, 161, 74, 22),
                );
                painter.rect_filled(
                    rect,
                    CornerRadius::same((g.d(5.0) as u8).max(2)),
                    Color32::from_rgb(0x2a, 0x1d, 0x18),
                );
                painter.rect_stroke(
                    rect,
                    CornerRadius::same((g.d(5.0) as u8).max(2)),
                    Stroke::new(g.d(1.5), board_orange()),
                    StrokeKind::Inside,
                );
                painter.circle_filled(
                    rect.center(),
                    g.d(6.0),
                    Color32::from_rgba_unmultiplied(255, 77, 77, 60),
                );
                painter.circle_filled(rect.center(), g.d(3.2), board_red());
            } else if captured {
                painter.rect_filled(
                    rect,
                    CornerRadius::same((g.d(5.0) as u8).max(2)),
                    accent().gamma_multiply(0.37),
                );
                painter.rect_stroke(
                    rect,
                    CornerRadius::same((g.d(5.0) as u8).max(2)),
                    Stroke::new(
                        g.d(1.0),
                        if hovered {
                            fx_look::tokens::accent_light()
                        } else {
                            accent().gamma_multiply(0.45)
                        },
                    ),
                    StrokeKind::Inside,
                );
                if let Some(peaks) = spark {
                    draw_spark(&painter, g, rect, &peaks);
                }
                if win.cell_one_shot(note, velocity) {
                    // A one-shot take has no clean loop: the result marks it with a dot.
                    painter.circle_filled(
                        pos2(rect.left() + g.d(7.0), rect.bottom() - g.d(7.0)),
                        g.d(1.8),
                        Color32::from_rgb(0xcf, 0xe0, 0xff),
                    );
                }
            } else {
                dashed_rect(
                    &painter,
                    rect,
                    g.d(5.0),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                    g.d(1.0),
                    g.d(3.0),
                    g.d(3.0),
                );
            }
            if hovered && !recording && !captured {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same((g.d(5.0) as u8).max(2)),
                    Stroke::new(g.d(1.0), accent().gamma_multiply(0.5)),
                    StrokeKind::Inside,
                );
            }
            if resp.clicked() {
                win.pinned = if win.pinned == Some((note, velocity)) {
                    None
                } else {
                    Some((note, velocity))
                };
            }
            if captured {
                let resp = resp.on_hover_text(trf(
                    "{} · vel {}",
                    &[&crate::inspector::note_name(note), &velocity],
                ));
                let _ = resp;
            }
        }
    }
}

/// The little waveform drawn in a captured cell: a line through the take's envelope.
fn draw_spark(painter: &Painter, g: G, rect: Rect, peaks: &[f32; SPARK_POINTS]) {
    let inner = rect.shrink2(vec2(g.d(5.0), g.d(8.0)));
    let mid = inner.center().y;
    let half = inner.height() / 2.0;
    let points: Vec<Pos2> = peaks
        .iter()
        .enumerate()
        .map(|(i, amp)| {
            let x = inner.left() + inner.width() * i as f32 / (SPARK_POINTS - 1) as f32;
            // The mockup's curve is a mostly falling waveform, not a symmetric envelope.
            let y = mid - (amp * (1.0 - i as f32 / SPARK_POINTS as f32 * 0.9) - 0.15) * half;
            pos2(x, y)
        })
        .collect();
    painter.add(Shape::line(
        points,
        Stroke::new(g.d(1.0), Color32::from_rgb(0xcf, 0xe0, 0xff)),
    ));
}

/// The keyboard under the grid: the sampled keys lit, the others plain.
fn keyboard(painter: &Painter, win: &Window, g: G) {
    let white: Vec<u8> = (24..=84).filter(|n| is_white_key(*n)).collect();
    let width = WIN_W - 24.0 - 56.0;
    let key_w = width / white.len() as f32;
    let roots: Vec<u8> = win
        .plan
        .key_ranges()
        .into_iter()
        .map(|(r, _, _)| r)
        .collect();
    let sampled = |n: u8| roots.contains(&n);
    // White keys.
    for (i, &note) in white.iter().enumerate() {
        let x = 56.0 + i as f32 * key_w;
        let rect = g.r(x, KEYBOARD_TOP, key_w - 1.0, WHITE_KEY_H);
        let fill = if sampled(note) {
            fx_look::tokens::accent_light()
        } else {
            Color32::from_gray(0xdf)
        };
        painter.rect_filled(rect, CornerRadius::same(3), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(g.d(0.8), Color32::from_gray(0x8a)),
            StrokeKind::Inside,
        );
    }
    // Black keys, two-thirds of a white key wide, between the right neighbours.
    for (i, &note) in white.iter().enumerate() {
        let black = match note % 12 {
            0 | 2 | 5 | 7 | 9 => note + 1,
            _ => continue,
        };
        if black > 84 || !(24..=84).contains(&black) {
            continue;
        }
        let x = 56.0 + i as f32 * key_w + key_w * 0.65;
        let rect = g.r(x, KEYBOARD_TOP, key_w * 0.7, BLACK_KEY_H);
        let fill = if sampled(black) {
            fx_look::tokens::accent_deep()
        } else {
            Color32::from_rgb(0x1b, 0x23, 0x30)
        };
        painter.rect_filled(rect, CornerRadius::same(2), fill);
    }
    // Octave labels under the keyboard.
    for octave in 1..=6u8 {
        let note = (octave - 1) * 12 + 24;
        if !(24..=84).contains(&note) {
            continue;
        }
        let index = white.iter().position(|n| *n == note).unwrap_or(0);
        let x = 56.0 + index as f32 * key_w;
        mono(
            painter,
            g,
            x,
            KEYBOARD_TOP + WHITE_KEY_H + 12.0,
            &format!("C{octave}"),
            9.0,
            faint(),
            Align2::LEFT_CENTER,
        );
    }
}

/// The glass control panel, its three columns of Logic's settings, and the run/result column.
fn panel(
    ui: &mut egui::Ui,
    p: &Project,
    win: &mut Window,
    g: G,
    actions: &mut Actions,
    source_meter: (f32, f32),
) {
    let painter = ui.painter_at(g.r(0.0, 0.0, WIN_W, WIN_H));
    let panel = g.r(PANEL_X, PANEL_TOP, WIN_W - PANEL_X * 2.0, PANEL_H);
    fx_look::glass(&painter, panel, fx_look::RADIUS_PANEL);
    let enabled = win.job.is_none();
    let locked = tr("The plan is locked while a run is in progress.");
    let left = PANEL_X + PANEL_PAD;
    let col = [left, left + 272.0, left + 504.0];
    let width = [250.0, 210.0, 220.0];

    // ---- column 1: what to record
    let source = row_pill(
        ui,
        &painter,
        g,
        col[0],
        row_center(g, 0),
        width[0],
        130.0,
        &p.tracks
            .get(win.track)
            .map_or_else(String::new, |t| t.name.clone()),
        enabled,
    );
    let source = if enabled {
        source
    } else {
        source.on_hover_text(locked)
    };
    if source.clicked() {
        egui::Popup::menu(&source).show(|ui| {
            for (i, t) in p.tracks.iter().enumerate() {
                if t.kind != TrackKind::Instrument {
                    continue;
                }
                if ui.selectable_label(i == win.track, &t.name).clicked() {
                    win.track = i;
                    win.name = clean_name(&t.name);
                    ui.close();
                }
            }
        });
    }
    row_label(&painter, g, col[0], row_center(g, 0), tr("Source"));
    let range = row_pill(
        ui,
        &painter,
        g,
        col[0],
        row_center(g, 1),
        width[0],
        130.0,
        &format!(
            "{} – {}",
            crate::inspector::note_name(win.plan.low),
            crate::inspector::note_name(win.plan.high)
        ),
        enabled,
    );
    let range = if enabled {
        range
    } else {
        range.on_hover_text(locked)
    };
    if range.clicked() {
        egui::Popup::menu(&range).show(|ui| {
            ui.label(tr("Range"));
            ui.horizontal(|ui| {
                let mut low = win.plan.low;
                ui.add(
                    egui::DragValue::new(&mut low)
                        .range(0..=127)
                        .custom_formatter(|n, _| crate::inspector::note_name(n as u8)),
                );
                win.plan.low = low.min(win.plan.high);
            });
            ui.horizontal(|ui| {
                let mut high = win.plan.high;
                ui.add(
                    egui::DragValue::new(&mut high)
                        .range(0..=127)
                        .custom_formatter(|n, _| crate::inspector::note_name(n as u8)),
                );
                win.plan.high = high.max(win.plan.low);
            });
        });
    }
    row_label(&painter, g, col[0], row_center(g, 1), tr("Range"));
    let interval_text = if win.plan.white_keys {
        tr("White keys").to_string()
    } else {
        format!("{} {}", win.plan.step, tr("semitones"))
    };
    let interval = row_pill(
        ui,
        &painter,
        g,
        col[0],
        row_center(g, 2),
        width[0],
        130.0,
        &interval_text,
        enabled,
    );
    let interval = if enabled {
        interval
    } else {
        interval.on_hover_text(locked)
    };
    if interval.clicked() {
        egui::Popup::menu(&interval).show(|ui| {
            for step in INTERVALS {
                let text = if step == 0 {
                    tr("White keys").to_string()
                } else {
                    format!("{} {}", step, tr("semitones"))
                };
                let lit = if step == 0 {
                    win.plan.white_keys
                } else {
                    !win.plan.white_keys && win.plan.step == step
                };
                if ui.selectable_label(lit, text).clicked() {
                    if step == 0 {
                        win.plan.white_keys = true;
                    } else {
                        win.plan.white_keys = false;
                        win.plan.step = step;
                    }
                    ui.close();
                }
            }
        });
    }
    row_label(&painter, g, col[0], row_center(g, 2), tr("Interval"));
    let layers = row_pill(
        ui,
        &painter,
        g,
        col[0],
        row_center(g, 3),
        width[0],
        130.0,
        &format!("{}", win.layers),
        enabled,
    );
    let layers = if enabled {
        layers
    } else {
        layers.on_hover_text(locked)
    };
    if layers.clicked() {
        egui::Popup::menu(&layers).show(|ui| {
            for count in LAYER_CHOICES {
                if ui
                    .selectable_label(win.layers == count, format!("{count}"))
                    .clicked()
                {
                    win.layers = count;
                    win.plan.velocities = velocities_for(count);
                    ui.close();
                }
            }
        });
    }
    row_label(&painter, g, col[0], row_center(g, 3), tr("Velocity layers"));
    let robins = row_pill(
        ui,
        &painter,
        g,
        col[0],
        row_center(g, 4),
        width[0],
        130.0,
        &format!("{}", win.plan.round_robins()),
        enabled,
    );
    let robins = if enabled {
        robins
    } else {
        robins.on_hover_text(locked)
    };
    if robins.clicked() {
        egui::Popup::menu(&robins).show(|ui| {
            for count in ROBIN_CHOICES {
                if ui
                    .selectable_label(win.plan.round_robins() == count, format!("{count}"))
                    .clicked()
                {
                    win.plan.round_robins = count;
                    ui.close();
                }
            }
        });
    }
    row_label(&painter, g, col[0], row_center(g, 4), tr("Round robins"));

    // ---- column 2: the note's envelope and the loop
    let note_length = seconds_pill(
        ui,
        &painter,
        g,
        col[1],
        row_center(g, 0),
        width[1],
        &mut win.plan.note_length_secs,
        0.05..=20.0,
        enabled,
    );
    row_label(&painter, g, col[1], row_center(g, 0), tr("Note length"));
    let _ = note_length;
    let sustain = seconds_pill(
        ui,
        &painter,
        g,
        col[1],
        row_center(g, 1),
        width[1],
        &mut win.plan.hold_secs,
        0.05..=20.0,
        enabled,
    );
    row_label(&painter, g, col[1], row_center(g, 1), tr("Sustain"));
    let _ = sustain;
    let release = seconds_pill(
        ui,
        &painter,
        g,
        col[1],
        row_center(g, 2),
        width[1],
        &mut win.plan.release_secs,
        0.0..=20.0,
        enabled,
    );
    row_label(&painter, g, col[1], row_center(g, 2), tr("Release tail"));
    let _ = release;
    let loop_row = switch_at(
        ui,
        g,
        col[1] + width[1] - 28.0,
        row_center(g, 3),
        win.plan.loop_detect,
        enabled,
    );
    let loop_row = if enabled {
        loop_row
    } else {
        loop_row.on_hover_text(locked)
    };
    if loop_row.clicked() {
        win.plan.loop_detect = !win.plan.loop_detect;
    }
    row_label(&painter, g, col[1], row_center(g, 3), tr("Loop detection"));
    let crossfade = milliseconds_pill(
        ui,
        &painter,
        g,
        col[1],
        row_center(g, 4),
        width[1],
        &mut win.plan.loop_crossfade_ms,
        enabled && win.plan.loop_detect,
    );
    if !win.plan.loop_detect {
        crossfade.on_hover_text(tr("Loop detection is off."));
    }
    row_label(&painter, g, col[1], row_center(g, 4), tr("Loop crossfade"));

    // ---- column 3: output
    let trim = switch_at(
        ui,
        g,
        col[2] + width[2] - 28.0,
        row_center(g, 0),
        win.plan.auto_trim,
        enabled,
    );
    let trim = if enabled {
        trim
    } else {
        trim.on_hover_text(locked)
    };
    if trim.clicked() {
        win.plan.auto_trim = !win.plan.auto_trim;
    }
    row_label(&painter, g, col[2], row_center(g, 0), tr("Auto-trim"));
    let normalise = switch_at(
        ui,
        g,
        col[2] + width[2] - 28.0,
        row_center(g, 1),
        win.plan.normalise,
        enabled,
    );
    let normalise = if enabled {
        normalise
    } else {
        normalise.on_hover_text(locked)
    };
    if normalise.clicked() {
        win.plan.normalise = !win.plan.normalise;
    }
    row_label(&painter, g, col[2], row_center(g, 1), tr("Normalise"));
    // The name is editable in place.
    let name_rect = g.r(
        col[2] + width[2] - 120.0,
        row_center(g, 2) - 11.0,
        120.0,
        22.0,
    );
    painter.rect_filled(
        name_rect,
        CornerRadius::same((g.d(6.0) as u8).max(2)),
        Color32::from_rgba_unmultiplied(0, 0, 0, 102),
    );
    painter.rect_stroke(
        name_rect,
        CornerRadius::same((g.d(6.0) as u8).max(2)),
        Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
        StrokeKind::Inside,
    );
    let mut name = win.name.clone();
    let name_resp = ui.put(
        name_rect.shrink2(vec2(g.d(8.0), g.d(2.0))),
        egui::TextEdit::singleline(&mut name)
            .font(g.mono(11.0))
            .frame(egui::Frame::NONE)
            .margin(vec2(0.0, 0.0)),
    );
    if name_resp.changed() {
        win.name = name;
    }
    row_label(&painter, g, col[2], row_center(g, 2), tr("Name"));
    let folder = row_pill(
        ui,
        &painter,
        g,
        col[2],
        row_center(g, 3),
        width[2],
        120.0,
        &short_folder(&win.out_dir),
        enabled,
    );
    let folder = if enabled {
        folder
    } else {
        folder.on_hover_text(locked)
    };
    if folder.clicked() {
        if let Some(dir) = rfd::FileDialog::new()
            .set_directory(&win.out_dir)
            .pick_folder()
        {
            win.out_dir = dir;
        }
    }
    row_label(&painter, g, col[2], row_center(g, 3), tr("Folder"));

    // ---- the right column: the run in progress, or the result
    let right_x = left + 744.0;
    let right_w = WIN_W - PANEL_X - PANEL_PAD - right_x;
    painter.line_segment(
        [
            g.p(right_x - 14.0, PANEL_TOP + 20.0),
            g.p(right_x - 14.0, PANEL_TOP + PANEL_H - 20.0),
        ],
        Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );
    let built = win.result.clone().or_else(|| win.demo_built.clone());
    if let Some(built) = built {
        result_column(ui, &painter, g, win, right_x, right_w, &built, actions);
    } else if win.run_view().is_some() {
        run_column(
            ui,
            &painter,
            g,
            win,
            right_x,
            right_w,
            actions,
            source_meter,
        );
    } else {
        ready_column(ui, &painter, g, win, right_x, right_w, actions);
    }
    if !win.status.is_empty() && win.job.is_none() {
        text(
            &painter,
            g,
            right_x,
            PANEL_TOP + PANEL_H - 12.0,
            &win.status,
            10.0,
            btn_red(),
            Align2::LEFT_BOTTOM,
        );
    }
}

fn btn_red() -> Color32 {
    Color32::from_rgb(0xff, 0x8a, 0x8a)
}

/// A row's label, 11 px, right-hand column of the pill.
fn row_label(painter: &Painter, g: G, x: f32, y: f32, label: &str) {
    text(painter, g, x, y, label, 11.0, dim(), Align2::LEFT_CENTER);
}

/// The recessed value pill of a row: right-aligned in its column, with a chevron.
fn pill(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    right: f32,
    y: f32,
    width: f32,
    value: &str,
    enabled: bool,
) -> Response {
    let rect = g.r(right - width, y - 11.0, width, 22.0);
    let resp = ui.interact(
        rect,
        ui.scope_id()
            .with(("auto_sampler_pill", right as i32, y as i32, value)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover =
        ui.ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered() && enabled, 0.09);
    let bg = fx_look::mix(
        Color32::from_rgba_unmultiplied(0, 0, 0, 102),
        Color32::from_rgba_unmultiplied(0, 0, 0, 150),
        hover,
    );
    painter.rect_filled(rect, CornerRadius::same((g.d(6.0) as u8).max(2)), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same((g.d(6.0) as u8).max(2)),
        Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
        StrokeKind::Inside,
    );
    let ink = if enabled { txt() } else { faint() };
    let room = rect.width() - g.d(26.0);
    let text_galley = painter.layout_no_wrap(value.to_string(), g.mono(11.0), ink);
    let shown = if text_galley.size().x <= room {
        value.to_string()
    } else {
        let mut s = value.to_string();
        while !s.is_empty() {
            s.pop();
            let w = painter
                .layout_no_wrap(format!("{s}…"), g.mono(11.0), ink)
                .size()
                .x;
            if w <= room {
                break;
            }
        }
        format!("{s}…")
    };
    painter.galley(
        pos2(rect.left() + g.d(8.0), rect.center().y - g.d(6.0)),
        painter.layout_no_wrap(shown, g.mono(11.0), ink),
        ink,
    );
    let c = pos2(rect.right() - g.d(11.0), rect.center().y);
    painter.add(Shape::line(
        vec![
            c + vec2(-g.d(3.5), -g.d(2.0)),
            c + vec2(0.0, g.d(1.5)),
            c + vec2(g.d(3.5), -g.d(2.0)),
        ],
        Stroke::new(g.d(1.5), dim()),
    ));
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// [`pill`] laid out from its left edge inside a column (rows put it at the column's right).
fn row_pill(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    x: f32,
    y: f32,
    column: f32,
    width: f32,
    value: &str,
    enabled: bool,
) -> Response {
    pill(ui, painter, g, x + column, y, width, value, enabled)
}

/// A seconds pill: clicking it opens a slider. Returns the pill's response.
fn seconds_pill(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    x: f32,
    y: f32,
    column: f32,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    enabled: bool,
) -> Response {
    let shown = format!("{:.1} s", *value);
    let resp = row_pill(ui, painter, g, x, y, column, 96.0, &shown, enabled);
    if enabled && resp.clicked() {
        egui::Popup::menu(&resp).show(|ui| {
            ui.add(
                egui::Slider::new(value, range)
                    .suffix(" s")
                    .max_decimals(2)
                    .clamping(egui::SliderClamping::Always),
            );
        });
    }
    resp
}

fn milliseconds_pill(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    x: f32,
    y: f32,
    column: f32,
    value: &mut f32,
    enabled: bool,
) -> Response {
    let shown = format!("{:.0} ms", *value);
    let resp = row_pill(ui, painter, g, x, y, column, 96.0, &shown, enabled);
    if enabled && resp.clicked() {
        egui::Popup::menu(&resp).show(|ui| {
            ui.add(
                egui::Slider::new(value, 0.0..=500.0)
                    .suffix(" ms")
                    .max_decimals(0),
            );
        });
    }
    resp
}

/// A 28×16 switch centred on `y`, with the mockup's glow when on.
fn switch_at(ui: &mut egui::Ui, g: G, x: f32, y: f32, on: bool, enabled: bool) -> Response {
    let rect = g.r(x, y - 8.0, 28.0, 16.0);
    let resp = ui.interact(
        rect,
        ui.scope_id()
            .with(("auto_sampler_switch", x as i32, y as i32)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("on"), on, 0.09);
    let painter = ui.painter();
    if t > 0.01 {
        for (grow, alpha) in [(4.0, 18), (2.0, 30), (0.0, 45)] {
            painter.rect_filled(
                rect.expand(g.d(grow)),
                CornerRadius::same((rect.height() / 2.0) as u8),
                Color32::from_rgba_unmultiplied(91, 155, 255, (alpha as f32 * t) as u8),
            );
        }
        painter.rect_filled(
            rect,
            CornerRadius::same((rect.height() / 2.0) as u8),
            fx_look::mix(accent(), fx_look::tokens::accent_deep(), 0.4),
        );
    } else {
        painter.rect_filled(
            rect,
            CornerRadius::same((rect.height() / 2.0) as u8),
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
        );
    }
    let knob_x = rect.left() + g.d(8.0) + t * g.d(12.0);
    painter.circle_filled(pos2(knob_x, rect.center().y), g.d(6.0), Color32::WHITE);
    if !enabled {
        painter.rect_filled(
            rect,
            CornerRadius::same((rect.height() / 2.0) as u8),
            win_bg().gamma_multiply(0.55),
        );
    }
    resp
}

/// The "ready to sample" column: the counts and the Run button.
fn ready_column(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    win: &mut Window,
    x: f32,
    w: f32,
    actions: &mut Actions,
) {
    text(
        painter,
        g,
        x,
        row_center(g, 0),
        tr("Ready to sample"),
        13.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    let takes = win.plan.takes().len();
    let left = trf("{} samples", &[&takes]);
    mono(
        painter,
        g,
        x,
        row_center(g, 1),
        &left,
        11.0,
        dim(),
        Align2::LEFT_CENTER,
    );
    let est = win.plan.take_seconds() * takes as f32;
    mono(
        painter,
        g,
        x,
        row_center(g, 2),
        &trf("about {}", &[&clock(est)]),
        11.0,
        faint(),
        Align2::LEFT_CENTER,
    );
    let run = action_button(
        ui,
        g,
        g.r(x, row_center(g, 3) - 14.0, 92.0, 28.0),
        tr("Run"),
        true,
        true,
        "auto_sampler_run",
    );
    if run.clicked() {
        actions.run = true;
    }
    let _ = w;
}

/// The run column: which take is recording, how far along, the time left, the source track's
/// live IN meter, and the two stopping buttons (one keeps the partial instrument, the other
/// throws the run away). The values come from the live [`Job`] or, in a layout picture, from
/// the board's fixture (see [`Window::picture`]).
#[allow(clippy::too_many_arguments)]
fn run_column(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    win: &mut Window,
    x: f32,
    w: f32,
    actions: &mut Actions,
    source_meter: (f32, f32),
) {
    let Some(view) = win.run_view() else {
        return;
    };
    let live = win.job.is_some();
    let title = trf(
        "Recording {} · vel {}",
        &[&crate::inspector::note_name(view.note), &view.velocity],
    );
    text(
        painter,
        g,
        x,
        row_center(g, 0),
        &title,
        13.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    let count = format!("{} / {}", view.done, view.total);
    mono(
        painter,
        g,
        x + w,
        row_center(g, 0),
        &count,
        11.0,
        dim(),
        Align2::RIGHT_CENTER,
    );
    // The 8 px progress bar.
    let bar = g.r(x, row_center(g, 0) + 18.0, w, 8.0);
    let frac = if view.total > 0 {
        view.done as f32 / view.total as f32
    } else {
        0.0
    };
    progress_bar(painter, g, bar, frac);
    let elapsed = trf("elapsed {}", &[&clock(view.elapsed)]);
    mono(
        painter,
        g,
        x,
        row_center(g, 2),
        &elapsed,
        11.0,
        dim(),
        Align2::LEFT_CENTER,
    );
    let remaining = view.remaining.map_or_else(
        || tr("estimating…").to_string(),
        |s| trf("about {} left", &[&clock(s)]),
    );
    mono(
        painter,
        g,
        x + w,
        row_center(g, 2),
        &remaining,
        11.0,
        faint(),
        Align2::RIGHT_CENTER,
    );
    // The IN meter shows the source track itself, through the same per-track engine meter the
    // mixer draws, so it moves with the instrument that is being sampled. A layout picture has
    // no engine, so it draws the board's fixture level instead.
    let level_db = view
        .demo_level_db
        .unwrap_or_else(|| crate::mixer::lin_to_db(source_meter.0.max(source_meter.1).max(0.0)));
    in_meter(ui, painter, g, x, row_center(g, 3), w, level_db, live);
    let keep = trf("Stop and keep {}", &[&view.kept]);
    let keep_resp = action_button(
        ui,
        g,
        g.r(x, row_center(g, 4) - 14.0, 138.0, 28.0),
        &keep,
        true,
        true,
        "auto_sampler_stop_keep",
    );
    if keep_resp.clicked() && live {
        actions.stop_keep = true;
    }
    let cancel = action_button(
        ui,
        g,
        g.r(x + 146.0, row_center(g, 4) - 14.0, 68.0, 28.0),
        tr("Cancel"),
        false,
        true,
        "auto_sampler_cancel",
    );
    if cancel.clicked() && live {
        actions.cancel = true;
    }
}

/// The run column's IN meter: the source track's level, on the mixer's meter taper
/// ([`crate::mixer::db_to_frac`]) with the mixer's 12 dB/s peak-hold fall. The board draws it
/// as a 6 px horizontal bar — "IN" on the left, the level on the right — filled with the
/// design system's level green to its level yellow (red once the source clips).
fn in_meter(ui: &egui::Ui, painter: &Painter, g: G, x: f32, y: f32, w: f32, db: f32, live: bool) {
    // The hold line lives in egui's temporary state so it survives frames, exactly as the
    // mixer's strips keep theirs (the same 12 dB/s fall).
    let hold_id = egui::Id::unique("auto_sampler_in_hold");
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let previous: f32 = ui.ctx().data(|d| d.get_temp(hold_id).unwrap_or(-120.0));
    let hold = db.max(previous - 12.0 * dt).clamp(-120.0, 12.0);
    ui.ctx().data_mut(|d| d.insert_temp(hold_id, hold));

    caps(painter, g, x, y, "IN", 9.0, dim());
    let readout = if db <= -60.0 {
        "-∞ dB".to_string()
    } else {
        format!("{db:.1} dB")
    };
    let readout_w = painter
        .layout_no_wrap(readout.clone(), g.mono(10.5), dim())
        .size()
        .x;
    let left = x + 22.0;
    let right = (x + w - readout_w / g.s - 8.0).max(left + 20.0);
    // Board points, mapped to the screen like everything else the window draws.
    let bar = g.r(left, y - 3.0, right - left, 6.0);
    let radius = CornerRadius::same((g.d(3.0) as u8).max(1));
    painter.rect_filled(
        bar,
        radius,
        Color32::from_rgba_unmultiplied(255, 255, 255, 18),
    );
    let frac = crate::mixer::db_to_frac(db);
    if frac > 0.0 {
        let filled = Rect::from_min_size(bar.min, vec2(bar.width() * frac, bar.height()));
        // A two-colour gradient mesh, clipped to the filled part: the board's green-to-yellow
        // meter fill, in the design system's level colours.
        let from = crate::fx_look::tokens::ok();
        let to = if db > 0.0 {
            crate::mixer::meter_colour(db)
        } else {
            crate::palette::MONITOR
        };
        let mut mesh = egui::Mesh::default();
        for (vx, colour) in [(filled.left(), from), (filled.right(), to)] {
            mesh.colored_vertex(pos2(vx, filled.top()), colour);
            mesh.colored_vertex(pos2(vx, filled.bottom()), colour);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        let clip = painter.with_clip_rect(filled.intersect(painter.clip_rect()));
        clip.add(egui::Shape::mesh(mesh));
        if hold > -60.0 {
            let hx = bar.left() + bar.width() * crate::mixer::db_to_frac(hold);
            painter.line_segment(
                [
                    pos2(hx, bar.top() - g.d(1.0)),
                    pos2(hx, bar.bottom() + g.d(1.0)),
                ],
                Stroke::new(
                    g.d(1.5),
                    crate::mixer::meter_colour(hold).lerp_to_gamma(Color32::WHITE, 0.4),
                ),
            );
        }
    }
    mono(
        painter,
        g,
        x + w,
        y,
        &readout,
        10.5,
        dim(),
        Align2::RIGHT_CENTER,
    );
    if live && (db > -60.0 || hold > -60.0) {
        ui.ctx().request_repaint();
    }
}

fn job_plan_first(plan: &Plan) -> u8 {
    plan.key_ranges().first().map_or(60, |r| r.0)
}

/// The result column's texts, so the window and the tests agree on exactly what it says.
#[derive(Clone, Debug, PartialEq)]
struct ResultLines {
    title: String,
    /// The counts: zones, looped and one-shot, in that order.
    counts: String,
    /// The instrument's size and how long its run took.
    size: String,
    /// What a stopped run kept, when there was a partial run.
    kept: Option<String>,
    /// Why the zones marked with a dot play one-shot.
    one_shot: Option<String>,
}

fn result_lines(built: &Built, partial: bool) -> ResultLines {
    let mut title = trf("{} built", &[&built.name]);
    if partial {
        title = format!("{} · {}", title, tr("stopped early"));
    }
    ResultLines {
        title,
        counts: trf(
            "{} zones · {} looped · {} one-shot",
            &[&built.zones, &built.looped, &built.one_shot],
        ),
        size: format!("{} · {}", size_text(built.bytes), clock(built.seconds)),
        kept: partial.then(|| trf("Kept {} of {} samples", &[&built.zones, &built.planned])),
        one_shot: (built.one_shot > 0 && !partial).then(|| {
            trf(
                "{} zones had no clean loop and play one-shot.",
                &[&built.one_shot],
            )
        }),
    }
}

/// The result column: what the run made, and the three things to do with it.
#[allow(clippy::too_many_arguments)]
fn result_column(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    win: &mut Window,
    x: f32,
    _w: f32,
    built: &Built,
    actions: &mut Actions,
) {
    let check = pos2(x + 11.0, row_center(g, 0) - 6.0);
    painter.circle_filled(
        g.p(check.x, check.y),
        g.d(11.0),
        board_green().gamma_multiply(0.18),
    );
    painter.text(
        g.p(check.x, check.y),
        Align2::CENTER_CENTER,
        "✓",
        g.font(12.0),
        board_green(),
    );
    let lines = result_lines(built, win.partial);
    text(
        painter,
        g,
        x + 28.0,
        row_center(g, 0),
        &lines.title,
        13.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    mono(
        painter,
        g,
        x,
        row_center(g, 1) - 4.0,
        &lines.counts,
        11.0,
        dim(),
        Align2::LEFT_CENTER,
    );
    mono(
        painter,
        g,
        x,
        row_center(g, 2) + 4.0,
        &lines.size,
        11.0,
        faint(),
        Align2::LEFT_CENTER,
    );
    // Row three says what a stopped run kept (the counts above already say what it is); a
    // complete run says instead why some zones play one-shot, as the board does.
    if let Some(kept) = &lines.kept {
        text(
            painter,
            g,
            x,
            row_center(g, 3),
            kept,
            10.5,
            dim(),
            Align2::LEFT_CENTER,
        );
    } else if let Some(note) = &lines.one_shot {
        text(
            painter,
            g,
            x,
            row_center(g, 3),
            note,
            10.5,
            faint(),
            Align2::LEFT_CENTER,
        );
    }
    let open = action_button(
        ui,
        g,
        g.r(x, row_center(g, 4) - 14.0, 92.0, 28.0),
        tr("Open in Sampler"),
        true,
        true,
        "auto_sampler_open",
    );
    if open.clicked() {
        actions.open = true;
    }
    let reveal = action_button(
        ui,
        g,
        g.r(x + 97.0, row_center(g, 4) - 14.0, 84.0, 28.0),
        tr("Show in Finder"),
        false,
        true,
        "auto_sampler_reveal",
    );
    if reveal.clicked() {
        actions.reveal = true;
    }
    let again = action_button(
        ui,
        g,
        g.r(x + 186.0, row_center(g, 4) - 14.0, 66.0, 28.0),
        tr("Sample again"),
        false,
        true,
        "auto_sampler_again",
    );
    if again.clicked() {
        actions.sample_again = true;
    }
}

/// A board button: primary (accent fill and ring) or quiet grey; 28 px high.
fn action_button(
    ui: &mut egui::Ui,
    g: G,
    rect: Rect,
    text_: &str,
    primary: bool,
    enabled: bool,
    id: &str,
) -> Response {
    let resp = ui.interact(
        rect,
        ui.scope_id().with((id, text_)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover =
        ui.ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered() && enabled, 0.09);
    let painter = ui.painter();
    let (fill, ink, ring) = if primary {
        (
            Color32::from_rgba_unmultiplied(91, 155, 255, 51),
            txt(),
            Color32::from_rgba_unmultiplied(91, 155, 255, 140),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(255, 255, 255, 9),
            dim(),
            Color32::TRANSPARENT,
        )
    };
    let fill = if hover > 0.5 {
        fx_look::mix(
            fill,
            Color32::from_rgba_unmultiplied(255, 255, 255, 30),
            0.5,
        )
    } else {
        fill
    };
    painter.rect_filled(rect, CornerRadius::same((g.d(7.0) as u8).max(2)), fill);
    if ring != Color32::TRANSPARENT {
        painter.rect_stroke(
            rect,
            CornerRadius::same((g.d(7.0) as u8).max(2)),
            Stroke::new(g.d(1.0), ring),
            StrokeKind::Inside,
        );
    }
    let single = painter.layout_no_wrap(text_.to_string(), g.font(10.5), ink);
    if single.size().x <= rect.width() - g.d(8.0) {
        painter.galley(rect.center() - single.size() / 2.0, single, ink);
    } else if let Some(split) = text_.rfind(' ') {
        let (first, second) = (&text_[..split], &text_[split + 1..]);
        let a = painter.layout_no_wrap(first.to_string(), g.font(10.5), ink);
        let b = painter.layout_no_wrap(second.to_string(), g.font(10.5), ink);
        let line = g.d(12.0);
        let top = rect.center().y - line;
        painter.galley(
            pos2(rect.center().x - a.size().x / 2.0, top - a.size().y / 2.0),
            a,
            ink,
        );
        painter.galley(
            pos2(
                rect.center().x - b.size().x / 2.0,
                top + line - b.size().y / 2.0,
            ),
            b,
            ink,
        );
    } else {
        painter.galley(rect.center() - single.size() / 2.0, single, ink);
    }
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// The translucent bottom bar: what is sampled from, the format, and the window size.
fn bottom_bar(ui: &mut egui::Ui, p: &Project, win: &mut Window, g: G, _actions: &mut Actions) {
    let painter = ui.painter_at(g.r(0.0, 0.0, WIN_W, WIN_H));
    let bar = g.r(0.0, WIN_H - BOTTOM_BAR_H, WIN_W, BOTTOM_BAR_H);
    fx_look::paint_bar(&painter, bar, false);
    let y = WIN_H - 17.0;
    text(
        &painter,
        g,
        12.0,
        y,
        tr("Input"),
        11.0,
        dim(),
        Align2::LEFT_CENTER,
    );
    let source = p
        .tracks
        .get(win.track)
        .map_or_else(String::new, |t| t.name.clone());
    mono(
        &painter,
        g,
        52.0,
        y,
        &shorten(&source, 22),
        11.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    divider(&painter, g, 200.0, WIN_H - 24.0, WIN_H - 10.0);
    text(
        &painter,
        g,
        218.0,
        y,
        tr("Latency comp."),
        11.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    mono(
        &painter,
        g,
        312.0,
        y,
        tr("Off"),
        11.0,
        accent(),
        Align2::LEFT_CENTER,
    );
    let latency = ui.interact(
        g.r(210.0, WIN_H - 28.0, 110.0, 22.0),
        ui.scope_id().with("auto_sampler_latency"),
        Sense::hover(),
    );
    latency.on_hover_text(tr(
        "The source instrument is rendered offline, so a plug-in's latency is not part of the capture.",
    ));
    divider(&painter, g, 340.0, WIN_H - 24.0, WIN_H - 10.0);
    text(
        &painter,
        g,
        354.0,
        y,
        tr("Format"),
        11.0,
        dim(),
        Align2::LEFT_CENTER,
    );
    let format = row_pill(
        ui,
        &painter,
        g,
        396.0,
        y,
        168.0,
        168.0,
        &sample_rate_text(win.sample_rate),
        true,
    );
    if format.clicked() {
        egui::Popup::menu(&format).show(|ui| {
            ui.label(tr("Sample rate"));
            for rate in [44_100u32, 48_000, 88_200, 96_000] {
                if ui
                    .selectable_label(win.sample_rate == rate, format!("{rate} Hz"))
                    .clicked()
                {
                    win.sample_rate = rate;
                    ui.close();
                }
            }
        });
    }

    // S M L XL at the right, the window's own size (as the other stock windows).
    let mut size_x = WIN_W - 12.0;
    let mut rects = [Rect::NOTHING; 4];
    for (i, label) in ["S", "M", "L", "XL"].into_iter().enumerate().rev() {
        let w = if label.len() > 1 { 24.0 } else { 20.0 };
        size_x -= w;
        rects[i] = g.r(size_x, WIN_H - 27.0, w, 20.0);
        size_x -= 2.0;
    }
    for (i, label) in ["S", "M", "L", "XL"].into_iter().enumerate() {
        let rect = rects[i];
        let resp = ui.interact(
            rect,
            ui.scope_id().with(("auto_sampler_size", i)),
            Sense::click(),
        );
        let lit = win.size == i;
        if lit {
            painter.rect_filled(
                rect,
                CornerRadius::same((g.d(5.0) as u8).max(1)),
                Color32::from_rgba_unmultiplied(91, 155, 255, 56),
            );
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            g.font(10.0),
            if lit { txt() } else { dim() },
        );
        if resp.clicked() {
            win.size = i;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

/// `text` with its middle taken out when it is longer than `max` characters.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max || max < 4 {
        return text.to_string();
    }
    let head = max / 2;
    let tail = max - head - 1;
    let start: String = text.chars().take(head).collect();
    let end: String = text
        .chars()
        .rev()
        .take(tail)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{start}…{end}")
}

fn sample_rate_text(rate: u32) -> String {
    format!("24-bit WAV · {} kHz", rate as f32 / 1000.0)
}

fn short_folder(path: &Path) -> String {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return path.display().to_string();
    };
    match path.strip_prefix(&home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn divider(painter: &Painter, g: G, x: f32, y0: f32, y1: f32) {
    painter.line_segment(
        [g.p(x, y0), g.p(x, y1)],
        Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );
}

/// The 8 px progress bar of the run column.
fn progress_bar(painter: &Painter, g: G, rect: Rect, frac: f32) {
    painter.rect_filled(
        rect,
        CornerRadius::same((rect.height() / 2.0) as u8),
        Color32::from_rgba_unmultiplied(255, 255, 255, 18),
    );
    let fill_w = rect.width() * frac.clamp(0.0, 1.0);
    if fill_w > 1.0 {
        let fill = Rect::from_min_size(rect.min, vec2(fill_w, rect.height()));
        let shape = fx_look::gradient_shape(
            fill,
            accent(),
            fx_look::tokens::accent_deep(),
            CornerRadius::same((rect.height() / 2.0) as u8),
        );
        painter.add(shape);
    }
    let _ = g;
}

/// A dashed rounded rectangle, the plan grid's "to do" cell.
fn dashed_rect(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    color: Color32,
    width: f32,
    dash: f32,
    gap: f32,
) {
    let path = rounded_rect_path(rect, radius, 26);
    let stroke = Stroke::new(width, color);
    let mut travelled = 0.0f32;
    let mut drawing = true;
    let mut from = path[0];
    for &to in &path[1..] {
        let len = from.distance(to);
        let mut done = 0.0;
        while done < len {
            let room = if drawing { dash } else { gap } - travelled;
            let step = room.min(len - done);
            let a = from + (to - from) * (done / len.max(1.0));
            let b = from + (to - from) * ((done + step) / len.max(1.0));
            if drawing && step > 0.5 {
                painter.line_segment([a, b], stroke);
            }
            done += step;
            travelled += step;
            if travelled >= (if drawing { dash } else { gap }) - 0.01 {
                travelled = 0.0;
                drawing = !drawing;
            }
        }
        from = to;
    }
}

/// The perimeter of a rounded rectangle, sampled densely enough to draw as a dashed outline.
fn rounded_rect_path(rect: Rect, radius: f32, per_corner: usize) -> Vec<Pos2> {
    let r = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    let mut out = Vec::with_capacity(per_corner * 4 + 8);
    let corners = [
        (rect.right() - r, rect.bottom() - r, 0.0f32),
        (
            rect.left() + r,
            rect.bottom() - r,
            std::f32::consts::FRAC_PI_2,
        ),
        (rect.left() + r, rect.top() + r, std::f32::consts::PI),
        (rect.right() - r, rect.top() + r, std::f32::consts::PI * 1.5),
    ];
    for (cx, cy, start) in corners {
        for i in 0..=per_corner {
            let a = start + std::f32::consts::FRAC_PI_2 * i as f32 / per_corner as f32;
            out.push(pos2(cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    out.push(out[0]);
    out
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
            white_keys: false,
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
            white_keys: false,
            velocities: vec![100],
            hold_secs: 0.2,
            release_secs: 0.1,
            ..Plan::default()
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

    // ---- the window's plan and progress, without touching an instrument ---------------------

    #[test]
    fn round_robins_repeat_every_note_and_layer() {
        let plan = Plan {
            low: 60,
            high: 64,
            step: 3,
            white_keys: true,
            velocities: vec![100],
            round_robins: 3,
            ..Plan::default()
        };
        assert_eq!(plan.round_robins(), 3);
        assert_eq!(
            plan.takes(),
            vec![
                (60, 100, 1),
                (60, 100, 2),
                (60, 100, 3),
                (62, 100, 1),
                (62, 100, 2),
                (62, 100, 3),
                (64, 100, 1),
                (64, 100, 2),
                (64, 100, 3),
            ]
        );
        // The values are clamped when the plan is written by hand.
        let wild = Plan {
            round_robins: 99,
            ..Plan::default()
        };
        assert_eq!(wild.round_robins(), 4);
    }

    #[test]
    fn note_length_caps_the_held_part_but_the_release_tail_plays_out() {
        let plan = Plan {
            hold_secs: 5.0,
            release_secs: 2.0,
            note_length_secs: 1.0,
            ..Plan::default()
        };
        assert_eq!(plan.capture_times(), (1.0, 2.0));
        let plan = Plan {
            hold_secs: 1.6,
            release_secs: 1.5,
            note_length_secs: 10.0,
            ..Plan::default()
        };
        assert_eq!(plan.capture_times(), (1.6, 1.5));
        assert!((plan.take_seconds() - 3.1).abs() < 1e-6);
        // Garbage in a plan cannot make a capture negative or endless.
        let plan = Plan {
            hold_secs: f32::NAN,
            release_secs: f32::NAN,
            note_length_secs: f32::INFINITY,
            ..Plan::default()
        };
        let (hold, release) = plan.capture_times();
        assert!(hold > 0.0 && release >= 0.0);
    }

    #[test]
    fn the_run_clocks_and_size_texts_read_correctly() {
        assert_eq!(remaining_seconds(0.0, 0, 10), None);
        assert_eq!(remaining_seconds(2.0, 0, 10), None);
        assert_eq!(remaining_seconds(2.0, 10, 10), None);
        assert_eq!(remaining_seconds(f32::NAN, 2, 10), None);
        assert_eq!(remaining_seconds(2.0, 2, 10), Some(8.0));
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(75.9), "1:16");
        assert_eq!(clock(-3.0), "0:00");
        assert_eq!(size_text(312 * 1024 * 1024), "312 MB");
        assert_eq!(size_text(2 * 1024 * 1024 * 1024), "2.0 GB");
        assert_eq!(size_text(500 * 1024), "500 kB");
    }

    #[test]
    fn stopping_a_run_keeps_the_takes_it_has() {
        let p = bass_project();
        let plan = Plan {
            low: 48,
            high: 51,
            step: 1,
            white_keys: false,
            velocities: vec![100],
            hold_secs: 0.12,
            release_secs: 0.05,
            ..Plan::default()
        };
        let dir = std::env::temp_dir().join(format!(
            "prowave-auto-sampler-partial-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut job = Job::new_named(&p, 0, &plan, 48_000, &dir, "Keep Me").unwrap();
        assert_eq!(job.total(), 4);
        assert!(job.step(), "the first take is rendered, more remain");
        assert_eq!(job.done(), 1);
        job.stop_after_current();
        assert!(!job.step(), "the run stops when asked");
        assert_eq!(job.done(), 1);
        assert_eq!(job.captured_count(), 1);
        assert_eq!(job.total(), 4, "the plan asked for four takes");
        assert_eq!(
            job.looped() + job.one_shot(),
            job.captured_count(),
            "every kept zone is counted as looped or one-shot"
        );
        // What the result view will say about the stopped run.
        let built = Built {
            track: 0,
            name: job.name().to_string(),
            zones: job.captured_count(),
            planned: job.total(),
            looped: job.looped(),
            one_shot: job.one_shot(),
            bytes: job.bytes(),
            seconds: job.elapsed(),
            folder: job.folder().to_path_buf(),
        };
        let lines = result_lines(&built, true);
        assert_eq!(lines.kept.as_deref(), Some("Kept 1 of 4 samples"));
        assert!(
            lines.counts.starts_with("1 zones · ") && lines.counts.ends_with(" one-shot"),
            "the counts say what was kept: {}",
            lines.counts
        );
        let sfz = job.finish().unwrap();
        let instrument = prowave_sfz::load(&sfz).unwrap();
        assert_eq!(
            instrument.regions.len(),
            1,
            "the kept take is an instrument"
        );
        assert!(sfz.parent().is_some_and(|p| p.join("README.txt").is_file()));

        // And it is playable, not only written: its zone builds and sounds.
        let zones = crate::sampler_load::build_zones(&SamplerSource::Sfz(sfz.clone())).unwrap();
        assert_eq!(zones.len(), 1);
        assert!(!zones[0].sample.frames.is_empty());
        let mut sampler = prowave_engine::sampler::Sampler::new(
            zones,
            48_000.0,
            prowave_engine::sampler::defaults(),
        );
        sampler.note_on(48, 100);
        let mut peak = 0.0f32;
        for _ in 0..2_400 {
            let (l, r) = sampler.render();
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak > 1e-4, "the kept sample was silent (peak {peak})");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_result_view_says_exactly_what_was_kept() {
        // A complete run: the board's line, and why the dotted zones play one-shot.
        let full = Built {
            track: 0,
            name: "Juno Pad".to_string(),
            zones: 84,
            planned: 84,
            looped: 79,
            one_shot: 5,
            bytes: 312 * 1024 * 1024,
            seconds: 309.0,
            folder: PathBuf::new(),
        };
        let lines = result_lines(&full, false);
        assert_eq!(lines.title, "Juno Pad built");
        assert_eq!(lines.counts, "84 zones · 79 looped · 5 one-shot");
        assert_eq!(lines.size, "312 MB · 5:09");
        assert!(lines.kept.is_none(), "a complete run kept the plan");
        assert_eq!(
            lines.one_shot.as_deref(),
            Some("5 zones had no clean loop and play one-shot.")
        );

        // A stopped run: the counts are the kept ones and the kept-of-planned line says how
        // much of the plan they are.
        let partial = Built {
            track: 0,
            name: "Juno Pad".to_string(),
            zones: 47,
            planned: 84,
            looped: 41,
            one_shot: 6,
            bytes: 12 * 1024 * 1024,
            seconds: 31.0,
            folder: PathBuf::new(),
        };
        let lines = result_lines(&partial, true);
        assert_eq!(lines.title, "Juno Pad built · stopped early");
        assert_eq!(lines.counts, "47 zones · 41 looped · 6 one-shot");
        assert_eq!(lines.size, "12 MB · 0:31");
        assert_eq!(lines.kept.as_deref(), Some("Kept 47 of 84 samples"));
    }

    #[test]
    fn open_in_sampler_opens_the_editor_or_says_why_it_cannot() {
        // A multi-zone Sampler result: this build has no Sampler editor window, so the result
        // view selects the new track and says so rather than the click doing nothing.
        let mut p = bass_project();
        let mut win = Window::picture("result", 0);
        let mut quick = None;
        let mut view = None;
        open_built(&mut p, &mut win, &mut quick, &mut view);
        assert_eq!(p.selected_track, 0, "the built track is selected");
        assert!(quick.is_none());
        assert!(
            view.is_none(),
            "the demo picture's track is not a mapped instrument"
        );
        assert_eq!(
            win.status,
            "The Sampler zone editor is not in this build yet."
        );

        // A Quick Sampler instrument opens its own window.
        p.tracks[0].sampler = Some(SamplerUse::new(SamplerSource::Audio {
            path: PathBuf::from("/tmp/never-read-by-this-test.wav"),
            root: 60,
            looped: false,
        }));
        let mut win = Window::new(0);
        win.result = Some(Built {
            track: 0,
            name: "Quick".to_string(),
            zones: 1,
            planned: 1,
            looped: 0,
            one_shot: 1,
            bytes: 1024,
            seconds: 1.0,
            folder: PathBuf::new(),
        });
        open_built(&mut p, &mut win, &mut quick, &mut view);
        assert!(quick.is_some(), "a Quick Sampler opens its window");
        assert!(win.status.is_empty());

        // A built multi-zone Sampler instrument opens in the read-only zone viewer.
        let dir = std::env::temp_dir().join(format!(
            "prowave-auto-sampler-viewer-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sfz = dir.join("instrument.sfz");
        std::fs::write(
            &sfz,
            "<region> sample=a.wav lokey=60 hikey=60 pitch_keycenter=60\n",
        )
        .unwrap();
        p.tracks[0].sampler = Some(SamplerUse::new(SamplerSource::Sfz(sfz.clone())));
        let mut quick = None;
        let mut view = None;
        open_built(&mut p, &mut win, &mut quick, &mut view);
        assert!(view.is_some(), "a mapped Sampler opens the zone viewer");
        assert!(quick.is_none());
        assert!(
            win.status.is_empty(),
            "the viewer is the editor this build has"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The brief's acceptance test: a 3-note × 2-layer plan renders, maps and plays without
    /// silence.
    #[test]
    fn a_three_note_two_layer_plan_renders_maps_and_plays() {
        let p = bass_project();
        let plan = Plan {
            low: 48,
            high: 52,
            step: 2,
            white_keys: false,
            velocities: vec![40, 110],
            hold_secs: 0.15,
            release_secs: 0.05,
            ..Plan::default()
        };
        let dir =
            std::env::temp_dir().join(format!("prowave-auto-sampler-3x2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut job = Job::new(&p, 0, &plan, 48_000, &dir).unwrap();
        assert_eq!(job.total(), 6, "three notes × two layers");
        while job.step() {}
        assert!(job.error().is_none(), "{:?}", job.error());
        let sfz = job.finish().unwrap();
        let zones = crate::sampler_load::build_zones(&SamplerSource::Sfz(sfz.clone())).unwrap();
        assert_eq!(zones.len(), 6, "one zone per recorded note and layer");
        // Every key of the span maps to a zone whose root is one of the three recorded notes.
        for key in 48..=52u8 {
            assert!(
                zones.iter().any(|z| z.key_low <= key && key <= z.key_high),
                "key {key} has no zone"
            );
        }
        let mut sampler = prowave_engine::sampler::Sampler::new(
            zones,
            48_000.0,
            prowave_engine::sampler::defaults(),
        );
        for key in [48, 49, 50, 51, 52] {
            sampler.note_on(key, 100);
        }
        let mut peak = 0.0f32;
        for _ in 0..2_400 {
            let (l, r) = sampler.render();
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(
            peak > 1e-4,
            "the mapped instrument was silent (peak {peak})"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_plan_grid_lights_the_recording_and_the_captured_cells() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].name = "Juno Pad".to_string();
        let run = Window::picture("run", t);
        let roots: Vec<u8> = run.plan.key_ranges().into_iter().map(|r| r.0).collect();
        assert_eq!(roots.len(), 21, "C1 – C6 every 3 semitones");
        assert!(run.cell_captured(roots[0], 32), "an early cell is captured");
        assert!(run.cell_captured(roots[11], 127));
        assert!(!run.cell_captured(roots[12], 32), "the next cell is to do");
        assert_eq!(
            run.recording_cell(),
            Some((roots[12], 32)),
            "the grid lights the take being recorded"
        );
        assert!(
            run.spark(roots[0], 32).is_some(),
            "captured cells have a waveform"
        );
        assert!(run.spark(roots[12], 32).is_none());
        let done = Window::picture("result", t);
        assert!(
            done.cell_captured(roots[20], 127),
            "a finished run fills the grid"
        );
        let built = done.demo_built.as_ref().expect("the result view has data");
        assert_eq!(built.zones, 84);
        assert_eq!(built.planned, 84);
        assert_eq!(built.one_shot, 5);
        // The partial picture: 12 of the 21 notes kept, and the result says what was kept.
        let stopped = Window::picture("partial", t);
        assert!(stopped.partial);
        assert_eq!(stopped.demo_done, 12);
        let kept = stopped.demo_built.as_ref().expect("the partial result");
        assert_eq!((kept.zones, kept.planned), (48, 84));
        assert_eq!(kept.looped + kept.one_shot, kept.zones);
        let dotless: usize = roots
            .iter()
            .flat_map(|root| stopped.plan.velocities.iter().map(move |v| (*root, *v)))
            .filter(|&(root, vel)| stopped.cell_one_shot(root, vel))
            .count();
        assert_eq!(
            dotless, kept.one_shot,
            "the partial picture dots exactly its one-shot takes"
        );
        let dots: usize = roots
            .iter()
            .flat_map(|root| done.plan.velocities.iter().map(move |v| (*root, *v)))
            .filter(|&(root, vel)| done.cell_one_shot(root, vel))
            .count();
        assert_eq!(dots, 5, "five one-shot takes are marked with a dot");
    }

    #[test]
    fn the_auto_sampler_window_draws_and_changes_nothing_by_looking() {
        let mut p = bass_project();
        let mut state = Some(Window::picture("run", 0));
        let mut audition = Vec::new();
        let mut quick = None;
        let mut view = None;
        let mut h = crate::ui_test::Harness::new(1200.0, 900.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| {
                window(
                    ui.ctx(),
                    &mut p,
                    &mut state,
                    &mut audition,
                    &mut quick,
                    &mut view,
                    (0.0, 0.0),
                )
            });
        }
        assert!(state.is_some(), "the window stays open");
        assert!(audition.is_empty(), "nothing plays when no cell is hovered");
        assert_eq!(p.tracks.len(), 1, "looking does not add a track");
        assert!(state.as_ref().is_some_and(|w| w.result.is_none()));

        // The result view draws too, and its buttons are inert until clicked.
        let mut state = Some(Window::picture("result", 0));
        for _ in 0..3 {
            h.frame(vec![], |ui| {
                window(
                    ui.ctx(),
                    &mut p,
                    &mut state,
                    &mut audition,
                    &mut quick,
                    &mut view,
                    (0.0, 0.0),
                )
            });
        }
        assert!(state.is_some());
        assert_eq!(p.tracks.len(), 1);
    }

    #[test]
    fn the_run_column_shows_the_boards_fixture_and_the_live_in_meter() {
        // The layout picture's run column is the board's: 48 of 84 takes, "Stop and keep 47",
        // 2:58 elapsed / about 2:17 left, and the IN meter at -9.1 dB.
        let mut p = bass_project();
        let mut state = Some(Window::picture("run", 0));
        let mut audition = Vec::new();
        let mut quick = None;
        let mut view = None;
        let mut h = crate::ui_test::Harness::new(1200.0, 900.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| {
                window(
                    ui.ctx(),
                    &mut p,
                    &mut state,
                    &mut audition,
                    &mut quick,
                    &mut view,
                    (0.0, 0.0),
                )
            });
        }
        let view = state.as_ref().and_then(Window::run_view).expect("a run");
        assert_eq!((view.done, view.total, view.kept), (48, 84, 47));
        let hold: f32 = h
            .ctx
            .data(|d| d.get_temp(egui::Id::unique("auto_sampler_in_hold")))
            .expect("the IN meter's peak hold");
        assert!(
            (hold - -9.1).abs() < 0.05,
            "the IN meter holds the board's -9.1 dB, not {hold}"
        );

        // The meter's own ballistics: a -9.1 dB source, then silence; the hold falls at the
        // mixer's 12 dB/s, and the level read is the source track's own peak.
        assert!((crate::mixer::lin_to_db(0.35) - -9.12).abs() < 0.05);
        let mut h = crate::ui_test::Harness::new(400.0, 200.0);
        let id = egui::Id::unique("auto_sampler_in_hold");
        h.frame(vec![], |ui| {
            let painter = ui.painter().clone();
            let g = G {
                c: Pos2::ZERO,
                s: 1.0,
            };
            in_meter(ui, &painter, g, 0.0, 20.0, 240.0, -9.1, true);
        });
        let first: f32 = h.ctx.data(|d| d.get_temp(id)).unwrap();
        assert!((first - -9.1).abs() < 0.01, "the level drives the meter");
        let dt = 1.0 / 60.0;
        h.frame(vec![], |ui| {
            let painter = ui.painter().clone();
            let g = G {
                c: Pos2::ZERO,
                s: 1.0,
            };
            in_meter(ui, &painter, g, 0.0, 20.0, 240.0, -120.0, true);
        });
        let second: f32 = h.ctx.data(|d| d.get_temp(id)).unwrap();
        let fallen = first - second;
        assert!(
            (fallen - 12.0 * dt).abs() < 0.01,
            "the hold falls 12 dB/s, the mixer's ballistics: {fallen}"
        );
    }

    #[test]
    fn a_run_into_a_project_adds_a_sampler_track() {
        let mut p = bass_project();
        let plan = Plan {
            low: 60,
            high: 60,
            step: 1,
            white_keys: false,
            velocities: vec![100],
            hold_secs: 0.2,
            release_secs: 0.1,
            ..Plan::default()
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
