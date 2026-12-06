//! The Track menu's windows (Logic Pro: Track > Rename Track, Assign Track Color, Assign Track
//! Icon, and Configure Track Header in the Tracks area's View menu).
//!
//! Each one changes the track or the header display at once and closes; Cancel and the window's
//! close button change nothing.

use crate::i18n::{tr, trf};
use crate::model::{HeaderPart, Project, Track, TrackKind};
use crate::track_icons::{draw_icon, IconKind};
use egui::{vec2, Color32, Sense, Stroke};

/// The colour swatches of Assign Track Color.
pub const TRACK_COLORS: [Color32; 32] = [
    Color32::from_rgb(0x4e, 0xb0, 0x4a),
    Color32::from_rgb(0x3f, 0x5f, 0xc0),
    Color32::from_rgb(0xd9, 0xaa, 0x2a),
    Color32::from_rgb(0x7a, 0x4f, 0xc0),
    Color32::from_rgb(0xc0, 0x3f, 0x3f),
    Color32::from_rgb(0xe0, 0x7a, 0x2a),
    Color32::from_rgb(0x2a, 0xb0, 0xb0),
    Color32::from_rgb(0xd0, 0x5a, 0x9a),
    Color32::from_rgb(0x8a, 0xc0, 0x3f),
    Color32::from_rgb(0x3f, 0x9a, 0xe0),
    Color32::from_rgb(0xa0, 0x6a, 0x3a),
    Color32::from_rgb(0x9a, 0x9a, 0x9a),
    Color32::from_rgb(0xe0, 0xe0, 0x6a),
    Color32::from_rgb(0x6a, 0x3a, 0x80),
    Color32::from_rgb(0x4a, 0x4a, 0x4a),
    Color32::from_rgb(0xf0, 0xa0, 0xb0),
    // Darker, softer and paler shades, so a project with many tracks and clips can use a
    // colour for each family of sounds (issue #118).
    Color32::from_rgb(0x2e, 0x7d, 0x4f),
    Color32::from_rgb(0x27, 0x40, 0x8b),
    Color32::from_rgb(0xb8, 0x86, 0x0b),
    Color32::from_rgb(0x4b, 0x3f, 0xa0),
    Color32::from_rgb(0x8c, 0x2f, 0x39),
    Color32::from_rgb(0xc2, 0x57, 0x1a),
    Color32::from_rgb(0x1f, 0x7a, 0x7a),
    Color32::from_rgb(0xb0, 0x30, 0x7a),
    Color32::from_rgb(0xb5, 0xd3, 0x34),
    Color32::from_rgb(0x6c, 0xc4, 0xf0),
    Color32::from_rgb(0xd2, 0xb4, 0x8c),
    Color32::from_rgb(0x6b, 0x7f, 0x99),
    Color32::from_rgb(0x8f, 0x4a, 0x9e),
    Color32::from_rgb(0xf4, 0xb3, 0x93),
    Color32::from_rgb(0x8f, 0xe3, 0xb9),
    Color32::from_rgb(0xb9, 0xa7, 0xf0),
];

/// The longest name Rename Track accepts, in characters.
pub const MAX_TRACK_NAME: usize = 64;

/// Track > Rename Selected Tracks…: one pattern for every selected track.
///
/// Traven (2026-11-30) pulls stems in named after the song ("Phases 121 bpm F min_2 - Hooks")
/// and wants to fix a whole selection at once. With no **Base Name** each selected track is
/// renamed in place after the Find/Replace (good for stripping a common prefix); with one, the
/// tracks are numbered from **Start Number** with **Digits** digits after the base name. The
/// preview shows exactly what Apply will write.
#[derive(Clone, Debug, PartialEq)]
pub struct BulkRename {
    pub base: String,
    /// The number the first selected track takes (tracks are renamed in project order).
    pub start: i32,
    /// Digits the number is padded to (1..=4): 1, 01, 001, 0001.
    pub digits: usize,
    pub find: String,
    pub replace: String,
}

impl Default for BulkRename {
    fn default() -> Self {
        Self {
            base: String::new(),
            start: 1,
            digits: 2,
            find: String::new(),
            replace: String::new(),
        }
    }
}

