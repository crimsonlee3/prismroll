//! Opening a Logic project: `prowave-logicx-import` decodes the bundle, this turns what it reads
//! into Pro Wave's own model — tempo and signature maps, tracks, MIDI regions with their notes,
//! and each track's channel strip with the plug-ins in its insert rack.
//!
//! A track is matched to its channel strip by the Environment channel the arrange row names
//! (`Track::channel`), never by the order the strips happen to sit in the file: the mixer strip
//! pool is not in arrange order, so a positional match puts every plug-in on the wrong strip.
//!
//! Audio regions are named in the project but their audio files are not copied or read here: a
//! Logic project points at files inside its own folder, and importing them needs the same
//! "where is the media" question the GarageBand import answers. Until then the import reports
//! them as missing rather than silently dropping them.

use crate::drum_kit::{DrumsUse, PadUse};
use crate::hosted_plugins::{self, Format};
use crate::model::{Note, Project, Region, RegionParams, SamplerUse, Track, TrackKind};
use crate::sampler_load::SamplerSource;
use prowave_engine::drum_machine::{PadKind, PADS};
use prowave_logicx_import::song::{
    self, PluginInsert, PluginKind, Song, Strip, NATIVE_INSTRUMENT_NAMES,
};
use std::path::{Path, PathBuf};

/// What an import produced: what was read, what was matched, and what was not — so a real
/// project says what it did instead of silently coming in short.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imported {
    pub tracks: usize,
    pub regions: usize,
    pub notes: usize,
    /// Audio regions the project names.
    pub audio_regions: usize,
    /// How many of them had a file that opened.
    pub audio_loaded: usize,
    /// Audio files the project names that were not found or would not open.
    pub missing: Vec<String>,
    /// Plug-in inserts put on a strip (a built-in effect, or a hosted Audio Unit).
    pub plugins_matched: usize,
    /// Plug-in inserts that could not be put on a strip, each as
    /// `Track "name", insert N: display name (Audio Unit codes)`.
    pub plugins_unmatched: Vec<String>,
    /// Instrument substitutions, one line per instrument track.
    pub instruments: Vec<String>,
    /// Sample files an instrument names that were not found in the bundle.
    pub samples_missing: Vec<String>,
}

impl Imported {
    /// What the status line says: tracks, regions, notes, audio, plug-ins, instruments.
    pub fn summary(&self) -> String {
        let mut line = format!(
            "{} tracks, {} regions, {} notes",
            self.tracks, self.regions, self.notes
        );
        if self.audio_regions > 0 {
            line.push_str(&format!(
                ", audio {}/{}",
                self.audio_loaded, self.audio_regions
            ));
        }
        line.push_str(&format!(
            ", plug-ins {} matched, {} unmatched",
            self.plugins_matched,
            self.plugins_unmatched.len()
        ));
        if !self.plugins_unmatched.is_empty() {
            line.push_str(" (");
            line.push_str(&self.plugins_unmatched.join("; "));
            line.push(')');
        }
        if !self.instruments.is_empty() {
            line.push_str("; instruments: ");
            line.push_str(&self.instruments.join("; "));
        }
        if !self.samples_missing.is_empty() {
            line.push_str("; samples missing: ");
            line.push_str(&self.samples_missing.join(", "));
        }
        if !self.missing.is_empty() {
            line.push_str(&format!("; {} audio files not found", self.missing.len()));
        }
        line
    }
}

/// Why a project could not be imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The bundle or its `ProjectData` could not be read.
    Read(String),
    /// The project has no musical content this importer understands yet.
    Nothing,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(why) => f.write_str(why),
            Self::Nothing => f.write_str("the project has nothing this importer can read yet"),
        }
    }
}

impl std::error::Error for Error {}

