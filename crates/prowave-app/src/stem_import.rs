//! The stem import screen (Q24): when several audio files are dropped (or chosen) together,
//! nothing lands until this listing has been checked. It reads each file's name and content
//! on this machine (name tokens first, then spectral and dynamic features), proposes a role,
//! and lets the set be renamed, recoloured and reordered. The row order becomes the track
//! order and each row's colour becomes its track's colour; the whole set lands as one undo
//! step. A single file never opens this screen.

use std::path::{Path, PathBuf};

use egui::{Align2, Color32, RichText, Stroke, Vec2};
use prowave_engine::AudioFile;

use crate::drag_drop::DropTarget;
use crate::i18n::{tr, trf};
use crate::model::Project;

/// The role a stem is guessed to be. The names are also the translation keys.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    Kick,
    Snare,
    Hats,
    Bass,
    Vocal,
    Keys,
    Guitar,
    Fx,
    Other,
}

impl Role {
    pub const ALL: [Role; 9] = [
        Role::Kick,
        Role::Snare,
        Role::Hats,
        Role::Bass,
        Role::Vocal,
        Role::Keys,
        Role::Guitar,
        Role::Fx,
        Role::Other,
    ];

    /// The English name, and the translation key.
    pub fn name(self) -> &'static str {
        match self {
            Role::Kick => "Kick",
            Role::Snare => "Snare",
            Role::Hats => "Hats",
            Role::Bass => "Bass",
            Role::Vocal => "Vocal",
            Role::Keys => "Keys",
            Role::Guitar => "Guitar",
            Role::Fx => "FX",
            Role::Other => "Other",
        }
    }

    /// The role's translated name. The literals are here (rather than `tr(self.name())`) so
    /// the translation completeness test can see every role name it must cover.
    pub fn label(self) -> &'static str {
        match self {
            Role::Kick => tr("Kick"),
            Role::Snare => tr("Snare"),
            Role::Hats => tr("Hats"),
            Role::Bass => tr("Bass"),
            Role::Vocal => tr("Vocal"),
            Role::Keys => tr("Keys"),
            Role::Guitar => tr("Guitar"),
            Role::Fx => tr("FX"),
            Role::Other => tr("Other"),
        }
    }

    /// The colour the row starts with (the user can change it). The palette is the tracks
    /// area's own track colours, so a stem looks like a track before it is one.
    pub fn color(self) -> Color32 {
        use crate::track_dialogs::TRACK_COLORS;
        let at = match self {
            Role::Kick => 0,
            Role::Snare => 4,
            Role::Hats => 8,
            Role::Bass => 12,
            Role::Vocal => 16,
            Role::Keys => 20,
            Role::Guitar => 24,
            Role::Fx => 28,
            Role::Other => 31,
        };
        TRACK_COLORS[at]
    }

    /// The role a file's own name states, if it does: tokens such as "kick", "snare", "vox",
    /// "gtr". A name is the strongest evidence there is, so it wins over the content.
    pub fn from_stem_name(stem: &str) -> Option<Role> {
        let lower = stem.to_lowercase();
        let tokens: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect();
        let has = |set: &[&str]| tokens.iter().any(|t| set.contains(t));
        if has(&["kick", "kik", "bd", "bassdrum", "bass_drum"]) {
            Some(Role::Kick)
        } else if has(&["snare", "snr", "clap", "claps", "rim", "rimshot", "sd"]) {
            Some(Role::Snare)
        } else if has(&[
            "hat", "hats", "hihat", "hihats", "hh", "ride", "crash", "cymbal", "cymbals",
            "shaker", "tamb", "tambourine", "perc",
        ]) {
            Some(Role::Hats)
        } else if has(&["bass", "basses", "sub", "subbass", "bassline"]) {
            Some(Role::Bass)
        } else if has(&[
            "vocal", "vocals", "vox", "voice", "lv", "leadvox", "bgv", "bgvs", "choir",
            "acapella", "acappella",
        ]) {
            Some(Role::Vocal)
        } else if has(&[
            "keys", "key", "piano", "pianos", "ep", "rhodes", "wurli", "organ", "synth",
            "synths", "pad", "pads", "arp", "pluck", "bell", "bells",
        ]) {
            Some(Role::Keys)
        } else if has(&["guitar", "guitars", "gtr", "gtrs", "strum", "riff"]) {
            Some(Role::Guitar)
        } else if has(&[
            "fx", "sfx", "noise", "riser", "sweep", "impact", "whoosh", "texture", "amb",
            "ambience",
        ]) {
            Some(Role::Fx)
        } else {
            None
        }
    }
}

/// The facts about a file the listing shows without reading the whole thing again.
#[derive(Clone, Debug, Default)]
pub struct FileInfo {
    pub duration: f64,
    pub tempo: Option<f64>,
    pub rate: u32,
    pub channels: usize,
}

