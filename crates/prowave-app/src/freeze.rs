// Nothing calls this yet outside its tests: the interface (the strip's frozen look, the
// plug-ins dimmed, the Freeze/Thaw command) is the next order, and this is the part it calls.
#![allow(dead_code)]

//! Freezing a track (Logic Pro: Track > Freeze).
//!
//! A heavy instrument costs as much to play as it costs to render, and Traven could not use
//! the ones he owns because of it. Freezing renders the track once — its instrument, and for
//! a full freeze its insert chain too — to an audio file, and while the track is frozen it
//! plays that file instead of running the chain. The fader, pan, sends and automation are still
//! the track's own: they come after the frozen file, exactly as they came after the instrument.
//!
//! The render uses the existing offline path (`auto_sampler::render_commands`): a fresh
//! [`EngineCore`] with no sound card, the track's own notes, patch and instrument, and one
//! track playing into the master at unity. What it writes is the track's own signal, so a
//! frozen track sounds like the track did.
//!
//! Two modes:
//! - [`FreezeMode::SourceOnly`] renders the instrument alone. The insert chain keeps running.
//! - [`FreezeMode::Full`] renders the instrument and its inserts. No chain runs while frozen.
//!
//! The stale state ([`is_stale`]) is a fingerprint of everything the render was made from —
//! the regions, the instrument, the tempo, and for a full freeze the inserts. A track edited
//! after freezing (a note moved, an effect changed, the tempo changed) no longer matches, so it
//! plays its live chain again instead of playing wrong audio; the window says it is stale and
//! offers Freeze again.

use crate::model::{Freeze, FreezeMode, Project, Track, TrackKind};
use prowave_engine::{AudioFile, Command};
use std::path::PathBuf;

/// Seconds rendered after the last region: the instrument's release and the effects' tails.
/// A frozen track that faded out abruptly would click; this is the room the tails need.
const TAIL_SECONDS: f64 = 2.0;

/// The folder frozen renders are written to. Same rule as the Flex cache: the user's config
/// folder when it can be written, the temporary one otherwise.
fn freeze_dir() -> PathBuf {
    crate::flex_edit::app_cache_dir("freeze")
}

/// An FNV-1a hash being fed words and text (the same shape as `FlexEdit::fingerprint`).
struct Mix(u64);

impl Mix {
    fn new() -> Self {
        Mix(0xcbf2_9ce4_8422_2325)
    }
    fn word(&mut self, w: u64) {
        self.0 = (self.0 ^ w).wrapping_mul(0x0000_0100_0000_01b3);
    }
    fn text(&mut self, s: &str) {
        for b in s.as_bytes() {
            self.word(u64::from(*b));
        }
        self.word(0xff);
    }
}

