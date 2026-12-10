//! Bridges the UI project model to `prowave-engine` using only `Command`s (never direct mutation).
use crate::drum_kit::DrumsUse;
use crate::model::TrackKind;
use crate::model::{
    Insert, Project, Region, SamplerUse, SoundFontUse, TempoPoint, Track, MAX_REGION_GAIN,
    MIN_REGION_GAIN,
};
use crate::patches::synth_patch;
use prowave_engine::{
    AutoLane, AutoTarget, Chain, Command, ControlEvent, Engine, Fx, InputSource, MonitorTrack,
    NoteEvent, Pdc, Route, SendSpec, SfPlayer, Song, SynthPatch, TrackMix, LIVE_TRACK_WORDS,
    MAX_MONITORS, MAX_TRACKS, PLUGIN_BLOCK,
};

/// The player for a track's SoundFont preset. The file's first preset plays if it has none
/// with the saved bank and program.
pub(crate) fn soundfont_player(
    sf: &SoundFontUse,
    sample_rate: f32,
) -> Result<Box<SfPlayer>, String> {
    let bank = crate::soundfonts::load(&sf.path)?;
    let preset = bank
        .presets()
        .iter()
        .find(|p| p.bank == sf.bank && p.program == sf.program)
        .or(bank.presets().first())
        .cloned()
        .ok_or_else(|| format!("{}: the SoundFont has no presets", sf.path))?;
    SfPlayer::new(&bank, &preset, sample_rate).map(Box::new)
}

#[derive(Clone, Copy, PartialEq)]
struct Mix {
    gain_db: f32,
    mute: bool,
    solo: bool,
    pan: f32,
}

/// Mirrors what the engine has accepted. Each field changes only when `Engine::send`
/// returns `true`, so a command rejected because the queue was full is retried on the next
/// `sync`. `None` means nothing has been accepted yet.
pub struct EngineSync {
    pub engine: Engine,
    playing: bool,
    /// The tracks that hear their input, as last sent.
    monitors: Vec<MonitorTrack>,
    /// Tempo, tempo changes and signature last sent.
    tempo: Option<TempoKey>,
    metronome: bool,
    /// The click level in dB and accent, and the reference pitch, as last sent.
    click: Option<(f32, bool)>,
    tuning: Option<f32>,
    cycle: (bool, f64, f64),
    master: Option<f32>,
    /// The Stereo Out's Mono / Stereo format last sent (Q28).
    master_format: Option<prowave_engine::ChannelFormat>,
    position: Option<f64>,
    mixes: Vec<Mix>,
    /// Last synth patch sent for each track (re-sent whenever the Library changes it).
    patches: Vec<SynthPatch>,
    /// The SoundFont each track was last given (`None`: its synth patch), by track.
    soundfonts: Vec<Option<SoundFontUse>>,
    /// The Drum Machine each track was last given, by track (`None`: none).
    drum_kits: Vec<Option<DrumsUse>>,
    /// Drum machines being built off the UI thread, by track.
    drum_jobs: std::collections::HashMap<usize, DrumJob>,
    /// The Sampler each track was last given, by track (`None`: none).
    samplers: Vec<Option<SamplerUse>>,
    /// The channel format a just-loaded Sampler's samples gave, waiting to be applied to the
    /// track (`sync` writes it, where the project is available).
    sampler_formats: Vec<Option<prowave_engine::ChannelFormat>>,
    /// Samplers being loaded off the UI thread, by track.
    sampler_jobs: std::collections::HashMap<usize, SamplerJob>,
    /// The Electric Piano dials each track was last given (`None`: no Electric Piano), by track.
    pianos: Vec<Option<[f32; prowave_engine::epiano::PARAMS]>>,
    /// Our DAW: the instrument plug-in each track was last given (rack number), and the rack's
    /// revision then (a plug-in found again or restarted after a crash is given again).
    plugin_instruments: Vec<Option<(u32, u64)>>,
    /// Which tracks the engine was told are external, by track.
    externals: Vec<bool>,
    /// How many strips the engine has been told about. A track that is deleted (or a project
    /// that is replaced) leaves its strip behind in the engine unless it is given up
    /// explicitly; this is the high-water mark, so the release knows which indices to clear.
    strips: usize,
    /// Which tracks' instruments were cleared because the track is frozen (so thawing sends
    /// the instrument again: the engine no longer has it).
    silenced: Vec<bool>,
    /// Which tracks' Instrument slot was last told is off (Q18), so the command goes once and
    /// the player is given up on the way in and sent again on the way out.
    instrument_off: Vec<bool>,
    /// The controller changes the engine has.
    controls: Vec<ControlEvent>,
    /// The MIDI/instrument region gain stages the engine has.
    region_gains: Vec<prowave_engine::RegionGain>,
    /// MIDI Time Code as the engine was last told: on, frame rate, project start in frames.
    mtc: Option<(bool, prowave_engine::SmpteRate, i64)>,
    song_rev: Option<u64>,
    /// For each track, the freeze it is playing now (its fingerprint and mode), or `None` when
    /// it runs its live instrument and effects. Kept with the song: a frozen track's render
    /// only changes when the project does (freezing, thawing, editing), and a stale one is not
    /// played at all.
    frozen: Vec<Option<(u64, crate::model::FreezeMode)>>,
    /// Audio layout of the song last sent with `SetSong`.
    layout: Option<AudioLayout>,
    /// The effects, routes and automation the engine has, by track.
    fx: Vec<Vec<Insert>>,
    /// The effects the engine has on the master bus.
    master_fx: Vec<Insert>,
    /// Space Designer responses being made off the UI thread, by track and slot.
    irs: std::collections::HashMap<(usize, usize), IrJob>,
    routes: Vec<Route>,
    /// The compensation delays the engine has, by track.
    pdc: Vec<(usize, usize)>,
    automation: Vec<AutoLane>,
    /// A command was rejected during the last `sync`.
    retry: bool,
    /// The plug-in revision the chains were last built for (see `plugins::revision`): when a
    /// missing plug-in is installed again, the strips that use hosted plug-ins are rebuilt.
    plugin_rev: u64,
    /// The tracks the engine was told are live (the ones the user is playing through), and the
    /// device callback size their hosted plug-ins run at. A live track's hosted plug-ins use
    /// the callback block; every other track keeps [`PLUGIN_BLOCK`].
    live: [u64; LIVE_TRACK_WORDS],
    live_block: usize,
    /// The track whose hosted-plug-in editor window is open (a live track). Kept here so the
    /// engine module needs no UI types; the app sets it before each sync.
    live_focus: Option<usize>,
    /// A bounce is running: no track is live, so the engine renders every hosted plug-in at
    /// [`PLUGIN_BLOCK`] and the file is exactly the one the old path wrote (the live buffer
    /// would move the mix by the block difference of the bounced track).
    live_suspended: bool,
}

/// The settings that change the impulse response of a Space Designer (not Predelay, Dry, Wet,
/// Input or Output EQ, which the audio thread applies as they move).
fn ir_key(insert: &Insert) -> Vec<u32> {
    let mut key: Vec<u32> = prowave_engine::IR_PARAMS
        .iter()
        .map(|&i| insert.params[i].to_bits())
        .collect();
    // A different impulse-response file is a different response.
    key.push(
        insert
            .ir_file
            .map_or(u32::MAX, crate::ir_files::IrFileId::number),
    );
    key
}

/// The key of the master bus in the Space Designer jobs (no track has this number).
const MASTER_KEY: usize = usize::MAX;

/// A Drum Machine being built on a background thread.
struct DrumJob {
    kit: DrumsUse,
    rx: Option<std::sync::mpsc::Receiver<prowave_engine::drum_machine::DrumMachine>>,
}

/// A Sampler being loaded on a background thread.
struct SamplerJob {
    source: crate::sampler_load::SamplerSource,
    /// The dials it was built with.
    params: [f32; prowave_engine::sampler::PARAMS],
    /// The Quick Sampler settings it was built with (single-file sources).
    quick: crate::model::QuickSampler,
    rx: Option<
        std::sync::mpsc::Receiver<(
            Result<prowave_engine::sampler::Sampler, String>,
            Vec<usize>,
        )>,
    >,
    ready: Option<prowave_engine::sampler::Sampler>,
    /// It could not be loaded: not tried again until the source changes.
    failed: bool,
}

/// A Space Designer response being made on a background thread. Settings that change while it
/// runs wait in `next`; only the newest is made after it, so dragging a control does not queue
/// up work.
struct IrJob {
    running: Option<std::sync::mpsc::Receiver<Box<prowave_engine::Convolver>>>,
    next: Option<(
        [f32; prowave_engine::MAX_FX_PARAMS],
        Option<crate::ir_files::IrFileId>,
    )>,
    /// A finished response the engine did not take yet.
    ready: Option<Box<prowave_engine::Convolver>>,
}

/// Play, or with Record and Count-in on, the bars of clicks set in Project Settings >
/// Recording first.
fn start_command(p: &Project) -> Command {
    if !(p.recording && p.count_in) {
        return Command::Play;
    }
    let bar = p.beats_to_bar(p.position_beats).floor().max(0.0) as u32;
    let (clicks, unit) = p.signature_of_bar(bar);
    Command::CountIn {
        clicks: clicks.saturating_mul(p.count_in_bars.clamp(1, 4)),
        beats_per_click: 4.0 / f64::from(unit.max(1)),
    }
}

/// The audio tracks whose I button is on.
fn monitors_of(p: &Project) -> Vec<MonitorTrack> {
    p.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            t.kind == TrackKind::Audio && t.monitor && t.input != InputSource::None
        })
        .take(MAX_MONITORS)
        .map(|(i, t)| {
            let (channel, stereo) = match t.input {
                InputSource::Mono(c) => (c, false),
                InputSource::Stereo(c) => (c, true),
                // Filtered out above; a strip with no input is never monitored.
                InputSource::None => (0, false),
            };
            MonitorTrack {
                track: i.min(usize::from(u16::MAX)) as u16,
                channel,
                stereo,
            }
        })
        .collect()
}

/// Where track `i`'s signal goes: its sends, and for an Aux strip the bus it listens to.
pub(crate) fn route_of(p: &Project, i: usize) -> Route {
    let Some(t) = p.tracks.get(i) else {
        return Route::default();
    };
    let mut route = Route {
        bus_in: p.aux_bus_of(i),
        output: t.output,
        format: t.channel_format().unwrap_or_default(),
        ..Route::default()
    };
    // An Aux strip does not send (a loop through the buses would never end).
    if t.kind != TrackKind::Aux {
        for (slot, s) in route.sends.iter_mut().zip(&t.sends) {
            if let Some(bus) = s.bus {
                *slot = SendSpec {
                    bus,
                    level: s.level,
                    pre: s.pre,
                };
            }
        }
    }
    route.sanitized()
}

/// What gives up a strip the project no longer has: its instrument player, its effects, its
/// route, its mix, its delay and its "external" flag. The player is the one that matters — a
/// SoundFont, Sampler or hosted instrument left on a strip the engine never hears about again
/// keeps its samples loaded and any note sounding, which is a sound the user cannot stop
/// because the track that owns it is gone.
pub(crate) fn release_commands(track: u16, sample_rate: f32) -> Vec<Command> {
    vec![
        Command::SetTrackSoundFont {
            track,
            player: None,
        },
        Command::SetInserts {
            track,
            chain: chain_of(&[], sample_rate),
        },
        Command::SetRoute {
            track,
            route: Route::default(),
        },
        Command::SetTrackMix {
            track,
            mix: TrackMix {
                mute: true,
                ..TrackMix::default()
            },
        },
        Command::SetPdc {
            track,
            pdc: Box::new(Pdc::default()),
        },
        Command::SetTrackExternal {
            track,
            external: false,
        },
    ]
}

/// The effects as a chain the audio thread can run (made here, off that thread).
pub(crate) fn chain_of(inserts: &[Insert], sample_rate: f32) -> Box<Chain> {
    Box::new(Chain::new(
        inserts
            .iter()
            .map(|i| {
                // Disabled (Q17): the slot keeps its place in the chain — so effect automation
                // lanes and the window's slot numbers do not move — but it is a pass-through
                // that holds nothing: a hosted plug-in is not asked for, so it is not loaded.
                if i.disabled {
                    return Fx::new(
                        prowave_engine::FxKind::Plugin,
                        [0.0; prowave_engine::MAX_FX_PARAMS],
                        true,
                        sample_rate,
                    );
                }
                if i.hosted != 0 {
                    crate::hosted_plugins::fx(i.hosted, i.bypass, sample_rate)
                } else {
                    let mut fx = Fx::new(i.kind, i.params, i.bypass, sample_rate);
                    // A LADSPA plug-in is started here, off the audio thread. One that cannot
                    // start leaves its slot passing the sound through (with the same delay).
                    if let Some(id) = i.plugin {
                        match crate::plugins::load_effect(id, sample_rate) {
                            Ok(plugin) => fx.set_plugin(plugin),
                            Err(e) => tracing::warn!("plug-in {}: {e}", crate::plugins::name(id)),
                        }
                    }
                    fx
                }
            })
            .collect(),
    ))
}

/// How much of a lane's value is the VCA's: only a fader lane adds the VCA's level.
fn lane_offset(p: &Project, i: usize, target: AutoTarget) -> f32 {
    match target {
        AutoTarget::Volume => p.vca_of(i).map_or(0.0, |v| v.volume_db),
        _ => 0.0,
    }
}

/// The lanes the engine should have for the project's automation.
fn automation_lanes(p: &Project) -> Vec<AutoLane> {
    let mut lanes = Vec::new();
    for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
        for (target, points) in t.auto.lanes() {
            if !points.is_empty() {
                lanes.push(
                    AutoLane {
                        track: i as u16,
                        target,
                        follow: t.auto.follows(target),
                        offset_db: lane_offset(p, i, target),
                        points: points.to_vec(),
                    }
                    .sanitized(),
                );
            }
        }
    }
    lanes
}

/// Whether `sent` is what [`automation_lanes`] would make, without making it (it runs every
/// frame, and a long recording has many points).
fn automation_unchanged(p: &Project, sent: &[AutoLane]) -> bool {
    let mut it = sent.iter();
    for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
        for (target, points) in t.auto.lanes() {
            if points.is_empty() {
                continue;
            }
            let Some(lane) = it.next() else {
                return false;
            };
            let (lo, hi) = crate::model::Automation::range(target);
            let (lo, hi) = match target {
                AutoTarget::Volume => (-96.0f32.max(lo), hi),
                _ => (lo, hi),
            };
            if lane.track as usize != i
                || lane.target != target
                || lane.follow != t.auto.follows(target)
                || lane.offset_db != lane_offset(p, i, target)
                || lane.points.len() != points.len().min(prowave_engine::MAX_AUTO_POINTS)
                || !lane.points.iter().zip(points).all(|(a, b)| {
                    a.beat == b.beat && a.value == b.value.clamp(lo, hi) && a.curve == b.curve
                })
            {
                return false;
            }
        }
    }
    it.next().is_none()
}

/// The delay every effect of the strip puts on the sound, in samples (background tracks: a
/// hosted plug-in is fed [`PLUGIN_BLOCK`]-frame blocks). Tests only: the sync path always
/// knows which tracks are live and calls [`latency_of_with`].
#[cfg(test)]
fn latency_of(t: &Track, sample_rate: f32) -> usize {
    latency_of_with(t, sample_rate, PLUGIN_BLOCK)
}

/// [`latency_of`] with the block a hosted plug-in of this strip is fed: the device callback
/// size on a live track, [`PLUGIN_BLOCK`] on a background one.
pub(crate) fn latency_of_with(t: &Track, sample_rate: f32, hosted_block: usize) -> usize {
    t.inserts
        .iter()
        .filter(|i| !i.bypass && !i.disabled)
        .map(|i| {
            if i.hosted != 0 {
                crate::hosted_plugins::latency_samples_with_block(i.hosted, hosted_block)
            } else {
                // The effect's own delay depends on its parameters (an oversampled drive
                // reports the latency of its half-band filters).
                i.kind.latency_samples_with(&i.params, sample_rate)
                    + i.plugin.map_or(0, crate::plugins::reported_latency)
            }
        })
        .sum()
}

/// Delay compensation for every track: (before the fader and sends, after them), in samples.
/// Strips whose effects look ahead delay the sound; the others wait for them so everything
/// stays in time. The signal sent to a bus is aligned too, and an Aux strip's own effects
/// are made up for after the fader.
#[cfg(test)]
fn pdc_plan(p: &Project, sample_rate: f32) -> Vec<(usize, usize)> {
    pdc_plan_with(p, sample_rate, &[0; LIVE_TRACK_WORDS], PLUGIN_BLOCK)
}

/// The live-track mask as engine words.
fn is_live(mask: &[u64; LIVE_TRACK_WORDS], track: usize) -> bool {
    track < MAX_TRACKS && mask[track / 64] & (1u64 << (track % 64)) != 0
}

/// Which tracks are live now: record-armed, input-monitored, selected, or with a hosted
/// plug-in editor window open. These run their hosted plug-ins at the device callback size;
/// `mask_of` is what the engine gets in [`Command::SetLiveTracks`].
fn live_mask_of(p: &Project, focus: Option<usize>) -> [u64; LIVE_TRACK_WORDS] {
    let mut mask = [0u64; LIVE_TRACK_WORDS];
    for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
        if t.rec || t.monitor || i == p.selected_track || focus == Some(i) {
            mask[i / 64] |= 1u64 << (i % 64);
        }
    }
    mask
}

