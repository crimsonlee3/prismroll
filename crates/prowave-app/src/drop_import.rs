//! What an audio file dropped in the Tracks area becomes.
//!
//! Since Logic Pro 10.5, dropping an audio file on a software-instrument track loads it into
//! that track's Quick Sampler, and Logic asks which way to take it in: **Optimized** analyses
//! the content, optimizes its tuning and loudness, searches for loop points and cuts silence;
//! **Original** uses the original tuning, loudness, looping and length of the content. Those two
//! names and descriptions are Logic's own (Logic Pro User Guide, "Insert an instrument plug-in
//! on a track using drag and drop" and "Add content to Logic Pro Quick Sampler"). Nothing is
//! loaded, and the track keeps its instrument, until one is chosen; Cancel leaves it alone.
//!
//! A drop anywhere else, or on a track that is not a software instrument, keeps the old
//! behaviour: the file is imported as audio, or as MIDI tracks for a `.mid`.
use crate::drag_drop::DropTarget;
use crate::i18n::{tr, trf};
use crate::model::{Project, QuickMode, TrackKind};
use crate::sampler_load::SamplerSource;
use crate::UiState;
use egui::{vec2, Align, Align2, Color32, Layout, Margin, RichText, Stroke};
use std::path::{Path, PathBuf};

/// What a drop does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// The track under the pointer is a software instrument and the file is audio: ask, leaving
    /// the track as it was until the question is answered.
    Ask { track: usize },
    /// Import it the ordinary way (an audio track, or MIDI tracks for a `.mid`).
    Import,
}

/// The question a drop asks, kept in [`UiState`] while the dialog is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickSamplerAsk {
    pub path: PathBuf,
    pub track: usize,
}

impl QuickSamplerAsk {
    pub fn new(path: impl Into<PathBuf>, track: usize) -> Self {
        Self {
            path: path.into(),
            track,
        }
    }
}

/// The two ways Logic takes a sample in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickChoice {
    Optimized,
    Original,
}

/// The two independent answers of the import question (Q21).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportOptions {
    /// Time-stretch the audio to the project's tempo.
    pub stretch: bool,
    /// Convert the audio to the project's sample rate.
    pub convert: bool,
}

/// The import question, kept in [`UiState`] while its dialog is open (Q21): the files of one
/// drop, where they will land, and what the question found out about them.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportAsk {
    pub paths: Vec<PathBuf>,
    pub target: Option<DropTarget>,
    pub session_rate: u32,
    pub project_bpm: f64,
    /// Whether the drop contains a file each choice would change.
    pub stretch_applies: bool,
    pub convert_applies: bool,
    /// The answers the dialog starts from (the remembered ones). Edited in place while the
    /// dialog is open, and written back every frame, so a click on a box sticks.
    pub options: ImportOptions,
    /// "Don't Ask Again", as the dialog has it now (persisted with the dialog, not with a frame).
    pub dont_ask: bool,
    /// The first audio file's numbers, for the dialog's line.
    pub file_rate: u32,
    pub file_bpm: Option<f64>,
}

/// The remembered answers, used when the question is turned off ("Don't Ask Again").
pub fn remembered_options() -> ImportOptions {
    ImportOptions {
        stretch: crate::view_prefs::import_stretch(),
        convert: crate::view_prefs::import_convert(),
    }
}

/// Q24: a drop of several audio files opens the stem import screen before anything lands. A
/// single file, or a mixed set (MIDI and audio), keeps the old import path. Returns whether the
/// screen opened; the caller then does not start the import. `slot` is `UiState::stem_import`,
/// taken separately so a caller already borrowing another `UiState` field can still call this.
pub fn open_stem_set(
    paths: &[PathBuf],
    target: Option<DropTarget>,
    session_rate: u32,
    slot: &mut Option<crate::stem_import::StemImport>,
) -> bool {
    crate::stem_import::open(paths, target, session_rate, slot)
}

/// The question a drop of audio files raises, or `None` when nothing would change or the user
/// asked not to be asked again. Inspects the audio files of `paths`; a file that cannot be
/// opened is left to [`import`] to name.
pub fn begin(
    p: &Project,
    paths: &[PathBuf],
    target: Option<DropTarget>,
    session_rate: u32,
) -> Option<ImportAsk> {
    if paths.is_empty() || !crate::view_prefs::import_ask() {
        return None;
    }
    let project_bpm = f64::from(p.tempo);
    let mut stretch_applies = false;
    let mut convert_applies = false;
    let mut first: Option<(u32, Option<f64>)> = None;
    for path in paths.iter().filter(|p| crate::import::is_audio_path(p)) {
        let Ok(ins) = crate::import_convert::inspect(path, session_rate, project_bpm) else {
            continue;
        };
        first.get_or_insert((ins.file_rate, ins.file_bpm));
        stretch_applies |= ins.stretch_applies();
        convert_applies |= ins.convert_applies();
    }
    if !(stretch_applies || convert_applies) {
        return None;
    }
    let (file_rate, file_bpm) = first?;
    Some(ImportAsk {
        paths: paths.to_vec(),
        target,
        session_rate,
        project_bpm,
        stretch_applies,
        convert_applies,
        options: remembered_options(),
        dont_ask: false,
        file_rate,
        file_bpm,
    })
}