/// The id a render of `track` `mode` gets: the fingerprint of everything in it. Used as the
/// file's name, so freezing the same track twice reuses the file.
pub fn fingerprint(p: &Project, index: usize, mode: FreezeMode) -> u64 {
    let Some(t) = p.tracks.get(index) else {
        return 0;
    };
    let mut m = Mix::new();
    // What the mode renders: the chain is only in a full freeze, so changing an effect never
    // makes a source-only freeze stale (its effects still run).
    m.text(mode.name());
    // The tempo: the notes' audio is rendered at it, and the file's length in beats comes from it.
    m.word(u64::from(p.tempo.to_bits()));
    m.word(u64::from(p.tempo_ramp));
    for point in &p.tempo_changes {
        m.word(point.beat.to_bits());
        m.word(u64::from(point.bpm.to_bits()));
        m.word(u64::from(point.ramp));
    }
    m.word(u64::from(p.sig.0));
    m.word(u64::from(p.sig.1));
    for sig in &p.sig_changes {
        m.word(u64::from(sig.bar));
        m.word(u64::from(sig.num));
        m.word(u64::from(sig.den));
    }
    // The channel format: a Mono strip folds the pair before the fader.
    m.word(
        t.channel_format()
            .map_or(0, |f| u64::from(f == prowave_engine::ChannelFormat::Mono)),
    );
    m.word(match t.kind {
        TrackKind::Instrument => 1,
        TrackKind::Drummer => 2,
        TrackKind::Audio => 3,
        _ => 0,
    });
    // The content: every region's place, its notes and its audio.
    for r in &t.regions {
        m.word(u64::from(r.start_bar.to_bits()));
        m.word(u64::from(r.len_bars.to_bits()));
        m.word(u64::from(r.params.mute));
        m.word(u64::from(
            r.params.quantize.map_or(f32::NAN.to_bits(), f32::to_bits),
        ));
        m.word(u64::from(r.params.transpose as u8));
        m.word(u64::from(r.params.velocity as u8));
        m.word(u64::from(r.params.gain_db.to_bits()));
        m.word(u64::from(r.params.fade_in.to_bits()));
        m.word(u64::from(r.params.fade_out.to_bits()));
        m.word(u64::from(r.params.reverse));
        m.word(u64::from(r.params.crossfade));
        for n in &r.notes {
            m.word(u64::from(n.start.to_bits()));
            m.word(u64::from(n.len.to_bits()));
            m.word(u64::from(n.pitch));
            m.word(u64::from(n.vel));
            m.word(u64::from(n.muted));
        }
        if let Some(a) = &r.audio {
            m.text(&a.file.path.to_string_lossy());
            m.word(a.file.frames);
            m.word(u64::from(a.file.sample_rate));
            m.word(a.file.channels as u64);
            m.word(a.start_frame);
            m.word(a.len_frames.unwrap_or(u64::MAX));
            m.word(a.content_offset);
        }
        if let Some(folder) = &r.folder {
            for (k, take) in folder.takes.iter().enumerate() {
                m.word(k as u64);
                for n in &take.notes {
                    m.word(u64::from(n.start.to_bits()));
                    m.word(u64::from(n.len.to_bits()));
                    m.word(u64::from(n.pitch));
                    m.word(u64::from(n.vel));
                    m.word(u64::from(n.muted));
                }
            }
            for seg in &folder.comp {
                m.word(u64::from(seg.start.to_bits()));
                m.word(u64::from(seg.end.to_bits()));
                m.word(seg.take as u64);
            }
        }
        if let Some(g) = &r.generated {
            m.text(&format!("{g:?}"));
        }
    }
    // The instrument.
    m.text(t.instrument.unwrap_or(""));
    m.text(t.category.unwrap_or(""));
    m.word(u64::from(t.plugin_instrument.unwrap_or(0)));
    if t.plugin_instrument.is_some() {
        // A plug-in reloaded or replaced is another instrument.
        m.word(crate::hosted_plugins::revision());
    }
    if let Some(s) = &t.sampler {
        m.text(&format!("{:?}", s.source));
        for v in &s.params {
            m.word(u64::from(v.to_bits()));
        }
        m.word(format!("{:?}", s.quick).len() as u64);
        m.text(&format!("{:?}", s.quick));
    }
    if let Some(s) = &t.soundfont {
        m.text(&format!("{:?}", s));
    }
    if let Some(e) = &t.epiano {
        m.text(&format!("{:?}", e));
    }
    if let Some(d) = &t.drums {
        m.text(&format!("{:?}", d));
    }
    // The Library patch the track's synth plays (it comes from the track's settings).
    m.text(&format!("{:?}", crate::patches::synth_patch(t)));
    // A full freeze holds the effects; a source-only one leaves them running.
    if mode == FreezeMode::Full {
        for i in &t.inserts {
            m.text(&format!("{:?}", i.kind));
            m.word(u64::from(i.bypass));
            for v in &i.params {
                m.word(u64::from(v.to_bits()));
            }
            m.word(u64::from(i.hosted));
            if i.hosted != 0 {
                m.word(crate::hosted_plugins::revision());
            }
            if let Some(p) = i.plugin {
                m.text(&format!("{p:?}"));
            }
            if let Some(ir) = &i.ir_file {
                m.text(&format!("{ir:?}"));
            }
        }
    }
    m.0.max(1)
}

/// The render this track plays now, when it has one and it is not stale.
pub fn playing(p: &Project, index: usize) -> Option<&Freeze> {
    let t = p.tracks.get(index)?;
    t.freeze
        .as_ref()
        .filter(|f| fingerprint(p, index, f.mode) == f.fingerprint)
}

/// The render the track is playing and its mode, computed: `None` when it has no freeze or the
/// freeze is stale. This hashes the track, so callers that run every frame must cache it (the
/// engine sync keeps it with the song, which only changes when the project does).
pub fn playing_mode_id(p: &Project, index: usize) -> Option<(u64, FreezeMode)> {
    let t = p.tracks.get(index)?;
    let f = t.freeze.as_ref()?;
    (fingerprint(p, index, f.mode) == f.fingerprint).then_some((f.fingerprint, f.mode))
}

/// Whether the track's freeze no longer matches the track: it was edited, re-instrumented or
/// its effects changed since the render. A stale freeze must not play.
pub fn is_stale(p: &Project, index: usize) -> bool {
    p.tracks.get(index).is_some_and(|t| {
        t.freeze
            .as_ref()
            .is_some_and(|f| fingerprint(p, index, f.mode) != f.fingerprint)
    })
}

/// The inserts a strip runs while its track is frozen: none for a full freeze (they are in
/// the file), the track's own for a source-only one (only its instrument was rendered).
pub fn running_inserts(p: &Project, index: usize) -> &[crate::model::Insert] {
    let Some(t) = p.tracks.get(index) else {
        return &[];
    };
    match playing_mode_id(p, index) {
        Some((_, FreezeMode::Full)) => &[],
        _ => &t.inserts,
    }
}