/// [`pdc_plan`] with the live tracks known: a live strip's hosted plug-ins are one device
/// callback late, so the plan aligns the rest of the project to that shorter latency.
fn pdc_plan_with(
    p: &Project,
    sample_rate: f32,
    live: &[u64; LIVE_TRACK_WORDS],
    live_block: usize,
) -> Vec<(usize, usize)> {
    pdc_plan_frozen(p, sample_rate, live, live_block, &[])
}

/// [`pdc_plan_with`] with the frozen tracks known: a full freeze plays a file, so its effects
/// are not running and it looks ahead by nothing (the other strips must not wait for it). A
/// source-only freeze keeps its effects, so its delay is its own as before.
fn pdc_plan_frozen(
    p: &Project,
    sample_rate: f32,
    live: &[u64; LIVE_TRACK_WORDS],
    live_block: usize,
    frozen: &[Option<(u64, crate::model::FreezeMode)>],
) -> Vec<(usize, usize)> {
    let sounds = |t: &Track| !matches!(t.kind, TrackKind::Vca | TrackKind::Folder);
    let full = |i: usize| {
        frozen
            .get(i)
            .copied()
            .flatten()
            .is_some_and(|(_, mode)| mode == crate::model::FreezeMode::Full)
    };
    let lat: Vec<usize> = p
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if full(i) {
                return 0;
            }
            let block = if is_live(live, i) {
                live_block
            } else {
                PLUGIN_BLOCK
            };
            latency_of_with(t, sample_rate, block) + instrument_latency(t, is_live(live, i))
        })
        .collect();
    let (mut plain, mut aux) = (0, 0);
    for (i, _) in p.tracks.iter().enumerate().filter(|(_, t)| sounds(t)) {
        if p.aux_bus_of(i) > 0 {
            aux = aux.max(lat[i]);
        } else {
            plain = plain.max(lat[i]);
        }
    }
    p.tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if !sounds(t) {
                (0, 0)
            } else if p.aux_bus_of(i) > 0 {
                (0, aux - lat[i])
            } else {
                (plain - lat[i], aux)
            }
        })
        .collect()
}

/// The delay a track's instrument plug-in puts on its sound: one [`PLUGIN_BLOCK`] on the live
/// track (rendered in place), two elsewhere (rendered ahead on a helper; see the engine's
/// `anticipate`). The built-in instruments and an external one add nothing.
pub(crate) fn instrument_latency(t: &Track, live: bool) -> usize {
    if t.plugin_instrument.is_none() || t.instrument_off || t.kind == TrackKind::ExternalMidi {
        return 0;
    }
    if live {
        PLUGIN_BLOCK
    } else {
        2 * PLUGIN_BLOCK
    }
}

/// Engine track number for UI track `i`. Tracks past the engine's `MAX_TRACKS` have none:
/// they are left out of the song (silent) instead of being folded onto the last track.
fn track_index(i: usize) -> Option<u16> {
    (i < MAX_TRACKS).then_some(i as u16)
}

/// The mix the engine plays track `i` with: its fader and its VCA's, Mute and Solo from the
/// track or its VCA.
fn mix_of(p: &Project, i: usize) -> Mix {
    let (gain_db, mute, solo) = p.track_mix_of(i);
    Mix {
        gain_db,
        mute,
        solo,
        pan: p.tracks[i].pan,
    }
}

/// Every track's mix as an engine song carries it.
pub(crate) fn track_mixes(p: &Project) -> Vec<TrackMix> {
    mixes(p)
        .into_iter()
        .map(|m| TrackMix {
            gain_db: m.gain_db,
            mute: m.mute,
            solo: m.solo,
            pan: m.pan,
        })
        .collect()
}

fn mixes(p: &Project) -> Vec<Mix> {
    (0..p.tracks.len().min(MAX_TRACKS))
        .map(|i| mix_of(p, i))
        .collect()
}

/// Notes of one MIDI region as the engine should play them, with the Region Inspector
/// (quantize, transpose, velocity) and Track Inspector (transpose, velocity, key and velocity
/// limits) applied non-destructively, as Logic does on playback.
///
/// The region's gain is NOT here: it is a real gain stage on the track's output for the
/// region's span (see [`region_gains`]), so the velocities the instrument receives are the
/// ones written, and the level changes without re-voicing the notes. An External MIDI track is
/// the one exception: the sound is made outside the app, so there is no track output to gain
/// stage, and its region gain still scales the velocities sent to the external instrument.
pub(crate) fn region_notes(t: &Track, r: &Region, origin: f64, track: u16) -> Vec<NoteEvent> {
    let (rp, tp) = (r.params, t.params);
    let external_gain = t.kind == TrackKind::ExternalMidi;
    let gain = if external_gain && rp.gain_db.is_finite() {
        10f32.powf(rp.gain_db.clamp(MIN_REGION_GAIN, MAX_REGION_GAIN) / 20.0)
    } else {
        1.0
    };
    r.notes
        .iter()
        // A muted note stays in the region (the Mute tool marks it) but never sounds.
        .filter(|n| !n.muted)
        .filter_map(|n| {
            let start = match rp.quantize {
                Some(q) if q > 0.0 => (n.start / q).round() * q,
                _ => n.start,
            };
            let pitch = n.pitch as i32 + rp.transpose as i32 + tp.transpose as i32;
            let vel = (n.vel as i32 + rp.velocity as i32 + tp.velocity as i32).clamp(1, 127);
            let in_keys = (tp.key_limit.0 as i32..=tp.key_limit.1 as i32).contains(&pitch);
            let in_vels = (tp.vel_limit.0 as i32..=tp.vel_limit.1 as i32).contains(&vel);
            if !(in_keys && in_vels && (0..=127).contains(&pitch)) {
                return None;
            }
            let vel = (vel as f32 * gain).round();
            (vel >= 0.5).then_some(NoteEvent {
                start_beat: origin + start as f64,
                end_beat: origin + (start + n.len) as f64,
                pitch: pitch as u8,
                vel: vel.clamp(1.0, 127.0) as u8,
                track,
            })
        })
        .collect()
}

/// The MIDI/instrument region gain stages the engine applies, sorted by track and start and
/// not overlapping on a track: a region's gain multiplies its track's output for the region's
/// span (a real gain stage, see `prowave_engine::RegionGain`), so −6.02 dB halves the level and
/// the notes' velocities stay as written. Audio regions keep their gain in the clip edits, and
/// an External MIDI track has no track output to gain stage (its region gain scales the
/// velocities sent out instead; see [`region_notes`]). Regions with no gain, and muted ones,
/// are left out. Overlapping regions on one track multiply their gains.
pub(crate) fn region_gains(p: &Project) -> Vec<prowave_engine::RegionGain> {
    let mut out = Vec::new();
    for (ti, t) in p.tracks.iter().enumerate() {
        let Some(track) = track_index(ti) else {
            continue;
        };
        if !matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer) {
            continue;
        }
        if crate::freeze::playing_mode_id(p, ti).is_some() {
            continue; // the region's gain is part of the frozen render
        }
        let spans: Vec<prowave_engine::RegionGain> = t
            .regions
            .iter()
            .filter(|r| !r.params.mute && r.audio.is_none())
            .filter_map(|r| {
                let gain = region_gain_linear(r.params.gain_db);
                (gain != 1.0).then(|| prowave_engine::RegionGain {
                    track,
                    start_beat: p.region_start_beats(r),
                    end_beat: p.region_end_beats(r),
                    gain,
                })
            })
            .collect();
        if spans.is_empty() {
            continue;
        }
        // Overlaps multiply: split the span at every region edge and multiply the regions that
        // cover each piece, so the engine gets non-overlapping stretches per track.
        let mut edges: Vec<f64> = spans
            .iter()
            .flat_map(|g| [g.start_beat, g.end_beat])
            .collect();
        edges.sort_by(f64::total_cmp);
        edges.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        for w in edges.windows(2) {
            let (start, end) = (w[0], w[1]);
            let mut gain = 1.0f32;
            let mut covered = false;
            for g in &spans {
                if g.start_beat <= start && g.end_beat >= end {
                    gain *= g.gain;
                    covered = true;
                }
            }
            if covered && gain != 1.0 && end > start {
                out.push(prowave_engine::RegionGain {
                    track,
                    start_beat: start,
                    end_beat: end,
                    gain,
                });
            }
        }
    }
    out
}

/// The linear gain of a region gain in dB, clamped to the Region Inspector's range.
fn region_gain_linear(gain_db: f32) -> f32 {
    if gain_db.is_finite() {
        10f32.powf(gain_db.clamp(MIN_REGION_GAIN, MAX_REGION_GAIN) / 20.0)
    } else {
        1.0
    }
}

/// Every unmuted region on an engine track, with its engine track number and start beat
/// (quarter notes, as the engine counts them).
fn playing_regions(p: &Project) -> impl Iterator<Item = (u16, &Track, &Region, f64)> {
    p.tracks
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| Some((track_index(ti)?, t)))
        .flat_map(move |(track, t)| {
            t.regions
                .iter()
                .filter(|r| !r.params.mute)
                .map(move |r| (track, t, r, p.region_start_beats(r)))
        })
}

/// The controller changes external instruments get: those recorded in the regions of External
/// MIDI tracks (the sustain pedal among them), at their place on the timeline.
fn song_controls(p: &Project) -> Vec<ControlEvent> {
    p.tracks
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| Some((track_index(ti)?, t)))
        .filter(|(_, t)| t.kind == TrackKind::ExternalMidi)
        .flat_map(|(track, t)| {
            let mut out = Vec::new();
            let (mut from, mut to) = (f64::MAX, 0.0f64);
            for r in t.regions.iter().filter(|r| !r.params.mute) {
                let origin = p.region_start_beats(r);
                from = from.min(origin);
                to = to.max(p.region_end_beats(r));
                out.extend(r.controls.iter().map(|c| ControlEvent {
                    beat: origin + f64::from(c.start),
                    track,
                    number: c.num.min(127),
                    value: c.val.min(127),
                }));
            }
            // A Modulator on the track sends its controller along all the regions.
            out.extend(
                crate::midi_fx::controls(&t.midi_fx, from, to)
                    .into_iter()
                    .map(|m| ControlEvent {
                        beat: m.beat,
                        track,
                        number: m.number,
                        value: u16::from(m.value),
                    }),
            );
            out
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn song_notes_for_test(p: &Project) -> Vec<NoteEvent> {
    song_notes(p)
}

pub(crate) fn song_notes(p: &Project) -> Vec<NoteEvent> {
    // The Groove Track's timing, for the tracks that follow it.
    let groove = p
        .tracks
        .iter()
        .any(|t| t.params.follow_groove)
        .then(|| crate::groove::template(p))
        .flatten();
    p.tracks
        .iter()
        .enumerate()
        // A frozen track plays its rendered file (see `build_song`), not its notes.
        .filter(|(ti, _)| crate::freeze::playing_mode_id(p, *ti).is_none())
        .filter_map(|(ti, t)| Some((track_index(ti)?, t)))
        .flat_map(|(track, t)| {
            let mut notes: Vec<NoteEvent> = t
                .regions
                .iter()
                .filter(|r| !r.params.mute)
                .flat_map(|r| region_notes(t, r, p.region_start_beats(r), track))
                .collect();
            if let Some(g) = groove
                .as_ref()
                .filter(|_| t.params.follow_groove && !t.params.groove)
            {
                crate::groove::apply(&mut notes, g);
            }
            // The track's MIDI FX change what it plays.
            if t.midi_fx.iter().any(|s| s.on) {
                crate::midi_fx::apply(&t.midi_fx, notes)
            } else {
                notes
            }
        })
        .collect()
}

/// What the engine's streamed audio depends on: the track count and each playing audio
/// region's file, track and start. When an edit leaves it unchanged (MIDI edits, mixer
/// changes), only the notes are swapped and the audio streams keep running.
#[derive(PartialEq, Default, Debug)]
struct AudioLayout {
    tracks: usize,
    /// File, track, start, edits, and the part of the file played (start frame, length; a
    /// non-destructive start trim moves the start and shortens the length, and an end trim
    /// shortens the length: the region's end cuts its playback without changing the recording).
    clips: Vec<(std::path::PathBuf, u16, u64, String, u64, Option<u64>)>,
}

/// The edits of region `r` of track `t`: its own gain, fades and reverse, with the fades
/// lengthened where it crossfades with another region.
fn clip_edit(p: &Project, t: &Track, r: &Region) -> prowave_engine::ClipEdit {
    let ti = p.tracks.iter().position(|x| std::ptr::eq(x, t));
    let ri = t.regions.iter().position(|x| std::ptr::eq(x, r));
    match (ti, ri) {
        (Some(ti), Some(ri)) => p.clip_edit_of(ti, ri),
        _ => r.params.clip_edit(),
    }
}

/// The part of its file region `r` streams, with the region's length on the timeline applied:
/// trimming the end in hides the rest of the file *without changing the recording*, so the
/// stream must stop at the region's new end (and dragging the end back out plays the rest
/// again). A reversed region plays its part backwards, so it is the part's first frames that
/// a shortened end hides.
///
/// [`Region::audio_span`] alone cannot say this: it knows the part of the file the region
/// holds, not how far the region runs, so a stream built from it plays on after the region
/// ends — the "cut-out audio is still heard" bug.
pub(crate) fn audio_span_in(
    map: &prowave_engine::TempoMap,
    p: &Project,
    r: &Region,
) -> Option<prowave_engine::FileSpan> {
    let a = r.audio.as_ref()?;
    let mut span = r.audio_span()?;
    let start = p.region_start_beats(r);
    let end = p.region_end_beats(r);
    let secs = (map.seconds_at(end) - map.seconds_at(start)).max(0.0);
    let rate = f64::from(a.file.sample_rate.max(1));
    let region_frames = (secs * rate).round() as u64;
    let part_len = span.len.unwrap_or(a.file.frames.saturating_sub(span.start));
    let played = part_len.min(region_frames);
    if played == part_len {
        return Some(span);
    }
    // The region is shorter than its part (its end was trimmed in): stop the stream there.
    if r.params.reverse {
        // Reversed playback starts at the part's last frame and runs back to its first, so the
        // frames an end trim hides are the part's first ones.
        span.start = span.start.saturating_add(part_len - played);
    }
    span.len = (span.start != 0 || played != a.file.frames).then_some(played);
    Some(span)
}

fn audio_layout(p: &Project) -> AudioLayout {
    let map = p.tempo_map();
    AudioLayout {
        tracks: p.tracks.len(),
        clips: playing_regions(p)
            .filter_map(|(track, t, r, origin)| {
                let a = r.audio.as_ref()?;
                let span = audio_span_in(&map, p, r)?;
                // Gain, fades and reverse are set when a clip starts streaming.
                let edit = format!("{:?}", clip_edit(p, t, r));
                Some((
                    a.file.path.clone(),
                    track,
                    origin.to_bits(),
                    edit,
                    span.start,
                    span.len,
                ))
            })
            .collect(),
    }
}

fn build_song(engine: &Engine, p: &Project) -> Song {
    // Every track playing a frozen render: the file covers its content, from the first region
    // on, so the clip starts where the render started.
    let frozen: Vec<(u16, &crate::model::Freeze)> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(i, _)| *i < MAX_TRACKS)
        .filter_map(|(i, t)| {
            let f = t.freeze.as_ref()?;
            (crate::freeze::playing_mode_id(p, i).is_some()).then_some((i as u16, f))
        })
        .collect();
    // Every clip reads ahead as much as the whole song's prefetch memory allows.
    let streamed = playing_regions(p)
        .filter(|(_, _, r, _)| r.audio.is_some())
        .count()
        + frozen.len();
    let map = p.tempo_map();
    let mut clips: Vec<prowave_engine::AudioClip> = playing_regions(p)
        .filter_map(|(track, t, r, origin)| {
            let a = r.audio.as_ref()?;
            Some(engine.stream_span_in(
                &a.file,
                track,
                origin,
                clip_edit(p, t, r),
                streamed,
                audio_span_in(&map, p, r)?,
            ))
        })
        .collect();
    for (track, f) in &frozen {
        // The whole file, at the beat the render started at: no gain, fades or reverse (the
        // render already has them), and the track's fader, pan, sends and automation still
        // follow it in the strip.
        clips.push(engine.stream_span_in(
            &f.file,
            *track,
            f.start_beat,
            prowave_engine::ClipEdit::default(),
            streamed,
            prowave_engine::FileSpan {
                start: 0,
                len: None,
            },
        ));
    }
    let notes = song_notes(p);
    let tracks = track_mixes(p);
    Song::new(notes, tracks)
        .with_clips(clips)
        .with_region_gains(region_gains(p))
}

/// The project's MIDI as an engine song, without audio regions (which need a running
/// `Engine` to stream). Used by the offline benchmark.
pub fn offline_song(p: &Project) -> Song {
    Song::new(song_notes(p), track_mixes(p)).with_region_gains(region_gains(p))
}

/// The project's Tempo track and time signature as an engine tempo map.
fn tempo_map(p: &Project) -> Command {
    Command::SetTempoMap(Box::new(p.tempo_map()))
}

/// What the engine's tempo map depends on: the start tempo, the tempo changes, the first
/// signature and the signature changes.
type TempoKey = (f32, Vec<TempoPoint>, (u8, u8), Vec<crate::model::SigChange>);

fn tempo_key(p: &Project) -> TempoKey {
    (p.tempo, p.tempo_points(), p.sig, p.sig_changes.clone())
}

/// What Project Settings > Audio shows about the running output.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioInfo {
    /// The output device's name.
    pub device: String,
    pub sample_rate: u32,
    /// The callback size the stream gets, in frames: measured once the callbacks run, else the
    /// size that was asked for, else `None`.
    pub buffer_frames: Option<u32>,
    /// The output latency the device reports, in microseconds, once the engine knows it.
    pub output_latency_us: Option<u32>,
}