/// What the detector thinks, in words. A role means it has a guess; `None` means it does not.
#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    pub role: Option<Role>,
    /// The name stated the role (rather than the content).
    pub via_name: bool,
}

impl Detection {
    /// The confidence as words: "likely kick" or "unclear — no guess". There is deliberately
    /// no percentage: the guess is a handful of features, not a calibrated probability.
    pub fn label(&self) -> String {
        match self.role {
            Some(role) => {
                let name = role.label().to_string();
                trf("likely {}", &[&name])
            }
            None => tr("unclear — no guess").to_string(),
        }
    }
}

/// The signal features the content detector uses, all computed here, with no model and no
/// network. `low`/`mid`/`high` are the share of spectral magnitude below 200 Hz, from 200 Hz to
/// 2 kHz, and above 2 kHz. `width` is the side/mid RMS ratio.
#[derive(Clone, Debug, Default)]
pub struct Features {
    pub centroid: f32,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub crest: f32,
    pub transients_per_s: f32,
    pub width: f32,
    pub pitch: Option<f32>,
}

/// One file in the listing. The name and track name start as the file's stem; role and colour
/// are editable; `order` is the row's place in the list (and so the track order).
#[derive(Clone, Debug)]
pub struct StemRow {
    pub path: PathBuf,
    pub name: String,
    pub track_name: String,
    pub role: Role,
    pub color: Color32,
    pub info: FileInfo,
    pub detection: Detection,
    pub error: Option<String>,
    /// The file is still being read (its facts and the content detection, which decodes the
    /// whole file): the row is shown at once and fills in when its read comes back (Q24).
    pub reading: bool,
}

impl StemRow {
    /// Reads one file: its facts, its features, and the detection. A file that cannot be read
    /// still appears in the listing (named), so the screen can say why rather than losing it.
    pub fn new(path: &Path) -> Self {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("stem")
            .to_string();
        let named = Role::from_stem_name(&stem);
        let mut error = None;
        let mut info = FileInfo::default();
        let mut features = Features::default();
        match AudioFile::open(path) {
            Ok(file) => {
                info.duration = file.duration_secs();
                info.rate = file.sample_rate;
                info.channels = file.channels;
                if let Ok(analysis) = file.analyze() {
                    info.tempo = analysis.tempo.as_ref().map(|t| t.bpm);
                }
                match file.decode_stereo() {
                    Ok((samples, rate)) => {
                        features = analyse(&samples, rate, file.channels);
                    }
                    Err(e) => error = Some(e.to_string()),
                }
            }
            Err(e) => error = Some(e.to_string()),
        }
        let detection = detect(named, &features);
        let role = detection.role.unwrap_or(Role::Other);
        Self {
            path: path.to_path_buf(),
            name: stem.clone(),
            track_name: stem,
            role,
            color: role.color(),
            info,
            detection,
            error,
            reading: false,
        }
    }

    /// A row as the screen opens it, before the file is read: its name, its role from the name,
    /// and nothing else. The read replaces it through [`StemImport::poll`].
    pub fn reading(path: &Path) -> Self {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("stem")
            .to_string();
        let named = Role::from_stem_name(&stem);
        let detection = detect(named, &Features::default());
        let role = detection.role.unwrap_or(Role::Other);
        Self {
            path: path.to_path_buf(),
            name: stem.clone(),
            track_name: stem,
            role,
            color: role.color(),
            info: FileInfo::default(),
            detection,
            error: None,
            reading: true,
        }
    }

    /// The row's place in the list, and whether it is still being read, for the screen.
    pub fn status(&self) -> Option<&'static str> {
        self.reading.then_some("Loading…")
    }
}

/// The bulk-rename fields. `apply` is one step; `undo` restores the names from before it.
#[derive(Clone, Default, Debug)]
pub struct BulkRename {
    pub prefix: String,
    pub suffix: String,
    pub search: String,
    pub replace: String,
    undo: Vec<Vec<(String, String)>>,
}

impl BulkRename {
    fn snapshot(&mut self, rows: &[StemRow]) {
        self.undo.push(
            rows.iter()
                .map(|r| (r.name.clone(), r.track_name.clone()))
                .collect(),
        );
    }

    /// Applies prefix, suffix and search/replace to every row's name. A track name that still
    /// matched the old name follows it; a track name the user changed is left alone.
    pub fn apply(&mut self, rows: &mut [StemRow]) {
        self.snapshot(rows);
        for row in rows {
            let old = row.name.clone();
            let mut name = format!("{}{}{}", self.prefix, old, self.suffix);
            if !self.search.is_empty() {
                name = name.replace(&self.search, &self.replace);
            }
            if row.track_name == old {
                row.track_name = name.clone();
            }
            row.name = name;
        }
    }