/// The name [`BulkRename`] gives `existing` when it is the `index`th (0-based) selected track.
pub fn bulk_name(spec: &BulkRename, existing: &str, index: usize) -> String {
    // The base is used as typed (its trailing space is what separates it from the number); only
    // whitespace alone counts as "no base name".
    let base = &spec.base;
    let mut name = if base.trim().is_empty() {
        existing.to_string()
    } else {
        let number = i64::from(spec.start) + index as i64;
        let width = spec.digits.clamp(1, 4);
        format!("{base}{number:0width$}")
    };
    if !spec.find.is_empty() {
        name = name.replace(&spec.find, &spec.replace);
    }
    name.trim().chars().take(MAX_TRACK_NAME).collect()
}

/// Applies it to `tracks` (in the order given): the selected tracks' new names. Returns how
/// many names changed; a name the pattern leaves empty or unchanged is kept.
pub fn apply_bulk_rename(p: &mut Project, tracks: &[usize], spec: &BulkRename) -> usize {
    let mut changed = 0;
    for (index, &track) in tracks.iter().enumerate() {
        let Some(t) = p.tracks.get_mut(track) else {
            continue;
        };
        let before = t.name.clone();
        let name = bulk_name(spec, &before, index);
        if !name.is_empty() && name != before {
            t.name = name;
            changed += 1;
        }
    }
    changed
}

/// The words a track's name is suggested from, in the order they win. A stem of a song named
/// after its part ("Kick_01.wav", "Lead Vox.wav") is the common case: the vocabulary is the
/// Logic/Drummer/loop-library way of naming parts, and the first match names the track.
const VOCABULARY: &[(&str, &str)] = &[
    ("kick", "Kick"),
    ("bd", "Kick"),
    ("snare", "Snare"),
    ("sd", "Snare"),
    ("rim", "Rim"),
    ("clap", "Clap"),
    ("shaker", "Shaker"),
    ("tamb", "Tambourine"),
    ("crash", "Crash"),
    ("ride", "Ride"),
    ("tom", "Tom"),
    ("perc", "Perc"),
    ("room", "Room"),
    ("drum", "Drums"),
    ("hat", "Hat"),
    ("hh", "Hat"),
    ("beat", "Drums"),
    ("bass", "Bass"),
    ("sub", "Sub Bass"),
    ("808", "808"),
    ("vox", "Vocal"),
    ("vocal", "Vocal"),
    ("choir", "Choir"),
    ("lead", "Lead"),
    ("pad", "Pad"),
    ("keys", "Keys"),
    ("piano", "Piano"),
    ("guitar", "Guitar"),
    ("gtr", "Guitar"),
    ("string", "Strings"),
    ("brass", "Brass"),
    ("organ", "Organ"),
    ("synth", "Synth"),
    ("arp", "Arp"),
    ("bell", "Bell"),
    ("riser", "Riser"),
    ("top", "Top Loop"),
    ("loop", "Loop"),
    ("fx", "FX"),
];