impl AudioInfo {
    /// The output latency in milliseconds: one buffer, plus the device's reported delay when
    /// it is known. `None` until the buffer size is known.
    pub fn latency_ms(&self) -> Option<f32> {
        let buffer = self.buffer_frames?;
        let buffer_ms = buffer as f32 * 1000.0 / self.sample_rate.max(1) as f32;
        let device_ms = self.output_latency_us.unwrap_or(0) as f32 / 1000.0;
        Some(buffer_ms + device_ms)
    }
}

impl EngineSync {
    /// The output the engine plays on: its device, sample rate and buffer size.
    pub fn audio_info(&mut self) -> AudioInfo {
        let (block, latency_us) = {
            let state = self.engine.state();
            (state.block_frames, state.output_latency_us)
        };
        AudioInfo {
            device: self.engine.device_name().to_string(),
            sample_rate: self.engine.sample_rate(),
            buffer_frames: (block > 0).then_some(block).or(self.engine.buffer_frames()),
            output_latency_us: (latency_us > 0).then_some(latency_us),
        }
    }

    pub fn new(engine: Engine, p: &Project) -> Self {
        let mut sync = Self {
            engine,
            playing: false,
            monitors: Vec::new(),
            tempo: None,
            metronome: false,
            click: None,
            tuning: None,
            cycle: (false, 0.0, 0.0),
            master: None,
            master_format: None,
            position: None,
            mixes: Vec::new(),
            patches: Vec::new(),
            soundfonts: Vec::new(),
            drum_kits: Vec::new(),
            drum_jobs: std::collections::HashMap::new(),
            samplers: Vec::new(),
            sampler_formats: Vec::new(),
            sampler_jobs: std::collections::HashMap::new(),
            pianos: Vec::new(),
            plugin_instruments: Vec::new(),
            externals: Vec::new(),
            strips: 0,
            silenced: Vec::new(),
            instrument_off: Vec::new(),
            controls: Vec::new(),
            region_gains: Vec::new(),
            mtc: None,
            song_rev: None,
            frozen: Vec::new(),
            layout: None,
            fx: Vec::new(),
            master_fx: Vec::new(),
            irs: std::collections::HashMap::new(),
            routes: Vec::new(),
            pdc: Vec::new(),
            automation: Vec::new(),
            retry: false,
            plugin_rev: crate::hosted_plugins::revision(),
            live: [0; LIVE_TRACK_WORDS],
            live_block: 0,
            live_focus: None,
            live_suspended: false,
        };
        sync.push(p);
        sync
    }

    /// The track whose hosted-plug-in editor window is open (a live track), set by the app
    /// before [`EngineSync::sync`]; `None` when no hosted editor is on screen.
    pub fn set_live_focus(&mut self, track: Option<usize>) {
        self.live_focus = track;
    }

    /// A bounce is running (or ended): while it runs no track is live, so the mix and the file
    /// are what the old path made regardless of which track is selected. Set by the app before
    /// [`EngineSync::sync`].
    pub fn set_live_suspended(&mut self, suspended: bool) {
        self.live_suspended = suspended;
    }

    /// Tells the engine which tracks are live when that set, or the device callback size its
    /// hosted plug-ins run at, changed. Nothing is sent when neither did (the common case).
    fn push_live_tracks(&mut self, p: &Project) {
        let mask = if self.live_suspended {
            [0u64; LIVE_TRACK_WORDS]
        } else {
            live_mask_of(p, self.live_focus)
        };
        let frames = self.engine.state().block_frames as usize;
        let block = if frames == 0 {
            128
        } else {
            frames.clamp(1, PLUGIN_BLOCK)
        };
        if mask == self.live && block == self.live_block {
            return;
        }
        if self.send(Command::SetLiveTracks { mask }) {
            self.live = mask;
            self.live_block = block;
        }
    }

    /// Call once per frame: push UI-side changes to the engine, then pull the playhead back.
    pub fn sync(&mut self, p: &mut Project) {
        self.push_live_tracks(p);
        let counted = !self.playing && p.playing && p.recording && p.count_in;
        let seek_done = self.push(p);
        // A Sampler that just loaded reported its samples' channel counts: the strip takes that
        // format unless the user saved one. The route follows on the next frame's comparison.
        for i in 0..self.sampler_formats.len() {
            if let Some(format) = self.sampler_formats[i].take() {
                if let Some(track) = p.tracks.get_mut(i) {
                    track.source_format = Some(format);
                }
            }
        }
        if counted && self.playing {
            p.counting_in = true;
        } else if p.counting_in && (!p.playing || self.engine.state().playing) {
            p.counting_in = false;
        }
        // Engine owns time while playing, unless a seek is still waiting to be accepted
        // (then the UI keeps the requested position and `push` retries it).
        if seek_done {
            if p.playing {
                p.position_beats = self.engine.state().position_beats;
            }
            self.position = Some(p.position_beats);
        }
    }