/// Whether the engine should have an instrument player for the track right now: never while
/// it plays a frozen render (the instrument is in the file, and must not run twice).
pub fn runs_instrument(p: &Project, index: usize) -> bool {
    p.tracks.get(index).is_some() && playing_mode_id(p, index).is_none()
}

/// The beat span the track's audible content covers, if it has any.
fn content_span(p: &Project, t: &Track) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for r in t.regions.iter().filter(|r| !r.params.mute) {
        let start = p.region_start_beats(r);
        let end = p.region_end_beats(r);
        if start.is_finite() && end.is_finite() && end > start {
            lo = lo.min(start);
            hi = hi.max(end);
        }
    }
    (lo.is_finite() && hi > lo).then_some((lo, hi))
}

/// Whether the track can be frozen at all, and why not when it cannot.
fn freezable(p: &Project, index: usize) -> Result<&Track, String> {
    let t = p.tracks.get(index).ok_or("no such track")?;
    if !matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer) {
        return Err("only a software instrument track can be frozen".to_string());
    }
    if t.sampler.is_some() {
        return Err(
            "this track plays a Sampler (SFZ, EXS or an audio file), which the offline renderer \
             cannot make yet; the Sampler itself is not loaded from disk in the offline engine"
                .to_string(),
        );
    }
    if t.drums.is_some() {
        return Err(
            "this track plays a Drum Machine, whose samples the offline renderer cannot read yet"
                .to_string(),
        );
    }
    Ok(t)
}

/// Renders track `index` offline and writes the file; the freeze is not put on the track (see
/// [`freeze`]).
///
/// The render starts at the track's first content and runs to its last plus [`TAIL_SECONDS`].
/// For a full freeze the insert chain's own latency is cut from the front of the file, so what
/// plays back lines up with where the live track played; `latency_frames` records how much.
pub fn render(
    p: &Project,
    index: usize,
    mode: FreezeMode,
    sample_rate: u32,
) -> Result<Freeze, String> {
    let t = freezable(p, index)?;
    if !(8_000..=384_000).contains(&sample_rate) {
        return Err(format!("{sample_rate} Hz is not a usable sample rate"));
    }
    let (start_beat, end_beat) = content_span(p, t).ok_or("this track has nothing to freeze")?;
    let sr = sample_rate as f32;
    let id = fingerprint(p, index, mode);
    let path = freeze_dir().join(format!("{id:016x}.wav"));
    let map = p.tempo_map();
    let span_secs = (map.seconds_at(end_beat) - map.seconds_at(start_beat)).max(0.0);
    if span_secs <= 0.0 {
        return Err("this track has nothing to freeze".to_string());
    }

    // The notes this track plays, as the live sync would send them (groove, MIDI FX and all),
    // moved onto engine track 0 of a song that has nothing else in it.
    let engine_track = index as u16;
    let notes: Vec<prowave_engine::NoteEvent> = crate::engine_sync::song_notes(p)
        .into_iter()
        .filter(|n| n.track == engine_track)
        .map(|n| prowave_engine::NoteEvent { track: 0, ..n })
        .collect();
    let gains: Vec<prowave_engine::RegionGain> = crate::engine_sync::region_gains(p)
        .into_iter()
        .filter(|g| g.track == engine_track)
        .map(|g| prowave_engine::RegionGain { track: 0, ..g })
        .collect();
    let song = prowave_engine::Song::new(notes, vec![prowave_engine::TrackMix::default()])
        .with_region_gains(gains);

    // The instrument, as the live sync builds it (a private instance for a hosted plug-in).
    let patch = crate::patches::synth_patch(t);
    let mut commands = vec![
        Command::SetSong(Box::new(song)),
        Command::SetTempoMap(Box::new(p.tempo_map())),
        Command::SetTrackPatch { track: 0, patch },
    ];
    if let Some(plugin) = t.plugin_instrument {
        let player = crate::auto_sampler::hosted_player(plugin, sample_rate)?;
        commands.push(Command::SetTrackSoundFont {
            track: 0,
            player: Some(Box::new(player)),
        });
    } else if let Some(dials) = t.epiano.map(|e| prowave_engine::epiano::clamp(e.params)) {
        commands.push(Command::SetTrackSoundFont {
            track: 0,
            player: Some(Box::new(prowave_engine::SfPlayer::electric_piano(
                dials, sr,
            ))),
        });
    } else if let Some(sf) = t.soundfont.as_ref() {
        match crate::engine_sync::soundfont_player(sf, sr) {
            Ok(player) => commands.push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(player),
            }),
            Err(e) => return Err(format!("the SoundFont cannot be played: {e}")),
        }
    }
    // A full freeze holds the insert chain. The strip's own delay is cut from the front of the
    // file afterwards, so the render is aligned to the timeline and not one effect behind it.
    let mut latency = 0usize;
    if mode == FreezeMode::Full {
        latency = crate::engine_sync::latency_of_with(t, sr, prowave_engine::PLUGIN_BLOCK);
        commands.push(Command::SetInserts {
            track: 0,
            chain: crate::engine_sync::chain_of(&t.inserts, sr),
        });
    }
    // Unity fader and centre pan: the frozen file is the signal *before* them, so they keep
    // their meaning when it plays back. No sends and no bus: a return would be in the file.
    let format = t.channel_format().unwrap_or_default();
    commands.push(Command::SetTrackMix {
        track: 0,
        mix: prowave_engine::TrackMix::default(),
    });
    commands.push(Command::SetRoute {
        track: 0,
        route: prowave_engine::Route {
            format,
            ..prowave_engine::Route::default()
        }
        .sanitized(),
    });
    commands.push(Command::SetPdc {
        track: 0,
        pdc: Box::new(prowave_engine::Pdc::new(0, 0)),
    });
    // The engine's master fader starts at 0.8 (−1.94 dB) and the app always tells it the
    // project's level; an offline render that does not is 1.94 dB quiet, and the frozen file
    // would play quieter than the track did. The file is pre-master on purpose: the master
    // applies at playback.
    commands.push(Command::SetMasterGain { linear: 1.0 });
    commands.push(Command::SetPosition { beat: start_beat });
    commands.push(Command::Play);

    let secs = span_secs + TAIL_SECONDS;
    let mut frames = crate::auto_sampler::render_commands(commands, sample_rate, secs, || {})?;
    // Remove the chain's latency from the front: the file now starts where the track's content
    // does. (A source-only freeze has no chain in it, so nothing to remove.)
    let cut = (latency * 2).min(frames.len());
    if cut > 0 {
        frames.drain(..cut);
    }
    if frames.is_empty() {
        return Err("the render made no audio".to_string());
    }
    std::fs::create_dir_all(freeze_dir()).map_err(|e| e.to_string())?;
    prowave_engine::write_wav(&path, &frames, sample_rate).map_err(|e| e.to_string())?;
    let file = AudioFile::open(&path).map_err(|e| e.to_string())?;
    let played = file.duration_secs();
    let len_beats = (map.beat_at(map.seconds_at(start_beat) + played) - start_beat).max(0.0);
    Ok(Freeze {
        mode,
        file,
        fingerprint: id,
        start_beat,
        len_beats,
        latency_frames: latency as u64,
    })
}