    /// Names every row from its role, numbered when a role appears more than once.
    pub fn name_from_role(&mut self, rows: &mut [StemRow]) {
        self.snapshot(rows);
        let mut counts = std::collections::HashMap::new();
        for row in rows {
            let n = counts.entry(row.role).or_insert(0usize);
            *n += 1;
            let old = row.name.clone();
            let name = format!("{} {}", row.role.label(), n);
            if row.track_name == old {
                row.track_name = name.clone();
            }
            row.name = name;
        }
    }

    /// Restores the names from before the last `apply`/`name_from_role`.
    pub fn undo(&mut self, rows: &mut [StemRow]) {
        let Some(before) = self.undo.pop() else {
            return;
        };
        for (row, (name, track)) in rows.iter_mut().zip(before) {
            row.name = name;
            row.track_name = track;
        }
    }
}

/// The screen's state. The project is untouched until the Import button lands the set.
pub struct StemImport {
    pub rows: Vec<StemRow>,
    pub bulk: BulkRename,
    pub target: Option<DropTarget>,
    pub session_rate: u32,
    /// Rows still being read, coming back one at a time from the reader thread.
    arriving: std::sync::mpsc::Receiver<(usize, StemRow)>,
    pending: usize,
}

impl StemImport {
    /// Opens the screen at once: every row is there by name, and a background thread reads the
    /// files (their facts and the content detection) and fills the rows in as it goes. A set of
    /// twenty stems used to block the window until all twenty were decoded (Q24).
    pub fn new(paths: Vec<PathBuf>, target: Option<DropTarget>, session_rate: u32) -> Self {
        let (tx, arriving) = std::sync::mpsc::channel();
        let jobs: Vec<(usize, PathBuf)> = paths.iter().cloned().enumerate().collect();
        let spawned = std::thread::Builder::new()
            .name("prowave-stem-read".into())
            .spawn(move || {
                for (i, path) in jobs {
                    if tx.send((i, StemRow::new(&path))).is_err() {
                        break;
                    }
                }
            })
            .is_ok();
        if !spawned {
            // No thread to read on (the system refused one): read here rather than show rows
            // that never fill in.
            let rows = paths.iter().map(|p| StemRow::new(p)).collect();
            return Self {
                rows,
                bulk: BulkRename::default(),
                target,
                session_rate,
                arriving,
                pending: 0,
            };
        }
        let rows = paths.iter().map(|p| StemRow::reading(p)).collect();
        Self {
            rows,
            bulk: BulkRename::default(),
            target,
            session_rate,
            arriving,
            pending: paths.len(),
        }
    }

    /// Takes the rows that have been read since the last frame. Returns whether one arrived.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((i, row)) = self.arriving.try_recv() {
            if let Some(slot) = self.rows.get_mut(i) {
                *slot = row;
            }
            self.pending = self.pending.saturating_sub(1);
            changed = true;
        }
        changed
    }

    /// Waits until every row has been read.
    pub fn wait(&mut self) {
        while self.pending > 0 {
            match self.arriving.recv() {
                Ok((i, row)) => {
                    if let Some(slot) = self.rows.get_mut(i) {
                        *slot = row;
                    }
                    self.pending -= 1;
                }
                Err(_) => self.pending = 0,
            }
        }
    }

    /// Whether a row is still being read (the Import button waits for them).
    pub fn reading(&self) -> bool {
        self.pending > 0
    }

    /// Makes the set land: one audio track per row, in row order, at the drop's bar (or the
    /// playhead's), each with the row's track name and colour. Returns the status line and the
    /// regions to select. The caller records one undo step for the whole set.
    pub fn land(
        &self,
        p: &mut Project,
        ctx: &egui::Context,
    ) -> (String, Vec<(usize, usize)>) {
        let bar = self
            .target
            .map(|t| t.bar)
            .unwrap_or_else(|| p.beats_to_bar(p.position_beats).floor() as u32 + 1);
        let options = crate::drop_import::remembered_options();
        let project_bpm = f64::from(p.tempo);
        let cache = crate::import_convert::cache_root();
        let mut select = Vec::new();
        let mut failed: Vec<String> = Vec::new();
        for row in &self.rows {
            let name = row.name.clone();
            if let Some(error) = &row.error {
                failed.push(format!("{name}: {error}"));
                continue;
            }
            let prepared = if let Some(cache) = cache.as_deref() {
                match crate::import_convert::prepare(
                    &row.path,
                    self.session_rate,
                    project_bpm,
                    options.stretch,
                    options.convert,
                    cache,
                ) {
                    Ok(p) => p,
                    Err(e) => {
                        failed.push(format!("{name}: {e}"));
                        continue;
                    }
                }
            } else {
                row.path.clone()
            };
            match crate::import::import_audio_at(p, &prepared, bar, ctx) {
                Ok(ti) => {
                    if let Some(track) = p.tracks.get_mut(ti) {
                        track.name = row.track_name.clone();
                        track.color = row.color;
                    }
                    select.push((ti, 0));
                }
                Err(e) => failed.push(format!("{name}: {e}")),
            }
        }
        let added = select.len();
        let mut status = if added > 0 {
            trf("imported {} stems", &[&added])
        } else {
            tr("Nothing was imported.").to_string()
        };
        if !failed.is_empty() {
            status = format!("{status}; {}", trf("could not read {}", &[&failed.join(", ")]));
        }
        (status, select)
    }
}