/// Carries out the import with the chosen answers: a file that is converted or stretched is
/// read through a copy at the project's sample rate (see [`crate::import_convert`]); a file that
/// cannot be prepared is named and left out, and the others still land.
pub fn import_with(
    p: &mut Project,
    paths: &[PathBuf],
    target: Option<DropTarget>,
    session_rate: u32,
    options: ImportOptions,
    ctx: &egui::Context,
) -> (String, Vec<(usize, usize)>) {
    let project_bpm = f64::from(p.tempo);
    let Some(cache) = crate::import_convert::cache_root() else {
        return import(p, paths, target, ctx);
    };
    let mut prepared = Vec::with_capacity(paths.len());
    let mut failed = Vec::new();
    for path in paths {
        if !crate::import::is_audio_path(path) {
            prepared.push(path.clone());
            continue;
        }
        match crate::import_convert::prepare(
            path,
            session_rate,
            project_bpm,
            options.stretch,
            options.convert,
            &cache,
        ) {
            Ok(out) => prepared.push(out),
            Err(e) => failed.push(format!(
                "{}: {e}",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("a file")
            )),
        }
    }
    let (mut status, select) = import(p, &prepared, target, ctx);
    if !failed.is_empty() {
        status = format!(
            "{status}; {}",
            trf("could not read {}", &[&failed.join(", ")])
        );
    }
    (status, select)
}

/// What the drop should do, given where it landed.
///
/// The Quick Sampler question is asked only for **one** audio file on a software-instrument
/// track. Several files are a stem set, and stems are audio tracks: asking once per file would
/// be wrong, and loading several samples into one track would not keep them aligned.
pub fn plan(p: &Project, paths: &[PathBuf], target: Option<DropTarget>) -> Plan {
    let [one] = paths else {
        return Plan::Import;
    };
    if !crate::import::is_audio_path(one) {
        return Plan::Import;
    }
    match target {
        Some(t) if quick_sampler_for(p, t.track, one).is_some() => Plan::Ask { track: t.track },
        _ => Plan::Import,
    }
}

/// The root key a sample dropped on track `ti` takes when nothing can be detected: a drum kit's
/// hits sit low on the keyboard, a melodic sample plays from middle C.
fn default_root(p: &Project, ti: usize) -> Option<u8> {
    Some(match p.tracks.get(ti)?.kind {
        TrackKind::Drummer => 36,
        TrackKind::Instrument => 60,
        _ => return None,
    })
}

/// A sample dropped on a software-instrument track becomes its Quick Sampler, played from one
/// root key; `None` for any other track, where the drop means "add an audio region" instead.
pub fn quick_sampler_for(p: &Project, ti: usize, path: &Path) -> Option<SamplerSource> {
    Some(source(path, default_root(p, ti)?, false))
}

/// Carries out a drop that does not ask. One file keeps the old rules: a MIDI file becomes
/// tracks, an audio file lands on the audio track under the pointer at the bar the preview
/// showed, or adds a track at the playhead when dropped over nothing. Several files are a stem
/// set: one new audio track each, **every region on the same bar**, in the order the files were
/// selected. A file that cannot be read is named and left out; the rest still land, and a
/// failed file never leaves a half-made track (the file is opened before its track is made).
///
/// Returns the status line and the regions to select.
pub fn import(
    p: &mut Project,
    paths: &[PathBuf],
    target: Option<DropTarget>,
    ctx: &egui::Context,
) -> (String, Vec<(usize, usize)>) {
    if let [one] = paths {
        let (status, select) = import_one(p, one, target, ctx);
        return (status, select.into_iter().collect());
    }
    import_many(p, paths, target, ctx)
}