/// Where an audio region's file lives: the folder Logic recorded, or beside the bundle.
fn resolve_audio_file(bundle: &Path, region: &song::AudioRegion) -> Option<PathBuf> {
    let name = region.file_name.trim();
    if name.is_empty() {
        return None;
    }
    let folder = region.folder.trim();
    let mut candidates: Vec<PathBuf> = Vec::new();
    let direct = Path::new(name);
    if direct.is_absolute() {
        candidates.push(direct.to_path_buf());
    }
    if !folder.is_empty() {
        let f = Path::new(folder);
        candidates.push(if f.is_absolute() {
            f.join(name)
        } else {
            bundle.join(f).join(name)
        });
    }
    candidates.push(bundle.join(name));
    candidates.push(bundle.join("Audio Files").join(name));
    candidates.push(bundle.join("Media").join("Audio Files").join(name));
    candidates.into_iter().find(|p| p.is_file())
}

/// Where a sample an instrument names lives. The state saves a name (relative to the bundle),
/// a path, or just a file name; the bundle's own media folder is tried for each.
fn resolve_sample(bundle: &Path, reference: &str) -> Option<PathBuf> {
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    let path = Path::new(reference);
    if path.is_absolute() && path.is_file() {
        return Some(path.to_path_buf());
    }
    let name = path.file_name()?;
    let mut candidates: Vec<PathBuf> = vec![bundle.join(path)];
    candidates.push(bundle.join("Media").join("Audio Files").join(name));
    candidates.push(bundle.join("Audio Files").join(name));
    candidates.push(bundle.join(name));
    candidates.into_iter().find(|p| p.is_file())
}

/// The `.logicx` bundle itself: the path, or the single bundle inside a folder project.
fn bundle_of(path: &Path) -> Option<PathBuf> {
    if path.join("Alternatives").is_dir() {
        return Some(path.to_path_buf());
    }
    let entries = std::fs::read_dir(path).ok()?;
    for entry in entries.flatten() {
        let candidate = entry.path();
        if candidate.is_dir()
            && candidate.extension().and_then(|e| e.to_str()) == Some("logicx")
            && candidate.join("Alternatives").is_dir()
        {
            return Some(candidate);
        }
    }
    None
}

/// The channel strip of `track`: the strip whose Environment channel the arrange row names.
fn strip_of<'a>(song: &'a Song, track: &song::Track) -> Option<&'a Strip> {
    song.strips
        .iter()
        .find(|strip| strip.channel == Some(track.channel))
}

/// Whether an insert is a track's instrument rather than an effect.
fn is_instrument_insert(insert: &PluginInsert) -> bool {
    match &insert.plugin {
        PluginKind::AudioUnit { type_code, .. } => type_code == "aumu",
        PluginKind::Native => {
            let name = insert.name.to_ascii_lowercase();
            NATIVE_INSTRUMENT_NAMES
                .iter()
                .any(|known| name.contains(known))
        }
    }
}

/// What an insert became: a built-in effect, a hosted plug-in, or nothing.
enum Matched {
    Builtin(prowave_engine::FxKind),
    Hosted(u32),
    Instrument,
    Unmatched,
}

/// Puts one reader insert (its saved identity, not its position) on the track's strip.
fn match_insert(insert: &PluginInsert, catalog: &[hosted_plugins::PluginInfo]) -> Matched {
    if is_instrument_insert(insert) {
        // The instrument slot: the instrument itself is handled apart from the effect rack
        // (a Logic instrument is mapped to ours; an Audio Unit instrument is hosted).
        return Matched::Instrument;
    }
    match &insert.plugin {
        PluginKind::Native => match prowave_engine::FxKind::from_name(&insert.name) {
            Some(kind) => Matched::Builtin(kind),
            None => Matched::Unmatched,
        },
        PluginKind::AudioUnit { .. } => {
            let Some(id) = insert.plugin.audio_unit_id() else {
                return Matched::Unmatched;
            };
            match catalog
                .iter()
                .find(|info| info.format == Format::AudioUnit && info.id == id)
            {
                // The strip gets the plug-in this project used, with its saved state put
                // aside for the engine to restore when it loads it.
                Some(info) => Matched::Hosted(hosted_plugins::add(info, None)),
                None => Matched::Unmatched,
            }
        }
    }
}