/// Whether a set of dropped/selected paths is a stem set: at least two files, all audio. A
/// single file keeps the old path (and never opens this screen).
pub fn is_stem_set(paths: &[PathBuf]) -> bool {
    paths.len() >= 2 && paths.iter().all(|p| crate::import::is_audio_path(p))
}

/// Opens the screen if `paths` is a stem set. Returns whether it opened; the caller then does
/// not start the old import.
pub fn open(
    paths: &[PathBuf],
    target: Option<DropTarget>,
    session_rate: u32,
    slot: &mut Option<StemImport>,
) -> bool {
    if !is_stem_set(paths) {
        return false;
    }
    *slot = Some(StemImport::new(paths.to_vec(), target, session_rate));
    true
}

/// Draws the screen while it is open; returns whether the project changed (so the caller
/// records one undo step). Import lands the set; Cancel/Escape leaves the project untouched.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut crate::UiState) -> bool {
    let Some(mut screen) = s.stem_import.take() else {
        return false;
    };
    // The rows the reader thread has finished since the last frame; while any are still out,
    // the window keeps drawing so they appear as they come.
    screen.poll();
    if screen.reading() {
        ctx.request_repaint();
    }
    let mut import = false;
    let mut cancel = false;
    let frame = egui::Frame::new()
        .fill(Color32::from_rgb(30, 33, 36))
        .stroke(Stroke::new(1.0, Color32::from_rgb(70, 72, 76)))
        .corner_radius(10)
        .inner_margin(egui::Margin::same(14));
    egui::Window::new(tr("Import Stems"))
        .id(egui::Id::unique("stem_import_screen"))
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(1120.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr("Import Stems"))
                        .strong()
                        .size(16.0)
                        .color(Color32::WHITE),
                );
                ui.add_space(8.0);
                ui.small(trf("{} files", &[&screen.rows.len()]));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr("Bulk Rename")).strong());
                ui.label(tr("Prefix"));
                ui.add(egui::TextEdit::singleline(&mut screen.bulk.prefix).desired_width(64.0));
                ui.label(tr("Suffix"));
                ui.add(egui::TextEdit::singleline(&mut screen.bulk.suffix).desired_width(64.0));
                ui.label(tr("Search"));
                ui.add(egui::TextEdit::singleline(&mut screen.bulk.search).desired_width(72.0));
                ui.label(tr("Replace"));
                ui.add(egui::TextEdit::singleline(&mut screen.bulk.replace).desired_width(72.0));
                if ui.button(tr("Apply")).clicked() {
                    screen.bulk.apply(&mut screen.rows);
                }
                if ui.button(tr("Name from Role")).clicked() {
                    screen.bulk.name_from_role(&mut screen.rows);
                }
                if ui.button(tr("Undo")).clicked() {
                    screen.bulk.undo(&mut screen.rows);
                }
            });
            ui.add_space(6.0);
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(480.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Grid::new("stem_import_rows")
                        .striped(true)
                        .num_columns(10)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            for h in [
                                tr("Name"),
                                tr("Detected"),
                                tr("Role"),
                                tr("Colour"),
                                tr("Length"),
                                tr("Tempo"),
                                tr("Sample Rate"),
                                tr("Channels"),
                                tr("Track"),
                                " ",
                            ] {
                                ui.label(RichText::new(h).small().strong());
                            }
                            ui.end_row();
                            let mut moves: Vec<(usize, i8)> = Vec::new();
                            for i in 0..screen.rows.len() {
                                if let Some(dir) = row_ui(ui, &mut screen.rows[i], i) {
                                    moves.push((i, dir));
                                }
                                ui.end_row();
                            }
                            for (i, dir) in moves {
                                if dir < 0 && i > 0 {
                                    screen.rows.swap(i, i - 1);
                                } else if dir > 0 && i + 1 < screen.rows.len() {
                                    screen.rows.swap(i, i + 1);
                                }
                            }
                        });
                });
            ui.add_space(6.0);
            ui.separator();
            ui.horizontal(|ui| {
                if let Some(row) = screen.rows.iter().find(|r| r.error.is_some()) {
                    ui.small(
                        RichText::new(format!(
                            "{}: {}",
                            row.name,
                            row.error.as_deref().unwrap_or("")
                        ))
                        .color(Color32::from_rgb(0xf0, 0xa0, 0x80)),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = trf("Import {} Stems", &[&screen.rows.len()]);
                    // A row still being read has no facts and no detected role yet: import
                    // once they are all in.
                    if ui
                        .add_enabled(
                            !screen.rows.is_empty() && !screen.reading(),
                            egui::Button::new(label),
                        )
                        .clicked()
                    {
                        import = true;
                    }
                });
            });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        cancel = true;
    }
    if import {
        let (status, select) = screen.land(p, ctx);
        s.status = Some(status);
        if !select.is_empty() {
            s.tracks.select_many(&select);
        }
        true
    } else {
        if !cancel {
            s.stem_import = Some(screen);
        }
        false
    }
}