/// One file: the drop rules from before multi-drag (see [`import`]).
fn import_one(
    p: &mut Project,
    path: &Path,
    target: Option<DropTarget>,
    ctx: &egui::Context,
) -> (String, Option<(usize, usize)>) {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("the file")
        .to_string();
    if crate::midi_file::is_midi_path(path) {
        return (
            match crate::midi_file::import_path(p, path) {
                Ok(n) => format!("added {n} tracks"),
                Err(e) => format!("cannot import: {e}"),
            },
            None,
        );
    }
    // Only an audio track takes the region at the bar; anywhere else grows a track, as before.
    let audio_target = target.filter(|t| {
        p.tracks
            .get(t.track)
            .is_some_and(|tr| tr.kind == TrackKind::Audio)
    });
    if let Some(t) = audio_target {
        // A stereo file on a mono strip is summed, and the status says so. The strip is not
        // rewritten on a drop: the route stays where the user put it (the button can change it).
        let mono_strip = p.tracks[t.track].channel_format()
            == Some(crate::channel_format::ChannelFormat::Mono);
        let stereo_file = prowave_engine::AudioFile::open(path)
            .ok()
            .is_some_and(|file| file.channels > 1);
        return match crate::import::place_audio_region(p, path, t.track, t.bar, ctx) {
            Ok(ri) => {
                let status = if mono_strip && stereo_file {
                    trf(
                        "{} is stereo; this mono track plays it summed. Switch the strip to Stereo to keep both channels.",
                        &[&name],
                    )
                } else {
                    trf("added {} at bar {}", &[&name, &t.bar])
                };
                (status, Some((t.track, ri)))
            }
            Err(e) => (trf("cannot import {}: {}", &[&name, &e]), None),
        };
    }
    match crate::import::import_audio(p, path, ctx) {
        Ok(()) => (
            tr("imported the audio file").to_string(),
            Some((p.tracks.len().saturating_sub(1), 0)),
        ),
        Err(e) => (trf("cannot import {}: {}", &[&name, &e]), None),
    }
}

/// Several files: one new audio track each, all regions on `target`'s bar (or the playhead's
/// when the drop was over nothing). MIDI files still make their own tracks; the status does
/// not claim a bar for them. See [`import`].
fn import_many(
    p: &mut Project,
    paths: &[PathBuf],
    target: Option<DropTarget>,
    ctx: &egui::Context,
) -> (String, Vec<(usize, usize)>) {
    let bar = target
        .map(|t| t.bar)
        .unwrap_or_else(|| p.beats_to_bar(p.position_beats).floor() as u32 + 1);
    let mut select = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut midi_tracks = 0usize;
    for path in paths {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("a file")
            .to_string();
        if crate::midi_file::is_midi_path(path) {
            match crate::midi_file::import_path(p, path) {
                Ok(n) => midi_tracks += n,
                Err(e) => failed.push(format!("{name}: {e}")),
            }
            continue;
        }
        if !crate::import::is_audio_path(path) {
            failed.push(name);
            continue;
        }
        match crate::import::import_audio_at(p, path, bar, ctx) {
            Ok(ti) => select.push((ti, 0)),
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    let added = select.len() + midi_tracks;
    let mut parts: Vec<String> = Vec::new();
    if added > 0 {
        parts.push(if midi_tracks == 0 {
            trf("added {} files at bar {}", &[&added, &bar])
        } else {
            trf("added {} files", &[&added])
        });
    }
    if !failed.is_empty() {
        parts.push(trf("could not read {}", &[&failed.join(", ")]));
    }
    let status = if parts.is_empty() {
        tr("Nothing was imported.").to_string()
    } else {
        parts.join("; ")
    };
    (status, select)
}

/// Draws the import question while it is open and carries out the answer. Returns whether the
/// project changed (so the caller records one undo step). The two answers are independent: a
/// file can be stretched without being converted, or converted without being stretched.
pub fn show_import_ask(ctx: &egui::Context, p: &mut Project, s: &mut UiState) -> bool {
    let Some(ask) = s.import_ask.clone() else {
        return false;
    };
    // The dialog's own state lives in `s.import_ask`. Starting a fresh copy of the options
    // every frame (and throwing the edits away) is what made the boxes impossible to uncheck:
    // the click toggled a local copy that the next frame replaced with the stored answer.
    let mut options = ask.options;
    let mut dont_ask = ask.dont_ask;
    let mut act = None;
    let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let name = match ask.paths.as_slice() {
        [one] => one
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("the file")
            .to_string(),
        many => trf("{} files", &[&many.len()]),
    };
    let width = 460.0;
    egui::Window::new(tr("Import Audio"))
        .id(egui::Id::unique("import_audio_ask"))
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .frame(
            egui::Frame::new()
                .fill(Color32::from_rgb(32, 35, 38))
                .stroke(Stroke::new(1.0, Color32::from_rgb(70, 70, 72)))
                .corner_radius(10)
                .inner_margin(Margin::same(16)),
        )
        .show(ctx, |ui| {
            ui.set_width(width - 32.0);
            ui.label(
                RichText::new(tr("Import Audio"))
                    .strong()
                    .size(15.0)
                    .color(Color32::WHITE),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(name.clone()).color(Color32::from_rgb(200, 204, 210)));
            ui.add_space(10.0);
            if ask.convert_applies {
                ui.label(
                    RichText::new(format!(
                        "{} Hz → {} Hz",
                        ask.file_rate, ask.session_rate
                    ))
                    .small()
                    .color(Color32::from_rgb(160, 166, 174)),
                );
                let r = ui.checkbox(&mut options.convert, tr("Convert to Project Sample Rate"));
            }
            if ask.stretch_applies {
                ui.label(
                    RichText::new(format!(
                        "{:.1} BPM → {:.1} BPM",
                        ask.file_bpm.unwrap_or(0.0),
                        ask.project_bpm
                    ))
                    .small()
                    .color(Color32::from_rgb(160, 166, 174)),
                );
                ui.checkbox(&mut options.stretch, tr("Stretch to Project Tempo"));
            }
            ui.add_space(6.0);
            ui.checkbox(&mut dont_ask, tr("Don't Ask Again"));
            ui.add_space(12.0);
            // A fixed-height row: a right-to-left layout that is handed the rest of the window
            // centres the buttons in *all* of it, so the content's measured height feeds the
            // window's height, which feeds the next frame's available height — the dialog grew
            // by 200 points after opening and slid under the pointer, so a click on a box could
            // miss it entirely.
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 26.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                let import = egui::Button::new(RichText::new(tr("Import")).color(Color32::WHITE))
                    .fill(Color32::from_rgb(20, 100, 220))
                    .corner_radius(5)
                    .min_size(vec2(90.0, 26.0));
                if ui.add(import).clicked() {
                    act = Some(true);
                }
                let cancel = egui::Button::new(
                    RichText::new(tr("Cancel")).color(Color32::WHITE),
                )
                .fill(Color32::from_rgb(84, 86, 90))
                .corner_radius(5)
                .min_size(vec2(90.0, 26.0));
                if ui.add(cancel).clicked() {
                    act = Some(false);
                }
                },
            );
        });
    // Whatever the user changed this frame is the dialog's answer from now on (and what the
    // next frame draws), so a box keeps the state it was clicked into.
    if let Some(stored) = s.import_ask.as_mut() {
        stored.options = options;
        stored.dont_ask = dont_ask;
    }
    if act == Some(true) {
        if dont_ask {
            crate::view_prefs::remember_import(options.stretch, options.convert);
        }
        let (status, select) = import_with(p, &ask.paths, ask.target, ask.session_rate, options, ctx);
        s.status = Some(status);
        if !select.is_empty() {
            s.tracks.select_many(&select);
        }
        s.import_ask = None;
        return true;
    }
    if act == Some(false) || cancel {
        s.import_ask = None;
        s.status = Some(tr("Nothing was changed.").to_string());
    }
    false
}