/// Puts the track's instrument slot on the track: an Audio Unit that is installed runs as our
/// instrument plug-in; a named kit becomes our Drum Machine (its samples on the pads) and a
/// single-sample instrument our Quick Sampler. What was substituted, and what could not be, is
/// reported in `out` — an instrument track must never silently fall back to the default synth.
fn apply_instrument(
    p: &mut Project,
    ti: usize,
    bundle: &Path,
    track_kind: song::TrackKind,
    insert: &PluginInsert,
    catalog: &[hosted_plugins::PluginInfo],
    out: &mut Imported,
) {
    let track_name = p.tracks[ti].name.clone();
    if track_kind != song::TrackKind::Instrument {
        out.instruments.push(format!(
            "{track_name}: instrument \"{}\" on an audio strip ignored",
            insert.name
        ));
        return;
    }
    // A third-party Audio Unit instrument: play it through the plug-in host.
    if let PluginKind::AudioUnit { type_code, .. } = &insert.plugin {
        if type_code == "aumu" {
            let installed = insert.plugin.audio_unit_id().and_then(|id| {
                catalog
                    .iter()
                    .find(|info| info.format == Format::AudioUnit && info.id == id)
            });
            match installed {
                Some(info) => {
                    let hosted = hosted_plugins::add(info, None);
                    p.tracks[ti].plugin_instrument = Some(hosted);
                    out.instruments
                        .push(format!("{track_name} → hosted Audio Unit \"{}\"", insert.name));
                }
                None => out.instruments.push(format!(
                    "{track_name}: Audio Unit instrument \"{}\" not installed, kept the default synth",
                    insert.name
                )),
            }
            return;
        }
    }
    // The samples the instrument's state names; those the bundle does not hold are reported.
    let mut samples = Vec::new();
    for reference in &insert.samples {
        match resolve_sample(bundle, reference) {
            Some(path) => samples.push(path),
            None => out
                .samples_missing
                .push(format!("{track_name}: {reference}")),
        }
    }
    let label = if insert.preset.trim().is_empty() {
        insert.name.clone()
    } else {
        insert.preset.trim().to_string()
    };
    let lower = format!("{} {}", insert.name, insert.preset).to_ascii_lowercase();
    let is_kit = lower.contains("drum") || lower.contains("kit");
    let is_quick = lower.contains("quick sampl");
    if is_kit {
        // A named kit: our Drum Machine, with the kit's samples on its pads in key order.
        let mut drums = DrumsUse::new();
        for (pad, path) in samples.iter().take(PADS).enumerate() {
            drums.pads[pad] = PadUse {
                settings: PadKind::Sample.settings(),
                sample: Some(path.clone()),
            };
        }
        let pads = samples.len().min(PADS);
        p.tracks[ti].instrument = Some("Drum Machine");
        p.tracks[ti].drums = Some(drums);
        let missing = insert.samples.len().saturating_sub(pads);
        out.instruments.push(if missing > 0 {
            format!(
                "{track_name} → Drum Machine \"{label}\" ({pads} pads; {missing} samples missing, default drums on the rest)"
            )
        } else {
            format!("{track_name} → Drum Machine \"{label}\" ({pads} pads)")
        });
    } else if is_quick || samples.len() == 1 {
        // A single sample: the Quick Sampler, playing it at its own pitch on every key.
        match samples.first() {
            Some(path) => {
                p.tracks[ti].instrument = Some("Quick Sampler");
                p.tracks[ti].sampler = Some(SamplerUse::new(SamplerSource::Audio {
                    path: path.clone(),
                    root: 60,
                    looped: false,
                }));
                out.instruments.push(format!(
                    "{track_name} → Quick Sampler ({})",
                    path.file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                ));
            }
            None => out.instruments.push(format!(
                "{track_name}: Quick Sampler \"{label}\" has no sample in the bundle, kept the default synth"
            )),
        }
    } else if samples.is_empty() {
        out.instruments.push(format!(
            "{track_name}: Logic instrument \"{label}\" not mapped and no samples in the bundle, kept the default synth"
        ));
    } else {
        out.instruments.push(format!(
            "{track_name}: Logic instrument \"{label}\" not mapped ({} samples), kept the default synth",
            samples.len()
        ));
    }
}

/// Reads a Logic project into `p`, adding its tracks, with the plug-ins installed here.
pub fn import(p: &mut Project, path: &Path, ctx: &egui::Context) -> Result<Imported, Error> {
    import_with_catalog(p, path, ctx, &hosted_plugins::catalog())
}