/// The lowercase words of a region or file name, digits and punctuation dropped: "Kick_01.wav"
/// is `kick` (the "01" is a take number, not a word).
fn name_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(|word| {
            word.trim_end_matches(|c: char| c.is_ascii_digit())
                .to_ascii_lowercase()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

/// `name`, or `name 2`, `name 3`... whichever is not in `taken`; the chosen one is added.
fn unique_name(name: &str, taken: &mut std::collections::BTreeSet<String>) -> String {
    if taken.insert(name.to_string()) {
        return name.to_string();
    }
    for n in 2.. {
        let candidate = format!("{name} {n}");
        if taken.insert(candidate.clone()) {
            return candidate;
        }
    }
    name.to_string()
}

/// A name suggested for `track` from what it holds: the words in its regions' names (the parts
/// of a stem), else its instrument, else what it is called now. `taken` keeps the names
/// already used, so two "Vocal" tracks become "Vocal" and "Vocal 2".
pub fn suggest_name(track: &Track, taken: &mut std::collections::BTreeSet<String>) -> String {
    let words: Vec<String> = track
        .regions
        .iter()
        .flat_map(|region| name_words(&region.name))
        .chain(
            track
                .regions
                .iter()
                .filter_map(|region| region.audio.as_ref())
                .flat_map(|audio| {
                    name_words(&audio.file.path.file_stem().map_or_else(
                        || String::new(),
                        |stem| stem.to_string_lossy().into_owned(),
                    ))
                }),
        )
        .collect();
    let mut found = None;
    // A word of the region matches a part; the vocabulary's order decides between "Lead" and
    // "Vocal" in "Lead Vox".
    for (word, part) in VOCABULARY {
        if words.iter().any(|w| w == word) {
            found = Some(*part);
            break;
        }
    }
    // No region to read: the instrument the track plays names it, again by the same words,
    // and failing that by its own name.
    let instrument: Option<String> = found.map(|part| part.to_string()).or_else(|| {
        let hosted_name: Option<String> = track
            .inserts
            .iter()
            .filter(|insert| insert.hosted > 0)
            .filter_map(|insert| crate::hosted_plugins::info(insert.hosted))
            .map(|info| info.name)
            .next();
        let words: Vec<String> = track
            .instrument
            .map(name_words)
            .unwrap_or_default()
            .into_iter()
            .chain(hosted_name.iter().flat_map(|name| name_words(name)))
            .collect();
        VOCABULARY
            .iter()
            .find(|(word, _)| words.iter().any(|w| w == word))
            .map(|(_, part)| part.to_string())
            .or_else(|| track.instrument.map(|name| name.to_string()))
            .or(hosted_name)
    });
    let name = instrument.unwrap_or_else(|| match track.kind {
        TrackKind::Aux => "Aux".to_string(),
        TrackKind::Folder => "Folder".to_string(),
        _ => track.name.clone(),
    });
    unique_name(name.trim(), taken)
}

/// The suggestions for `tracks` in project order: (track index, suggested name). Names already
/// used by the tracks that are not being renamed are kept out of the way.
pub fn suggest_track_names(p: &Project, tracks: &[usize]) -> Vec<(usize, String)> {
    let mut taken: std::collections::BTreeSet<String> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(index, _)| !tracks.contains(index))
        .map(|(_, track)| track.name.clone())
        .collect();
    tracks
        .iter()
        .filter_map(|&index| {
            let track = p.tracks.get(index)?;
            Some((index, suggest_name(track, &mut taken)))
        })
        .collect()
}

/// Writes `names` onto their tracks; returns how many names changed.
pub fn apply_track_names(p: &mut Project, names: &[(usize, String)]) -> usize {
    let mut changed = 0;
    for (index, name) in names {
        if let Some(track) = p.tracks.get_mut(*index) {
            if !name.is_empty() && track.name != *name {
                track.name = name.clone();
                changed += 1;
            }
        }
    }
    changed
}

/// A window of the Track menu, and the track it is about (by index).
#[derive(Clone, Debug, PartialEq)]
pub enum TrackDialog {
    Rename { track: usize, name: String },
    Color { track: usize },
    Icon { track: usize },
    Header,
}

/// The track a dialog is about, if it is about one.
impl TrackDialog {
    pub fn track(&self) -> Option<usize> {
        match self {
            TrackDialog::Rename { track, .. }
            | TrackDialog::Color { track }
            | TrackDialog::Icon { track } => Some(*track),
            TrackDialog::Header => None,
        }
    }
}

/// The name of a header part in Configure Track Header. The texts are literal `tr` calls so the
/// translation test finds them.
fn part_label(part: HeaderPart) -> &'static str {
    match part {
        HeaderPart::Number => tr("Track Number"),
        HeaderPart::Icon => tr("Track Icon"),
        HeaderPart::Name => tr("Track Name"),
        HeaderPart::Buttons => tr("Mute, Solo, Record and Monitor"),
        HeaderPart::Volume => tr("Volume Slider and Meter"),
        HeaderPart::Pan => tr("Pan Knob"),
    }
}