/// The Quick Sampler source for a file, at `root`, looping when `looped`.
fn source(path: &Path, root: u8, looped: bool) -> SamplerSource {
    SamplerSource::Audio {
        path: path.to_path_buf(),
        root,
        looped,
    }
}

/// Answers the question: Optimized or Original. Returns the line for the status bar. The track
/// is changed only when the answer can be carried out.
pub fn apply(p: &mut Project, ask: &QuickSamplerAsk, choice: QuickChoice) -> String {
    let name = ask
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("The sample")
        .to_string();
    if p.tracks.get(ask.track).is_none() {
        return tr("Nothing was changed.").to_string();
    }
    let fallback = default_root(p, ask.track).unwrap_or(60);
    match choice {
        QuickChoice::Optimized => match crate::sampler_load::optimise(&ask.path, fallback) {
            Some(opt) => {
                let looped = matches!(opt.quick.mode, QuickMode::Loop | QuickMode::Sustain);
                let source = source(&ask.path, opt.root, looped);
                crate::inspector::use_sampler_with(p, ask.track, source, opt.quick);
                trf("{} is this track's Quick Sampler (Optimized)", &[&name])
            }
            None => trf(
                "Cannot analyse {}; the track keeps its instrument.",
                &[&ask.path.display()],
            ),
        },
        QuickChoice::Original => {
            let source = source(&ask.path, fallback, false);
            crate::inspector::use_sampler(p, ask.track, source);
            trf("{} is this track's Quick Sampler (Original)", &[&name])
        }
    }
}