    /// Sends every change the engine has not accepted yet. Returns `false` while a playhead
    /// move is still pending.
    fn push(&mut self, p: &Project) -> bool {
        self.retry = false;
        // Tracks or regions changed. Re-streaming audio reopens every file and briefly drops
        // it out, so swap only the notes unless the audio layout itself changed.
        if self.song_rev != Some(p.song_rev) {
            self.frozen = (0..p.tracks.len())
                .map(|i| crate::freeze::playing_mode_id(p, i))
                .collect();
            let layout = audio_layout(p);
            let sent = if self.layout.as_ref() == Some(&layout) {
                self.send(Command::set_notes(song_notes(p)))
            } else {
                let song = build_song(&self.engine, p);
                let sent = self.send(Command::SetSong(Box::new(song)));
                if sent {
                    self.mixes = mixes(p);
                    self.layout = Some(layout);
                    // The new song has no controllers yet: they follow below.
                    self.controls.clear();
                }
                sent
            };
            if sent {
                self.song_rev = Some(p.song_rev);
            }
        }
        let controls = song_controls(p);
        if self.song_rev == Some(p.song_rev)
            && controls != self.controls
            && self.send(Command::set_controls(controls.clone()))
        {
            self.controls = controls;
        }
        // A MIDI/instrument region's gain is a stage on the track's output: sent whenever it
        // changes (the Smart Tool's gain band, the Inspector), with the notes untouched.
        let gains = region_gains(p);
        if gains != self.region_gains && self.send(Command::set_region_gains(gains.clone())) {
            self.region_gains = gains;
        }
        // The user moved the playhead (ruler drag, rewind buttons, menu).
        let seek_done = match self.position {
            Some(q) if (p.position_beats - q).abs() <= 1e-9 => true,
            _ => self.send(Command::SetPosition {
                beat: p.position_beats,
            }),
        };
        let monitors = monitors_of(p);
        if monitors != self.monitors {
            let mut tracks = [MonitorTrack::default(); MAX_MONITORS];
            tracks[..monitors.len()].copy_from_slice(&monitors);
            let count = monitors.len() as u8;
            if self.send(Command::SetMonitors { tracks, count }) {
                self.monitors = monitors;
            }
        }
        if p.playing != self.playing
            && self.send(if p.playing {
                start_command(p)
            } else {
                Command::Pause
            })
        {
            self.playing = p.playing;
        }
        let key = tempo_key(p);
        if self.tempo.as_ref() != Some(&key) && self.send(tempo_map(p)) {
            self.tempo = Some(key);
        }
        let mtc = (p.mtc_out.is_some(), p.smpte_rate, p.smpte_offset_frames());
        if self.mtc != Some(mtc)
            && self.send(Command::SetMtc {
                on: mtc.0,
                rate: mtc.1,
                offset_frames: mtc.2,
            })
        {
            self.mtc = Some(mtc);
        }
        if p.metronome != self.metronome && self.send(Command::SetMetronome { on: p.metronome }) {
            self.metronome = p.metronome;
        }
        let click = (p.click_volume_db, p.click_accent);
        if self.click != Some(click)
            && self.send(Command::SetClick {
                gain_db: click.0,
                accent: click.1,
            })
        {
            self.click = Some(click);
        }
        if self.tuning != Some(p.tuning_hz) && self.send(Command::SetTuning { a4_hz: p.tuning_hz })
        {
            self.tuning = Some(p.tuning_hz);
        }
        let cycle = (p.cycle, p.cycle_start, p.cycle_end);
        if cycle != self.cycle
            && self.send(Command::SetCycle {
                on: p.cycle,
                start_beat: p.cycle_start,
                end_beat: p.cycle_end,
            })
        {
            self.cycle = cycle;
        }
        if self.master != Some(p.master_vol)
            && self.send(Command::SetMasterGain {
                linear: p.master_vol,
            })
        {
            self.master = Some(p.master_vol);
        }
        // Q28: the Stereo Out's Mono / Stereo format; the engine folds the whole mix at the
        // output stage, at the next block boundary.
        let master_format = p.master_format();
        if self.master_format != Some(master_format)
            && self.send(Command::SetMasterFormat {
                format: master_format,
            })
        {
            self.master_format = Some(master_format);
        }
        // Library patches: send each track's synth patch whenever it changes. Stop at the
        // first rejection so `patches` stays indexed by track; the rest go next frame.
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let patch = synth_patch(t);
            if self.patches.get(i) == Some(&patch) {
                continue;
            }
            let track = i as u16;
            if !self.send(Command::SetTrackPatch { track, patch }) {
                break;
            }
            if i < self.patches.len() {
                self.patches[i] = patch;
            } else {
                self.patches.push(patch);
            }
        }
        // SoundFont instruments: a track's player is made again whenever its file or preset
        // changes. A file that cannot be played is logged and the track plays its synth patch.
        let sample_rate = self.engine.sample_rate() as f32;
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let external = t.kind == TrackKind::ExternalMidi;
            if self.plugin_instruments.len() <= i {
                self.plugin_instruments.resize(i + 1, None);
            }
            if self.silenced.len() <= i {
                self.silenced.resize(i + 1, false);
            }
            // A frozen track plays its rendered file: no instrument of its own runs. Its
            // player is given up once; the caches forget what the track plays, so thawing
            // sends that instrument again (the engine no longer has it).
            if self.frozen.get(i).copied().flatten().is_some() {
                if !self.silenced[i] {
                    if !self.send(Command::SetTrackSoundFont {
                        track: i as u16,
                        player: None,
                    }) {
                        break;
                    }
                    self.silenced[i] = true;
                    for slot in self.soundfonts.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    for slot in self.pianos.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    for slot in self.samplers.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    for slot in self.drum_kits.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    for slot in self.plugin_instruments.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    self.sampler_jobs.remove(&i);
                    self.drum_jobs.remove(&i);
                }
                continue;
            }
            self.silenced[i] = false;
            if self.instrument_off.len() <= i {
                self.instrument_off.resize(i + 1, false);
            }
            // Q18: the Instrument slot's power switch. Off, the engine plays none of the
            // track's notes, and the player is given up here — off the audio thread — so a
            // disabled instrument's memory goes back. On again, the caches below are empty,
            // so the instrument is built and sent afresh.
            if t.instrument_off {
                if !self.instrument_off[i] {
                    if !self.send(Command::SetTrackInstrument {
                        track: i as u16,
                        on: false,
                    }) {
                        break;
                    }
                    if !self.send(Command::SetTrackSoundFont {
                        track: i as u16,
                        player: None,
                    }) {
                        break;
                    }
                    self.instrument_off[i] = true;
                    for slot in self.soundfonts.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    for slot in self.pianos.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    for slot in self.samplers.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    for slot in self.drum_kits.get_mut(i).into_iter() {
                        *slot = None;
                    }
                    for slot in self.plugin_instruments.get_mut(i).into_iter() {
                        *slot = None;
                    }
                }
                continue;
            }
            if self.instrument_off[i] {
                if !self.send(Command::SetTrackInstrument {
                    track: i as u16,
                    on: true,
                }) {
                    break;
                }
                self.instrument_off[i] = false;
            }
            // Our DAW: an instrument plug-in wins over every built-in instrument. It is given
            // again when the rack changes (found again, restarted after a crash).
            if let Some(plugin) = t.plugin_instrument.filter(|_| !external) {
                let want = (plugin, crate::hosted_plugins::revision());
                if self.plugin_instruments[i] != Some(want) {
                    let player =
                        crate::hosted_plugins::instrument(plugin, sample_rate).map(Box::new);
                    if !self.send(Command::SetTrackSoundFont {
                        track: i as u16,
                        player,
                    }) {
                        break;
                    }
                    self.plugin_instruments[i] = Some(want);
                    // Whatever the track plays after the plug-in is sent again.
                    if let Some(slot) = self.soundfonts.get_mut(i) {
                        *slot = None;
                    }
                    if let Some(slot) = self.pianos.get_mut(i) {
                        *slot = None;
                    }
                    if let Some(slot) = self.samplers.get_mut(i) {
                        *slot = None;
                    }
                    if let Some(slot) = self.drum_kits.get_mut(i) {
                        *slot = None;
                    }
                }
                continue;
            }
            let plugin_was = self.plugin_instruments[i].take().is_some();
            // A Drum Machine wins over a Sampler, an Electric Piano and a SoundFont; its sample
            // pads are read in the background, and its pad settings move while it plays.
            if let Some(drums) = t.drums.as_ref().filter(|_| !external) {
                if !self.sync_drums(i, drums) {
                    break;
                }
                if let Some(slot) = self.pianos.get_mut(i) {
                    *slot = None;
                }
                continue;
            }
            // A Sampler wins over an Electric Piano and a SoundFont: it is loaded in the
            // background and handed over when ready; its dials move while it plays.
            if let Some(sampler) = t.sampler.as_ref().filter(|_| !external) {
                if !self.sync_sampler(i, sampler) {
                    break;
                }
                if let Some(slot) = self.pianos.get_mut(i) {
                    *slot = None;
                }
                continue;
            }
            // The Sampler was taken away: the engine still plays it, so what the track should
            // play now (a piano, a SoundFont, or its synth patch) is sent even if it did not
            // change.
            let drums_were = self
                .drum_kits
                .get_mut(i)
                .is_some_and(|d| d.take().is_some());
            self.drum_jobs.remove(&i);
            let force = self.samplers.get_mut(i).is_some_and(|s| s.take().is_some())
                || drums_were
                || plugin_was;
            self.sampler_jobs.remove(&i);
            let want = if external { None } else { t.soundfont.as_ref() };
            let want_piano = if external {
                None
            } else {
                t.epiano.map(|e| prowave_engine::epiano::clamp(e.params))
            };
            let sent_piano = self.pianos.get(i).copied().flatten();
            let same_sound = match self.soundfonts.get(i) {
                Some(sent) => sent.as_ref() == want,
                None => want.is_none(),
            } && sent_piano.is_some() == want_piano.is_some();
            if same_sound && !force {
                // Only the Electric Piano's dials moved: they change while the notes ring.
                if let (Some(dials), true) = (want_piano, sent_piano != want_piano) {
                    if !self.send(Command::SetPianoParams {
                        track: i as u16,
                        params: dials,
                    }) {
                        break;
                    }
                    self.pianos[i] = Some(dials);
                }
                continue;
            }
            // An Electric Piano wins over a SoundFont; a SoundFont that cannot be played is
            // logged and the track plays its synth patch.
            let player = if let Some(dials) = want_piano {
                Some(Box::new(SfPlayer::electric_piano(dials, sample_rate)))
            } else {
                match want {
                    Some(sf) => match soundfont_player(sf, sample_rate) {
                        Ok(player) => Some(player),
                        Err(e) => {
                            tracing::warn!("SoundFont of track {}: {e}", t.name);
                            None
                        }
                    },
                    None => None,
                }
            };
            if !self.send(Command::SetTrackSoundFont {
                track: i as u16,
                player,
            }) {
                break;
            }
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = want.cloned();
            if self.pianos.len() <= i {
                self.pianos.resize(i + 1, None);
            }
            self.pianos[i] = want_piano;
        }
        // External MIDI tracks: their notes go out as MIDI instead of sounding here.
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let external = t.kind == TrackKind::ExternalMidi;
            if self.externals.get(i).copied().unwrap_or(false) == external {
                continue;
            }
            if !self.send(Command::SetTrackExternal {
                track: i as u16,
                external,
            }) {
                break;
            }
            self.externals
                .resize(self.externals.len().max(i + 1), false);
            self.externals[i] = external;
        }
        self.sync_strips(p);
        // Mixer moves. Until a song is accepted, its `SetSong` carries the mix instead.
        if self.layout.is_some() {
            for i in 0..p.tracks.len().min(MAX_TRACKS) {
                let m = mix_of(p, i);
                if self.mixes.get(i) == Some(&m) {
                    continue;
                }
                let mix = TrackMix {
                    gain_db: m.gain_db,
                    mute: m.mute,
                    solo: m.solo,
                    pan: m.pan,
                };
                if !self.send(Command::SetTrackMix {
                    track: i as u16,
                    mix,
                }) {
                    break;
                }
                if let Some(slot) = self.mixes.get_mut(i) {
                    *slot = m;
                }
            }
        }
        seek_done
    }

    /// Pushes the effect settings the plug-in windows changed after this frame's [`Self::sync`]
    /// ran. The sync happens near the top of the frame, before the windows are drawn, so a knob
    /// move made in a window would otherwise reach the engine only on the next frame — two
    /// frames from the pointer to the sound, and on a loaded session that is the "the filter
    /// catches up slowly" a sweep sounds like. Cheap when nothing moved: every setting is
    /// compared with what the engine already has.
    pub fn sync_effects(&mut self, p: &Project) {
        self.sync_strips(p);
    }

    /// Effects, sends and automation. Each is sent only when it differs from what the engine
    /// has; a rejected command is tried again next frame.
    /// Gives up the strips the project no longer has.
    ///
    /// A track that is deleted — or every track, when the project is replaced — leaves its
    /// strip behind unless it is released: the engine would keep the track's instrument player
    /// (with its samples loaded and any note still sounding), its effects, its route and its
    /// delay, and never hear about that index again. That is a sound the user cannot stop,
    /// because the track that owns it is gone.
    ///
    /// Runs every frame; it does nothing (one comparison) unless the track count fell.
    fn release_gone_strips(&mut self, p: &Project) {
        let now = p.tracks.len().min(MAX_TRACKS);
        if now >= self.strips {
            self.strips = now;
            return;
        }
        let sr = self.engine.sample_rate() as f32;
        for i in (now..self.strips).rev() {
            for cmd in release_commands(i as u16, sr) {
                if !self.send(cmd) {
                    // The queue was full: the rest go next frame (the count stays high).
                    return;
                }
            }
            self.forget_strip(i);
        }
        self.strips = now;
    }

    /// Forgets what the engine had for strip `i`, so a track that appears at that index again
    /// is given everything fresh rather than nothing (the caches would say "already sent").
    fn forget_strip(&mut self, i: usize) {
        if i < self.fx.len() {
            self.fx[i] = Vec::new();
        }
        if i < self.routes.len() {
            self.routes[i] = Route::default();
        }
        if i < self.pdc.len() {
            self.pdc[i] = (0, 0);
        }
        if i < self.mixes.len() {
            self.mixes[i] = Mix {
                gain_db: 0.0,
                mute: false,
                solo: false,
                pan: 0.0,
            };
        }
        if i < self.patches.len() {
            self.patches[i] = SynthPatch::default();
        }
        if i < self.soundfonts.len() {
            self.soundfonts[i] = None;
        }
        if i < self.pianos.len() {
            self.pianos[i] = None;
        }
        if i < self.samplers.len() {
            self.samplers[i] = None;
        }
        if i < self.drum_kits.len() {
            self.drum_kits[i] = None;
        }
        if i < self.plugin_instruments.len() {
            self.plugin_instruments[i] = None;
        }
        if i < self.instrument_off.len() {
            self.instrument_off[i] = false;
        }
        if i < self.externals.len() {
            self.externals[i] = false;
        }
        self.irs.retain(|(t, _), _| *t != i);
        self.sampler_jobs.remove(&i);
        self.drum_jobs.remove(&i);
    }

    fn sync_strips(&mut self, p: &Project) {
        self.release_gone_strips(p);
        let sr = self.engine.sample_rate() as f32;
        let n = p.tracks.len().min(MAX_TRACKS).max(self.fx.len());
        self.fx.resize_with(n, Vec::new);
        self.routes.resize(n, Route::default());
        let revision = crate::hosted_plugins::revision();
        // A plug-in that was missing and is installed now is only in the engine once the chains
        // that use it are built again: those are rebuilt although their kinds did not change.
        let relinked = revision != self.plugin_rev;
        if !self.sync_master_fx(p, sr, relinked) {
            return;
        }
        for i in 0..n {
            let want: &[Insert] = if i < MAX_TRACKS {
                // While a track is frozen the strip runs what `freeze::running_inserts` says:
                // nothing for a full freeze (the chain is in the file), its own effects for a
                // source-only one.
                crate::freeze::running_inserts(p, i)
            } else {
                &[]
            };
            let rebuild = relinked && want.iter().any(|x| x.hosted != 0);
            let same_kinds = !rebuild
                && self.fx[i].len() == want.len()
                && self.fx[i].iter().zip(want).all(|(a, b)| {
                    a.kind == b.kind && a.plugin == b.plugin && a.hosted == b.hosted
                        && a.disabled == b.disabled
                });
            if !same_kinds {
                let chain = chain_of(want, sr);
                if !self.send(Command::SetInserts {
                    track: i as u16,
                    chain,
                }) {
                    return;
                }
                self.fx[i] = want.to_vec();
                self.irs.retain(|(t, _), _| *t != i);
                self.queue_file_irs(i, want);
            } else {
                for (slot, (have, w)) in self.fx[i].iter_mut().zip(want).enumerate() {
                    if have == w {
                        continue;
                    }
                    // The engine's slot is a pass-through while the insert is disabled (its
                    // settings are sent by the rebuild that enables it again); moving its
                    // parameters now would talk to the wrong effect.
                    if w.disabled {
                        *have = *w;
                        continue;
                    }
                    let cmd = Command::SetFx {
                        track: i as u16,
                        slot: slot as u8,
                        params: w.params,
                        bypass: w.bypass,
                    };
                    if !self.engine.send(cmd) {
                        self.retry = true;
                        return;
                    }
                    if w.kind == prowave_engine::FxKind::Reverb && ir_key(have) != ir_key(w) {
                        let job = self.irs.entry((i, slot)).or_insert(IrJob {
                            running: None,
                            next: None,
                            ready: None,
                        });
                        job.next = Some((w.params, w.ir_file));
                    }
                    *have = *w;
                }
            }
            let route = route_of(p, i);
            if self.routes[i] != route {
                if !self.send(Command::SetRoute {
                    track: i as u16,
                    route,
                }) {
                    return;
                }
                self.routes[i] = route;
            }
        }
        // Delay compensation follows the effects (a limiter looks ahead, a live strip's
        // hosted plug-ins are only one callback late).
        let plan = pdc_plan_frozen(p, sr, &self.live, self.live_block.max(1), &self.frozen);
        self.pdc.resize(n, (0, 0));
        for (i, want) in plan.iter().copied().enumerate().take(n) {
            if self.pdc[i] != want {
                let cmd = Command::SetPdc {
                    track: i as u16,
                    pdc: Box::new(Pdc::new(want.0, want.1)),
                };
                if !self.send(cmd) {
                    return;
                }
                self.pdc[i] = want;
            }
        }
        // Tracks that are gone have no compensation either.
        for i in plan.len()..n {
            if self.pdc[i] != (0, 0) {
                let cmd = Command::SetPdc {
                    track: i as u16,
                    pdc: Box::new(Pdc::default()),
                };
                if !self.send(cmd) {
                    return;
                }
                self.pdc[i] = (0, 0);
            }
        }
        self.run_ir_jobs(sr);
        if !automation_unchanged(p, &self.automation) {
            let lanes = automation_lanes(p);
            if self.send(Command::SetAutomation(lanes.clone())) {
                self.automation = lanes;
            }
        }
        self.plugin_rev = revision;
    }

    /// The effects of the Stereo Out strip, sent like a track's: a new chain when the kinds
    /// change (or a hosted plug-in was found again, see `sync_strips`), else the changed
    /// settings. Returns false when the engine's queue was full.
    fn sync_master_fx(&mut self, p: &Project, sr: f32, relinked: bool) -> bool {
        let want = &p.master_inserts;
        let rebuild = relinked && want.iter().any(|x| x.hosted != 0);
        let same_kinds = !rebuild
            && self.master_fx.len() == want.len()
            && self.master_fx.iter().zip(want).all(|(a, b)| {
                a.kind == b.kind
                    && a.plugin == b.plugin
                    && a.hosted == b.hosted
                    && a.disabled == b.disabled
            });
        if !same_kinds {
            if !self.send(Command::SetMasterInserts(chain_of(want, sr))) {
                return false;
            }
            self.master_fx = want.to_vec();
            self.irs.retain(|(t, _), _| *t != MASTER_KEY);
            self.queue_file_irs(MASTER_KEY, want);
            return true;
        }
        for (slot, (have, w)) in self.master_fx.iter_mut().zip(want).enumerate() {
            if have == w {
                continue;
            }
            if w.disabled {
                *have = *w;
                continue;
            }
            let cmd = Command::SetFx {
                track: prowave_engine::MASTER_TRACK,
                slot: slot as u8,
                params: w.params,
                bypass: w.bypass,
            };
            if !self.engine.send(cmd) {
                self.retry = true;
                return false;
            }
            if w.kind == prowave_engine::FxKind::Reverb && ir_key(have) != ir_key(w) {
                let job = self.irs.entry((MASTER_KEY, slot)).or_insert(IrJob {
                    running: None,
                    next: None,
                    ready: None,
                });
                job.next = Some((w.params, w.ir_file));
            }
            *have = *w;
        }
        true
    }

    /// Keeps track `i`'s Drum Machine in step with `want`: pad settings that changed move live;
    /// a change in which pads play which sample files builds the kit again in the background
    /// and swaps it in when it is ready (the old kit plays until then). Returns false when the
    /// engine's queue was full.
    fn sync_drums(&mut self, i: usize, want: &DrumsUse) -> bool {
        if self.drum_kits.len() <= i {
            self.drum_kits.resize(i + 1, None);
        }
        if let Some(sent) = self.drum_kits[i].clone() {
            if sent.sample_pads() == want.sample_pads()
                && sent
                    .pads
                    .iter()
                    .map(|p| p.settings.kind)
                    .eq(want.pads.iter().map(|p| p.settings.kind))
            {
                self.drum_jobs.remove(&i);
                for (pad, (a, b)) in sent.pads.iter().zip(&want.pads).enumerate() {
                    if a.settings != b.settings {
                        let cmd = Command::SetDrumPad {
                            track: i as u16,
                            pad: pad as u8,
                            settings: b.settings,
                        };
                        if !self.send(cmd) {
                            return false;
                        }
                        if let Some(s) = self.drum_kits[i].as_mut() {
                            s.pads[pad].settings = b.settings;
                        }
                    }
                }
                return true;
            }
        }
        if !self.drum_jobs.get(&i).is_some_and(|j| j.kit == *want) {
            let (tx, rx) = std::sync::mpsc::channel();
            let kit = want.clone();
            let sr = self.engine.sample_rate() as f32;
            let spawned = std::thread::Builder::new()
                .name("drum-kit-load".into())
                .spawn(move || {
                    let _ = tx.send(crate::drum_kit::build_machine(&kit, sr));
                });
            self.drum_jobs.insert(
                i,
                DrumJob {
                    kit: want.clone(),
                    rx: spawned.is_ok().then_some(rx),
                },
            );
        }
        let Some(job) = self.drum_jobs.get_mut(&i) else {
            return true;
        };
        let machine = match job.rx.as_ref().map(std::sync::mpsc::Receiver::try_recv) {
            Some(Ok(machine)) => Some(machine),
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                self.retry = true;
                None
            }
            _ => None,
        };
        if let Some(machine) = machine {
            let kit = job.kit.clone();
            let cmd = Command::SetTrackSoundFont {
                track: i as u16,
                player: Some(Box::new(SfPlayer::drum_machine(machine))),
            };
            // A rejected command drops the built kit with it; the next frame builds it again.
            if !self.send(cmd) {
                self.drum_jobs.remove(&i);
                return false;
            }
            self.drum_kits[i] = Some(kit);
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = None;
            self.drum_jobs.remove(&i);
        }
        true
    }

    /// Keeps track `i`'s Sampler in step with `want`: moves its dials when only they changed,
    /// else loads the new instrument in the background and swaps it in when it is ready (the
    /// old instrument plays until then; one that cannot be loaded is logged and the old one
    /// stays). Returns false when the engine's queue was full.
    fn sync_sampler(&mut self, i: usize, want: &SamplerUse) -> bool {
        if self.samplers.len() <= i {
            self.samplers.resize(i + 1, None);
        }
        if let Some(sent) = &self.samplers[i] {
            if sent.source == want.source {
                self.sampler_jobs.remove(&i);
                if sent.params != want.params {
                    let cmd = Command::SetSamplerParams {
                        track: i as u16,
                        params: want.params,
                    };
                    if !self.send(cmd) {
                        return false;
                    }
                    self.samplers[i] = Some(want.clone());
                }
                return true;
            }
        }
        if !self
            .sampler_jobs
            .get(&i)
            .is_some_and(|j| j.source == want.source && j.quick == want.quick)
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let (source, params, quick) = (want.source.clone(), want.params, want.quick);
            let sr = self.engine.sample_rate() as f32;
            let spawned = std::thread::Builder::new()
                .name("sampler-load".into())
                .spawn(move || {
                    // The samples' channel counts come back with the zones, for the strip's
                    // format; a Sampler whose samples are all mono makes its track mono.
                    let (zones, channels) =
                        crate::sampler_load::build_zones_with_channels(&source, Some(quick));
                    let loaded = zones
                        .map(|zones| prowave_engine::sampler::Sampler::new(zones, sr, params));
                    let _ = tx.send((loaded, channels));
                });
            self.sampler_jobs.insert(
                i,
                SamplerJob {
                    source: want.source.clone(),
                    params: want.params,
                    quick,
                    rx: spawned.is_ok().then_some(rx),
                    ready: None,
                    failed: spawned.is_err(),
                },
            );
        }
        let Some(job) = self.sampler_jobs.get_mut(&i) else {
            return true;
        };
        if job.failed {
            // Not tried again until the source changes (the old instrument keeps playing).
            return true;
        }
        let mut loaded_format = None;
        if let Some(rx) = &job.rx {
            match rx.try_recv() {
                Ok((Ok(sampler), channels)) => {
                    job.ready = Some(sampler);
                    job.rx = None;
                    loaded_format = crate::channel_format::format_from_channels(&channels);
                }
                Ok((Err(e), channels)) => {
                    tracing::warn!("Sampler of track {}: {e}", i + 1);
                    job.rx = None;
                    job.failed = true;
                    // The files were there even if the instrument was not: keep their format.
                    loaded_format = crate::channel_format::format_from_channels(&channels);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.retry = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    job.rx = None;
                    job.failed = true;
                }
            }
        }
        if let Some(format) = loaded_format {
            if self.sampler_formats.len() <= i {
                self.sampler_formats.resize(i + 1, None);
            }
            self.sampler_formats[i] = Some(format);
        }
        let Some(job) = self.sampler_jobs.get_mut(&i) else {
            return true;
        };
        if let Some(sampler) = job.ready.take() {
            let (source, params, quick) = (job.source.clone(), job.params, job.quick);
            let cmd = Command::SetTrackSoundFont {
                track: i as u16,
                player: Some(Box::new(SfPlayer::sampler(sampler))),
            };
            // A rejected command drops the loaded instrument with it; the next frame loads it
            // again (the queue is only ever full for a moment).
            if !self.send(cmd) {
                self.sampler_jobs.remove(&i);
                return false;
            }
            self.samplers[i] = Some(SamplerUse {
                source,
                params,
                quick,
            });
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = None;
            self.sampler_jobs.remove(&i);
        }
        true
    }

    /// A new chain's Space Designers start with a built-in response; the ones that play an
    /// impulse-response file get a job that reads it and swaps its response in.
    fn queue_file_irs(&mut self, key: usize, inserts: &[Insert]) {
        for (slot, ins) in inserts.iter().enumerate() {
            let file = ins.ir_file.filter(|_| {
                ins.kind == prowave_engine::FxKind::Reverb
                    && ins.params[prowave_engine::sd::IR_TYPE].round() as i32 == 2
            });
            if let Some(file) = file {
                self.irs.insert(
                    (key, slot),
                    IrJob {
                        running: None,
                        next: Some((ins.params, Some(file))),
                        ready: None,
                    },
                );
            }
        }
    }

    /// Starts the response for the newest Space Designer settings, hands finished ones to the
    /// engine, and keeps the screen redrawing while any is being made.
    fn run_ir_jobs(&mut self, sr: f32) {
        let keys: Vec<(usize, usize)> = self.irs.keys().copied().collect();
        for key in keys {
            let strip = if key.0 == MASTER_KEY {
                Some(&self.master_fx)
            } else {
                self.fx.get(key.0)
            };
            let still_there = strip
                .and_then(|f| f.get(key.1))
                .is_some_and(|i| i.kind == prowave_engine::FxKind::Reverb);
            let Some(job) = self.irs.get_mut(&key) else {
                continue;
            };
            if !still_there {
                self.irs.remove(&key);
                continue;
            }
            if let Some(rx) = &job.running {
                match rx.try_recv() {
                    Ok(conv) => {
                        job.running = None;
                        job.ready = Some(conv);
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => job.running = None,
                }
            }
            if let Some(conv) = job.ready.take() {
                let cmd = Command::SetConvolver {
                    track: if key.0 == MASTER_KEY {
                        prowave_engine::MASTER_TRACK
                    } else {
                        key.0 as u16
                    },
                    slot: key.1 as u8,
                    conv,
                };
                // A rejected command is dropped with its response: the next one replaces it.
                if !self.engine.send(cmd) {
                    self.retry = true;
                }
            }
            let Some(job) = self.irs.get_mut(&key) else {
                continue;
            };
            if job.running.is_none() {
                if let Some((params, file)) = job.next.take() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let spawned = std::thread::Builder::new()
                        .name("space-designer-ir".into())
                        .spawn(move || {
                            // An impulse-response file is read and resampled here, off the UI
                            // and audio threads; one that cannot be read plays the built-in
                            // response chosen by IR.
                            let frames = file
                                .and_then(|id| crate::ir_files::resampled(id, sr.round() as u32));
                            let conv = prowave_engine::Convolver::for_params_with(
                                &params,
                                sr,
                                frames.as_ref().map(|f| f.as_slice()),
                            );
                            let _ = tx.send(Box::new(conv));
                        });
                    job.running = spawned.is_ok().then_some(rx);
                }
            }
            if job.running.is_some() || job.next.is_some() {
                self.retry = true;
            }
        }
        self.irs
            .retain(|_, j| j.running.is_some() || j.next.is_some() || j.ready.is_some());
    }

    /// `Engine::send`, remembering a rejection so the caller keeps redrawing to retry.
    fn send(&mut self, cmd: Command) -> bool {
        let sent = self.engine.send(cmd);
        self.retry |= !sent;
        sent
    }

    /// The MIDI the engine sends to external instruments (once).
    pub fn take_midi_out(&mut self) -> Option<rtrb::Consumer<prowave_engine::MidiOutEvent>> {
        self.engine.take_midi_out()
    }

    /// The MIDI Clock the engine sends (once).
    pub fn take_clock_out(&mut self) -> Option<rtrb::Consumer<prowave_engine::ClockMessage>> {
        self.engine.take_clock_out()
    }

    /// The MIDI Time Code the engine sends (once).
    pub fn take_mtc_out(&mut self) -> Option<rtrb::Consumer<prowave_engine::MtcMessage>> {
        self.engine.take_mtc_out()
    }

    /// Whether a command was rejected (queue full) and is waiting to be retried.
    pub fn needs_retry(&self) -> bool {
        self.retry
    }

    /// Clears the streaming-underrun count. The count is how many blocks the audio callback
    /// asked the disk for and did not get; it is cumulative for the session, so it is cleared
    /// when the transport starts — otherwise a single hiccup follows the user from project to
    /// project as a permanent "disk too slow" message (Traven, 2026-11-23: every project showed
    /// the same 71).
    pub fn reset_underruns(&mut self) {
        self.engine
            .shared()
            .underruns
            .store(0, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn underruns(&self) -> u32 {
        self.engine
            .shared()
            .underruns
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Callbacks in which some streamed clip had nothing to play (`underruns` counts one per
    /// clip; this counts the callback once).
    pub fn starve_callbacks(&self) -> u32 {
        self.engine
            .shared()
            .starve_callbacks
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// One line per sounding track for a timing measurement: its name, the delay its strip
    /// reports (effects, then the instrument), the compensation the engine was sent (before
    /// and after the fader) and each hosted plug-in's own reported latency. `--bench-song`
    /// writes these into its report.
    pub fn pdc_lines(&self, p: &Project) -> Vec<String> {
        let sr = self.engine.sample_rate() as f32;
        p.tracks
            .iter()
            .enumerate()
            .take(MAX_TRACKS)
            .map(|(i, t)| {
                let live = is_live(&self.live, i);
                let block = if live { self.live_block.max(1) } else { PLUGIN_BLOCK };
                let hosted: Vec<String> = t
                    .inserts
                    .iter()
                    .filter(|x| x.hosted != 0)
                    .map(|x| {
                        format!(
                            "{}={}{}",
                            crate::hosted_plugins::name(x.hosted),
                            crate::hosted_plugins::latency_samples_with_block(x.hosted, block),
                            if x.bypass || x.disabled { "(off)" } else { "" }
                        )
                    })
                    .chain(t.plugin_instrument.map(|n| {
                        format!(
                            "instrument {}={}",
                            crate::hosted_plugins::name(n),
                            crate::hosted_plugins::latency_samples_with_block(n, block)
                        )
                    }))
                    .collect();
                let (pre, post) = self.pdc.get(i).copied().unwrap_or((0, 0));
                format!(
                    "{}\tlive={}\tfx={}\tinstrument={}\tpdc_pre={pre}\tpdc_post={post}\t{}",
                    t.name,
                    live as u8,
                    latency_of_with(t, sr, block),
                    instrument_latency(t, live),
                    hosted.join(", ")
                )
            })
            .collect()
    }

    /// The buffer size the app asked the device for (clamped to what it says it supports),
    /// `None` when the device's own default was used. The size the callbacks actually get is
    /// [`AudioInfo::buffer_frames`]: a device may hand out more than it was asked for.
    pub fn buffer_asked(&self) -> Option<u32> {
        self.engine.buffer_frames()
    }

    /// Gaps that interrupted a streamed clip which was already playing: the disk fell behind.
    /// This is the number that means "disk too slow".
    pub fn mid_stream_gaps(&self) -> u32 {
        self.engine
            .shared()
            .mid_stream_gaps
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Gaps right after a clip was repositioned (first play, seek, cycle wrap): the read-ahead
    /// refilling. Audible at that moment, but not evidence of a slow disk.
    pub fn seek_gaps(&self) -> u32 {
        self.engine
            .shared()
            .seek_gaps
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The longest stretch of silence a streamed clip played while waiting for the disk, in
    /// frames.
    pub fn worst_gap_frames(&self) -> u32 {
        self.engine
            .shared()
            .worst_gap_frames
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The longest stretch of silence a streamed clip played while waiting for the disk, in
    /// milliseconds.
    pub fn worst_gap_ms(&self) -> f32 {
        self.worst_gap_frames() as f32 * 1000.0 / self.engine.sample_rate().max(1) as f32
    }

    /// How many times a streamed clip was repositioned.
    pub fn repositions(&self) -> u32 {
        self.engine
            .shared()
            .repositions
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Glitches the audio device itself reported, since the stream opened.
    pub fn xruns(&self) -> u32 {
        self.engine.xruns()
    }

    /// What the audio callbacks cost since the last call, then reset.
    pub fn take_callback_stats(&self) -> prowave_engine::CallbackStats {
        self.engine.take_callback_stats()
    }

    /// Where `track`'s Quick Sampler playhead is (0..1 of the played part of its sample), or
    /// `None` while it is not sounding, for the Quick Sampler window's playhead.
    pub fn sampler_playhead(&mut self, track: usize) -> Option<f32> {
        self.engine.state().sampler_playhead(track)
    }

    /// Post-fader stereo peaks for the first `n` tracks (linear), for the mixer meters.
    pub fn track_meters(&mut self, n: usize) -> Vec<(f32, f32)> {
        let state = self.engine.state();
        (0..n).map(|i| state.track_peaks(i)).collect()
    }

    /// Post-fader stereo RMS of each track over the last block (linear), for Auto Gain.
    pub fn track_rms(&mut self, n: usize) -> Vec<(f32, f32)> {
        let state = self.engine.state();
        (0..n).map(|i| state.track_rms(i)).collect()
    }

    /// Stereo width of each track (0 mono … 1 wide), for the pan scope.
    pub fn track_width(&mut self, n: usize) -> Vec<f32> {
        let state = self.engine.state();
        (0..n).map(|i| state.track_width(i)).collect()
    }

    /// Post-fader stereo peaks of one track (linear), from the same state the mixer's meters
    /// read: a window that shows a track's own meter (the Auto Sampler's IN) takes it here
    /// rather than through a second path. Read-only and lock-free.
    pub fn track_peaks(&mut self, track: usize) -> (f32, f32) {
        self.engine.state().track_peaks(track)
    }

    /// Gain reduction in dB of the compressors of the first `n` tracks, for the mixer.
    pub fn gain_reduction(&mut self, n: usize) -> Vec<f32> {
        let state = self.engine.state();
        (0..n).map(|i| state.gain_reduction(i)).collect()
    }

    /// The level going into the Space Designer of the first `n` tracks (linear), for its Input
    /// meter.
    pub fn fx_inputs(&mut self, n: usize) -> Vec<f32> {
        let state = self.engine.state();
        (0..n).map(|i| state.fx_input(i)).collect()
    }

    /// Gain reduction in dB and Space Designer input level (linear) of the master bus's effects.
    pub fn master_fx_meters(&mut self) -> (f32, f32) {
        let state = self.engine.state();
        (state.master_reduction, state.master_fx_input)
    }

    /// Highest audio-callback DSP load since the last call (1.0 = full budget).
    pub fn take_dsp_load(&self) -> f32 {
        self.engine.shared().take_dsp_load()
    }

    /// How busy the disk streaming thread has been lately, 0 to 1 (the LCD's HD meter).
    pub fn disk_load(&self) -> f32 {
        self.engine.disk_load()
    }

    pub fn master_peaks(&mut self) -> (f32, f32) {
        self.engine.state().peaks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AudioRegion, Note, RegionParams, TrackKind, TrackParams};
    use prowave_engine::TempoMap;

    /// A fresh engine with no sound card, and the queue to it: the same loop the offline
    /// renderer runs.
    fn offline_engine() -> (
        prowave_engine::EngineCore,
        rtrb::Producer<Command>,
        rtrb::Consumer<prowave_engine::Garbage>,
    ) {
        let (tx, rx) = rtrb::RingBuffer::<Command>::new(1024);
        let (trash_tx, trash) = rtrb::RingBuffer::<prowave_engine::Garbage>::new(1024);
        let core = prowave_engine::EngineCore::new(
            48_000,
            rx,
            trash_tx,
            std::sync::Arc::new(prowave_engine::Shared::new()),
        );
        (core, tx, trash)
    }

    /// A stopped transport leaves nothing sounding: the same engine path a dropped sample's
    /// note goes through. A note held when Pause arrives must be gone, not decaying into the
    /// next thing the user does.
    #[test]
    fn stopping_the_transport_silences_what_is_sounding() {
        let (mut core, mut tx, mut trash) = offline_engine();
        let mut out = vec![0.0f32; 1024];
        tx.push(Command::SetSong(Box::new(prowave_engine::Song::new(
            vec![prowave_engine::NoteEvent {
                start_beat: 0.0,
                end_beat: 32.0,
                pitch: 60,
                vel: 100,
                track: 0,
            }],
            vec![prowave_engine::TrackMix::default()],
        ))))
        .unwrap();
        tx.push(Command::SetPosition { beat: 0.0 }).unwrap();
        tx.push(Command::Play).unwrap();
        let mut heard = 0.0f32;
        for _ in 0..40 {
            core.process(&mut out);
            heard = heard.max(out.iter().fold(0.0f32, |m, x| m.max(x.abs())));
            while trash.pop().is_ok() {}
        }
        assert!(heard > 0.0, "the note sounds before the stop");
        tx.push(Command::Pause).unwrap();
        let mut after = 0.0f32;
        for _ in 0..20 {
            core.process(&mut out);
            after = after.max(out.iter().fold(0.0f32, |m, x| m.max(x.abs())));
            while trash.pop().is_ok() {}
        }
        assert!(after < 1e-6, "silence after Pause, heard {after}");
    }

    /// A sound must not outlive the track that makes it. A dropped sample (or any instrument)
    /// is a player on the engine's strip; when the track is deleted — or the whole project is
    /// replaced — the sync has to give that strip up, or the player keeps its samples loaded
    /// and its notes sounding and the engine never hears about that index again.
    #[test]
    fn a_track_that_is_gone_takes_its_player_and_its_chain_with_it() {
        use crate::model::Insert;
        use prowave_engine::FxKind;
        let sr = 48_000u32;
        let (mut core, mut tx, mut trash) = offline_engine();
        let mut run = |core: &mut prowave_engine::EngineCore| {
            let mut out = vec![0.0f32; 512];
            core.process(&mut out);
            while trash.pop().is_ok() {}
        };
        // The engine as a one-track project left it: an instrument player and two effects.
        tx.push(Command::SetTrackSoundFont {
            track: 0,
            player: Some(Box::new(prowave_engine::SfPlayer::electric_piano(
                [0.0; prowave_engine::epiano::PARAMS],
                sr as f32,
            ))),
        })
        .unwrap();
        tx.push(Command::SetInserts {
            track: 0,
            chain: chain_of(
                &[
                    Insert::new(FxKind::Compressor),
                    Insert::new(FxKind::Limiter),
                ],
                sr as f32,
            ),
        })
        .unwrap();
        run(&mut core);
        assert!(
            core.strip_has_player(0),
            "the player is there before the delete"
        );
        assert_eq!(core.strip_fx_len(0), 2);

        // The track is deleted (or the project replaced): what the sync sends for a strip the
        // project no longer has.
        for cmd in release_commands(0, sr as f32) {
            tx.push(cmd).unwrap();
        }
        run(&mut core);
        assert!(!core.strip_has_player(0), "the instrument player is gone");
        assert_eq!(core.strip_fx_len(0), 0, "the chain is gone");
    }

    fn track(notes: Vec<Note>) -> Track {
        Track {
            name: "t".into(),
            kind: TrackKind::Instrument,
            format: None,
            source_format: None,
            color: egui::Color32::GREEN,
            mute: false,
            solo: false,
            rec: false,
            monitor: false,
            input: prowave_engine::InputSource::Mono(0),
            output: 0,
            aux_bus: 0,
            volume_db: 0.0,
            pan: 0.0,
            inserts: vec![],
            instrument: None,
            instrument_off: false,
            regions: vec![Region {
                name: "r".into(),
                start_bar: 1.0,
                len_bars: 1.0,
                notes,
                controls: Vec::new(),
                folder: None,
                generated: None,
                audio: None,
                params: RegionParams::default(),
            }],
            params: TrackParams::default(),
            category: None,
            sends: Vec::new(),
            auto: crate::model::Automation::default(),
            group: None,
            height: 1.0,
            indent: 0,
            folded: false,
            hidden: false,
            icon: None,
            vca: None,
            midi_port: None,
            soundfont: None,
            sampler: None,
            epiano: None,
            plugin_instrument: None,
            drums: None,
            summing_stack: false,
            freeze: None,
            midi_channel: 1,
            midi_program: None,
            midi_bank: None,
            midi_fx: Vec::new(),
        }
    }

    fn note(start: f32, pitch: u8, vel: u8) -> Note {
        Note {
            start,
            len: 0.5,
            pitch,
            vel,
            muted: false,
        }
    }

    /// The Mute tool marks a note; a marked note stays in the region but never sounds.
    #[test]
    fn a_muted_note_never_reaches_the_engine() {
        let mut p = Project::demo();
        let before = region_notes(&p.tracks[0], &p.tracks[0].regions[0], 0.0, 0).len();
        assert!(before > 0, "the demo region has notes");
        p.tracks[0].regions[0].notes[0].muted = true;
        let after = region_notes(&p.tracks[0], &p.tracks[0].regions[0], 0.0, 0).len();
        assert_eq!(after, before - 1);
    }

    #[test]
    fn sends_aux_buses_and_automation_reach_the_engine_as_the_project_says() {
        use crate::model::{AutoMode, AutoTarget, SendSlot};
        let mut p = Project::demo();
        let a1 = p.add_track(TrackKind::Aux);
        let a2 = p.add_track(TrackKind::Aux);
        p.tracks[0].sends = vec![
            SendSlot {
                bus: Some(2),
                level: 0.5,
                pre: true,
            },
            SendSlot {
                bus: None,
                level: 0.9,
                pre: false,
            },
        ];
        // Aux strips take Bus 1, Bus 2... in order, and do not send themselves.
        p.tracks[a1].sends = p.tracks[0].sends.clone();
        assert_eq!(
            (p.aux_bus_of(a1), p.aux_bus_of(a2), p.aux_bus_of(0)),
            (1, 2, 0)
        );
        assert_eq!(route_of(&p, a2).bus_in, 2);
        assert!(!route_of(&p, a1).has_sends());
        let r = route_of(&p, 0);
        assert_eq!((r.bus_in, r.sends[0].bus, r.sends[0].pre), (0, 2, true));
        assert_eq!(r.sends[1].bus, 0, "an empty slot sends nothing");
        // The tenth Aux strip takes Bus 10 (the buses are 256 now).
        for _ in 0..8 {
            p.add_track(TrackKind::Aux);
        }
        assert_eq!(p.aux_bus_of(p.tracks.len() - 1), 10);

        // Automation: the lanes sent are what the project has, and the comparison knows it.
        assert!(automation_unchanged(&p, &[]));
        p.tracks[1].auto.mode = AutoMode::Read;
        p.tracks[1].auto.set_point(AutoTarget::Volume, 2.0, -9.0);
        p.tracks[1].auto.set_point(AutoTarget::Pan, 1.0, 0.25);
        let lanes = automation_lanes(&p);
        assert_eq!(lanes.len(), 2);
        assert!(lanes.iter().all(|l| l.track == 1 && l.follow));
        assert!(automation_unchanged(&p, &lanes));
        p.tracks[1].auto.set_point(AutoTarget::Volume, 3.0, -9.0);
        assert!(!automation_unchanged(&p, &lanes));
        let lanes = automation_lanes(&p);
        p.tracks[1].auto.mode = AutoMode::Write;
        assert!(!automation_unchanged(&p, &lanes), "no longer played");
        assert!(automation_lanes(&p).iter().all(|l| !l.follow));
        // A VCA's level is added to the lane.
        let lanes = automation_lanes(&p);
        let vca = p.add_track(TrackKind::Vca);
        p.tracks[vca].volume_db = -4.0;
        p.assign_vca(1, Some(vca));
        assert!(!automation_unchanged(&p, &lanes));
        assert_eq!(automation_lanes(&p)[0].offset_db, -4.0);
        // The effects as the audio thread gets them.
        let chain = chain_of(&p.tracks[0].inserts, 48_000.0);
        assert_eq!(chain.fx.len(), p.tracks[0].inserts.len());
    }

    #[test]
    fn a_look_ahead_effect_delays_the_other_strips_so_everything_stays_in_time() {
        use crate::model::Insert;
        use prowave_engine::FxKind;
        let sr = 48_000.0;
        let mut p = Project::empty();
        let a = p.add_track(TrackKind::Audio);
        let b = p.add_track(TrackKind::Audio);
        let aux = p.add_track(TrackKind::Aux);
        let vca = p.add_track(TrackKind::Vca);
        // Nothing looks ahead: nothing is delayed.
        assert!(pdc_plan(&p, sr).iter().all(|d| *d == (0, 0)));
        let look = FxKind::Limiter.latency_samples(sr);
        assert!(look > 0);
        p.tracks[a].inserts = vec![Insert::new(FxKind::Limiter)];
        let plan = pdc_plan(&p, sr);
        assert_eq!(latency_of(&p.tracks[a], sr), look);
        // The limiter's own strip is the latest: the others wait for it before their sends
        // and faders; none of them needs more after.
        assert_eq!(plan[a], (0, 0));
        assert_eq!(plan[b], (look, 0));
        assert_eq!(plan[0], (look, 0));
        assert_eq!(plan[vca], (0, 0), "a VCA has no sound");
        // A bypassed limiter delays nothing.
        p.tracks[a].inserts[0].bypass = true;
        assert!(pdc_plan(&p, sr).iter().all(|d| *d == (0, 0)));
        p.tracks[a].inserts[0].bypass = false;
        // A limiter on an Aux strip: every other strip is delayed after its fader, by as much
        // as the Aux strip is late; the Aux strip itself needs nothing.
        p.tracks[aux].inserts = vec![Insert::new(FxKind::Limiter)];
        let plan = pdc_plan(&p, sr);
        assert_eq!(plan[aux], (0, 0));
        assert_eq!(plan[b], (look, look));
        assert_eq!(plan[a], (0, look));
        // Two limiters in a row add up.
        p.tracks[b].inserts = vec![Insert::new(FxKind::Limiter), Insert::new(FxKind::Limiter)];
        assert_eq!(latency_of(&p.tracks[b], sr), 2 * look);
        assert_eq!(pdc_plan(&p, sr)[a].0, look);
    }

    #[test]
    fn a_spectral_eq_band_is_delayed_for_and_makes_the_others_wait() {
        use crate::model::Insert;
        use prowave_engine::eq::{self, field, SPECTRAL_MODE, SPECTRAL_RESOLUTION};
        use prowave_engine::spectral::Resolution;
        use prowave_engine::FxKind;
        let sr = 48_000.0;
        let mut p = Project::empty();
        let a = p.add_track(TrackKind::Audio);
        let b = p.add_track(TrackKind::Audio);
        let mut eq = Insert::new(FxKind::ChannelEq);
        eq.params[eq::index(0, field::ON)] = 1.0;
        eq.params[eq::index(0, field::TYPE)] = 0.0; // bell
        eq.params[eq::index(0, field::FREQ)] = 1_000.0;
        eq.params[eq::index(0, field::DYN_RANGE)] = -12.0;
        eq.params[eq::index(0, field::DYN_THRESHOLD)] = -30.0;
        eq.params[SPECTRAL_MODE] = 1.0;
        eq.params[SPECTRAL_RESOLUTION] = Resolution::Medium.value();
        p.tracks[a].inserts = vec![eq];
        // The STFT's delay is reported as the strip's latency, so the other strips wait for it.
        let latency = Resolution::Medium.latency();
        assert_eq!(latency_of(&p.tracks[a], sr), latency);
        let plan = pdc_plan(&p, sr);
        assert_eq!(plan[a], (0, 0), "the spectral strip is the latest");
        assert_eq!(plan[b], (latency, 0));
        // A resolution change re-plans the compensation: High is a 4096-point frame.
        p.tracks[a].inserts[0].params[SPECTRAL_RESOLUTION] = Resolution::High.value();
        let high = Resolution::High.latency();
        assert_eq!(latency_of(&p.tracks[a], sr), high);
        assert_eq!(pdc_plan(&p, sr)[b], (high, 0));
        // A spectral band with no dynamic range, or a static band, adds no delay.
        p.tracks[a].inserts[0].params[eq::index(0, field::DYN_RANGE)] = 0.0;
        assert_eq!(latency_of(&p.tracks[a], sr), 0);
        assert!(pdc_plan(&p, sr).iter().all(|d| *d == (0, 0)));
        p.tracks[a].inserts[0].params[eq::index(0, field::DYN_RANGE)] = -12.0;
        p.tracks[a].inserts[0].params[SPECTRAL_MODE] = 0.0;
        assert_eq!(latency_of(&p.tracks[a], sr), 0);
    }

    #[test]
    fn oversampling_a_drive_grows_the_strip_latency_by_its_filter_delay() {
        use crate::model::Insert;
        use prowave_engine::FxKind;
        let sr = 48_000.0;
        let mut p = Project::empty();
        let a = p.add_track(TrackKind::Audio);
        let b = p.add_track(TrackKind::Audio);
        let mut drive = Insert::new(FxKind::Overdrive);
        let param = drive
            .kind
            .params()
            .iter()
            .position(|i| i.name == "Oversampling")
            .expect("the drive has an Oversampling parameter");
        assert_eq!(latency_of(&p.tracks[a], sr), 0);
        drive.params[param] = 1.0; // 2x
        let two = prowave_engine::oversampling_latency(1.0, sr);
        assert!(two > 0);
        p.tracks[a].inserts = vec![drive];
        assert_eq!(latency_of(&p.tracks[a], sr), two);
        // Every other strip waits for the oversampled one, before its fader and sends.
        let plan = pdc_plan(&p, sr);
        assert_eq!(plan[a], (0, 0));
        assert_eq!(plan[b], (two, 0));
        // 4x is later still.
        p.tracks[a].inserts[0].params[param] = 2.0;
        let four = prowave_engine::oversampling_latency(2.0, sr);
        assert!(four > two);
        assert_eq!(latency_of(&p.tracks[a], sr), four);
        assert_eq!(pdc_plan(&p, sr)[b], (four, 0));
        // Off again: no delay.
        p.tracks[a].inserts[0].params[param] = 0.0;
        assert_eq!(latency_of(&p.tracks[a], sr), 0);
        assert!(pdc_plan(&p, sr).iter().all(|d| *d == (0, 0)));
    }

    #[test]
    fn quantize_transpose_and_velocity_are_applied() {
        let mut t = track(vec![note(0.9, 60, 100)]);
        t.regions[0].params = RegionParams {
            mute: false,
            quantize: Some(0.25),
            transpose: 12,
            velocity: -10,
            ..RegionParams::default()
        };
        t.params.transpose = -2;
        let out = region_notes(&t, &t.regions[0], 4.0, 3);
        assert_eq!(out.len(), 1);
        assert!(
            (out[0].start_beat - 5.0).abs() < 1e-6,
            "{}",
            out[0].start_beat
        );
        assert_eq!((out[0].pitch, out[0].vel, out[0].track), (70, 90, 3));
    }

    #[test]
    fn key_and_velocity_limits_filter_notes() {
        let mut t = track(vec![
            note(0.0, 40, 100),
            note(1.0, 60, 100),
            note(2.0, 60, 20),
        ]);
        t.params.key_limit = (48, 72);
        t.params.vel_limit = (30, 127);
        let out = region_notes(&t, &t.regions[0], 0.0, 0);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].pitch, 60);
        assert!((out[0].start_beat - 1.0).abs() < 1e-6);
    }

    #[test]
    fn velocity_is_clamped_and_out_of_range_pitch_dropped() {
        let mut t = track(vec![note(0.0, 120, 120), note(1.0, 60, 120)]);
        t.regions[0].params.transpose = 12;
        t.regions[0].params.velocity = 50;
        let out = region_notes(&t, &t.regions[0], 0.0, 0);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].pitch, out[0].vel), (72, 127));
    }

    /// A project with one instrument track whose one-bar region has `notes`.
    fn midi_region_project(notes: Vec<Note>) -> Project {
        let mut p = Project::empty();
        p.tempo = 120.0;
        p.tracks[0].regions = vec![Region {
            name: "r".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes,
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
        }];
        p
    }

    #[test]
    fn a_midi_region_gain_halves_the_track_level_without_touching_velocities() {
        let mut p = midi_region_project(vec![
            Note {
                start: 0.0,
                len: 1.0,
                pitch: 60,
                vel: 100,
                muted: false,
            },
            Note {
                start: 1.0,
                len: 1.0,
                pitch: 64,
                vel: 90,
                muted: false,
            },
        ]);
        let dry = crate::bench::render(&p, 1.0);
        assert!(dry.peak > 0.01, "the notes sound");
        let velocities = |p: &Project| -> Vec<u8> {
            region_notes(&p.tracks[0], &p.tracks[0].regions[0], 0.0, 0)
                .iter()
                .map(|n| n.vel)
                .collect()
        };
        let dry_velocities = velocities(&p);
        assert_eq!(dry_velocities, vec![100, 90]);
        // -6.0206 dB is exactly half (10^(-6.0206/20) is 0.5 exactly in f32): the level
        // halves, the velocities do not move.
        p.tracks[0].regions[0].params.gain_db = -6.0206;
        let gained = crate::bench::render(&p, 1.0);
        assert_eq!(
            velocities(&p),
            dry_velocities,
            "the instrument gets the same velocities"
        );
        assert_eq!(
            gained.peak,
            dry.peak * 0.5,
            "peak {} is not half of {}",
            gained.peak,
            dry.peak
        );
        // The engine gets one gain stage for the region's own span.
        let gains = region_gains(&p);
        assert_eq!(gains.len(), 1);
        assert_eq!(gains[0].track, 0);
        assert_eq!(gains[0].gain, 0.5, "the stage's linear gain");
        assert_eq!(
            (gains[0].start_beat, gains[0].end_beat),
            (0.0, 4.0),
            "the region's span"
        );
    }

    #[test]
    fn region_gain_stages_are_absent_at_unity_and_for_old_projects() {
        let mut p = midi_region_project(vec![note(0.0, 60, 100)]);
        // A project saved before the gain field (or one at 0 dB) has no region gain stages, so
        // its sound is exactly what it always was.
        assert!(region_gains(&p).is_empty());
        assert!(offline_song(&p).region_gains.is_empty());
        assert_eq!(
            region_notes(&p.tracks[0], &p.tracks[0].regions[0], 0.0, 0)[0].vel,
            100
        );
        // A muted region gets no stage, and its span does not leak onto the rest of the track.
        p.tracks[0].regions[0].params.mute = true;
        p.tracks[0].regions[0].params.gain_db = -12.0;
        assert!(region_gains(&p).is_empty());
        // An audio region keeps its gain in the clip edit (the existing linear stage), not in
        // the MIDI region gain stages.
        let mut q = midi_region_project(vec![]);
        q.tracks[0].kind = TrackKind::Audio;
        let file = prowave_engine::AudioFile {
            path: "loop.wav".into(),
            sample_rate: 44_100,
            frames: 88_200,
            channels: 2,
        };
        q.tracks[0].regions[0].audio =
            Some(crate::model::AudioRegion::whole(file, Default::default()));
        q.tracks[0].regions[0].params.gain_db = -6.0;
        assert!(region_gains(&q).is_empty());
        assert_eq!(q.clip_edit_of(0, 0).gain_db, -6.0);
    }

    #[test]
    fn overlapping_region_gains_multiply_for_the_stretch_they_share() {
        let mut p = midi_region_project(vec![note(0.0, 60, 100)]);
        p.tracks[0].regions[0].params.gain_db = -6.0206; // 0.5
        let mut second = p.tracks[0].regions[0].clone();
        second.start_bar = 1.5; // half a bar later: four beats of overlap
        second.len_bars = 1.0;
        second.params.gain_db = -12.0412; // 0.25
        p.tracks[0].regions.push(second);
        let gains = region_gains(&p);
        // 0..2 beats: 0.5; 2..4 beats: 0.5 * 0.25; 4..6 beats: 0.25.
        assert_eq!(gains.len(), 3, "{gains:?}");
        assert_eq!((gains[0].start_beat, gains[0].end_beat), (0.0, 2.0));
        assert_eq!((gains[1].start_beat, gains[1].end_beat), (2.0, 4.0));
        assert_eq!((gains[2].start_beat, gains[2].end_beat), (4.0, 6.0));
        assert!((gains[1].gain - 0.125).abs() < 1e-6, "{}", gains[1].gain);
        // The engine's own list stays sorted by track and start, as it requires.
        assert!(gains.windows(2).all(|w| w[0].track <= w[1].track
            && (w[0].track != w[1].track || w[0].start_beat < w[1].start_beat)));
    }

    #[test]
    fn regions_start_where_the_engine_puts_the_bar_in_any_signature() {
        let mut p = Project::demo();
        p.tracks.truncate(1);
        p.tracks[0].regions.truncate(1);
        p.tracks[0].regions[0].params.mute = false;
        p.tracks[0].regions[0].start_bar = 3.0;
        for (sig, quarters_per_bar) in [((4, 4), 4.0), ((6, 8), 3.0), ((7, 8), 3.5), ((2, 2), 4.0)]
        {
            p.sig = sig;
            assert_eq!(p.bar_len(0), quarters_per_bar, "{sig:?}");
            let (_, _, _, origin) = playing_regions(&p).next().unwrap();
            // Bar 3 (1-based) is the engine's bar 2 (0-based).
            let engine_beat = TempoMap::constant(p.tempo, sig).beat_of_bar(2);
            assert!(
                (origin - engine_beat).abs() < 1e-9,
                "{sig:?}: {origin} vs {engine_beat}"
            );
        }
    }

    #[test]
    fn external_tracks_send_the_controllers_recorded_in_their_regions() {
        use crate::model::{Control, TrackKind};
        let mut p = Project::demo();
        let ext = p.add_track(TrackKind::ExternalMidi);
        let plain = p.add_track(TrackKind::Instrument);
        for t in [ext, plain] {
            p.tracks[t].regions.push(crate::model::Region {
                name: "r".into(),
                start_bar: 3.0,
                len_bars: 2.0,
                notes: vec![],
                controls: vec![
                    Control {
                        start: 1.0,
                        num: 64,
                        val: 127,
                    },
                    Control {
                        start: 2.0,
                        num: 64,
                        val: 0,
                    },
                    Control {
                        start: 0.5,
                        num: 1,
                        val: 200,
                    },
                ],
                folder: None,
                audio: None,
                params: RegionParams::default(),
                generated: None,
            });
        }
        let c = song_controls(&p);
        assert_eq!(c.len(), 3, "only the External MIDI track: {c:?}");
        assert!(c.iter().all(|e| e.track == ext as u16));
        // Bar 3 starts at beat 8.
        let mut beats: Vec<f64> = c.iter().map(|e| e.beat).collect();
        beats.sort_by(f64::total_cmp);
        assert_eq!(beats, [8.5, 9.0, 10.0]);
        assert!(c.iter().all(|e| e.value <= 127), "wild values are repaired");
        p.tracks[ext].regions[0].params.mute = true;
        assert!(song_controls(&p).is_empty(), "a muted region sends nothing");
    }

    #[test]
    fn a_tracks_midi_fx_change_the_notes_the_engine_gets() {
        use crate::midi_fx::{FxSlot, MidiFx};
        let mut p = Project::demo();
        let plain = song_notes(&p);
        p.tracks[0].midi_fx = vec![FxSlot {
            fx: MidiFx::Transposer { semitones: 7 },
            on: true,
        }];
        let fx = song_notes(&p);
        assert_eq!(plain.len(), fx.len());
        let first =
            |notes: &[NoteEvent]| notes.iter().filter(|n| n.track == 0).map(|n| n.pitch).max();
        assert_eq!(first(&fx), first(&plain).map(|x| x + 7));
        // The other tracks are as they were.
        let other = |notes: &[NoteEvent]| notes.iter().filter(|n| n.track == 1).count();
        assert_eq!(other(&fx), other(&plain));
        // Switched off, the notes are the original ones.
        p.tracks[0].midi_fx[0].on = false;
        assert_eq!(song_notes(&p).len(), plain.len());
        assert_eq!(first(&song_notes(&p)), first(&plain));
    }

    #[test]
    fn regions_and_the_engine_agree_on_bars_with_several_signatures() {
        let mut p = Project::demo();
        p.set_signature_from(3, (3, 4));
        p.set_signature_from(5, (6, 8));
        p.set_signature_from(7, (7, 8));
        p.set_signature_from(10, (5, 4));
        let map = p.tempo_map();
        for bar in 0..14u32 {
            let engine = map.beat_of_bar(bar);
            let app = p.bar_to_beats(bar as f64);
            assert!((engine - app).abs() < 1e-9, "bar {bar}: {engine} vs {app}");
        }
        for beats in [0.0, 3.9, 8.0, 12.5, 14.0, 20.0, 23.4, 30.0, 41.0] {
            let pos = map.position(beats);
            let bars = p.beats_to_bar(beats);
            assert_eq!(pos.bar as f64, bars.floor(), "bar of {beats}");
        }
        // A change of signature is sent to the engine as a change of the tempo map.
        let before = tempo_key(&p);
        p.set_signature_from(12, (2, 4));
        assert_ne!(tempo_key(&p), before);
    }

    #[test]
    fn editing_the_signature_repositions_the_notes_sent_to_the_engine() {
        let mut p = Project::demo();
        p.tracks.truncate(1);
        p.tracks[0].regions.truncate(1);
        p.tracks[0].regions[0].params.mute = false;
        p.tracks[0].regions[0].start_bar = 3.0;
        let first = |p: &Project| {
            song_notes(p)
                .iter()
                .map(|n| n.start_beat)
                .fold(f64::MAX, f64::min)
        };
        let (before, rev) = (first(&p), p.song_rev);
        // 4/4 -> 3/4: bar 3 starts at quarter note 6 instead of 8, so every note moves 2 earlier.
        assert!(p.step_signature(crate::model::SigPart::Numerator, -1));
        assert!(
            (before - first(&p) - 2.0).abs() < 1e-9,
            "{before} -> {}",
            first(&p)
        );
        assert_ne!(p.song_rev, rev, "the engine is told to rebuild the song");
    }

    #[test]
    fn bar_display_counts_signature_beats() {
        let mut p = Project::demo();
        // 4.75 quarter notes: bar 2 + 1.75 quarters.
        assert_eq!(p.bbdt(4.75), (2, 1, 4, 1));
        // In 6/8 a bar is 3 quarters: bar 2 + 1.75 quarters = 3.5 eighths -> beat 4, 16th 2.
        p.sig = (6, 8);
        assert_eq!(p.bbdt(4.75), (2, 4, 2, 1));
        p.position_beats = 4.75;
        assert_eq!(p.bar_beat_tick(), (2, 4, 480));
    }

    #[test]
    fn tracks_past_the_engine_limit_are_left_out_not_aliased() {
        let mut p = Project::demo();
        p.tracks.truncate(1);
        p.tracks[0].regions.truncate(1);
        p.tracks[0].regions[0].params.mute = false;
        p.tracks = vec![p.tracks[0].clone(); MAX_TRACKS + 3];
        let notes = song_notes(&p);
        let per_track = notes.iter().filter(|n| n.track == 0).count();
        assert!(per_track > 0);
        assert_eq!(notes.len(), per_track * MAX_TRACKS);
        assert_eq!(
            notes
                .iter()
                .filter(|n| usize::from(n.track) == MAX_TRACKS - 1)
                .count(),
            per_track,
            "the last engine track must not collect notes from later tracks"
        );
        assert_eq!(mixes(&p).len(), MAX_TRACKS);
        assert_eq!(track_index(MAX_TRACKS - 1), Some((MAX_TRACKS - 1) as u16));
        assert_eq!(track_index(MAX_TRACKS), None);
    }

    #[test]
    fn only_audio_changes_need_a_full_song_rebuild() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("loop.wav");
        crate::project_io::tests::write_wav(&wav);
        let ctx = egui::Context::default();
        let mut p = Project::demo();
        crate::import::import_audio(&mut p, &wav, &ctx).unwrap();
        let before = audio_layout(&p);
        assert_eq!(before.clips.len(), 1);

        // MIDI edits and mixer moves keep the streamed audio.
        p.tracks[0].regions[0].notes[0].pitch += 1;
        p.tracks[0].regions[0].start_bar += 1.0;
        p.tracks[1].volume_db = -12.0;
        assert_eq!(audio_layout(&p), before);

        // Moving or muting the audio region, or adding a track, does not.
        let audio = p.tracks.len() - 1;
        p.tracks[audio].regions[0].start_bar += 1.0;
        assert_ne!(audio_layout(&p), before);
        p.tracks[audio].regions[0].start_bar -= 1.0;
        p.tracks[audio].regions[0].params.mute = true;
        assert_ne!(audio_layout(&p), before);
        p.tracks[audio].regions[0].params.mute = false;
        // Nor do gain, fades or reverse, which a clip gets when it starts streaming.
        for edit in [
            |r: &mut RegionParams| r.gain_db = -6.0,
            |r: &mut RegionParams| r.fade_out = 1.0,
            |r: &mut RegionParams| r.reverse = true,
        ] {
            let mut q = Project::demo();
            q.tracks = p.tracks.clone();
            let before = audio_layout(&q);
            edit(&mut q.tracks[audio].regions[0].params);
            assert_ne!(audio_layout(&q), before);
        }
        p.tracks.push(p.tracks[0].clone());
        assert_ne!(audio_layout(&p), before);
    }

    #[test]
    fn record_with_count_in_clicks_one_bar_of_the_signature() {
        let mut p = Project::empty();
        assert!(matches!(start_command(&p), Command::Play), "not recording");
        p.recording = true;
        p.count_in = false;
        assert!(matches!(start_command(&p), Command::Play), "count-in off");
        p.count_in = true;
        p.sig = (6, 8);
        match start_command(&p) {
            Command::CountIn {
                clicks,
                beats_per_click,
            } => assert_eq!((clicks, beats_per_click), (6, 0.5)),
            _ => panic!("no count-in"),
        }
        // Two bars of count-in: twice the clicks.
        p.count_in_bars = 2;
        match start_command(&p) {
            Command::CountIn { clicks, .. } => assert_eq!(clicks, 12),
            _ => panic!("no count-in"),
        }
    }

    #[test]
    fn the_i_button_makes_a_monitor_of_the_tracks_input() {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tracks.push(Track::new("Keys", TrackKind::Instrument));
        p.tracks.push(Track::new("Vox", TrackKind::Audio));
        p.tracks[0].monitor = true;
        assert!(monitors_of(&p).is_empty(), "audio tracks only");
        p.tracks[1].monitor = true;
        p.tracks[1].input = InputSource::Stereo(2);
        assert_eq!(
            monitors_of(&p),
            vec![MonitorTrack {
                track: 1,
                channel: 2,
                stereo: true
            }]
        );
    }

    #[test]
    fn the_route_carries_the_tracks_channel_format() {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tracks.push(Track::new("Vox", TrackKind::Audio));
        assert_eq!(
            route_of(&p, 0).format,
            prowave_engine::ChannelFormat::Stereo,
            "a track with no format is stereo"
        );
        p.tracks[0].format = Some(prowave_engine::ChannelFormat::Mono);
        assert_eq!(
            route_of(&p, 0).format,
            prowave_engine::ChannelFormat::Mono,
            "the route follows the strip"
        );
    }

    #[test]
    fn a_track_and_an_aux_can_play_into_a_bus_but_an_aux_cannot_send() {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tracks.push(Track::new("Vox", TrackKind::Audio));
        p.tracks.push(Track::new("Aux 1", TrackKind::Aux));
        p.tracks[0].output = 3;
        p.tracks[1].output = 3;
        // An Aux may play into another bus (Logic's nested bus / stem bus); the engine orders
        // the Aux strips by that dependency.
        assert_eq!(route_of(&p, 0).output, 3);
        assert_eq!(route_of(&p, 1).output, 3);
        // It still does not send: a loop through the buses would never end.
        p.tracks[1].sends.push(crate::model::SendSlot {
            bus: Some(1),
            level: 0.5,
            pre: false,
        });
        assert!(!route_of(&p, 1).has_sends());
    }

    #[test]
    fn a_soundfont_that_cannot_be_read_gives_no_player() {
        let sf = SoundFontUse {
            path: "/nonexistent/prowave-missing.sf2".into(),
            bank: 0,
            program: 0,
        };
        assert!(soundfont_player(&sf, 48_000.0).is_err());
    }

    /// The General MIDI SoundFont named by `PROWAVE_TEST_SF2`, if set (it is not in the repo).
    #[test]
    fn a_soundfont_file_gives_a_player_for_its_preset() {
        let Ok(path) = std::env::var("PROWAVE_TEST_SF2") else {
            return;
        };
        let sf = SoundFontUse {
            path,
            bank: 0,
            program: 0,
        };
        assert!(soundfont_player(&sf, 48_000.0).is_ok());
    }

    #[test]
    fn a_different_impulse_response_file_is_a_different_response_for_the_jobs() {
        let mut a = Insert::new(prowave_engine::FxKind::Reverb);
        let b = a;
        assert_eq!(ir_key(&a), ir_key(&b));
        a.ir_file = Some(crate::ir_files::intern(std::path::Path::new("/irs/a.wav")));
        assert_ne!(ir_key(&a), ir_key(&b));
        let mut c = a;
        c.ir_file = Some(crate::ir_files::intern(std::path::Path::new("/irs/c.wav")));
        assert_ne!(ir_key(&a), ir_key(&c));
        // The mix (Dry, Wet) is not part of the response.
        let mut d = a;
        d.params[prowave_engine::sd::WET] = -20.0;
        assert_eq!(ir_key(&a), ir_key(&d));
    }

    // ---------------------------------------------------------------- non-destructive trim

    /// 2 s of 44.1 kHz mono 440 Hz sine at amplitude 0.5, written as a WAV in `dir`.
    fn sine_wav(dir: &std::path::Path) -> std::path::PathBuf {
        let path = dir.join("tone.wav");
        let rate = 44_100u32;
        let frames = rate * 2;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + frames * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes()); // PCM
        b.extend_from_slice(&1u16.to_le_bytes()); // mono
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(frames * 2).to_le_bytes());
        for i in 0..frames {
            let s = (i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.5;
            b.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(&path, b).unwrap();
        path
    }

    /// A project with one audio track whose region plays `dir/tone.wav` from bar 1, two bars
    /// long (four seconds at 120 BPM, so the two-second file is not cut off by the region).
    fn audio_project(dir: &std::path::Path) -> Project {
        use crate::model::{AudioRegion, RegionParams};
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        let t = p.add_track(TrackKind::Audio);
        let file = prowave_engine::AudioFile::open(sine_wav(dir)).unwrap();
        p.tracks[t].regions.push(Region {
            name: "tone".into(),
            start_bar: 1.0,
            len_bars: 2.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(AudioRegion::whole(file, Default::default())),
            params: RegionParams::default(),
            generated: None,
        });
        p
    }

    /// Applies the same non-destructive start trim the Smart Tool makes: the region starts at
    /// `to_beat` while its content stays on the timeline.
    fn trim_start_to(p: &mut Project, from_beat: f64, to_beat: f64) {
        let region = &p.tracks[0].regions[0];
        let offset0 = region.audio.as_ref().unwrap().content_offset;
        let trim = crate::region_edit::audio_start_trim(p, region, from_beat, offset0, to_beat);
        let start_bar = p.beats_to_bar(trim.start_beat) as f32 + 1.0;
        let end_bar = p.beats_to_bar(p.region_end_beats(&p.tracks[0].regions[0])) as f32;
        let region = &mut p.tracks[0].regions[0];
        region.start_bar = start_bar;
        region.len_bars = end_bar - (start_bar - 1.0);
        region.audio.as_mut().unwrap().content_offset = trim.content_offset;
        p.song_rev += 1;
    }

    const OUT_RATE: u32 = 48_000;

    /// Renders the project's audio regions offline through the real streaming engine (no sound
    /// card) and returns the left channel, `secs` of it. The command sequence is the app's:
    /// the song with its streamed clips, the tempo map, and play from the start.
    fn render_audio(p: &Project, secs: f64) -> Vec<f32> {
        use prowave_engine::{DiskThread, EngineCore, Shared, RING_BLOCKS_MAX};
        let disk = DiskThread::spawn();
        let map = p.tempo_map();
        let clips: Vec<prowave_engine::AudioClip> = playing_regions(p)
            .filter_map(|(track, t, r, origin)| {
                let file = &r.audio.as_ref()?.file;
                Some(disk.stream_span_with_ring(
                    file,
                    OUT_RATE,
                    track,
                    origin,
                    clip_edit(p, t, r),
                    RING_BLOCKS_MAX,
                    audio_span_in(&map, p, r)?,
                ))
            })
            .collect();
        let (mut tx, rx) = rtrb::RingBuffer::<Command>::new(64);
        let (gtx, _grx) = rtrb::RingBuffer::new(8);
        let shared = std::sync::Arc::new(Shared::new());
        let mut core = EngineCore::new(OUT_RATE, rx, gtx, shared.clone());
        let _ = core.take_state_reader();
        let song = Song::new(song_notes(p), track_mixes(p)).with_clips(clips);
        for cmd in [
            Command::SetSong(Box::new(song)),
            Command::SetTempoMap(Box::new(p.tempo_map())),
            Command::SetPosition { beat: 0.0 },
        ] {
            assert!(tx.push(cmd).is_ok());
        }
        // Let the disk thread fill the rings before the transport starts (as the app's
        // read-ahead does), then play in real time so it keeps up.
        let mut buf = [0f32; 512 * 2];
        for _ in 0..2 {
            core.process(&mut buf);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut left = Vec::new();
        let began = std::time::Instant::now();
        assert!(tx.push(Command::Play).is_ok());
        for _ in 0..((secs * OUT_RATE as f64) / 512.0).ceil() as usize {
            core.process(&mut buf);
            left.extend(buf.iter().step_by(2).copied());
            let deadline =
                began + std::time::Duration::from_secs_f64(left.len() as f64 / f64::from(OUT_RATE));
            std::thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
        }
        left
    }

    // ------------------------------------------------------------------ bounce through the new DSP

    /// 1 s of 48 kHz mono with one sample of 0.25 at frame 0 and silence after it: the
    /// sharpest probe of where a chain puts the sound, and where a bounce finds it.
    fn impulse_wav(dir: &std::path::Path) -> std::path::PathBuf {
        let path = dir.join("impulse.wav");
        let rate = 48_000u32;
        let frames = rate;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + frames * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes()); // PCM
        b.extend_from_slice(&1u16.to_le_bytes()); // mono
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(frames * 2).to_le_bytes());
        for i in 0..frames {
            let s: i16 = if i == 0 { 8_192 } else { 0 };
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(&path, b).unwrap();
        path
    }

    /// `tracks` audio tracks, each playing the same impulse from bar 1.
    fn impulse_project(dir: &std::path::Path, tracks: usize) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        for _ in 0..tracks {
            let file = prowave_engine::AudioFile::open(impulse_wav(dir)).unwrap();
            let t = p.add_track(TrackKind::Audio);
            p.tracks[t].regions.push(Region {
                name: "impulse".into(),
                start_bar: 1.0,
                len_bars: 2.0,
                notes: Vec::new(),
                controls: Vec::new(),
                folder: None,
                audio: Some(AudioRegion::whole(file, Default::default())),
                params: RegionParams::default(),
                generated: None,
            });
        }
        p
    }

    /// The inserted unit the queue's proof uses: the delivered FET 76, the Tube EQ, and the
    /// Graphic EQ switched to Linear Phase — a saturating port with 4x oversampling, the
    /// Tube EQ's own 6-sample design, and the 4 096-tap FIR.
    fn the_new_dsp_chain() -> Vec<Insert> {
        let mut graphic = Insert::new(prowave_engine::FxKind::GraphicEq);
        graphic.params[prowave_engine::eq::GRAPHIC_LINEAR_PHASE] = 1.0;
        vec![
            Insert::new(prowave_engine::FxKind::Fet76),
            Insert::new(prowave_engine::FxKind::PultEq),
            graphic,
        ]
    }

    /// Renders `p` offline the way the app plays and the bounce records it: the project's
    /// insert chains and the app's PDC plan, then a capture sink on the master exactly as
    /// `bounce::Bounce::start` sets one. Returns the master's left channel and what the
    /// capture ring received.
    fn render_captured(p: &Project, secs: f64) -> (Vec<f32>, Vec<f32>) {
        use prowave_engine::{CaptureSink, DiskThread, EngineCore, Pdc, Shared, RING_BLOCKS_MAX};
        use std::sync::atomic::{AtomicU64, Ordering};
        let disk = DiskThread::spawn();
        let map = p.tempo_map();
        let clips: Vec<prowave_engine::AudioClip> = playing_regions(p)
            .filter_map(|(track, t, r, origin)| {
                let file = &r.audio.as_ref()?.file;
                Some(disk.stream_span_with_ring(
                    file,
                    OUT_RATE,
                    track,
                    origin,
                    clip_edit(p, t, r),
                    RING_BLOCKS_MAX,
                    audio_span_in(&map, p, r)?,
                ))
            })
            .collect();
        let (mut tx, rx) = rtrb::RingBuffer::<Command>::new(64);
        let (gtx, mut grx) = rtrb::RingBuffer::new(64);
        let shared = std::sync::Arc::new(Shared::new());
        let mut core = EngineCore::new(OUT_RATE, rx, gtx, shared);
        let _ = core.take_state_reader();
        let song = Song::new(song_notes(p), track_mixes(p)).with_clips(clips);
        let mut commands = vec![
            Command::SetSong(Box::new(song)),
            Command::SetTempoMap(Box::new(map)),
            Command::SetPosition { beat: 0.0 },
        ];
        for (i, t) in p.tracks.iter().enumerate() {
            if !t.inserts.is_empty() {
                commands.push(Command::SetInserts {
                    track: i as u16,
                    chain: chain_of(&t.inserts, OUT_RATE as f32),
                });
            }
        }
        // The component's own numbers are the ones PDC works from (`Chain::latency`), so
        // handing the whole project's effects over at once is the app's path, not a test path.
        for (i, (before, after)) in pdc_plan(p, OUT_RATE as f32).into_iter().enumerate() {
            if (before, after) != (0, 0) {
                commands.push(Command::SetPdc {
                    track: i as u16,
                    pdc: Box::new(Pdc::new(before, after)),
                });
            }
        }
        for cmd in commands {
            assert!(tx.push(cmd).is_ok());
        }
        // Let the disk thread fill the rings before the transport starts, as the app's
        // read-ahead does.
        let mut buf = [0f32; 512 * 2];
        for _ in 0..2 {
            core.process(&mut buf);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (frames, mut received) = rtrb::RingBuffer::<[f32; 2]>::new(65_536);
        let dropped = std::sync::Arc::new(AtomicU64::new(0));
        assert!(tx
            .push(Command::SetCapture(Some(CaptureSink {
                frames,
                dropped: dropped.clone(),
            })))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut master = Vec::new();
        let mut captured = Vec::new();
        for _ in 0..((secs * f64::from(OUT_RATE)) / 512.0).ceil() as usize {
            core.process(&mut buf);
            master.extend(buf.iter().step_by(2).copied());
            while let Ok(frame) = received.pop() {
                captured.push(frame[0]);
            }
            while grx.pop().is_ok() {}
        }
        assert_eq!(
            dropped.load(Ordering::Relaxed),
            0,
            "the capture ring lost frames"
        );
        (master, captured)
    }

    /// The sample with the largest magnitude in `x`.
    fn peak_at(x: &[f32]) -> usize {
        x.iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    #[test]
    fn a_bounce_captures_the_master_and_the_new_units_delay_exactly_what_pdc_reports() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = impulse_project(dir.path(), 1);
        p.tracks[0].inserts = the_new_dsp_chain();
        let reported = latency_of_with(&p.tracks[0], OUT_RATE as f32, PLUGIN_BLOCK);
        assert!(
            reported >= 2048, // the Linear Phase FIR's half length
            "the chain looks ahead by the FIR and both oversamplers: {reported}"
        );
        let (master, captured) = render_captured(&p, 0.5);
        assert_eq!(
            captured, master,
            "what a bounce writes is the master frame for frame"
        );
        let at = peak_at(&captured);
        assert!(
            (at as isize - reported as isize).abs() <= 1,
            "the impulse came out at {at}, the app reports {reported} samples of latency"
        );
    }

    #[test]
    fn delay_compensation_lines_a_clean_track_up_with_the_new_units() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = impulse_project(dir.path(), 2);
        p.tracks[0].inserts = the_new_dsp_chain();
        let reported = latency_of_with(&p.tracks[0], OUT_RATE as f32, PLUGIN_BLOCK);

        // The chain alone.
        let (wet, _) = render_captured(&p, 0.5);
        // The clean track alone; track 0 is muted, so the PDC plan is the same one.
        p.tracks[0].mute = true;
        let (dry, _) = render_captured(&p, 0.5);
        let (both, _) = {
            p.tracks[0].mute = false;
            render_captured(&p, 0.5)
        };

        let wet_at = peak_at(&wet);
        let dry_at = peak_at(&dry);
        assert_eq!(
            wet_at, reported,
            "the chain's own delay is what the app reports"
        );
        assert_eq!(
            dry_at, reported,
            "the clean strip waits for the chain, the length PDC gave it"
        );
        assert_eq!(peak_at(&both), reported, "the mix lands on one sample");
    }

    #[test]
    fn a_disabled_insert_passes_the_sound_and_takes_no_latency() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = impulse_project(dir.path(), 1);
        // What the strip makes with no effects at all.
        let clean = render_captured(&p, 0.5).0;

        // Q17: disabled, the chain holds a pass-through instead of the units, and PDC has
        // nothing to make up.
        p.tracks[0].inserts = the_new_dsp_chain();
        for insert in &mut p.tracks[0].inserts {
            insert.disabled = true;
        }
        assert_eq!(
            latency_of_with(&p.tracks[0], OUT_RATE as f32, PLUGIN_BLOCK),
            0,
            "a disabled insert delays nothing"
        );
        let disabled = render_captured(&p, 0.5).0;
        assert_eq!(
            disabled, clean,
            "the sound is exactly what the strip makes with no effects at all"
        );
    }

    #[test]
    fn enabling_a_disabled_insert_brings_the_units_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = impulse_project(dir.path(), 1);
        p.tracks[0].inserts = the_new_dsp_chain();
        let running = render_captured(&p, 0.5).0;
        for insert in &mut p.tracks[0].inserts {
            insert.disabled = true;
        }
        let _ = render_captured(&p, 0.5);
        for insert in &mut p.tracks[0].inserts {
            insert.disabled = false;
        }
        let again = render_captured(&p, 0.5).0;
        assert_eq!(again, running, "enabling runs the same units, sample for sample");
    }

    #[test]
    fn a_trimmed_audio_region_plays_the_remaining_audio_from_the_right_sample() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = audio_project(dir.path());
        let whole = render_audio(&p, 0.9);
        // One beat in at 120 BPM is half a second: 22 050 frames of the 44.1 kHz file.
        trim_start_to(&mut p, 0.0, 1.0);
        let trimmed = render_audio(&p, 0.9);
        let skip = (0.5 * f64::from(OUT_RATE)) as usize; // the region now starts at 0.5 s
        assert!(
            trimmed[..skip].iter().all(|x| *x == 0.0),
            "nothing plays before the new start"
        );
        // From the new start on, the region plays exactly what it played at the same place on
        // the timeline before the trim: the remaining audio, from the right sample.
        let start = skip + 2400; // 50 ms in, past the exact edge
        let end = skip + 9600; // 200 ms of audio
        for i in start..end {
            assert!(
                (trimmed[i] - whole[i]).abs() < 1e-4,
                "frame {i}: {} vs {}",
                trimmed[i],
                whole[i]
            );
        }
        assert!(
            trimmed[start..end].iter().any(|x| x.abs() > 0.1),
            "the trimmed region is not silent"
        );
    }

    #[test]
    fn a_trim_out_and_back_renders_the_same_audio_samples() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = audio_project(dir.path());
        let before = render_audio(&p, 0.6);
        // Trim the start 1/2 beat in, then drag it back: the same audio samples must come out.
        trim_start_to(&mut p, 0.0, 0.5);
        let mid = render_audio(&p, 0.6);
        assert_ne!(before, mid, "the trim changed the sound");
        trim_start_to(&mut p, 0.5, 0.0);
        assert_eq!(
            p.tracks[0].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .content_offset,
            0
        );
        let after = render_audio(&p, 0.6);
        assert_eq!(before, after, "trimming out and back is null");
    }

    /// Ends region 0 of track 0 at `end_beat` the way the Smart Tool's end trim does: the region
    /// is shorter, the recording is untouched (so dragging the end back out reveals it again).
    fn trim_end_to(p: &mut Project, end_beat: f64) {
        let start_bar = p.tracks[0].regions[0].start_bar;
        let end_bar = p.beats_to_bar(end_beat) as f32;
        p.tracks[0].regions[0].len_bars = (end_bar - (start_bar - 1.0)).max(1.0 / 64.0);
        p.song_rev += 1;
    }

    /// Renders 1.5 s of the project plus a whole-region reference, cuts the region's end, and
    /// checks three things: the kept audio is the same samples as before the cut, the removed
    /// audio is silent, and dragging the end back out restores the original rendering.
    #[test]
    fn a_trimmed_end_audio_region_goes_silent_where_it_was_cut() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = audio_project(dir.path());
        // A one-bar region at 120 BPM is two seconds, as long as the file: it plays it all.
        p.tracks[0].regions[0].len_bars = 1.0;
        let whole = render_audio(&p, 1.5);
        let edge = OUT_RATE as usize; // the cut will be one second in
        assert!(
            whole[..(1.4 * f64::from(OUT_RATE)) as usize]
                .iter()
                .any(|x| x.abs() > 0.1),
            "the whole region sounds"
        );
        // Cut the end in to half a bar: one second at 120 BPM. The second second is removed.
        trim_end_to(&mut p, 2.0);
        let trimmed = render_audio(&p, 1.5);
        let keep = (0.05 * f64::from(OUT_RATE)) as usize..edge - 2400; // 50 ms..0.95 s
        for i in keep {
            assert!(
                (trimmed[i] - whole[i]).abs() < 1e-4,
                "kept frame {i}: {} vs {}",
                trimmed[i],
                whole[i]
            );
        }
        assert!(
            trimmed[..edge / 2].iter().any(|x| x.abs() > 0.1),
            "the kept audio still sounds"
        );
        let after = edge + 2400..(1.4 * f64::from(OUT_RATE)) as usize; // 1.05..1.4 s
        assert!(
            trimmed[after.clone()].iter().all(|x| *x == 0.0),
            "the removed audio must be silent, heard {}",
            trimmed[after].iter().filter(|x| **x != 0.0).count()
        );
        // Dragging the end back out is non-destructive: exactly the samples as before the cut.
        trim_end_to(&mut p, 4.0);
        assert_eq!(
            whole,
            render_audio(&p, 1.5),
            "the end trim is undone by dragging it back"
        );
    }

    /// The part of its file an audio region streams follows the region's own length: an end
    /// trim shortens the stream (and reversing runs the same part backwards, so an end trim
    /// hides the part's first frames), and a region longer than its file streams the file.
    #[test]
    fn the_streamed_span_follows_the_regions_end() {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        let t = p.add_track(TrackKind::Audio);
        let file = prowave_engine::AudioFile {
            path: "tone.wav".into(),
            sample_rate: 44_100,
            frames: 88_200, // 2 s: one bar at 120 BPM
            channels: 2,
        };
        p.tracks[t].regions.push(Region {
            name: "tone".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(crate::model::AudioRegion::whole(file, Default::default())),
            params: crate::model::RegionParams::default(),
            generated: None,
        });
        let span = |p: &Project| audio_span_in(&p.tempo_map(), p, &p.tracks[t].regions[0]);
        assert_eq!(span(&p), Some(prowave_engine::FileSpan::default()));
        // Half a bar: one second of the two-second file streams, and the end trim can be undone.
        p.tracks[t].regions[0].len_bars = 0.5;
        assert_eq!(
            span(&p),
            Some(prowave_engine::FileSpan {
                start: 0,
                len: Some(44_100)
            })
        );
        p.tracks[t].regions[0].len_bars = 1.0;
        assert_eq!(span(&p), Some(prowave_engine::FileSpan::default()));
        // A region longer than its file plays the file (the region's silent tail is not audio).
        p.tracks[t].regions[0].len_bars = 2.0;
        assert_eq!(span(&p), Some(prowave_engine::FileSpan::default()));
        // Reversed, the same part runs backwards: a shortened end hides the part's first frames,
        // so its playback still begins at the file's last frame.
        p.tracks[t].regions[0].len_bars = 0.5;
        p.tracks[t].regions[0].params.reverse = true;
        assert_eq!(
            span(&p),
            Some(prowave_engine::FileSpan {
                start: 44_100,
                len: Some(44_100)
            })
        );
    }

    #[test]
    fn deleting_a_slice_of_audio_goes_silent_where_it_was_cut() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = audio_project(dir.path());
        p.tracks[0].regions[0].len_bars = 1.0; // the two-second file fills the region
        let whole = render_audio(&p, 1.5);
        // Slice at beat 2 (one second in) and delete the right piece: the Smart Tool's slice
        // and Delete.
        let mut v = crate::tracks_area::TracksView::default();
        p.position_beats = 2.0;
        let right = crate::region_edit::split_at(&mut p, 0, 0, 2.0).expect("the slice");
        v.select_only(0, right);
        crate::tracks_area::delete_selected(&mut p, &mut v);
        assert_eq!(p.tracks[0].regions.len(), 1, "the piece is gone");
        let cut = render_audio(&p, 1.5);
        let edge = OUT_RATE as usize; // the cut is one second in
        for i in (0.05 * f64::from(OUT_RATE)) as usize..edge - 2400 {
            assert!(
                (cut[i] - whole[i]).abs() < 1e-4,
                "kept frame {i}: {} vs {}",
                cut[i],
                whole[i]
            );
        }
        assert!(
            cut[edge + 2400..(1.4 * f64::from(OUT_RATE)) as usize]
                .iter()
                .all(|x| *x == 0.0),
            "the deleted piece must be silent"
        );
    }

    /// Removes the content offset field from a saved project's JSON, as a project file written
    /// before the field existed has it.
    fn strip_audio_offset_field(path: &std::path::Path) {
        use std::io::{Read, Write};
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).unwrap();
            let name = entry
                .enclosed_name()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            entries.push((name, data));
        }
        drop(archive);
        let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, mut data) in entries {
            if name == prowave_project::PROJECT_JSON {
                let text = String::from_utf8(data).unwrap();
                assert!(text.contains("\"audio_offset\": 0"));
                data = text
                    .replace(", \"audio_offset\": 0", "")
                    .replace(",\"audio_offset\": 0", "")
                    .into_bytes();
            }
            writer.start_file(name, options).unwrap();
            writer.write_all(&data).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn a_project_saved_before_the_content_offset_renders_identical() {
        let dir = tempfile::tempdir().unwrap();
        let p = audio_project(dir.path());
        let before = render_audio(&p, 0.5);
        let path = crate::project_io::save_project(&p, &dir.path().join("song")).unwrap();
        strip_audio_offset_field(&path);
        let (old, warnings) =
            crate::project_io::open_project(&path, &egui::Context::default()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            old.tracks[0].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .content_offset,
            0,
            "an old file has no offset: the whole part plays"
        );
        assert_eq!(
            old.tracks[0].regions[0].audio_span(),
            p.tracks[0].regions[0].audio_span()
        );
        let after = render_audio(&old, 0.5);
        assert_eq!(before, after, "an old project renders the same samples");
    }

    #[test]
    fn the_live_tracks_are_the_armed_selected_monitored_and_editor_ones() {
        let mut p = Project::empty();
        let a = p.add_track(TrackKind::Audio);
        let b = p.add_track(TrackKind::Audio);
        let c = p.add_track(TrackKind::Audio);
        let d = p.add_track(TrackKind::Audio);
        p.selected_track = a;
        assert!(is_live(&live_mask_of(&p, None), a));
        // Armed, monitored, and the editor's track are live too; a plain track is not.
        p.tracks[b].rec = true;
        p.tracks[c].monitor = true;
        let mask = live_mask_of(&p, Some(d));
        for t in [a, b, c, d] {
            assert!(is_live(&mask, t), "track {t} is live");
        }
        assert!(
            !is_live(&mask, p.tracks.len()),
            "past the end is never live"
        );
        // A selection change moves the live track with it; the armed track stays live.
        p.selected_track = b;
        let mask = live_mask_of(&p, None);
        assert!(is_live(&mask, b), "selected");
        assert!(is_live(&mask, c), "monitored");
        assert!(!is_live(&mask, a), "no longer selected, never armed");
    }

    #[test]
    fn a_live_hosted_chain_is_made_up_for_by_the_callback_not_the_plugin_block() {
        let sr = 48_000.0;
        let mut p = Project::empty();
        let live = p.add_track(TrackKind::Audio);
        let other = p.add_track(TrackKind::Audio);
        // A hosted plug-in with no own latency: its strip is exactly one block late. (The rack
        // has no such plug-in in a test, so its reported latency is 0.)
        p.tracks[live].inserts = vec![crate::model::Insert::new_hosted(999)];
        // A background slot renders ahead: two blocks (`slot_delay`).
        let bg = prowave_engine::slot_delay(PLUGIN_BLOCK);
        assert_eq!(latency_of_with(&p.tracks[live], sr, PLUGIN_BLOCK), bg);
        assert_eq!(latency_of_with(&p.tracks[live], sr, 128), 128);
        // Background project: the hosted chain sets the latency, the others wait for it.
        let plain = pdc_plan(&p, sr);
        assert_eq!(plain[live], (0, 0));
        assert_eq!(plain[other].0, bg);
        // The track is live now: its chain is one callback late, so the other strips wait for
        // 128 samples instead of a whole plug-in block. The live track itself still waits for
        // nothing: the live buffer adds no latency on top of what the chain already needs.
        let mut mask = [0u64; LIVE_TRACK_WORDS];
        mask[live / 64] |= 1 << (live % 64);
        let plan = pdc_plan_with(&p, sr, &mask, 128);
        assert_eq!(plan[live], (0, 0));
        assert_eq!(plan[other], (128, 0));
        // A background track's hosted chain is not affected by somebody else being live.
        p.tracks[other].inserts = vec![crate::model::Insert::new_hosted(998)];
        let plan = pdc_plan_with(&p, sr, &mask, 128);
        assert_eq!(
            latency_of_with(&p.tracks[other], sr, PLUGIN_BLOCK),
            bg,
            "a background hosted chain keeps its block"
        );
        // Both chains are hosted: the live one is 128 late, the background one two blocks, so
        // the live strip waits the difference and the background one nothing.
        assert_eq!(plan[live], (bg - 128, 0));
        assert_eq!(plan[other], (0, 0));
    }
}


#[cfg(test)]
mod q27_tests {
    use super::*;

    /// Q27: "No Input" only takes the interface away; the strip's effects chain is still built
    /// and still plays.
    #[test]
    fn an_inputless_strip_keeps_its_effects_chain() {
        let mut t = Track::new("Stem", TrackKind::Audio);
        t.input = InputSource::None;
        t.inserts = vec![crate::model::Insert::new(prowave_engine::FxKind::ChannelEq)];
        let (_, out) = prowave_engine::FxKind::ChannelEq.io_gains();
        t.inserts[0].params[out.unwrap()] = 6.0;
        let mut chain = chain_of(&t.inserts, 48_000.0);
        let (l, _) = chain.process(0.1, 0.1);
        assert!(
            (l - 0.2).abs() < 0.02,
            "the inputless strip's EQ still processed the signal: {l}"
        );
    }
}