/// Freezes track `index`: renders it and puts the result on the track.
pub fn freeze(
    p: &mut Project,
    index: usize,
    mode: FreezeMode,
    sample_rate: u32,
) -> Result<(), String> {
    let f = render(p, index, mode, sample_rate)?;
    let Some(t) = p.tracks.get_mut(index) else {
        return Err("no such track".to_string());
    };
    t.freeze = Some(f);
    p.song_rev += 1;
    Ok(())
}

/// Thaws track `index`: the track runs its instrument and effects again, exactly as it did
/// before it was frozen (its data never changed — only this `Freeze` is dropped).
pub fn thaw(p: &mut Project, index: usize) -> bool {
    let Some(t) = p.tracks.get_mut(index) else {
        return false;
    };
    let had = t.freeze.take().is_some();
    if had {
        p.song_rev += 1;
    }
    had
}

/// What the interface asks Freeze to do (the Track menu's entries and the strip's button).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreezeCmd {
    /// Freeze the track in `mode` (freezing a stale one again replaces its render).
    Freeze(FreezeMode),
    /// Thaw the track: its own instrument and effects play again.
    Thaw,
    /// The strip's own button: thaw when frozen, else freeze (full — the mode that makes a
    /// heavy instrument cheap, which is what the button is for).
    Toggle,
}

/// What the mixer and the inspector show for a track's freeze.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StripState {
    /// The track plays a frozen render now (not stale).
    pub frozen: bool,
    /// It has a freeze that no longer matches it: edited since. It plays its live chain, and
    /// the strip says why rather than looking frozen.
    pub stale: bool,
    pub mode: Option<FreezeMode>,
}

impl StripState {
    /// Whether the strip's plug-ins and instrument can be used. A frozen strip's cannot: its
    /// effects and instrument are in the file, and changing them would change nothing. A stale
    /// one can — it is playing its live chain.
    pub fn controls_live(self) -> bool {
        !self.frozen
    }