/// Draws the question while it is open and applies the answer. Returns whether the project
/// changed (so the caller can record one undo step).
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) -> bool {
    let Some(ask) = s.quick_sampler_ask.clone() else {
        return false;
    };
    let mut chosen = None;
    let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let name = ask
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("the sample")
        .to_string();
    let track_name = p
        .tracks
        .get(ask.track)
        .map_or_else(String::new, |t| t.name.clone());

    let width = 520.0;
    egui::Window::new(tr("Quick Sampler"))
        .id(egui::Id::unique("quick_sampler_ask"))
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .frame(
            egui::Frame::new()
                .fill(Color32::from_rgb(32, 35, 38))
                .stroke(Stroke::new(1.0, Color32::from_rgb(70, 70, 72)))
                .corner_radius(10)
                .inner_margin(Margin::same(16)),
        )
        .show(ctx, |ui| {
            ui.set_width(width - 32.0);
            ui.label(
                RichText::new(tr("Quick Sampler"))
                    .strong()
                    .size(15.0)
                    .color(Color32::WHITE),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(if track_name.is_empty() {
                    name.clone()
                } else {
                    format!("{name} → {track_name}")
                })
                .color(Color32::from_rgb(200, 204, 210)),
            );
            ui.add_space(12.0);
            // Logic's two choices: the names and the descriptions below are its own wording.
            let optimized = egui::Button::new(
                RichText::new(tr("Optimized")).color(Color32::WHITE),
            )
            .fill(Color32::from_rgb(20, 100, 220))
            .min_size(vec2(120.0, 26.0));
            if ui.add(optimized).clicked() {
                chosen = Some(QuickChoice::Optimized);
            }
            ui.label(
                RichText::new(tr("Analyzes the content, optimizes its tuning and loudness, searches for loop points, and cuts silence."))
                .color(Color32::from_rgb(200, 204, 210)),
            );
            ui.add_space(10.0);
            let original = egui::Button::new(
                RichText::new(tr("Original")).color(Color32::WHITE),
            )
            .fill(Color32::from_rgb(84, 86, 90))
            .min_size(vec2(120.0, 26.0));
            if ui.add(original).clicked() {
                chosen = Some(QuickChoice::Original);
            }
            ui.label(
                RichText::new(tr("Uses the original tuning, loudness, looping, and length of the content."))
                .color(Color32::from_rgb(200, 204, 210)),
            );
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new(tr("Cancel")).color(Color32::WHITE))
                            .fill(Color32::from_rgb(84, 86, 90))
                            .corner_radius(5)
                            .min_size(vec2(90.0, 26.0)),
                    )
                    .clicked()
                {
                    cancel = true;
                }
            });
        });

    if let Some(choice) = chosen {
        s.status = Some(apply(p, &ask, choice));
        s.quick_sampler_ask = None;
        return true;
    }
    if cancel {
        s.quick_sampler_ask = None;
        s.status = Some(tr("Nothing was changed.").to_string());
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;
    use crate::ui_test::Harness;

    /// A 48 kHz mono 32-bit float WAV of `prefix` silent frames, then a sine, then `suffix`.
    fn tone_wav(prefix: usize, tone: usize, suffix: usize, hz: f32) -> Vec<u8> {
        let frames = prefix + tone + suffix;
        let data = frames as u32 * 4;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&3u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&48_000u32.to_le_bytes());
        v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
        v.extend_from_slice(&4u16.to_le_bytes());
        v.extend_from_slice(&32u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        for i in 0..frames {
            let level = if i < prefix || i >= prefix + tone {
                0.0
            } else {
                (std::f32::consts::TAU * hz * (i - prefix) as f32 / 48_000.0).sin() * 0.4
            };
            v.extend_from_slice(&level.to_le_bytes());
        }
        v
    }

    fn rig() -> (Project, DropTarget) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        let target = DropTarget {
            track: 0,
            bar: 3,
            beat: p.bar_to_beats(2.0),
        };
        (p, target)
    }

    /// Q21's boxes had to be clickable both ways: the dialog rebuilt its options from the
    /// stored answer every frame, so a click toggled a copy that the next frame threw away and
    /// neither box could be unchecked.
    #[test]
    fn the_import_questions_boxes_stay_where_they_are_clicked() {
        let (mut p, target) = rig();
        let mut s = crate::UiState::new();
        let mut h = Harness::new(1000.0, 800.0);
        h.record_widgets();
        s.import_ask = Some(ImportAsk {
            paths: vec![PathBuf::from("/tmp/loop.wav")],
            target: Some(target),
            session_rate: 48_000,
            project_bpm: 120.0,
            stretch_applies: true,
            convert_applies: true,
            options: ImportOptions {
                stretch: true,
                convert: true,
            },
            dont_ask: false,
            file_rate: 44_100,
            file_bpm: Some(100.0),
        });
        let draw = |h: &mut Harness, p: &mut Project, s: &mut crate::UiState| {
            h.frame(vec![], |ui| {
                show_import_ask(ui.ctx(), p, s);
            });
        };
        draw(&mut h, &mut p, &mut s);
        draw(&mut h, &mut p, &mut s);
        let box_at = |h: &Harness, label: &str| {
            h.find_label_rect(label)
                .unwrap_or_else(|| panic!("the dialog has \"{label}\""))
                .1
                .center()
        };
        // Uncheck conversion.
        let at = box_at(&h, "Convert to Project Sample Rate");
        h.click(at, |ui| {
            show_import_ask(ui.ctx(), &mut p, &mut s);
        });
        draw(&mut h, &mut p, &mut s);
        assert!(
            !s.import_ask.as_ref().unwrap().options.convert,
            "the box stayed unchecked"
        );
        // And check it again.
        let at = box_at(&h, "Convert to Project Sample Rate");
        h.click(at, |ui| {
            show_import_ask(ui.ctx(), &mut p, &mut s);
        });
        draw(&mut h, &mut p, &mut s);
        assert!(s.import_ask.as_ref().unwrap().options.convert);
        // "Don't Ask Again" is the same dialog state, and stays ticked.
        let at = box_at(&h, "Don't Ask Again");
        h.click(at, |ui| {
            show_import_ask(ui.ctx(), &mut p, &mut s);
        });
        draw(&mut h, &mut p, &mut s);
        assert!(s.import_ask.as_ref().unwrap().dont_ask, "it stayed ticked");
    }

    #[test]
    fn a_drop_on_an_instrument_track_asks_before_touching_it() {
        let (p, target) = rig();
        let path = PathBuf::from("/tmp/kick.wav");
        assert_eq!(plan(&p, &[path.clone()], Some(target)), Plan::Ask { track: 0 });
        // A file that is not audio, or a drop on an audio track, imports the old way.
        let mut a = p.clone();
        a.tracks[0].kind = TrackKind::Audio;
        assert_eq!(plan(&a, &[path.clone()], Some(target)), Plan::Import);
        assert_eq!(
            plan(&p, &[PathBuf::from("/tmp/song.mid")], Some(target)),
            Plan::Import
        );
        assert_eq!(plan(&p, &[path.clone()], None), Plan::Import, "no track under it");
    }

    #[test]
    fn original_loads_the_sample_untouched_and_keeps_the_same_root() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("hit.wav");
        std::fs::write(&file, tone_wav(4_800, 48_000, 4_800, 220.0)).unwrap();
        let (mut p, _) = rig();
        let before = std::fs::read(&file).unwrap();
        let status = apply(
            &mut p,
            &QuickSamplerAsk::new(&file, 0),
            QuickChoice::Original,
        );
        assert!(status.contains("Original"), "{status}");
        let sampler = p.tracks[0].sampler.as_ref().expect("the track now samples");
        assert_eq!(
            sampler.quick,
            crate::model::QuickSampler::default(),
            "no shaping"
        );
        assert!(
            matches!(&sampler.source, SamplerSource::Audio { root: 60, .. }),
            "middle C, as before"
        );
        // The bytes the engine reads are the file's own, unchanged.
        let raw = prowave_engine::sample_file::read_sample(&file).unwrap();
        let zones = crate::sampler_load::build_zones_with(&sampler.source, Some(sampler.quick))
            .expect("zones");
        assert_eq!(zones[0].sample.frames, raw.frames);
        assert_eq!(
            std::fs::read(&file).unwrap(),
            before,
            "the file is untouched"
        );
    }

    #[test]
    fn optimized_cuts_roots_and_loops_and_plays_at_the_detected_pitch() {
        use prowave_engine::sampler::Sampler;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tone.wav");
        // 0.2 s of silence, a 1 s A3, 0.2 s of silence: A3 is 220 Hz, key 57.
        std::fs::write(&file, tone_wav(9_600, 48_000, 9_600, 220.0)).unwrap();
        let (mut p, _) = rig();
        let status = apply(
            &mut p,
            &QuickSamplerAsk::new(&file, 0),
            QuickChoice::Optimized,
        );
        assert!(status.contains("Optimized"), "{status}");
        let sampler = p.tracks[0].sampler.as_ref().expect("the track now samples");
        let q = sampler.quick;
        assert!(
            q.start > 0.1 && q.start < 0.3,
            "the lead silence is cut: {}",
            q.start
        );
        assert!(
            q.end > 0.7 && q.end < 0.9,
            "the tail silence is cut: {}",
            q.end
        );
        assert_eq!(q.mode, QuickMode::Loop, "a steady tone has a loop");
        assert!(q.normalise, "the loudness is optimized");
        let SamplerSource::Audio { root, .. } = &sampler.source else {
            panic!("an audio sample");
        };
        assert_eq!(*root, 57, "the detected root, A3");
        assert_eq!(
            q.tune_cents, 0.0,
            "the root key carries the pitch, nothing is retuned"
        );

        // The sampler really sounds A3 on that key: about 220 cycles a second.
        let zones = crate::sampler_load::build_zones_with(&sampler.source, Some(q)).expect("zones");
        assert_eq!(zones[0].root_key, 57);
        let mut sampler = Sampler::new(zones, 48_000.0, prowave_engine::sampler::defaults());
        sampler.note_on(57, 100);
        let x: Vec<f32> = (0..24_000).map(|_| sampler.render().0).collect();
        let cycles = x[2_000..]
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count() as f32
            / (22_000.0 / 48_000.0);
        assert!((cycles - 220.0).abs() < 6.0, "{cycles} Hz");
    }

    #[test]
    fn cancelling_the_question_leaves_the_track_alone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("hit.wav");
        std::fs::write(&file, tone_wav(0, 4_800, 0, 220.0)).unwrap();
        let (mut p, _) = rig();
        let mut s = UiState::new();
        s.quick_sampler_ask = Some(QuickSamplerAsk::new(&file, 0));
        let mut h = Harness::new(700.0, 700.0);
        h.frame(
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            |ui| {
                let ctx = ui.ctx().clone();
                show(&ctx, &mut p, &mut s);
            },
        );
        assert!(s.quick_sampler_ask.is_none(), "the question closed");
        assert!(
            p.tracks[0].sampler.is_none(),
            "the track kept its instrument"
        );
    }

    #[test]
    fn the_question_offers_logic_s_two_choices_and_optimized_applies() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tone.wav");
        std::fs::write(&file, tone_wav(0, 9_600, 0, 220.0)).unwrap();
        let (mut p, _) = rig();
        let mut s = UiState::new();
        s.quick_sampler_ask = Some(QuickSamplerAsk::new(&file, 0));
        let mut h = Harness::new(760.0, 700.0);
        h.record_widgets();
        for _ in 0..6 {
            h.frame(vec![], |ui| {
                let ctx = ui.ctx().clone();
                show(&ctx, &mut p, &mut s);
            });
        }
        let (_, optimised) = h
            .find_label_rect("Optimized")
            .expect("the Optimized choice");
        let _ = h.find_label_rect("Original").expect("the Original choice");
        let _ = h.find_label_rect("Cancel").expect("Cancel");
        let at = optimised.center();
        let mut ui = |ui: &mut egui::Ui| {
            let ctx = ui.ctx().clone();
            show(&ctx, &mut p, &mut s);
        };
        h.frame(vec![egui::Event::PointerMoved(at)], &mut ui);
        h.frame(
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut ui,
        );
        h.frame(
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut ui,
        );
        h.frame(vec![], &mut ui);
        h.frame(vec![], &mut ui);
        let sampler = p.tracks[0].sampler.as_ref().expect("Optimized loaded it");
        assert!(sampler.quick.normalise);
        assert!(s.quick_sampler_ask.is_none(), "the question closed");
    }

    #[test]
    fn a_44_1_file_into_a_48_project_asks_and_converting_lands_a_sample_accurate_copy() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("loop.wav");
        // One second at 44.1 kHz (tone_wav writes 48 kHz, so this file is written here).
        let frames = 44_100usize;
        let mut v = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (std::f32::consts::TAU * 220.0 * i as f32 / 44_100.0).sin() * 0.2;
            v.push(s);
            v.push(s);
        }
        prowave_engine::write_wav(&src, &v, 44_100).unwrap();
        let before = std::fs::read(&src).unwrap();
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        let target = DropTarget {
            track: 0,
            bar: 5,
            beat: p.bar_to_beats(4.0),
        };
        let ask = begin(&p, &[src.clone()], Some(target), 48_000).expect("the question is asked");
        assert!(ask.convert_applies, "44.1 into 48 asks to convert");
        let (status, select) = import_with(
            &mut p,
            &[src.clone()],
            Some(target),
            48_000,
            ImportOptions {
                stretch: false,
                convert: true,
            },
            &ctx,
        );
        assert_eq!(select.len(), 1, "{status}");
        let (ti, ri) = select[0];
        let audio = p.tracks[ti].regions[ri].audio.as_ref().expect("an audio region");
        assert_eq!(audio.file.sample_rate, 48_000, "the region plays the converted copy");
        assert_eq!(audio.file.frames, 48_000, "one second at the project rate");
        assert_eq!(p.tracks[ti].regions[ri].start_bar, 5.0, "still at the drop bar");
        assert_eq!(
            std::fs::read(&src).unwrap(),
            before,
            "the user's file is untouched"
        );
    }

    #[test]
    fn keeping_original_imports_the_source_file_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("loop.wav");
        let frames = 44_100usize;
        let v: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = (std::f32::consts::TAU * 220.0 * i as f32 / 44_100.0).sin() * 0.2;
                [s, s]
            })
            .collect();
        prowave_engine::write_wav(&src, &v, 44_100).unwrap();
        let before = std::fs::read(&src).unwrap();
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        p.tracks.clear();
        let (status, select) = import_with(
            &mut p,
            &[src.clone()],
            None,
            48_000,
            ImportOptions {
                stretch: false,
                convert: false,
            },
            &ctx,
        );
        assert_eq!(select.len(), 1, "{status}");
        let audio = p.tracks[select[0].0].regions[select[0].1]
            .audio
            .as_ref()
            .expect("an audio region");
        assert_eq!(audio.file.path, src, "the region points at the original");
        assert_eq!(std::fs::read(&src).unwrap(), before);
    }

    #[test]
    fn dont_ask_again_is_remembered_and_the_setting_turns_it_back_on() {
        crate::view_prefs::remember_import(false, true);
        assert!(!crate::view_prefs::import_ask());
        let (p, target) = rig();
        let path = PathBuf::from("/tmp/a.wav");
        assert!(
            begin(&p, &[path], Some(target), 48_000).is_none(),
            "the question is not asked again"
        );
        assert_eq!(
            remembered_options(),
            ImportOptions {
                stretch: false,
                convert: true
            },
            "the remembered answers are kept"
        );
        crate::view_prefs::set_import_ask(true);
        assert!(crate::view_prefs::import_ask(), "the setting turns it back on");
        // Leave the shared test state as the other tests expect it.
        crate::view_prefs::remember_import(true, true);
        crate::view_prefs::set_import_ask(true);
    }

    #[test]
    fn a_multi_file_drop_never_asks_the_question() {
        let (p, target) = rig();
        let paths = vec![PathBuf::from("/tmp/a.wav"), PathBuf::from("/tmp/b.wav")];
        assert_eq!(plan(&p, &paths, Some(target)), Plan::Import);
    }

    /// The ticket's acceptance case: a folder of stems, all six at the same bar.
    #[test]
    fn three_stems_dropped_at_bar_five_make_three_tracks_all_starting_at_beat_twenty() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for (n, name) in ["Kick.wav", "Snare.wav", "Bass.wav"].iter().enumerate() {
            let path = dir.path().join(name);
            std::fs::write(&path, tone_wav(0, 4_800 + n * 1_000, 0, 220.0)).unwrap();
            paths.push(path);
        }
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        p.tracks.clear();
        let target = DropTarget {
            track: 0,
            bar: 5,
            beat: p.bar_to_beats(4.0),
        };
        let (status, select) = import(&mut p, &paths, Some(target), &ctx);
        assert_eq!(select.len(), 3, "one region per file");
        assert_eq!(p.tracks.len(), 3, "one new audio track per file");
        for (k, (ti, ri)) in select.iter().enumerate() {
            let t = &p.tracks[*ti];
            assert_eq!(t.kind, TrackKind::Audio);
            assert_eq!(
                t.name,
                paths[k].file_stem().unwrap().to_str().unwrap(),
                "named for its file, in selection order"
            );
            let region = &t.regions[*ri];
            assert_eq!(region.start_bar, 5.0, "all on the same drop bar");
            assert_eq!(
                p.region_start_beats(region),
                p.bar_to_beats(4.0),
                "bar 5's start (beat 16 in 4/4)"
            );
        }
        assert_eq!(status, trf("added {} files at bar {}", &[&3, &5]));
        assert_eq!(p.selected_track, 2, "the last stem is selected");
    }

    #[test]
    fn an_unreadable_stem_is_named_and_the_others_still_land() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for name in ["Kick.wav", "Snare.wav", "Bass.wav"] {
            let path = dir.path().join(name);
            std::fs::write(&path, tone_wav(0, 4_800, 0, 220.0)).unwrap();
            paths.push(path);
        }
        paths.push(dir.path().join("Broken.wav"));
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        p.tracks.clear();
        let target = DropTarget {
            track: 0,
            bar: 5,
            beat: p.bar_to_beats(4.0),
        };
        let (status, select) = import(&mut p, &paths, Some(target), &ctx);
        assert_eq!(select.len(), 3, "the three readable files landed");
        assert_eq!(p.tracks.len(), 3, "no half-made track for the fourth");
        assert!(status.contains("added 3 files at bar 5"), "{status}");
        assert!(status.contains("could not read"), "{status}");
        assert!(
            status.contains("Broken.wav"),
            "the failed file is named: {status}"
        );
    }
}