/// Reads a Logic project into `p`, matching plug-ins against `catalog` (the installed
/// plug-ins). Tests pass a synthetic catalog; the app passes `hosted_plugins::catalog()`.
pub fn import_with_catalog(
    p: &mut Project,
    path: &Path,
    ctx: &egui::Context,
    catalog: &[hosted_plugins::PluginInfo],
) -> Result<Imported, Error> {
    let bundle = bundle_of(path)
        .ok_or_else(|| Error::Read("the path is not a Logic project bundle".to_string()))?;
    let info = prowave_logicx_import::read(&bundle).map_err(|e| Error::Read(e.to_string()))?;
    let data_path = bundle
        .join("Alternatives")
        .join(format!("{:03}", info.alternative))
        .join("ProjectData");
    let data = std::fs::read(&data_path)
        .map_err(|e| Error::Read(format!("{}: {e}", data_path.display())))?;
    let song = song::read_song(&data).map_err(|e| Error::Read(e.to_string()))?;

    // Logic's tempo map, in beats from bar 1.
    let ppq = f64::from(song::PPQ);
    p.tempo = song
        .tempos
        .first()
        .map_or(info.tempo as f32, |(_, bpm)| *bpm as f32);

    // A fresh project carries one empty track; an import replaces it rather than leaving a
    // stray empty channel beside the imported material.
    if p.tracks.len() == 1 && p.tracks[0].regions.is_empty() {
        p.tracks.clear();
        p.selected_track = 0;
    }
    let mut out = Imported::default();
    for (index, track) in song.tracks.iter().enumerate() {
        let kind = match track.kind {
            song::TrackKind::Audio => TrackKind::Audio,
            song::TrackKind::Instrument => TrackKind::Instrument,
        };
        let ti = p.add_track(kind);
        p.tracks[ti].name = if track.name.is_empty() {
            format!("Track {}", index + 1)
        } else {
            track.name.clone()
        };
        out.tracks += 1;
        for region in &track.midi {
            out.regions += 1;
            let notes: Vec<Note> = region
                .notes
                .iter()
                .map(|n| Note {
                    // Logic counts ticks from the region's start at 960 PPQ.
                    start: (f64::from(n.tick) / ppq) as f32,
                    len: (f64::from(n.length) / ppq).max(1.0 / 960.0) as f32,
                    pitch: n.pitch.min(127),
                    vel: n.velocity.clamp(1, 127),
                    muted: false,
                })
                .collect();
            out.notes += notes.len();
            let start_bar = p.beats_to_bar(f64::from(region.start) / ppq) as f32 + 1.0;
            let len_bars = (f64::from(region.length) / ppq).max(1.0) as f32;
            p.tracks[ti].regions.push(Region {
                name: if region.name.is_empty() {
                    "Region".to_string()
                } else {
                    region.name.clone()
                },
                start_bar,
                len_bars,
                notes,
                controls: Vec::new(),
                folder: None,
                generated: None,
                audio: None,
                params: RegionParams::default(),
            });
        }
        for region in &track.audio {
            out.audio_regions += 1;
            match resolve_audio_file(&bundle, region) {
                Some(file_path) => match prowave_engine::AudioFile::open(&file_path) {
                    Ok(file) => {
                        let audio = crate::import::audio_region(file, ctx);
                        let start_bar = p.beats_to_bar(f64::from(region.start) / ppq) as f32 + 1.0;
                        // The region is as long as the part of the file it plays.
                        let secs = if region.sample_rate > 0 {
                            f64::from(region.frames) / f64::from(region.sample_rate)
                        } else {
                            audio.file.duration_secs()
                        };
                        let start = p.bar_to_beats(f64::from(start_bar) - 1.0);
                        let end = p.tempo_map().advance(start, secs);
                        let len_bars = (p.beats_to_bar(end) - f64::from(start_bar - 1.0)) as f32;
                        let name = if region.name.is_empty() {
                            region.file_name.clone()
                        } else {
                            region.name.clone()
                        };
                        p.tracks[ti].regions.push(Region {
                            name,
                            start_bar,
                            len_bars,
                            notes: Vec::new(),
                            controls: Vec::new(),
                            folder: None,
                            generated: None,
                            audio: Some(audio),
                            params: RegionParams::default(),
                        });
                        out.audio_loaded += 1;
                    }
                    Err(e) => out.missing.push(format!("{}: {e}", region.file_name)),
                },
                None => out.missing.push(region.file_name.clone()),
            }
        }
        // The strip named by this track's channel — not the next strip in the file. Its
        // effects go on the track with the identity they were saved with; anything that
        // cannot be put there is reported by name rather than dropped or shifted. The
        // instrument slot is set apart: a Logic instrument has to become one of ours, and a
        // track that keeps the default synth says so.
        let mut instrument_seen = false;
        if let Some(strip) = strip_of(&song, track) {
            if let Some(insert) = strip
                .inserts
                .iter()
                .find(|insert| is_instrument_insert(insert))
            {
                instrument_seen = true;
                apply_instrument(p, ti, &bundle, track.kind, insert, catalog, &mut out);
            }
            for insert in &strip.inserts {
                match match_insert(insert, catalog) {
                    Matched::Builtin(kind) => {
                        p.tracks[ti].inserts.push(crate::model::Insert::new(kind));
                        out.plugins_matched += 1;
                    }
                    Matched::Hosted(hosted) => {
                        p.tracks[ti]
                            .inserts
                            .push(crate::model::Insert::new_hosted(hosted));
                        out.plugins_matched += 1;
                    }
                    Matched::Instrument => {}
                    Matched::Unmatched => out.plugins_unmatched.push(format!(
                        "{}: {} ({})",
                        track.name,
                        insert.name,
                        insert.plugin.describe()
                    )),
                }
            }
        }
        if track.kind == song::TrackKind::Instrument && !instrument_seen {
            out.instruments.push(format!(
                "{}: no instrument identity readable, kept the default synth",
                track.name
            ));
        }
    }
    if p.tracks.iter().all(|t: &Track| t.regions.is_empty()) {
        return Err(Error::Nothing);
    }
    if let Some(stem) = bundle.file_stem().and_then(|s| s.to_str()) {
        p.name = stem.to_string();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reader's own fixture: one instrument track, one bar, three notes.
    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/F4b_midinotes.logicx")
    }

    /// The synthetic fixture: three tracks whose strips (in a different order in the file)
    /// carry the donor's plug-ins plus a kit, a Quick Sampler and two Audio Units.
    fn synthetic() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/SYNTHETIC_strips.logicx")
    }

    /// A catalog holding the synthetic fixture's FabFilter effect, as a scanned AU would be.
    fn catalog() -> Vec<hosted_plugins::PluginInfo> {
        vec![hosted_plugins::PluginInfo {
            format: Format::AudioUnit,
            id: "61756678:46513470:46616246".to_string(), // aufx/FQ4p/FabF
            name: "FabFilter Pro-Q 4".to_string(),
            vendor: "FabFilter".to_string(),
            path: PathBuf::new(),
            instrument: false,
        }]
    }

    fn imported() -> (Project, Imported) {
        let mut p = Project::empty();
        let done = import_with_catalog(&mut p, &synthetic(), &egui::Context::default(), &catalog())
            .expect("imports");
        (p, done)
    }

    #[test]
    fn a_logic_project_becomes_tracks_and_notes() {
        let mut p = Project::empty();
        let done = import(&mut p, &fixture(), &egui::Context::default()).expect("imports");
        assert_eq!(done.tracks, 1);
        assert_eq!(done.notes, 3);
        assert_eq!(p.tracks[0].name, "Inst 1");
        let region = &p.tracks[0].regions[0];
        assert_eq!(region.notes.len(), 3);
        // C1, C3, C5 on beats 1, 2 and 3.
        let starts: Vec<f32> = region.notes.iter().map(|n| n.start).collect();
        assert_eq!(starts, vec![0.0, 1.0, 2.0]);
        assert_eq!(region.notes[0].pitch, 36);
        assert!(region.len_bars >= 1.0);
    }

    /// The donor's Inst 1 strip carries the metronome only (a native Klopfgeist); with no
    /// installed plug-in catalog nothing matches and the track is reported, not shifted.
    #[test]
    fn the_donor_has_one_track_and_no_effects() {
        let mut p = Project::empty();
        let done = import(&mut p, &fixture(), &egui::Context::default()).expect("imports");
        assert_eq!(p.tracks.len(), 1);
        assert!(p.tracks[0].inserts.is_empty());
        assert_eq!(done.plugins_matched, 0);
        assert!(done.plugins_unmatched.is_empty());
    }

    /// The three faults' fixture: every effect lands on the track whose channel strip names it
    /// — the mixer strip pool is in a different order than the tracks, so a positional match
    /// would give every track its neighbour's plug-ins.
    #[test]
    fn effects_land_on_the_strip_that_names_them_not_on_a_position() {
        let (p, done) = imported();
        let track = |name: &str| {
            p.tracks
                .iter()
                .find(|t| t.name == name)
                .unwrap_or_else(|| panic!("no track {name}"))
        };
        // Drums: one effect (the FabFilter AU), the kit is the instrument slot and not an effect.
        let drums = track("Inst 1");
        assert_eq!(drums.inserts.len(), 1);
        assert_eq!(drums.inserts[0].name(), "FabFilter Pro-Q 4");
        // Keys: the Compressor that the owner strip (Inst 2) carries.
        let keys = track("Keys");
        assert_eq!(keys.inserts.len(), 1);
        assert_eq!(keys.inserts[0].kind, prowave_engine::FxKind::Compressor);
        // GTR: its strip has the uninstalled UAD effect and a Channel EQ; only the EQ is put on.
        let gtr = track("GTR");
        assert_eq!(gtr.inserts.len(), 1);
        assert_eq!(gtr.inserts[0].kind, prowave_engine::FxKind::ChannelEq);
        // A plug-in that is not installed is reported by name and track, never shifted.
        assert_eq!(done.plugins_matched, 3);
        assert_eq!(done.plugins_unmatched.len(), 1);
        let unmatched = &done.plugins_unmatched[0];
        assert!(unmatched.starts_with("GTR: Fairchild 66"), "{unmatched}");
        assert!(
            unmatched.contains("Audio Unit aufx/Fair/UADx"),
            "{unmatched}"
        );
    }

    /// An audio region names a file and the folder Logic recorded it in; both shapes resolve.
    #[test]
    fn an_audio_region_finds_its_file_in_the_bundle() {
        let dir = std::env::temp_dir().join("pro-wave-logic-audio-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Audio Files")).unwrap();
        std::fs::write(dir.join("Audio Files").join("kick.wav"), b"x").unwrap();
        let region = prowave_logicx_import::song::AudioRegion {
            name: "kick".to_string(),
            start: 0,
            file_name: "kick.wav".to_string(),
            folder: "Audio Files".to_string(),
            trim_in: 0,
            frames: 100,
            sample_rate: 48_000,
        };
        assert_eq!(
            resolve_audio_file(&dir, &region),
            Some(dir.join("Audio Files").join("kick.wav"))
        );
        // A file the project names but does not have comes back as None, not a guess.
        let gone = prowave_logicx_import::song::AudioRegion {
            file_name: "gone.wav".to_string(),
            folder: String::new(),
            ..region
        };
        assert_eq!(resolve_audio_file(&dir, &gone), None);
    }

    /// An instrument's sample names resolve inside the bundle's media folder, and a name the
    /// bundle does not have is reported rather than invented.
    #[test]
    fn an_instrument_sample_finds_its_file_in_the_bundle() {
        let bundle = synthetic();
        assert!(resolve_sample(&bundle, "kick.wav").is_some());
        assert!(resolve_sample(&bundle, "Media/Audio Files/vox.wav").is_some());
        assert_eq!(resolve_sample(&bundle, "tom.wav"), None);
    }

    #[test]
    fn a_folder_that_is_not_a_bundle_is_refused() {
        let dir = std::env::temp_dir().join("pro-wave-not-a-project");
        let _ = std::fs::create_dir_all(&dir);
        assert!(matches!(
            import(&mut Project::empty(), &dir, &egui::Context::default()),
            Err(Error::Read(_))
        ));
    }
}