    /// The hover text: what the strip is, or why it cannot be touched.
    pub fn note(self) -> Option<&'static str> {
        if self.frozen {
            Some(match self.mode {
                Some(FreezeMode::SourceOnly) => {
                    "Frozen — Source Only (the instrument is rendered; the effects still run)"
                }
                _ => "Frozen — Full (the instrument and the effects are rendered; nothing on the strip runs)",
            })
        } else if self.stale {
            Some("Frozen, but the track changed since: it plays its own chain. Freeze it again to update")
        } else {
            None
        }
    }
}

/// The freeze state the interface draws for track `index`.
pub fn strip_state(p: &Project, index: usize) -> StripState {
    let Some(t) = p.tracks.get(index) else {
        return StripState::default();
    };
    let Some(f) = t.freeze.as_ref() else {
        return StripState::default();
    };
    let frozen = playing_mode_id(p, index).is_some();
    StripState {
        frozen,
        stale: !frozen,
        mode: Some(f.mode),
    }
}

/// Runs a freeze command for track `index` and returns the status line: what happened, or the
/// reason it could not. The strip shows it and nothing else changes.
pub fn run(p: &mut Project, index: usize, cmd: FreezeCmd, sample_rate: u32) -> String {
    let name = p
        .tracks
        .get(index)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| format!("track {}", index + 1));
    let mode = match cmd {
        FreezeCmd::Thaw => None,
        FreezeCmd::Toggle if playing_mode_id(p, index).is_some() => None,
        FreezeCmd::Toggle => Some(FreezeMode::Full),
        FreezeCmd::Freeze(mode) => Some(mode),
    };
    let Some(mode) = mode else {
        return if thaw(p, index) {
            format!("Thawed {name}")
        } else {
            format!("{name} is not frozen")
        };
    };
    match freeze(p, index, mode, sample_rate) {
        Ok(()) => format!("Froze {name} — {}", mode.label()),
        Err(e) => e,
    }
}