fn row_ui(ui: &mut egui::Ui, row: &mut StemRow, i: usize) -> Option<i8> {
    ui.add_sized([140.0, 20.0], egui::TextEdit::singleline(&mut row.name));
    let (detected, detected_color) = if row.reading {
        (tr("Loading…").to_string(), Color32::from_rgb(0x8a, 0x8a, 0x8a))
    } else if row.detection.role.is_some() {
        (row.detection.label(), Color32::from_rgb(0x9e, 0xd8, 0xb8))
    } else {
        (row.detection.label(), Color32::from_rgb(0x9a, 0x9a, 0x9a))
    };
    ui.label(RichText::new(detected).small().color(detected_color));
    egui::ComboBox::from_id_salt(("stem_role", i))
        .width(86.0)
        .selected_text(row.role.label())
        .show_ui(ui, |ui| {
            for role in Role::ALL {
                if ui
                    .selectable_label(row.role == role, tr(role.name()))
                    .clicked()
                {
                    row.role = role;
                    row.color = role.color();
                }
            }
        });
    let swatch = ui.add(
        egui::Button::new("")
            .fill(row.color)
            .min_size(Vec2::new(28.0, 18.0)),
    );
    egui::Popup::menu(&swatch).show(|ui| {
        ui.set_min_width(200.0);
        egui::Grid::new(("stem_colors", i))
            .spacing([3.0, 3.0])
            .show(ui, |ui| {
                for (n, color) in crate::track_dialogs::TRACK_COLORS.iter().enumerate() {
                    let r = ui.add(
                        egui::Button::new("")
                            .fill(*color)
                            .min_size(Vec2::new(20.0, 16.0)),
                    );
                    if r.clicked() {
                        row.color = *color;
                        ui.close();
                    }
                    if n % 8 == 7 {
                        ui.end_row();
                    }
                }
            });
    });
    ui.small(format!("{:.1} s", row.info.duration));
    ui.small(match row.info.tempo {
        Some(bpm) => format!("{bpm:.1}"),
        None => "—".to_string(),
    });
    ui.small(if row.info.rate > 0 {
        format!("{} Hz", row.info.rate)
    } else {
        "—".to_string()
    });
    ui.small(if row.info.channels > 0 {
        row.info.channels.to_string()
    } else {
        "—".to_string()
    });
    ui.add_sized([120.0, 20.0], egui::TextEdit::singleline(&mut row.track_name));
    let mut moved = None;
    ui.horizontal(|ui| {
        if i > 0 && ui.small_button("↑").on_hover_text(tr("Up")).clicked() {
            moved = Some(-1);
        }
        if ui.small_button("↓").on_hover_text(tr("Down")).clicked() {
            moved = Some(1);
        }
    });
    moved
}

/// The content detector, from the name first and then the features. It is deliberately a
/// handful of readable rules: a sine at 60 Hz reads as bass because the low share is high and
/// the pitch is low; a train of noise bursts reads as hats because the centroid is high and the
/// transients are dense; a name that says "kick" wins outright.
pub fn detect(named: Option<Role>, f: &Features) -> Detection {
    if let Some(role) = named {
        return Detection {
            role: Some(role),
            via_name: true,
        };
    }
    let role = if f.low > 0.5
        && f.pitch.is_some_and(|p| (40.0..300.0).contains(&p))
        && f.centroid < 1_500.0
    {
        Some(Role::Bass)
    } else if f.high > 0.4 && f.centroid > 2_500.0 && f.transients_per_s >= 2.0 {
        Some(Role::Hats)
    } else if f.low > 0.4
        && f.crest > 2.3
        && f.transients_per_s < 3.0
        && f.centroid < 1_200.0
    {
        Some(Role::Kick)
    } else if f.crest > 2.0 && f.mid > 0.2 && f.high > 0.15 && f.transients_per_s >= 0.8 {
        Some(Role::Snare)
    } else if f.pitch.is_some_and(|p| (80.0..600.0).contains(&p))
        && f.mid > 0.2
        && f.crest < 4.0
    {
        Some(Role::Vocal)
    } else if f.centroid > 4_000.0 && f.crest < 2.5 && f.width > 0.4 {
        Some(Role::Fx)
    } else {
        None
    };
    Detection {
        role,
        via_name: false,
    }
}