/// Track > Rename Track: the name without its surrounding spaces, at most [`MAX_TRACK_NAME`]
/// characters. An empty name, or a track that is not there, changes nothing (`false`).
pub fn rename_track(p: &mut Project, track: usize, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || track >= p.tracks.len() {
        return false;
    }
    p.tracks[track].name = name.chars().take(MAX_TRACK_NAME).collect();
    true
}

/// Configure Track Header: shows or hides one part of every track header.
pub fn set_header_part(p: &mut Project, part: HeaderPart, shown: bool) {
    p.header_hidden.retain(|h| *h != part);
    if !shown {
        p.header_hidden.push(part);
    }
}

/// Draws the open window, if any, and applies what the user chose.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut crate::UiState) {
    // Track > Suggest Track Names…: the names the content suggests, shown for approval. The
    // window is read-only: Apply writes them all, Cancel changes nothing.
    if let Some(names) = s.smart_rename.clone() {
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new(tr("Suggested Track Names"))
            .id(egui::Id::unique("smart_rename"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_min_width(340.0);
                ui.label(trf("{} tracks selected", &[&names.len()]));
                ui.label(tr("From the regions, files and instruments each track holds."));
                ui.separator();
                for (index, name) in names.iter().take(12) {
                    let before = p
                        .tracks
                        .get(*index)
                        .map_or_else(String::new, |t| t.name.clone());
                    ui.label(format!("{before}  →  {name}"));
                }
                if names.len() > 12 {
                    ui.label(trf("…and {} more", &[&(names.len() - 12)]));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(tr("Apply")).clicked() {
                        apply = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
        if apply {
            let changed = apply_track_names(p, &names);
            s.status = Some(trf("Renamed {} tracks", &[&changed]));
            open = false;
        }
        if cancel {
            open = false;
        }
        if open {
            s.smart_rename = Some(names);
        }
        return;
    }
    // Track > Rename Selected Tracks…: its own window, over the same selection the Tracks area
    // keeps (the selected track and the Shift/Command-clicked ones, in project order).
    if let Some(mut spec) = s.bulk_rename.take() {
        let tracks = s.tracks.selected_tracks(p);
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new(tr("Rename Selected Tracks"))
            .id(egui::Id::unique("bulk_rename"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_min_width(340.0);
                ui.label(trf("{} tracks selected", &[&tracks.len()]));
                ui.horizontal(|ui| {
                    ui.label(tr("Base Name"));
                    ui.add(egui::TextEdit::singleline(&mut spec.base).hint_text(tr("(keep the names)")));
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Start Number"));
                    ui.add(egui::DragValue::new(&mut spec.start).range(0..=9999));
                    ui.label(tr("Digits"));
                    ui.add(egui::DragValue::new(&mut spec.digits).range(1..=4));
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Find"));
                    ui.add(egui::TextEdit::singleline(&mut spec.find));
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Replace"));
                    ui.add(egui::TextEdit::singleline(&mut spec.replace));
                });
                ui.separator();
                // The preview is exactly what Apply writes, in project order.
                for (index, &track) in tracks.iter().take(12).enumerate() {
                    if let Some(t) = p.tracks.get(track) {
                        let name = bulk_name(&spec, &t.name, index);
                        ui.label(format!("{}  →  {name}", t.name));
                    }
                }
                if tracks.len() > 12 {
                    ui.label(trf("…and {} more", &[&(tracks.len() - 12)]));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(tr("Apply")).clicked() {
                        apply = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        apply = false;
                        cancel = true;
                    }
                });
            });
        if apply {
            let changed = apply_bulk_rename(p, &tracks, &spec);
            s.status = Some(trf("Renamed {} tracks", &[&changed]));
            open = false;
        }
        if cancel {
            open = false;
        }
        if open {
            s.bulk_rename = Some(spec);
        }
        return;
    }
    let Some(mut dialog) = s.track_dialog.take() else {
        return;
    };
    // A dialog about a track that is gone (deleted while the window was open) just closes.
    if dialog.track().is_some_and(|t| t >= p.tracks.len()) {
        return;
    }
    let mut open = true;
    let mut done = false;
    let title = match &dialog {
        TrackDialog::Rename { .. } => tr("Rename Track"),
        TrackDialog::Color { .. } => tr("Assign Track Color…"),
        TrackDialog::Icon { .. } => tr("Assign Track Icon…"),
        TrackDialog::Header => tr("Configure Track Header…"),
    };
    egui::Window::new(title)
        .id(egui::Id::unique("track_dialog"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_min_width(300.0);
            match &mut dialog {
                TrackDialog::Rename { track, name } => {
                    let track = *track;
                    ui.add(egui::TextEdit::singleline(name).char_limit(MAX_TRACK_NAME));
                    let ok = !name.trim().is_empty();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(ok, egui::Button::new(tr("OK"))).clicked()
                            && rename_track(p, track, name.as_str())
                        {
                            done = true;
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            done = true;
                        }
                    });
                }
                TrackDialog::Color { track } => {
                    let track = *track;
                    let current = p.tracks[track].color;
                    ui.horizontal_wrapped(|ui| {
                        for color in TRACK_COLORS {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                            let g = ui.painter_at(r);
                            g.rect_filled(r.shrink(2.0), 3.0, color);
                            if color == current {
                                g.rect_stroke(
                                    r.shrink(1.0),
                                    3.0,
                                    Stroke::new(2.0, Color32::WHITE),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if resp.clicked() {
                                p.tracks[track].color = color;
                                done = true;
                            }
                        }
                    });
                }
                TrackDialog::Icon { track } => {
                    let track = *track;
                    let chosen = p.tracks[track].icon;
                    if ui
                        .selectable_label(chosen.is_none(), tr("Automatic"))
                        .clicked()
                    {
                        p.tracks[track].icon = None;
                        done = true;
                    }
                    ui.horizontal_wrapped(|ui| {
                        for kind in IconKind::ALL {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                            let g = ui.painter_at(r);
                            if chosen == Some(kind) {
                                g.rect_filled(r, 4.0, Color32::from_gray(0x44));
                            }
                            draw_icon(&g, r.shrink(4.0), kind);
                            if resp.clicked() {
                                p.tracks[track].icon = Some(kind);
                                done = true;
                            }
                        }
                    });
                }
                TrackDialog::Header => {
                    for part in HeaderPart::ALL {
                        let mut shown = !p.header_hidden.contains(&part);
                        if ui.checkbox(&mut shown, part_label(part)).changed() {
                            set_header_part(p, part, shown);
                        }
                    }
                }
            }
        });
    if open && !done {
        s.track_dialog = Some(dialog);
    }
}

/// The dialog a Track menu entry opens for the selected track, if it opens one.
pub fn open_for(label: &str, p: &Project) -> Option<TrackDialog> {
    let t = p.selected_track;
    let name = || p.tracks.get(t).map(|tr| tr.name.clone());
    match label {
        "Rename Track" => Some(TrackDialog::Rename {
            track: t,
            name: name()?,
        }),
        "Assign Track Color…" => (t < p.tracks.len()).then_some(TrackDialog::Color { track: t }),
        "Assign Track Icon…" => (t < p.tracks.len()).then_some(TrackDialog::Icon { track: t }),
        "Configure Track Header…" => Some(TrackDialog::Header),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;

    /// The stem case Traven described: every track is named after the song, and one Find/Replace
    /// strips the prefix; with a base name the same selection is numbered instead.
    /// A region with nothing but a name, enough for the naming test.
    fn named_region(name: &str) -> crate::model::Region {
        let mut region = Project::demo().tracks[0]
            .regions
            .pop()
            .expect("the demo has a region");
        region.name = name.to_string();
        region
    }

    /// Suggestions come from the words the content carries: a stem's part names the track, and
    /// two tracks of the same part are numbered rather than given the same name.
    #[test]
    fn names_are_suggested_from_the_regions_and_files_a_track_holds() {
        let mut p = Project::demo();
        let kick = named_region("Kick_01.wav");
        p.tracks[0].name = "Audio 1".to_string();
        p.tracks[0].regions = vec![kick];
        let vox = named_region("Lead Vox.wav");
        p.tracks[1].name = "Audio 2".to_string();
        p.tracks[1].regions = vec![vox.clone()];
        p.tracks[2].name = "Audio 3".to_string();
        p.tracks[2].regions = vec![vox];
        let names = suggest_track_names(&p, &[0, 1, 2]);
        assert_eq!(names[0].1, "Kick", "{names:?}");
        assert_eq!(names[1].1, "Vocal", "{names:?}");
        assert_eq!(names[2].1, "Vocal 2", "the second one is numbered: {names:?}");
        // A track with no region takes its instrument's word.
        p.tracks[3].name = "Inst 1".to_string();
        p.tracks[3].instrument = Some("Drawbar Organ");
        let names = suggest_track_names(&p, &[3]);
        assert_eq!(names[0].1, "Organ", "{names:?}");
        // Names already used by tracks that are not renamed are kept out of the way.
        p.tracks[4].name = "Kick".to_string();
        let names = suggest_track_names(&p, &[0]);
        assert_eq!(names[0].1, "Kick 2", "{names:?}");
        // And applying writes them: three renames, no more on a second run.
        let names = suggest_track_names(&p, &[0, 1, 2]);
        assert_eq!(apply_track_names(&mut p, &names), 3);
        let again = suggest_track_names(&p, &[0, 1, 2]);
        assert_eq!(apply_track_names(&mut p, &again), 0, "nothing left to change");
    }

    #[test]
    fn bulk_rename_strips_a_prefix_or_numbers_the_selection() {
        use crate::model::TrackKind;
        let mut p = Project::empty();
        p.tracks.clear();
        for _ in 0..3 {
            p.add_track(TrackKind::Audio);
        }
        p.tracks[0].name = "Phases 121 bpm F min_2 - Hooks".into();
        p.tracks[1].name = "Phases 121 bpm F min_2 - Verses".into();
        p.tracks[2].name = "Phases 121 bpm F min_2 - main libs".into();
        let strip = BulkRename {
            find: "Phases 121 bpm F min_2 - ".into(),
            ..BulkRename::default()
        };
        assert_eq!(bulk_name(&strip, &p.tracks[0].name, 0), "Hooks");
        assert_eq!(bulk_name(&strip, &p.tracks[2].name, 2), "main libs");
        assert_eq!(apply_bulk_rename(&mut p, &[0, 1, 2], &strip), 3);
        assert_eq!(p.tracks[1].name, "Verses");

        // With a base name the selection is numbered from Start Number, padded to Digits.
        p.tracks[0].name = "anything".into();
        let numbered = BulkRename {
            base: "Stem ".into(),
            start: 1,
            digits: 2,
            ..BulkRename::default()
        };
        assert_eq!(bulk_name(&numbered, "x", 0), "Stem 01");
        assert_eq!(bulk_name(&numbered, "x", 9), "Stem 10");
        assert_eq!(apply_bulk_rename(&mut p, &[0, 1, 2], &numbered), 3);
        assert_eq!(p.tracks[0].name, "Stem 01");
        assert_eq!(p.tracks[2].name, "Stem 03");
        // A pattern that would write an empty name keeps the one the track had.
        let blank = BulkRename {
            find: "Stem".into(),
            replace: String::new(),
            ..BulkRename::default()
        };
        p.tracks[0].name = "   ".into();
        assert_eq!(apply_bulk_rename(&mut p, &[0], &blank), 0);
        assert_eq!(p.tracks[0].name, "   ");
    }

    #[test]
    fn every_colour_and_icon_has_a_distinct_choice() {
        for (i, a) in TRACK_COLORS.iter().enumerate() {
            assert!(
                TRACK_COLORS[i + 1..].iter().all(|b| b != a),
                "{a:?} repeats"
            );
        }
        for (i, a) in IconKind::ALL.iter().enumerate() {
            assert!(IconKind::ALL[i + 1..].iter().all(|b| b != a));
            assert_eq!(IconKind::from_name(a.name()), Some(*a));
        }
        assert_eq!(IconKind::from_name("nope"), None);
    }

    #[test]
    fn every_header_part_has_a_name_that_round_trips() {
        for part in HeaderPart::ALL {
            assert_eq!(HeaderPart::from_name(part.name()), Some(part));
        }
        assert_eq!(HeaderPart::from_name("nope"), None);
    }

    #[test]
    fn rename_trims_limits_and_refuses_an_empty_name() {
        let mut p = Project::demo();
        assert!(rename_track(&mut p, 0, "  Lead Vox  "));
        assert_eq!(p.tracks[0].name, "Lead Vox");
        assert!(!rename_track(&mut p, 0, "   "), "blank");
        assert_eq!(p.tracks[0].name, "Lead Vox");
        assert!(!rename_track(&mut p, 999, "x"), "no such track");
        let long = "é".repeat(MAX_TRACK_NAME + 10);
        assert!(rename_track(&mut p, 1, &long));
        assert_eq!(p.tracks[1].name.chars().count(), MAX_TRACK_NAME);
    }

    #[test]
    fn hiding_and_showing_a_header_part_is_undone_by_showing_it_again() {
        let mut p = Project::demo();
        set_header_part(&mut p, HeaderPart::Pan, false);
        set_header_part(&mut p, HeaderPart::Pan, false);
        assert_eq!(p.header_hidden, vec![HeaderPart::Pan], "no duplicates");
        set_header_part(&mut p, HeaderPart::Pan, true);
        assert!(p.header_hidden.is_empty());
    }

    #[test]
    fn the_menu_opens_the_right_window_for_the_selected_track() {
        let mut p = Project::demo();
        p.selected_track = 1;
        let name = p.tracks[1].name.clone();
        assert_eq!(
            open_for("Rename Track", &p),
            Some(TrackDialog::Rename { track: 1, name })
        );
        assert_eq!(
            open_for("Assign Track Color…", &p),
            Some(TrackDialog::Color { track: 1 })
        );
        assert_eq!(
            open_for("Assign Track Icon…", &p),
            Some(TrackDialog::Icon { track: 1 })
        );
        assert_eq!(
            open_for("Configure Track Header…", &p),
            Some(TrackDialog::Header)
        );
        assert_eq!(open_for("Cut", &p), None);
        // No track selected (past the end): the track dialogs do not open.
        p.selected_track = 999;
        assert_eq!(open_for("Assign Track Color…", &p), None);
        assert_eq!(open_for("Rename Track", &p), None);
    }

    /// Runs the window for a few frames; returns what it left open.
    fn run(p: &mut Project, s: &mut crate::UiState) {
        let mut h = Harness::new(900.0, 700.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), p, s));
        }
    }

    #[test]
    fn every_dialog_draws_and_stays_open_until_chosen() {
        for dialog in [
            TrackDialog::Rename {
                track: 0,
                name: "Vox".into(),
            },
            TrackDialog::Color { track: 0 },
            TrackDialog::Icon { track: 0 },
            TrackDialog::Header,
        ] {
            let (mut p, mut s) = (Project::demo(), crate::UiState::new());
            s.track_dialog = Some(dialog.clone());
            run(&mut p, &mut s);
            assert_eq!(s.track_dialog, Some(dialog));
        }
    }

    /// Q35's check that the original rename path still works: Track > Rename Track's window
    /// commits through OK (the menu's `open_for` is covered by the test above).
    #[test]
    fn the_rename_window_commits_through_ok() {
        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        s.track_dialog = Some(TrackDialog::Rename {
            track: 0,
            name: "Lead Vox".into(),
        });
        let mut h = Harness::new(900.0, 700.0);
        h.record_widgets();
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        let ok = h
            .find_label_rect("OK")
            .expect("the rename window has an OK button");
        h.click(ok.1.center(), |ui| show(ui.ctx(), &mut p, &mut s));
        assert_eq!(p.tracks[0].name, "Lead Vox");
        assert!(s.track_dialog.is_none(), "the window closed");
    }

    #[test]
    fn a_dialog_about_a_removed_track_closes() {
        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        s.track_dialog = Some(TrackDialog::Color { track: 999 });
        run(&mut p, &mut s);
        assert!(s.track_dialog.is_none());
    }
}