/// The tracks whose freeze no longer matches them: edited since it was rendered.
pub fn stale_tracks(p: &Project) -> Vec<usize> {
    (0..p.tracks.len()).filter(|i| is_stale(p, *i)).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::model::{Insert, Note, Region, RegionParams};
    use prowave_engine::{EngineCore, FxKind, Garbage, Shared};

    const SR: u32 = 48_000;

    /// A project with one software instrument track playing one note at `start` beats into a
    /// four-bar region starting at bar 1 (so a note at 4 is at 2 s at 120 BPM). The pitch is
    /// each test's own: two tracks with the same content share a render (same fingerprint),
    /// and these tests run in parallel.
    fn project_with_a_note(start: f32, pitch: u8) -> (Project, usize) {
        let mut p = Project::empty();
        p.tempo = 120.0;
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].regions.push(Region {
            name: "r".into(),
            start_bar: 1.0,
            len_bars: 4.0,
            notes: vec![Note {
                start,
                len: 1.0,
                pitch,
                vel: 100,
                muted: false,
            }],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
        });
        (p, t)
    }

    /// A fresh engine with no sound card, and the queue to it: the same loop the offline
    /// renderer runs. Returns the core, the command queue and the state reader.
    struct Offline {
        core: EngineCore,
        tx: rtrb::Producer<prowave_engine::Command>,
        trash: rtrb::Consumer<Garbage>,
        state: prowave_engine::StateReader,
    }

    fn offline() -> Offline {
        let (tx, rx) = rtrb::RingBuffer::<prowave_engine::Command>::new(1024);
        let (trash_tx, trash) = rtrb::RingBuffer::<Garbage>::new(1024);
        let mut core = EngineCore::new(SR, rx, trash_tx, std::sync::Arc::new(Shared::new()));
        let state = core.take_state_reader().expect("state reader");
        Offline {
            core,
            tx,
            trash,
            state,
        }
    }

    impl Offline {
        fn send(&mut self, c: prowave_engine::Command) {
            assert!(self.tx.push(c).is_ok(), "the queue is full");
        }
        fn run(&mut self, frames: usize) {
            let mut out = vec![0.0f32; frames * 2];
            self.core.process(&mut out);
            while self.trash.pop().is_ok() {}
        }
    }

    #[test]
    fn a_frozen_tracks_chain_is_not_instantiated() {
        let (mut p, t) = project_with_a_note(0.0, 60);
        p.tracks[t].inserts = vec![
            Insert::new(FxKind::Compressor),
            Insert::new(FxKind::Limiter),
        ];
        // The engine builds the live strip: two effects and an instrument player.
        let mut e = offline();
        let chain = crate::engine_sync::chain_of(&p.tracks[t].inserts, SR as f32);
        e.send(prowave_engine::Command::SetInserts {
            track: t as u16,
            chain,
        });
        e.send(prowave_engine::Command::SetTrackSoundFont {
            track: t as u16,
            player: Some(Box::new(prowave_engine::SfPlayer::electric_piano(
                [0.0; prowave_engine::epiano::PARAMS],
                SR as f32,
            ))),
        });
        e.run(512);
        assert_eq!(e.core.strip_fx_len(t), 2, "the live strip's chain");
        assert!(
            e.core.strip_has_player(t),
            "the live strip's instrument player"
        );

        // Freeze it (full) and give the engine what the sync's decision says the strip runs.
        freeze(&mut p, t, FreezeMode::Full, SR).unwrap();
        let want = running_inserts(&p, t);
        assert!(want.is_empty(), "a full freeze runs no effects");
        e.send(prowave_engine::Command::SetInserts {
            track: t as u16,
            chain: crate::engine_sync::chain_of(want, SR as f32),
        });
        e.send(prowave_engine::Command::SetTrackSoundFont {
            track: t as u16,
            player: None,
        });
        e.run(512);
        // Not a flag: the engine's own view of the strip.
        assert_eq!(e.core.strip_fx_len(t), 0, "no chain was built");
        assert!(!e.core.strip_has_player(t), "no instrument player");
        assert!(!runs_instrument(&p, t), "the engine is told to run none");

        // A source-only freeze renders only the instrument: the effects keep running.
        let mut q = p.clone();
        crate::freeze::thaw(&mut q, t);
        freeze(&mut q, t, FreezeMode::SourceOnly, SR).unwrap();
        assert_eq!(running_inserts(&q, t).len(), 2, "its own effects still run");
        assert!(!runs_instrument(&q, t), "its instrument is in the file");
    }

    /// The first sample of a file that is above −60 dBFS, in seconds.
    fn first_sound(file: &AudioFile) -> Option<f64> {
        let stereo = file.read_stereo().ok()?;
        let sr = f64::from(file.sample_rate);
        stereo
            .chunks(2)
            .position(|c| c[0].abs() > 1e-3)
            .map(|i| i as f64 / sr)
    }

    fn peak(file: &AudioFile) -> f32 {
        file.read_stereo()
            .map(|s| s.iter().fold(0.0f32, |a, b| a.max(b.abs())))
            .unwrap_or(0.0)
    }

    #[test]
    fn the_render_lines_up_with_the_timeline_and_carries_its_latency_out() {
        let (mut p, t) = project_with_a_note(4.0, 62);
        // A limiter looks ahead: without the trim the render would sit one chain late.
        p.tracks[t].inserts = vec![Insert::new(FxKind::Limiter)];
        let f = render(&p, t, FreezeMode::Full, SR).unwrap();
        assert!(
            f.latency_frames > 0,
            "the limiter's look-ahead was measured"
        );
        assert_eq!(f.start_beat, 0.0, "the region starts at bar 1");
        let onset = first_sound(&f.file).expect("the note sounds");
        // The note is at beat 4 = 2.0 s at 120 BPM.
        assert!(
            (onset - 2.0).abs() < 0.01,
            "the render starts the note at {onset:.4} s, not 2.0 s"
        );
    }

    #[test]
    fn the_render_is_at_the_level_the_live_track_plays_at() {
        let (p, t) = project_with_a_note(0.0, 64);
        // The live track, through the engine, at the strip's own fader (unity here).
        let mut e = offline();
        e.send(prowave_engine::Command::SetSong(Box::new(
            prowave_engine::Song::new(
                crate::engine_sync::song_notes(&p),
                crate::engine_sync::track_mixes(&p),
            ),
        )));
        e.send(prowave_engine::Command::SetTempoMap(Box::new(
            p.tempo_map(),
        )));
        e.send(prowave_engine::Command::SetTrackPatch {
            track: t as u16,
            patch: crate::patches::synth_patch(&p.tracks[t]),
        });
        e.send(prowave_engine::Command::SetPosition { beat: 0.0 });
        e.send(prowave_engine::Command::Play);
        // The meter falls back between blocks, so read it every block and keep the highest.
        let mut live = 0.0f32;
        for _ in 0..128 {
            e.run(256);
            let peaks = e.state.read().track_peaks(t);
            live = live.max(peaks.0).max(peaks.1);
        }

        let f = render(&p, t, FreezeMode::SourceOnly, SR).unwrap();
        let made = peak(&f.file);
        let db = |x: f32| 20.0 * (x.max(1e-9)).log10();
        assert!(live > 0.0 && made > 0.0, "both played: {live} {made}");
        assert!(
            (db(live) - db(made)).abs() < 0.5,
            "the render is {:.2} dB, the live track {:.2} dB",
            db(made),
            db(live)
        );
    }

    #[test]
    fn saving_and_reopening_keeps_the_freeze_and_does_not_render_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, t) = project_with_a_note(0.0, 65);
        freeze(&mut p, t, FreezeMode::Full, SR).unwrap();
        let fp = p.tracks[t].freeze.as_ref().unwrap().fingerprint;
        let file = p.tracks[t].freeze.as_ref().unwrap().file.path.clone();
        let written = std::fs::metadata(&file).unwrap().modified().unwrap();
        let path = crate::project_io::save_project(&p, &dir.path().join("freeze.pwproj")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let (q, _warnings) = crate::project_io::open_project(&path, &egui::Context::default())
            .expect("the project opens");
        let kept = q.tracks[t].freeze.as_ref().expect("the freeze came back");
        assert_eq!(kept.fingerprint, fp);
        assert_eq!(kept.mode, FreezeMode::Full);
        assert_eq!(kept.file.path, file);
        assert!(!is_stale(&q, t), "it matches the track it was made from");
        assert_eq!(
            std::fs::metadata(&file).unwrap().modified().unwrap(),
            written,
            "reopening must not render it again"
        );
    }

    #[test]
    fn a_track_edited_after_freezing_is_stale_rather_than_playing_wrong_audio() {
        let (mut p, t) = project_with_a_note(0.0, 67);
        freeze(&mut p, t, FreezeMode::Full, SR).unwrap();
        assert!(!is_stale(&p, t));
        assert!(playing_mode_id(&p, t).is_some());
        // A note added after the render: the file no longer says what the track says.
        p.tracks[t].regions[0].notes.push(Note {
            start: 2.0,
            len: 0.5,
            pitch: 64,
            vel: 90,
            muted: false,
        });
        assert!(is_stale(&p, t), "it reports itself stale");
        assert!(
            playing_mode_id(&p, t).is_none(),
            "and it does not play the file"
        );
        // The live chain is what plays instead.
        assert!(runs_instrument(&p, t));
        // An effect changed after a full freeze is stale too; after a source-only one it is not
        // (the effects still run then).
        let (mut q, u) = project_with_a_note(0.0, 68);
        freeze(&mut q, u, FreezeMode::SourceOnly, SR).unwrap();
        q.tracks[u].inserts = vec![Insert::new(FxKind::Chorus)];
        assert!(
            !is_stale(&q, u),
            "a source-only freeze leaves the effects live"
        );
        freeze(&mut q, u, FreezeMode::Full, SR).unwrap();
        q.tracks[u].inserts[0].bypass = true;
        assert!(is_stale(&q, u), "a full freeze holds the effects");
    }

    #[test]
    fn thaw_restores_the_chain_and_the_track_renders_exactly_as_before() {
        let (mut p, t) = project_with_a_note(0.0, 69);
        p.tracks[t].inserts = vec![Insert::new(FxKind::Chorus)];
        // The track as it sounds before any freezing.
        let before = render(&p, t, FreezeMode::Full, SR).unwrap();
        let before_audio = before.file.read_stereo().unwrap();
        let before_fp = before.fingerprint;
        // Freeze, then thaw.
        freeze(&mut p, t, FreezeMode::Full, SR).unwrap();
        assert!(thaw(&mut p, t), "it was frozen");
        assert!(p.tracks[t].freeze.is_none());
        assert_eq!(running_inserts(&p, t).len(), 1, "the chain is back");
        assert!(runs_instrument(&p, t), "the instrument runs again");
        // The null test: the track renders exactly what it rendered before.
        let after = render(&p, t, FreezeMode::Full, SR).unwrap();
        assert_eq!(after.fingerprint, before_fp, "same track, same render");
        let after_audio = after.file.read_stereo().unwrap();
        assert_eq!(after_audio.len(), before_audio.len());
        assert_eq!(after_audio, before_audio, "thaw is exact");
    }

    #[test]
    fn what_cannot_be_rendered_says_so_and_freezes_nothing() {
        let (mut p, t) = project_with_a_note(0.0, 71);
        // A Sampler is loaded from disk by a background job the offline path does not run.
        p.tracks[t].sampler = Some(crate::model::SamplerUse {
            source: crate::sampler_load::SamplerSource::Sfz(PathBuf::from("/nope.sfz")),
            params: [0.0; prowave_engine::sampler::PARAMS],
            quick: crate::model::QuickSampler::default(),
        });
        let e = freeze(&mut p, t, FreezeMode::Full, SR).unwrap_err();
        assert!(e.contains("Sampler"), "{e}");
        assert!(p.tracks[t].freeze.is_none(), "nothing was frozen");
        // An empty track has nothing to render.
        let (mut q, u) = project_with_a_note(0.0, 72);
        q.tracks[u].regions.clear();
        assert!(render(&q, u, FreezeMode::Full, SR).is_err());
    }
}