fn analyse(samples: &[f32], rate: u32, _channels: usize) -> Features {
    let frames = samples.len() / 2;
    let limit = (rate as usize).saturating_mul(12).min(frames);
    let mut mono = Vec::with_capacity(limit);
    let mut side = Vec::with_capacity(limit);
    for i in 0..limit {
        let l = samples[i * 2];
        let r = samples[i * 2 + 1];
        mono.push((l + r) * 0.5);
        side.push((l - r) * 0.5);
    }
    if mono.is_empty() {
        return Features::default();
    }
    let rms = (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt();
    let peak = mono.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    let side_rms = (side.iter().map(|s| s * s).sum::<f32>() / side.len() as f32).sqrt();
    let width = if rms > 1e-6 { side_rms / rms } else { 0.0 };
    let (centroid, low, mid, high) = spectral(&mono, rate);
    let duration = mono.len() as f32 / rate.max(1) as f32;
    let transients_per_s = transient_density(&mono, rate) / duration.max(0.01);
    Features {
        centroid,
        low,
        mid,
        high,
        crest: if rms > 1e-6 { peak / rms } else { 0.0 },
        transients_per_s,
        width,
        pitch: pitch(&mono, rate),
    }
}

/// The first ten seconds' own onsets: 10 ms RMS frames, a hit when the level jumps from quiet
/// to above 0.05. Enough to tell a sustained part from a dense hat pattern.
fn transient_density(mono: &[f32], rate: u32) -> f32 {
    let win = ((rate as f32) * 0.01) as usize;
    if win == 0 {
        return 0.0;
    }
    let env: Vec<f32> = mono
        .chunks(win)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let mut hits = 0.0f32;
    let mut quiet = 0;
    for e in env {
        if e > 0.05 && quiet >= 2 {
            hits += 1.0;
            quiet = 0;
        } else if e < 0.02 {
            quiet += 1;
        }
    }
    hits
}

/// Spectral centroid and the low/mid/high shares, from four windowed 1024-point FFTs. The DFT
/// is a small radix-2 transform; the stems screen runs off the audio thread and only reads a
/// handful of windows.
fn spectral(mono: &[f32], rate: u32) -> (f32, f32, f32, f32) {
    const N: usize = 1024;
    if mono.len() < N {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let starts = [
        0,
        (mono.len() - N) / 3,
        2 * (mono.len() - N) / 3,
        mono.len() - N,
    ];
    let hann: Vec<f32> = (0..N)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (N - 1) as f32).cos())
        .collect();
    let mut total = 0.0f32;
    let mut centroid = 0.0f32;
    let (mut low, mut mid, mut high) = (0.0f32, 0.0f32, 0.0f32);
    let mut re = vec![0.0f32; N];
    let mut im = vec![0.0f32; N];
    for start in starts {
        for i in 0..N {
            re[i] = mono[start + i] * hann[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        for k in 1..N / 2 {
            let mag = (re[k] * re[k] + im[k] * im[k]).sqrt();
            let f = k as f32 * rate as f32 / N as f32;
            total += mag;
            centroid += f * mag;
            if f < 200.0 {
                low += mag;
            } else if f < 2_000.0 {
                mid += mag;
            } else {
                high += mag;
            }
        }
    }
    if total <= 1e-9 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    (
        centroid / total,
        low / total,
        mid / total,
        high / total,
    )
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = (i as u32).reverse_bits() >> (32 - bits);
        if (j as usize) > i {
            re.swap(i, j as usize);
            im.swap(i, j as usize);
        }
    }
    let mut len = 2;
    while len <= n {
        let step = std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((step * k as f32).cos(), -(step * k as f32).sin());
                let a = start + k;
                let b = a + len / 2;
                let tr = re[b] * wr - im[b] * wi;
                let ti = re[b] * wi + im[b] * wr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// The strongest autocorrelation peak in the 60–1000 Hz range, if it is strong enough to be a
/// note rather than a rumble or noise.
fn pitch(mono: &[f32], rate: u32) -> Option<f32> {
    let n = mono.len().min(rate as usize / 2).max(1);
    let mean = mono[..n].iter().sum::<f32>() / n as f32;
    let x: Vec<f32> = mono[..n].iter().map(|s| s - mean).collect();
    let r0: f32 = x.iter().map(|s| s * s).sum();
    if r0 <= 1e-9 {
        return None;
    }
    let min_lag = (rate as f32 / 1_000.0).max(2.0) as usize;
    let max_lag = (rate as f32 / 60.0) as usize;
    let mut best = 0.0f32;
    let mut best_lag = 0;
    for lag in min_lag..=max_lag.min(n / 2) {
        let mut dot = 0.0f32;
        let mut energy = 0.0f32;
        for i in 0..n - lag {
            dot += x[i] * x[i + lag];
            energy += x[i + lag] * x[i + lag];
        }
        let norm = dot / (r0 * energy.max(1e-9)).sqrt();
        if norm > best {
            best = norm;
            best_lag = lag;
        }
    }
    if best >= 0.45 && best_lag > 0 {
        Some(rate as f32 / best_lag as f32)
    } else {
        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::UiState;
    use prowave_engine::write_wav;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("prowave-stems-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, samples: &[f32], rate: u32) {
        write_wav(path, samples, rate).unwrap();
    }

    fn tone(hz: f32, secs: f32, rate: u32) -> Vec<f32> {
        let n = (secs * rate as f32) as usize;
        let mut v = Vec::with_capacity(n);
        for i in 0..n {
            v.push(0.25 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin());
        }
        v
    }

    fn bursts(rate: u32, secs: f32) -> Vec<f32> {
        let n = (secs * rate as f32) as usize;
        let mut v = vec![0.0f32; n];
        let mut seed = 0x1234_5678u32;
        let period = (0.25 * rate as f32) as usize;
        let hit = (0.06 * rate as f32) as usize;
        for start in (0..n).step_by(period.max(1)) {
            for i in 0..hit.min(n - start) {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 0.35;
                // High-pass the burst a little so it reads as a hat, not a kick.
                v[start + i] = if i == 0 { noise } else { noise - v[start + i - 1] * 0.7 };
            }
        }
        v
    }

    fn stereo(v: &[f32]) -> Vec<f32> {
        v.iter().flat_map(|s| [*s, *s]).collect()
    }

    #[test]
    fn a_folder_of_named_stems_lands_with_the_expected_roles_and_colours() {
        let dir = tmp("named");
        let names = [
            ("Kick", Role::Kick),
            ("Snare", Role::Snare),
            ("Hats", Role::Hats),
            ("Bass", Role::Bass),
            ("Vocal", Role::Vocal),
            ("Keys", Role::Keys),
            ("Guitar", Role::Guitar),
            ("FX", Role::Fx),
        ];
        let mut paths = Vec::new();
        for (name, _) in names {
            let path = dir.join(format!("{name}.wav"));
            write(&path, &stereo(&tone(220.0, 0.3, 48_000)), 48_000);
            paths.push(path);
        }
        let mut screen = StemImport::new(paths, None, 48_000);
        screen.wait();
        assert_eq!(screen.rows.len(), names.len());
        for (row, (name, role)) in screen.rows.iter().zip(names) {
            assert_eq!(row.role, role, "{name}");
            assert_eq!(row.color, role.color(), "{name}");
            assert_eq!(row.name, name);
            assert!(row.detection.via_name, "{name}");
            assert!(row.error.is_none(), "{name}");
            assert!(row.info.rate > 0 && row.info.duration > 0.0, "{name}");
        }
    }

    #[test]
    fn the_content_detector_reads_a_sine_as_bass_and_a_noise_burst_train_as_hats() {
        let dir = tmp("content");
        let sine = dir.join("stem-a.wav");
        let hats = dir.join("stem-b.wav");
        write(&sine, &stereo(&tone(60.0, 2.0, 48_000)), 48_000);
        write(&hats, &stereo(&bursts(48_000, 2.0)), 48_000);
        let bass = StemRow::new(&sine);
        assert_eq!(bass.detection.role, Some(Role::Bass), "{:?}", bass.detection);
        let hat = StemRow::new(&hats);
        assert_eq!(hat.detection.role, Some(Role::Hats), "{:?}", hat.detection);
    }

    #[test]
    fn bulk_rename_renames_every_row_and_undoes() {
        let dir = tmp("bulk");
        let paths: Vec<PathBuf> = ["Kick", "Snare", "Bass"]
            .iter()
            .map(|n| {
                let p = dir.join(format!("{n}.wav"));
                write(&p, &stereo(&tone(100.0, 0.2, 48_000)), 48_000);
                p
            })
            .collect();
        let mut screen = StemImport::new(paths, None, 48_000);
        screen.wait();
        screen.bulk.prefix = "Set ".into();
        screen.bulk.suffix = " A".into();
        screen.bulk.apply(&mut screen.rows);
        assert!(screen.rows.iter().all(|r| r.name.starts_with("Set ") && r.name.ends_with(" A")));
        assert!(screen.rows.iter().all(|r| r.track_name.starts_with("Set ")));
        screen.bulk.search = "Set ".into();
        screen.bulk.replace = "Stem ".into();
        screen.bulk.apply(&mut screen.rows);
        assert!(screen.rows.iter().all(|r| r.name.starts_with("Stem ")));
        screen.bulk.undo(&mut screen.rows);
        assert!(screen.rows.iter().all(|r| r.name.starts_with("Set ")));
        screen.bulk.undo(&mut screen.rows);
        assert_eq!(screen.rows[0].name, "Kick");
        assert_eq!(screen.rows[1].name, "Snare");
        assert_eq!(screen.rows[2].name, "Bass");
    }

    /// Q24: the screen used to wait for every file to be decoded before it appeared. It now
    /// opens with every row by name (nothing read yet) and the rows fill in from a reader
    /// thread, one at a time.
    #[test]
    fn the_stem_screen_opens_before_the_files_are_read_and_the_rows_fill_in() {
        let dir = tmp("async");
        let paths: Vec<PathBuf> = ["Kick", "Snare", "stem-a", "Bass"]
            .iter()
            .map(|n| {
                let p = dir.join(format!("{n}.wav"));
                // A low sine in a file whose name says nothing: only the content read can
                // call it a bass.
                write(&p, &stereo(&tone(60.0, 0.5, 48_000)), 48_000);
                p
            })
            .collect();
        let mut screen = StemImport::new(paths, None, 48_000);
        assert_eq!(screen.rows.len(), 4, "every row is on the screen at once");
        assert!(
            screen.rows.iter().all(|r| r.reading),
            "nothing has been read yet: the rows come first"
        );
        assert!(screen.rows.iter().all(|r| !r.name.is_empty()), "named already");
        assert!(screen.reading(), "and the screen knows reads are out");

        // Poll as the app does each frame until every row is in.
        let started = std::time::Instant::now();
        while screen.reading() && started.elapsed() < std::time::Duration::from_secs(10) {
            screen.poll();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!screen.reading(), "the reads came back");
        assert!(screen.rows.iter().all(|r| !r.reading));
        assert!(
            screen.rows.iter().all(|r| r.info.rate == 48_000 && r.info.duration > 0.0),
            "the rows filled in with the files' facts"
        );
        let unnamed = screen.rows.iter().find(|r| r.name == "stem-a").unwrap();
        assert_eq!(
            unnamed.role,
            Role::Bass,
            "the content read replaced the name-only guess"
        );
        assert!(screen.rows.iter().all(|r| r.error.is_none()));
    }

    #[test]
    fn a_single_file_never_opens_the_screen() {
        let dir = tmp("single");
        let one = dir.join("Kick.wav");
        write(&one, &stereo(&tone(100.0, 0.2, 48_000)), 48_000);
        let mut s = UiState::new();
        assert!(!open(&[one.clone()], None, 48_000, &mut s.stem_import));
        assert!(s.stem_import.is_none());
        let two = dir.join("Snare.wav");
        write(&two, &stereo(&tone(200.0, 0.2, 48_000)), 48_000);
        assert!(open(&[one, two], None, 48_000, &mut s.stem_import));
        assert_eq!(s.stem_import.as_ref().map(|s| s.rows.len()), Some(2));
    }

    #[test]
    fn the_screen_draws_its_rows_and_the_import_button() {
        let dir = tmp("draw");
        let paths: Vec<PathBuf> = ["Kick", "Bass"]
            .iter()
            .map(|n| {
                let p = dir.join(format!("{n}.wav"));
                write(&p, &stereo(&tone(100.0, 0.2, 48_000)), 48_000);
                p
            })
            .collect();
        let mut s = UiState::new();
        s.stem_import = Some(StemImport::new(paths, None, 48_000));
        let mut p = Project::empty();
        let mut h = crate::ui_test::Harness::new(1400.0, 950.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| {
                show(ui.ctx(), &mut p, &mut s);
            });
        }
        assert!(s.stem_import.is_some(), "the screen stays open until Import/Cancel");
    }

    #[test]
    fn the_whole_stem_set_is_one_undo_step() {
        let dir = tmp("undo");
        let paths: Vec<PathBuf> = ["Kick", "Snare"]
            .iter()
            .map(|n| {
                let p = dir.join(format!("{n}.wav"));
                write(&p, &stereo(&tone(100.0, 0.2, 48_000)), 48_000);
                p
            })
            .collect();
        let mut screen = StemImport::new(paths, None, 48_000);
        screen.wait();
        let mut p = Project::empty();
        let before = p.tracks.len();
        let mut history = crate::undo::History::new(&p);
        let ctx = egui::Context::default();
        let (status, select) = screen.land(&mut p, &ctx);
        assert!(status.contains('2') || status.contains("2"), "{status}");
        assert_eq!(select.len(), 2);
        assert_eq!(p.tracks.len(), before + 2);
        assert_eq!(p.tracks[before].name, "Kick");
        assert_eq!(p.tracks[before + 1].name, "Snare");
        assert_eq!(p.tracks[before].color, Role::Kick.color());
        assert_eq!(p.tracks[before + 1].color, Role::Snare.color());
        history.record(&p);
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks.len(), before, "one undo removes the whole set");
    }
}