#[cfg(test)]
mod interface_tests {
    use super::*;
    use crate::model::{Note, Region, RegionParams, TrackKind};

    const SR: u32 = 48_000;

    /// One software instrument track with a note, at pitch `pitch` so parallel tests do not
    /// share a render.
    fn project(pitch: u8) -> (Project, usize) {
        let mut p = Project::empty();
        p.tempo = 120.0;
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].regions.push(Region {
            name: "r".into(),
            start_bar: 1.0,
            len_bars: 2.0,
            notes: vec![Note {
                start: 0.0,
                len: 1.0,
                pitch,
                vel: 100,
                muted: false,
            }],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
        });
        (p, t)
    }

    #[test]
    fn the_strip_button_freezes_and_thaws() {
        let (mut p, t) = project(60);
        assert_eq!(strip_state(&p, t), StripState::default(), "not frozen yet");
        // The button: freeze (full), which is the mode that answers a heavy instrument.
        let note = run(&mut p, t, FreezeCmd::Toggle, SR);
        assert!(note.starts_with("Froze"), "{note}");
        assert!(note.contains("Full"), "{note}");
        let state = strip_state(&p, t);
        assert!(state.frozen, "the strip reports itself frozen");
        assert!(!state.controls_live(), "its plug-ins are not live");
        assert_eq!(state.mode, Some(FreezeMode::Full));
        assert!(state.note().unwrap_or("").contains("Frozen"));
        // Pressed again: thaw.
        let note = run(&mut p, t, FreezeCmd::Toggle, SR);
        assert!(note.starts_with("Thawed"), "{note}");
        assert!(p.tracks[t].freeze.is_none());
        assert_eq!(strip_state(&p, t), StripState::default());
        assert!(strip_state(&p, t).controls_live());
    }

    #[test]
    fn the_menu_commands_freeze_both_modes_and_thaw() {
        let (mut p, t) = project(61);
        let note = run(&mut p, t, FreezeCmd::Freeze(FreezeMode::SourceOnly), SR);
        assert!(note.starts_with("Froze"), "{note}");
        assert!(note.contains("Source Only"), "{note}");
        let state = strip_state(&p, t);
        assert_eq!(state.mode, Some(FreezeMode::SourceOnly));
        run(&mut p, t, FreezeCmd::Thaw, SR);
        assert!(p.tracks[t].freeze.is_none());
        run(&mut p, t, FreezeCmd::Freeze(FreezeMode::Full), SR);
        assert_eq!(p.tracks[t].freeze.as_ref().unwrap().mode, FreezeMode::Full);
        // Thawing a track that is not frozen says so rather than pretending.
        run(&mut p, t, FreezeCmd::Thaw, SR);
        let again = run(&mut p, t, FreezeCmd::Thaw, SR);
        assert!(again.contains("not frozen"), "{again}");
    }

    #[test]
    fn a_track_edited_under_a_freeze_is_stale_and_never_plays_the_file() {
        let (mut p, t) = project(62);
        run(&mut p, t, FreezeCmd::Freeze(FreezeMode::Full), SR);
        p.tracks[t].regions[0].notes.push(Note {
            start: 1.0,
            len: 0.5,
            pitch: 64,
            vel: 90,
            muted: false,
        });
        let state = strip_state(&p, t);
        assert!(state.stale, "the strip says it is stale");
        assert!(!state.frozen);
        assert!(
            state.note().unwrap_or("").contains("changed"),
            "and says why: {:?}",
            state.note()
        );
        assert!(state.controls_live(), "it plays its live chain again");
        assert!(
            playing_mode_id(&p, t).is_none(),
            "the rendered file is not played"
        );
        // Freezing again is the way out: a fresh render, and the strip is frozen again.
        let note = run(&mut p, t, FreezeCmd::Freeze(FreezeMode::Full), SR);
        assert!(note.starts_with("Froze"), "{note}");
        assert!(strip_state(&p, t).frozen);
        assert!(!strip_state(&p, t).stale);
    }

    #[test]
    fn what_cannot_be_frozen_says_why_on_the_strip() {
        // An audio track: its sound is the recording, not an instrument to render.
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Audio);
        let note = run(&mut p, t, FreezeCmd::Freeze(FreezeMode::Full), SR);
        assert!(note.contains("software instrument"), "{note}");
        assert!(p.tracks[t].freeze.is_none());
        // A Sampler: the offline renderer cannot make it, and the reason names it.
        let (mut q, u) = project(63);
        q.tracks[u].sampler = Some(crate::model::SamplerUse {
            source: crate::sampler_load::SamplerSource::Sfz("/nope.sfz".into()),
            params: [0.0; prowave_engine::sampler::PARAMS],
            quick: crate::model::QuickSampler::default(),
        });
        let note = run(&mut q, u, FreezeCmd::Freeze(FreezeMode::Full), SR);
        assert!(note.contains("Sampler"), "{note}");
        assert!(q.tracks[u].freeze.is_none(), "nothing frozen");
    }
}
