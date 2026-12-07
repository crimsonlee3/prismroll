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
use crate::i18n::tr;
use crate::hosted_plugins::{self, Format};
use crate::model::{
    AutoPoint, AutoTarget, ImportedFxLane, Marker, Note, Project, Region, RegionParams, SamplerUse,
    TempoPoint, Track, TrackKind, MARKER_COLORS,
};
use crate::sampler_load::SamplerSource;
use crate::stock_plugin_state::StockState;
use prowave_engine::drum_machine::{PadKind, PADS};
use prowave_logicx_import::automation as logic_automation;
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
    /// Plug-ins loaded as another installed version or edition of the same product, each as
    /// `Track "name": saved name → installed name`. Logic cannot substitute silently, so a
    /// project from another machine says what it substituted.
    pub plugins_substituted: Vec<String>,
    /// Plug-ins this project names that are Intel-only on this Mac (an x86_64 binary with no
    /// arm64 one): they run under Rosetta, heavier and less stable. Q19's Import Report line.
    pub intel_only: Vec<String>,
    /// Instrument substitutions, one line per instrument track.
    pub instruments: Vec<String>,
    /// Logic stock plug-ins whose saved settings were carried into our equivalents, one line
    /// per decoded insert (`Track "name": ChromaVerb → Colour Verb: decay …`).
    pub stock_settings: Vec<String>,
    /// Sample files an instrument names that were not found in the bundle.
    pub samples_missing: Vec<String>,
    /// Regions that carry a Logic palette colour, one line per region. Pro Wave has no
    /// per-region colour, so this says what was kept in the project but not applied.
    pub region_colours: Vec<String>,
    /// Routing facts Logic has that Pro Wave cannot hold, one line each: an Aux that plays into
    /// another bus, a send to a bus no Aux listens for (a plug-in side-chain feed), a send the
    /// strip already has no room for. The Import Report's "Routing" group.
    pub routing_notes: Vec<String>,
    /// Automation lanes carried into the tracks (the strip fader and the pan knob), and how
    /// many points they hold.
    pub automation_lanes: usize,
    /// Tracks that were muted in Logic and arrive muted.
    pub muted: Vec<String>,
    /// MIDI regions muted in Logic (they arrive muted).
    pub regions_muted: usize,
    /// Tracks hidden in Logic (they arrive hidden).
    pub hidden: Vec<String>,
    pub automation_points: usize,
    /// Automation the importer could not express, one line per lane with the reason. It is
    /// reported in the "Could not be placed" group rather than dropped: Logic holds more than
    /// the fader and the pan, and our model cannot address all of it.
    pub automation_unplaced: Vec<String>,
}

/// What the report says about an insert that was matched by display name only. When the names
/// are equal a "Pro-Q 4 → Pro-Q 4" line tells the reader nothing (QC, phase pass 2), so it says
/// what actually happened instead.
fn name_only_note(saved: &str, installed: &str) -> String {
    if saved == installed {
        format!("{saved}: matched by display name only, not by its Audio Unit identity")
    } else {
        format!("{saved} → {installed}")
    }
}

/// `1 track`, `3 tracks` — a report reads as English, not as `1 tracks`.
fn plural(n: usize, singular: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {singular}s")
    }
}

impl Imported {
    /// The plug-in half of the status line. A project with no insert records reads
    /// "plug-ins 0 matched, 0 unmatched" if it is counted like one that did: a pair of zeroes
    /// that reads as a scan that failed, when the truth is that there was nothing to match.
    /// (The converted project's own converter had eight plug-ins it could not write, so its
    /// report's zeros looked like an import fault.) A project that has no inserts says so in
    /// words; one that had inserts keeps its counts, even when none of them matched.
    fn plugin_counts(&self) -> String {
        if self.plugins_matched == 0 && self.plugins_unmatched.is_empty() {
            "no plug-in inserts in this project".to_string()
        } else {
            format!(
                "plug-ins {} matched, {} unmatched",
                self.plugins_matched,
                self.plugins_unmatched.len()
            )
        }
    }

    /// What the status line says: tracks, regions, notes, audio, plug-ins, instruments.
    pub fn summary(&self) -> String {
        let mut line = format!(
            "{}, {}, {}",
            plural(self.tracks, "track"),
            plural(self.regions, "region"),
            plural(self.notes, "note")
        );
        if self.audio_regions > 0 {
            line.push_str(&format!(
                ", audio {}/{}",
                self.audio_loaded, self.audio_regions
            ));
        }
        line.push_str(", ");
        line.push_str(&self.plugin_counts());
        if !self.plugins_unmatched.is_empty() {
            line.push_str(" (");
            line.push_str(&self.plugins_unmatched.join("; "));
            line.push(')');
        }
        if !self.plugins_substituted.is_empty() {
            line.push_str("; different version of: ");
            line.push_str(&self.plugins_substituted.join("; "));
        }
        if !self.instruments.is_empty() {
            line.push_str("; instruments: ");
            line.push_str(&self.instruments.join("; "));
        }
        if !self.stock_settings.is_empty() {
            line.push_str(&format!(
                "; stock plug-in settings: {}",
                self.stock_settings.len()
            ));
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

    /// The status bar's one line: the counts only, never the item lists, so a project with
    /// twenty unmatched plug-ins still reads on one line instead of being clipped off the
    /// window (QC build 45, finding B). The detail is [`sections`](Self::sections).
    pub fn headline(&self) -> String {
        let mut line = format!(
            "{}, {}, {}",
            plural(self.tracks, "track"),
            plural(self.regions, "region"),
            plural(self.notes, "note")
        );
        if self.audio_regions > 0 {
            line.push_str(&format!(
                ", audio {}/{}",
                self.audio_loaded, self.audio_regions
            ));
        }
        line.push_str(", ");
        line.push_str(&self.plugin_counts());
        if !self.stock_settings.is_empty() {
            line.push_str(&format!(", settings carried {}", self.stock_settings.len()));
        }
        line
    }

    /// The Import Report's groups in the order a reader cares about: what did not come across,
    /// what came across differently, then what came across whole. Empty groups are left out, so
    /// an import with no trouble has nothing to report. The titles are translated here, each
    /// with a literal key, so the completeness test sees them (see `i18n`).
    /// What came across, counted, so the report window says what is right as well as what
    /// is not (the Slint window shows it in green above the sections).
    pub fn came_across(&self) -> Vec<String> {
        // What came across, counted, so the report says what is right as well as what is not.
        let mut came = vec![
            format!("{} carried", plural(self.tracks, "track")),
            format!(
                "{}, {} carried",
                plural(self.regions, "region"),
                plural(self.notes, "note")
            ),
        ];
        if self.audio_regions > 0 {
            let line = format!(
                "Audio: {} of {} regions carried",
                self.audio_loaded, self.audio_regions
            );
            came.push(if self.audio_loaded < self.audio_regions {
                format!("{line} (partly: see Audio)")
            } else {
                line
            });
        }
        if self.plugins_matched > 0 {
            came.push(format!("{} carried", plural(self.plugins_matched, "plug-in")));
        }
        came
    }

    pub fn sections(&self) -> Vec<(String, Vec<String>)> {
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();

        // One group for everything that could not be placed on the project as it stands:
        // plug-ins, automation lanes and region colours, each with its own reason. Three teams
        // contributed to it, so it is built from three lists rather than one.
        if !self.plugins_unmatched.is_empty()
            || !self.automation_unplaced.is_empty()
            || !self.region_colours.is_empty()
        {
            let mut lines = self.plugins_unmatched.clone();
            lines.extend(self.automation_unplaced.iter().cloned());
            lines.extend(self.region_colours.iter().cloned());
            groups.push((tr("Could not be placed").to_string(), lines));
        }
        if !self.plugins_substituted.is_empty() {
            groups.push((
                tr("Different version").to_string(),
                self.plugins_substituted.clone(),
            ));
        }
        // Q19: an Intel-only plug-in loads and runs, through Rosetta, heavier and less stable.
        // The report says which ones, so a session that opens slowly has its reason named.
        if !self.intel_only.is_empty() {
            groups.push((tr("Intel-only plug-ins").to_string(), self.intel_only.clone()));
        }
        if !self.routing_notes.is_empty() {
            groups.push((tr("Routing").to_string(), self.routing_notes.clone()));
        }
        if !self.instruments.is_empty() {
            groups.push((tr("Instruments").to_string(), self.instruments.clone()));
        }
        if !self.missing.is_empty() {
            groups.push((tr("Audio").to_string(), self.missing.clone()));
        }
        if !self.samples_missing.is_empty() {
            groups.push((tr("Samples").to_string(), self.samples_missing.clone()));
        }
        // What came across, not only what did not: the stock settings and the automation lanes
        // that landed. A carried lane used to be silent — the report only spoke about the ones
        // it could not place (QC, phase pass 2).
        let mut carried = self.stock_settings.clone();
        if !self.muted.is_empty() {
            carried.push(format!(
                "Muted as in Logic: {}",
                self.muted.join(", ")
            ));
        }
        if self.regions_muted > 0 {
            carried.push(format!(
                "Muted regions as in Logic: {}",
                self.regions_muted
            ));
        }
        if !self.hidden.is_empty() {
            carried.push(format!(
                "Hidden as in Logic: {}",
                self.hidden.join(", ")
            ));
        }
        if self.automation_lanes > 0 {
            carried.push(format!(
                "Automation: {}, {} carried",
                plural(self.automation_lanes, "lane"),
                plural(self.automation_points, "point")
            ));
        }
        if !carried.is_empty() {
            groups.push((tr("Settings carried").to_string(), carried));
        }
        groups
    }

    /// A held automation lane bound to its plug-in's parameter once the plug-in loaded: the
    /// report line written at import named the plug-in's raw parameter id; this rewrites it to
    /// name the parameter on the loaded plug-in. The report window reads the same `Imported`,
    /// so the line is readable the next time it is drawn.
    pub fn lane_bound(&mut self, bound: &crate::automation::BoundLane) {
        let start = format!("Track \"{}\": insert {}", bound.track, bound.logic_slot);
        let id = format!("parameter {}", bound.parameter);
        for line in &mut self.automation_unplaced {
            if line.starts_with(&start) && line.contains(&id) {
                *line = format!(
                    "Track \"{}\": insert {} \"{}\" automation bound to \"{}\" ({} points)",
                    bound.track,
                    bound.logic_slot,
                    bound.insert,
                    bound.parameter_name,
                    bound.points
                );
                return;
            }
        }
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
    // A project saved as a folder keeps its audio beside the bundle (`<folder>/Audio Files`),
    // and a relative folder the region names is relative to that folder, not the bundle.
    if let Some(project_folder) = bundle.parent() {
        if !folder.is_empty() && !Path::new(folder).is_absolute() {
            candidates.push(project_folder.join(folder).join(name));
        }
        candidates.push(project_folder.join("Audio Files").join(name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Percent-decode a URL path (`%20`, `%C3%A9`, …); a malformed escape stays as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16).map(|digit| digit as u8);
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(high * 16 + low);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The path a saved sample reference names. Logic's state carries a bare file name, a path
/// inside the bundle, the absolute path of the machine that saved it, or a macOS bookmark URL.
/// The bookmark scheme varies by bookmark type: real Logic 11 saves use `gfile://`/`cfile://`
/// (and `bfile://`), and every URL path is percent-encoded.
fn decoded_sample_path(reference: &str) -> Option<String> {
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    let lower = reference.to_ascii_lowercase();
    let path = match lower.find("file://") {
        Some(at) => &reference[at + "file://".len()..],
        None => reference,
    };
    let decoded = percent_decode(path);
    (!decoded.is_empty()).then_some(decoded)
}

/// The file name a saved reference names, after decoding the URL scheme and percent escapes.
fn sample_file_name(reference: &str) -> Option<String> {
    let decoded = decoded_sample_path(reference)?;
    Path::new(&decoded)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// Where a sample an instrument names lives. The state saves a name (relative to the bundle),
/// a path, an absolute path, or a `gfile://`/`cfile://` bookmark URL; the bundle's own copies are
/// tried first, because the project is imported from a copy (or moved) and the absolute path in
/// the state is the machine that saved it.
fn resolve_sample(bundle: &Path, reference: &str) -> Option<PathBuf> {
    let reference = decoded_sample_path(reference)?;
    let path = Path::new(&reference);
    let name = path.file_name()?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    if !path.is_absolute() {
        candidates.push(bundle.join(path));
    }
    candidates.push(bundle.join("Media").join("Audio Files").join(name));
    candidates.push(bundle.join("Audio Files").join(name));
    // Logic 11 keeps Quick Sampler/Sampler media under `Media/Samples/…`, not `Media/Audio
    // Files`; the saved state spells a bare file name, a bundle path, or a `gfile://` URL.
    candidates.push(
        bundle
            .join("Media")
            .join("Samples")
            .join("Quick Sampler")
            .join(name),
    );
    candidates.push(bundle.join("Media").join("Samples").join(name));
    candidates.push(bundle.join("Media").join(name));
    candidates.push(bundle.join(name));
    // A project saved as a *folder* (File > Save As with "Organize my project as a: Folder")
    // keeps its media beside the bundle, not in it: `<folder>/Samples/Quick Sampler/…` and
    // `<folder>/Audio Files/…` (`Carey Cupid`). Every drum sampler of such a project fell back
    // to the default synth.
    if let Some(folder) = bundle.parent() {
        candidates.push(folder.join("Samples").join("Quick Sampler").join(name));
        candidates.push(folder.join("Samples").join("Sampler").join(name));
        candidates.push(folder.join("Samples").join(name));
        candidates.push(folder.join("Audio Files").join(name));
    }
    // No copy in the bundle: an absolute path the project was saved with (the original
    // project's media, or media kept outside it) is still the right file when it exists.
    if path.is_absolute() {
        candidates.push(path.to_path_buf());
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Every sample an instrument's state names, resolved: the files found (first-seen order, no
/// duplicates) and the names that are in none of them. The state spells the same sample several
/// ways (a display name with Logic's `TBOS` marker in front, a bare name, an absolute path, a
/// percent-encoded bookmark URL): one spelling that names the file is the sample, so a missing
/// spelling is only reported when no sibling copy of that file name resolved.
fn resolve_samples(bundle: &Path, references: &[String]) -> (Vec<PathBuf>, Vec<String>) {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut unresolved: Vec<String> = Vec::new();
    for reference in references {
        match resolve_sample(bundle, reference) {
            Some(path) => {
                if !files.contains(&path) {
                    files.push(path);
                }
            }
            None => {
                if let Some(name) = sample_file_name(reference) {
                    unresolved.push(name);
                }
            }
        }
    }
    let resolved: Vec<String> = files
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .collect();
    let mut missing: Vec<String> = Vec::new();
    for name in unresolved {
        let key = name.to_ascii_lowercase();
        if key.is_empty() || missing.iter().any(|seen| seen.to_ascii_lowercase() == key) {
            continue;
        }
        // A prefixed display name (`TBOS100 clip kick.wav`) names the file it ends with.
        if resolved
            .iter()
            .any(|found| key == *found || key.ends_with(found.as_str()))
        {
            continue;
        }
        missing.push(name);
    }
    (files, missing)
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

/// How an Audio Unit the project names was matched against the installed catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuMatch {
    /// The same type/subtype/manufacturer triple: the plug-in itself.
    Exact,
    /// Another installed version or edition of the same product (the saved one is not
    /// installed here); Logic cannot substitute silently, so the import says it did.
    ByName,
}

/// Whether the shorter name is the longer one with only a version or edition appended:
/// `Analog Lab` and `Analog Lab V`, `Serum` and `Serum 2`, `Pro-Q` and `Pro-Q 4`. The remainder
/// must start a new word, so `Kick` never names `Kickbox` and `Pro` never names `Pro-Q 4` (which
/// could be a different product of the same line).
fn name_match(saved: &str, installed: &str) -> Option<u8> {
    if saved == installed {
        return Some(0);
    }
    let (shorter, longer) = if installed.len() > saved.len() {
        (saved, installed)
    } else {
        (installed, saved)
    };
    if shorter.is_empty() || !longer.starts_with(shorter) {
        return None;
    }
    longer[shorter.len()..]
        .chars()
        .next()
        .is_some_and(|first| first.is_whitespace() || first.is_ascii_digit())
        .then_some(1)
}

/// The catalog's Audio Unit for the one the project names. The type/subtype/manufacturer
/// triple is the identity Logic loads by, so an exact match is the plug-in itself. When that
/// version is not installed, the installed AU of the same product (the saved name is a prefix
/// of its name, or the other way round) is used — the way Traven's own converter loads the
/// newest installed version of the same product (KNOWN-BUGS 16) — and reported as a
/// substitution. The instrument/effect class must agree: an instrument is never loaded as an
/// effect.
fn match_audio_unit(
    insert: &PluginInsert,
    catalog: &[hosted_plugins::PluginInfo],
) -> Option<(hosted_plugins::PluginInfo, AuMatch)> {
    let id = insert.plugin.audio_unit_id()?;
    let instrument = is_instrument_insert(insert);
    let candidates = || {
        catalog
            .iter()
            .filter(move |info| info.format == Format::AudioUnit && info.instrument == instrument)
    };
    if let Some(info) = candidates().find(|info| info.id == id) {
        return Some((info.clone(), AuMatch::Exact));
    }
    let saved = insert.name.trim().to_ascii_lowercase();
    if saved.is_empty() {
        return None;
    }
    candidates()
        .filter_map(|info| {
            let installed = info.name.trim().to_ascii_lowercase();
            Some((name_match(&saved, &installed)?, info))
        })
        // The closest name wins: an exact name before a longer version, the shortest longer
        // name before the rest, so `Analog Lab` picks `Analog Lab V`, not `Analog Lab V X`.
        // A stereo variant beats its mono twin: Waves (and others) list the same plug-in as
        // "MV2 (m)" (mono) and "MV2 (s)" (stereo), and picking the mono one left the insert
        // unloadable on a stereo strip ("the plugin didn't load").
        .min_by_key(|(how, info)| {
            (
                *how,
                if is_mono_name(&info.name) { 1 } else { 0 },
                info.name.len(),
                info.name.clone(),
            )
        })
        .map(|(_, info)| (info.clone(), AuMatch::ByName))
}

/// Whether a plug-in's displayed name marks it as the **mono** variant ("MV2 (m)",
/// "Pro-Q 4 (mono)", "… (m)"), which a stereo strip cannot host. The stereo twin of the same
/// plug-in is preferred when the project names the plug-in only by its base name.
fn is_mono_name(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    name.ends_with("(m)")
        || name.ends_with("(mono)")
        || name.contains("(mono)")
        || name.ends_with(" mono")
}

/// What an insert became: a built-in effect, a hosted plug-in, or nothing.
enum Matched {
    Builtin(prowave_engine::FxKind),
    /// The hosted plug-in's number, the saved name when another version took its place, and
    /// whether it is Intel-only on this Mac (the Import Report says so, Q19).
    Hosted {
        plugin: u32,
        substituted: Option<String>,
        intel: bool,
    },
    Instrument,
    /// A MIDI effect: it goes into the track's MIDI FX chain, never the audio insert rack.
    MidiFx,
    /// Not put on the strip, and why (for the report).
    Unmatched(String),
}

/// Puts one reader insert (its saved identity, not its position) on the track's strip.
fn match_insert(insert: &PluginInsert, catalog: &[hosted_plugins::PluginInfo]) -> Matched {
    if is_instrument_insert(insert) {
        // The instrument slot: the instrument itself is handled apart from the effect rack
        // (a Logic instrument is mapped to ours; an Audio Unit instrument is hosted).
        return Matched::Instrument;
    }
    match &insert.plugin {
        PluginKind::Native if insert.name.trim().eq_ignore_ascii_case("arpeggiator") => {
            // Logic's Arpeggiator is a MIDI effect on the channel strip, not an audio insert:
            // it belongs in the track's MIDI FX chain.
            Matched::MidiFx
        }
        PluginKind::Native => match prowave_engine::FxKind::from_name(&insert.name) {
            Some(kind) => Matched::Builtin(kind),
            None => {
                Matched::Unmatched("Logic plug-in, no built-in effect of that name".to_string())
            }
        },
        PluginKind::AudioUnit { .. } => match match_audio_unit(insert, catalog) {
            Some((info, how)) => {
                // The strip gets the plug-in this project used, with the state the project
                // saved for it put aside for the engine to restore when it loads it.
                // The save named this insert by display name only, so it was matched by name
                // rather than by the Audio Unit's identity. When the names are equal a
                // "Pro-Q 4 → Pro-Q 4" note tells the reader nothing, so say what actually
                // happened instead (QC, phase pass 2).
                let substituted = (how == AuMatch::ByName)
                    .then(|| name_only_note(insert.name.trim(), &info.name));
                Matched::Hosted {
                    plugin: hosted_plugins::add(&info, insert.state.clone()),
                    substituted,
                    intel: hosted_plugins::is_intel_only(&info),
                }
            }
            None => Matched::Unmatched(format!(
                "{} not installed as this Mac's Audio Unit",
                insert.plugin.describe()
            )),
        },
    }
}

/// The Quick Sampler parameters a Logic 11 `.pst` (the `MELC` insert's state) carries, by
/// parameter id. The file is a `TBOS` chunk list; the parameter table is the `01010004`
/// ("Default Param") chunk: a count, that many `u8` ids with their `s16` values, then a count
/// of `(u16 id, s16 value)` pairs for ids at 256 and above. Empty when the state is not a
/// Quick Sampler preset or a chunk does not add up.
fn quick_sampler_params(state: &[u8]) -> std::collections::HashMap<u16, i16> {
    use std::collections::HashMap;
    let u32_at = |b: &[u8], o: usize| -> Option<u32> {
        Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
    };
    let mut out: HashMap<u16, i16> = HashMap::new();
    let mut o = 0x58;
    while o + 84 <= state.len() {
        let Some(size) = u32_at(state, o + 4).map(|n| n as usize) else {
            return out;
        };
        if state.get(o..o + 4) == Some(&[1, 1, 0, 4]) {
            let Some(data) = state.get(o + 84..(o + 84 + size).min(state.len())) else {
                return out;
            };
            let Some(count) = u32_at(data, 0).map(|n| n as usize) else {
                return out;
            };
            let table = 4;
            let values = table + count;
            let pairs_at = values + count * 2;
            if table + count + count * 2 > data.len() {
                return out;
            }
            for i in 0..count {
                let id = u16::from(data[table + i]);
                let value = i16::from_le_bytes([data[values + i * 2], data[values + i * 2 + 1]]);
                if id != 0 {
                    out.insert(id, value);
                }
            }
            let Some(pairs) = u32_at(data, pairs_at).map(|n| n as usize) else {
                return out;
            };
            let at = pairs_at + 4;
            if at + pairs * 4 > data.len() {
                return out;
            }
            for i in 0..pairs {
                let id = u16::from_le_bytes([data[at + i * 4], data[at + i * 4 + 1]]);
                let value =
                    i16::from_le_bytes([data[at + i * 4 + 2], data[at + i * 4 + 3]]);
                if id != 0 {
                    out.insert(id, value);
                }
            }
            return out;
        }
        let next = o + 84 + size;
        if next <= o {
            break;
        }
        o = next;
    }
    out
}

/// Logic's own keyboard instruments, by the insert name the save keeps: Studio Piano saves as
/// `Piano`, Vintage Electric Piano as `Vintage EP`/`Vintage Electric Piano`.
fn is_logic_keys(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n == "piano" || n.starts_with("studio piano") || n.starts_with("vintage e")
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
    // A third-party Audio Unit instrument: play it through the plug-in host, with the state the
    // project saved for it.
    if let PluginKind::AudioUnit { type_code, .. } = &insert.plugin {
        if type_code == "aumu" {
            match match_audio_unit(insert, catalog) {
                Some((info, how)) => {
                    let hosted = hosted_plugins::add(&info, insert.state.clone());
                    p.tracks[ti].plugin_instrument = Some(hosted);
                    let mut line = format!("{track_name} → hosted Audio Unit \"{}\"", info.name);
                    if how == AuMatch::ByName {
                        line.push_str(&format!(
                            " (different version of \"{}\")",
                            insert.name.trim()
                        ));
                        out.plugins_substituted
                            .push(format!("{}: {} → {}", track_name, insert.name.trim(), info.name));
                    }
                    if insert.state.is_some() {
                        line.push_str(" with its saved settings");
                    }
                    out.instruments.push(line);
                    if hosted_plugins::is_intel_only(&info) {
                        out.intel_only.push(format!(
                            "{track_name}: hosted Audio Unit \"{}\" is Intel-only, so it runs under Rosetta",
                            info.name
                        ));
                    }
                }
                None => out.instruments.push(format!(
                    "{track_name}: Audio Unit instrument \"{}\" not installed as this Mac's Audio Unit, kept the default synth",
                    insert.name
                )),
            }
            return;
        }
    }
    // The samples the instrument's state names; those the bundle does not hold are reported
    // once, by name, and only after none of the state's spellings of that sample resolved.
    let (samples, missing) = resolve_samples(bundle, &insert.samples);
    let samples_missing = missing.len();
    for name in missing {
        out.samples_missing.push(format!("{track_name}: {name}"));
    }
    let label = if insert.preset.trim().is_empty() {
        insert.name.clone()
    } else {
        insert.preset.trim().to_string()
    };
    let lower = format!("{} {}", insert.name, insert.preset).to_ascii_lowercase();
    let is_kit = lower.contains("drum") || lower.contains("kit");
    // Logic 11 names its Quick Sampler insert `Q-Sampler` (the saved state spells the long
    // name); the reader keeps the insert name, so match both spellings.
    let is_quick = lower.contains("quick sampl") || lower.contains("q-sampler");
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
        out.instruments.push(if samples_missing > 0 {
            format!(
                "{track_name} → Drum Machine \"{label}\" ({pads} pads; {samples_missing} samples missing, default drums on the rest)"
            )
        } else {
            format!("{track_name} → Drum Machine \"{label}\" ({pads} pads)")
        });
    } else if is_quick || samples.len() == 1 {
        // A single sample: our Quick Sampler, with the settings Logic saved in its own state
        // (play mode, root key, fine tune, key tracking). The defaults are a One Shot at middle
        // C with key tracking on, so a project from before the state was read, and one whose
        // usages are all defaults, keep exactly what they had.
        match samples.first() {
            Some(path) => {
                let saved = quick_sampler_params(insert.native_state.as_deref().unwrap_or(&[]));
                let root = saved
                    .get(&308)
                    .copied()
                    .filter(|v| (0..=127).contains(v))
                    .unwrap_or(60) as u8;
                let mut quick = crate::model::QuickSampler::default();
                quick.mode = match saved.get(&300).copied().unwrap_or(1) {
                    // 0 is Classic (a loop while held) and 2 Sliced; the one-shot triggers a
                    // drum channel gets are 1.
                    1 => crate::model::QuickMode::OneShot,
                    _ => crate::model::QuickMode::Gate,
                };
                quick.tune_cents = saved.get(&309).copied().unwrap_or(0) as f32;
                // Logic's Key Tracking: on unless the saved switch says off.
                quick.pitch_track = saved.get(&310).copied().unwrap_or(1) != 0;
                let mut sampler = SamplerUse::new(SamplerSource::Audio {
                    path: path.clone(),
                    root,
                    looped: false,
                });
                sampler.quick = quick;
                p.tracks[ti].instrument = Some("Quick Sampler");
                p.tracks[ti].sampler = Some(sampler);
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
    } else if samples.is_empty() && is_logic_keys(&insert.name) {
        // Logic's own keyboard instruments (Studio Piano, Vintage Electric Piano): the nearest
        // built-in Pro Wave instrument plays the part, so the track is heard, not a beep synth.
        let electric = {
            let hay = format!("{} {} {}", insert.name, insert.preset, track_name).to_ascii_lowercase();
            ["electric", "rhodes", "wurli", "e-piano", "e piano", "vintage", " ep"]
                .iter()
                .any(|k| hay.contains(k))
        };
        if electric {
            p.tracks[ti].epiano = Some(crate::model::EPianoUse::default());
            out.instruments.push(format!(
                "{track_name} → Electric Piano (stand-in for Logic's \"{}\")",
                insert.name.trim()
            ));
        } else {
            p.tracks[ti].category = Some("Piano");
            out.instruments.push(format!(
                "{track_name} → Piano patch (stand-in for Logic's \"{}\")",
                insert.name.trim()
            ));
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

/// The send-knob position that plays `db` in Pro Wave: the engine's `send_gain(level) = 2 ·
/// level²` (silent at 0, unity at 0.71, +6 dB at the top), so `level = sqrt(10^(dB/20) / 2)`.
fn send_knob(db: f32) -> f32 {
    if !db.is_finite() || db <= -96.0 {
        return 0.0;
    }
    (10f32.powf(db / 20.0) / 2.0).sqrt().clamp(0.0, 1.0)
}

/// Puts one reader insert on track `ti`: a decoded Logic stock state first (which already knows
/// our equivalent and its settings), then the built-in / hosted / MIDI-effect match. Shared by
/// the arrange-track loop and by Aux strips taken from the mixer, so an Aux keeps its effects.
fn apply_effect_insert(
    p: &mut Project,
    ti: usize,
    track_name: &str,
    insert: &PluginInsert,
    catalog: &[hosted_plugins::PluginInfo],
    out: &mut Imported,
) {
    // A stock plug-in's saved settings are decoded before matching: the reader exposes the raw
    // "GAMETSPP" preset and this side knows what its indices mean. A decoded unit is put on the
    // strip with its carried settings, so a converted project no longer gets the right plug-in
    // on defaults (ticket X2).
    if let Some(state) = StockState::from_insert(insert) {
        out.stock_settings
            .push(format!("{track_name}: {}", state.describe()));
        match &state.plugin {
            crate::stock_plugin_state::StockPlugin::Arpeggiator(settings) => {
                // The Arpeggiator is a MIDI effect: it goes into the track's MIDI FX chain, not
                // the audio insert rack.
                p.tracks[ti].midi_fx.push(crate::midi_fx::FxSlot {
                    fx: crate::midi_fx::MidiFx::Arpeggiator(settings.clone()),
                    on: true,
                });
                out.plugins_matched += 1;
            }
            _ => {
                if let (Some(kind), Some(params)) = (state.plugin.kind(), state.plugin.params()) {
                    let mut ins = crate::model::Insert::new(kind);
                    ins.params = params;
                    p.tracks[ti].inserts.push(ins);
                    out.plugins_matched += 1;
                }
            }
        }
        return;
    }
    match match_insert(insert, catalog) {
        Matched::Builtin(kind) => {
            p.tracks[ti].inserts.push(crate::model::Insert::new(kind));
            out.plugins_matched += 1;
        }
        Matched::Hosted {
            plugin,
            substituted,
            intel,
        } => {
            p.tracks[ti]
                .inserts
                .push(crate::model::Insert::new_hosted(plugin));
            out.plugins_matched += 1;
            if let Some(note) = substituted {
                out.plugins_substituted
                    .push(format!("{track_name}: {note}"));
            }
            if intel {
                out.intel_only.push(format!(
                    "{track_name}: {} (Audio Unit) is Intel-only, so it runs under Rosetta",
                    hosted_plugins::name(plugin)
                ));
            }
        }
        Matched::MidiFx => {
            // No decodable state (or no preset envelope): still carry the unit into the MIDI
            // FX chain on our defaults.
            p.tracks[ti].midi_fx.push(crate::midi_fx::FxSlot {
                fx: crate::midi_fx::MidiFx::Arpeggiator(Box::new(
                    crate::midi_fx::ArpSettings::default(),
                )),
                on: true,
            });
            out.plugins_matched += 1;
        }
        Matched::Instrument => {}
        Matched::Unmatched(why) => out
            .plugins_unmatched
            .push(format!("{track_name}: {} ({why})", insert.name)),
    }
}

/// Puts a strip's routing on track `ti`: its output destination, an Aux's input bus, and its
/// sends with their levels. `sidechain_feeds` collects the sends so the caller can tell, once
/// every Aux exists, which of them go to a bus nothing listens for. Anything Pro Wave cannot
/// hold is named in `notes` rather than dropped silently.
fn apply_routing(
    p: &mut Project,
    ti: usize,
    track_name: &str,
    strip: &Strip,
    sidechain_feeds: &mut Vec<(String, u16)>,
    notes: &mut Vec<String>,
) {
    let aux = p.tracks[ti].kind == TrackKind::Aux;
    match strip.output_bus() {
        Ok(0) => {}
        // An Aux may play into another bus, as a track may: the engine orders the Aux strips by
        // that dependency and adds the post-fader signal to the output bus.
        Ok(bus) => p.tracks[ti].output = bus,
        Err(why) => notes.push(format!(
            "{track_name}: Logic's output is {why}; Pro Wave has no such output, so the strip plays into Stereo Out"
        )),
    }
    if aux {
        p.tracks[ti].aux_bus = strip.aux_bus.unwrap_or(0);
        if strip.aux_bus.is_none() {
            notes.push(format!(
                "{track_name}: this Aux listens to no bus in the save; nothing feeds it"
            ));
        }
        if !strip.sends.is_empty() {
            notes.push(format!(
                "{track_name}: {} send(s) not imported — a Pro Wave Aux strip has no sends",
                strip.sends.len()
            ));
        }
        return;
    }
    for send in &strip.sends {
        if p.tracks[ti].sends.len() >= crate::model::MAX_SENDS {
            notes.push(format!(
                "{track_name}: send to Bus {} not imported — the strip already holds the {} sends Pro Wave allows",
                send.bus,
                crate::model::MAX_SENDS
            ));
            continue;
        }
        p.tracks[ti].sends.push(crate::model::SendSlot {
            bus: Some(send.bus),
            level: send_knob(send.level_db()),
            pre: send.pre.unwrap_or(false),
        });
        sidechain_feeds.push((track_name.to_string(), send.bus));
    }
}

/// Logic lets an Aux play into a bus another Aux listens to (a nested bus, a stem bus), but a
/// chain that leads back to the bus it started from has no end. The engine breaks such a loop
/// when it orders the strips (`prowave-engine/src/core.rs`, `sort_strips`); the import clears the
/// looped strips' output as well, so the mixer does not show a route that plays nowhere, and
/// names every strip in the loop in the report.
fn clear_aux_loops(p: &mut Project, notes: &mut Vec<String>) {
    let auxes: Vec<(usize, u16)> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.kind == TrackKind::Aux && track.aux_bus > 0)
        .map(|(i, track)| (i, track.aux_bus))
        .collect();
    let mut loops: Vec<usize> = Vec::new();
    for &(start, _) in &auxes {
        let mut seen: Vec<usize> = Vec::new();
        let mut current = start;
        loop {
            if let Some(at) = seen.iter().position(|i| *i == current) {
                for &i in &seen[at..] {
                    if !loops.contains(&i) {
                        loops.push(i);
                    }
                }
                break;
            }
            seen.push(current);
            let output = p.tracks[current].output;
            if output == 0 {
                break;
            }
            let Some(&(next, _)) = auxes.iter().find(|(_, bus)| *bus == output) else {
                break;
            };
            current = next;
        }
    }
    for i in loops {
        let name = p.tracks[i].name.clone();
        let input = p.tracks[i].aux_bus;
        let output = p.tracks[i].output;
        p.tracks[i].output = 0;
        notes.push(format!(
            "{name}: its bus chain loops (Bus {output} leads back to Bus {input}); the loop is silenced"
        ));
    }
}

/// Reads a Logic project into `p`, adding its tracks, with the plug-ins installed here.
pub fn import(p: &mut Project, path: &Path, ctx: &egui::Context) -> Result<Imported, Error> {
    // The app lists installed plug-ins in the background at start; a project opened before that
    // scan publishes the Audio Units must still get its AUs, so this also asks the system's own
    // AU list (which runs no plug-in code).
    import_with_catalog(p, path, ctx, &hosted_plugins::catalog_for_import())
}

/// Puts Logic's time signatures (ticks from bar 1 at `ppq` per quarter note) on the project's
/// signature track: the first is bar 1's signature, each later one starts the 1-based bar its
/// tick lands on. The song used to import as 4/4 always, so a 3/4 region at bar 3 was placed at
/// bar 2.5 and a one-bar region became 0.75 bars.
fn import_signatures(p: &mut Project, signatures: &[(u32, u8, u8)], ppq: f64) {
    let Some(&(_, num, den)) = signatures.first() else {
        return;
    };
    // Quarter notes in a bar of `num/den`.
    let bar_len = |num: u8, den: u8| f64::from(num.max(1)) * 4.0 / f64::from(den.max(1));
    p.sig = (num.max(1), den.max(1));
    p.sig_changes.clear();
    let mut cur = p.sig;
    let mut bar0: u32 = 0; // 0-based bar at `at`
    let mut at: f64 = 0.0; // beats at the start of `bar0`
    for &(ticks, num, den) in signatures.iter().skip(1) {
        let beats = f64::from(ticks) / ppq;
        if beats <= at + 1e-9 {
            continue; // a duplicate, or a change inside the current bar
        }
        let len = bar_len(cur.0, cur.1);
        let whole = (((beats - at) / len) - 1e-9).floor().max(0.0) as u32;
        bar0 += whole;
        at += f64::from(whole) * len;
        // A Logic signature change is on a bar line; one that is not takes effect next bar.
        if beats > at + 1e-9 {
            bar0 += 1;
            at += len;
        }
        let (num, den) = (num.max(1), den.max(1));
        p.sig_changes.push(crate::model::SigChange {
            bar: bar0 + 1,
            num,
            den,
        });
        cur = (num, den);
    }
    p.tidy_signatures();
}

/// Logic's tempo track → the project's tempo map. The first point is the start tempo; every
/// later one is a change at its beat. Logic stores a tempo *curve* as a run of sampled points
/// (one per division, each holding until the next), so every point is imported and none is
/// collapsed to a ramp: the beat → seconds mapping is the one Logic's own stored times obey.
fn import_tempo(p: &mut Project, tempos: &[song::TempoPoint], ppq: f64) {
    let Some(first) = tempos.first() else {
        return;
    };
    p.tempo = (first.bpm as f32).clamp(crate::model::MIN_BPM, crate::model::MAX_BPM);
    p.tempo_ramp = first.ramp;
    p.tempo_changes = tempos
        .iter()
        .skip(1)
        .map(|t| TempoPoint {
            beat: f64::from(t.tick) / ppq,
            bpm: t.bpm as f32,
            ramp: t.ramp,
        })
        .collect();
    p.tidy_tempo();
}

/// Logic's marker track → the Marker track, in beats from bar 1. Logic's marker length (1 is
/// its "to the next marker", shown as ∞) is not carried: every Pro Wave marker runs to the
/// next one. Logic's marker colour is not in the marker's event, so the palette's colours are
/// assigned in order.
fn import_markers(p: &mut Project, markers: &[song::Marker], ppq: f64) {
    p.markers.clear();
    for (i, marker) in markers.iter().enumerate() {
        let name = marker.name.trim();
        p.markers.push(Marker {
            beat: f64::from(marker.tick) / ppq,
            name: if name.is_empty() {
                format!("Marker {}", i + 1)
            } else {
                name.to_string()
            },
            color: MARKER_COLORS[i % MARKER_COLORS.len()],
        });
    }
    p.tidy_markers();
}

/// Logic's cycle locators → the transport's cycle, in beats from bar 1. Logic has no Skip
/// Cycle flag: the button swaps the two stored locators, so a swapped pair is put back in
/// order (a range) here. Returns whether the project carried a cycle range at all.
fn import_cycle(p: &mut Project, cycle: Option<song::Cycle>, ppq: f64) {
    let Some(cycle) = cycle else {
        return;
    };
    let left = f64::from(cycle.left.min(cycle.right)) / ppq;
    let right = f64::from(cycle.left.max(cycle.right)) / ppq;
    p.cycle = cycle.on;
    p.cycle_start = left;
    p.cycle_end = right;
}

/// The palette index of a region colour the user chose, as opposed to one of Logic's
/// automatic colours. A colour picked in Logic's Color window is stored as `24 + swatch`;
/// automatic ones are below 24 (measured: 9 for a MIDI region, 16 for an audio region, both
/// on the real project and on Logic's own saves).
fn explicit_region_colour(colour: u8) -> Option<u8> {
    (colour >= 24).then_some(colour)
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

    // Logic's tempo map, in beats from bar 1: the start tempo and every later point, so a
    // tempo change or a stored curve is imported whole and not just its first tempo.
    let ppq = f64::from(song::PPQ);
    if song.tempos.is_empty() {
        p.tempo = info.tempo as f32;
    } else {
        import_tempo(p, &song.tempos, ppq);
    }
    // The signature track too: the ticks-to-bars maths below reads it.
    import_signatures(p, &song.signatures, ppq);
    // The arrangement the project opens with: its markers and the cycle range.
    import_markers(p, &song.markers, ppq);
    import_cycle(p, song.cycle, ppq);

    // A fresh project carries one empty track; an import replaces it rather than leaving a
    // stray empty channel beside the imported material.
    if p.tracks.len() == 1 && p.tracks[0].regions.is_empty() {
        p.tracks.clear();
        p.selected_track = 0;
    }
    // The track each Environment channel belongs to, in `song.tracks` order, so the
    // automation below can find the track a lane names.
    let mut channels: Vec<(u32, usize)> = Vec::new();
    // The inserts the import put on a strip: (track, the reader's raw slot field, the insert's
    // index in the track's rack, the hosted plug-in number or 0 for a built-in). A plug-in
    // automation lane needs it to find the insert Logic wrote the lane for.
    let mut placed: Vec<(usize, u16, usize, u32)> = Vec::new();
    let mut out = Imported::default();
    // Routing that needs the whole mixer (a send to a bus nothing listens for) is checked after
    // every Aux exists; the rest is applied per track.
    let mut routing_notes: Vec<String> = Vec::new();
    let mut sidechain_feeds: Vec<(String, u16)> = Vec::new();
    let mut sends_imported = 0usize;
    let mut used_channels: std::collections::HashSet<u32> =
        song.tracks.iter().map(|track| track.channel).collect();
    for (index, track) in song.tracks.iter().enumerate() {
        // The strip decides what the row is: an Aux channel that Logic gave a track shows as an
        // Aux strip, not a software instrument. Rows are matched by Environment channel, never
        // by position in the file.
        let strip = strip_of(&song, track);
        let kind = match strip.map(|strip| strip.kind) {
            Some(song::StripKind::Aux) => TrackKind::Aux,
            Some(song::StripKind::Audio) => TrackKind::Audio,
            Some(song::StripKind::Instrument) => TrackKind::Instrument,
            _ => match track.kind {
                song::TrackKind::Audio => TrackKind::Audio,
                song::TrackKind::Instrument => TrackKind::Instrument,
            },
        };
        let ti = p.add_track(kind);
        p.tracks[ti].name = if track.name.is_empty() {
            format!("Track {}", index + 1)
        } else {
            track.name.clone()
        };
        channels.push((track.channel, ti));
        out.tracks += 1;
        // Logic's track Mute (the strip's M button) carries: a part muted so the rest can be
        // heard stays muted.
        // Logic's Hide (H) carries too: the track arrives hidden.
        if track.hidden {
            p.tracks[ti].hidden = true;
            out.hidden.push(p.tracks[ti].name.clone());
        }
        if strip.is_some_and(|strip| strip.muted) {
            p.tracks[ti].mute = true;
            out.muted.push(p.tracks[ti].name.clone());
        }
        for region in &track.midi {
            out.regions += 1;
            if let Some(index) = explicit_region_colour(region.color) {
                out.region_colours.push(format!(
                    "Track \"{}\": region \"{}\" is colour {index} in Logic; kept the track colour (no per-region colour in the model)",
                    track.name, region.name
                ));
            }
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
            // Logic's positions are ticks at 960 PPQ; the model's regions are in bars. Convert
            // the ticks to beats once, then let the signature map turn beats into bars: the old
            // `length / ppq` read beats as bars, so every imported region was beats-per-bar too
            // long (a 4/4 bar became four bars) and neighbours overlapped.
            let start_beats = f64::from(region.start) / ppq;
            let len_beats = f64::from(region.length) / ppq;
            let start_bar = p.beats_to_bar(start_beats) as f32 + 1.0;
            let len_bars =
                (p.beats_to_bar(start_beats + len_beats) - p.beats_to_bar(start_beats)) as f32;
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
                // Logic's region Mute carries: the region stays, silent, as in Logic.
                params: RegionParams {
                    mute: region.muted,
                    ..RegionParams::default()
                },
            });
            if region.muted {
                out.regions_muted += 1;
            }
        }
        for region in &track.audio {
            out.audio_regions += 1;
            if let Some(index) = explicit_region_colour(region.color) {
                out.region_colours.push(format!(
                    "Track \"{}\": region \"{}\" is colour {index} in Logic; kept the track colour (no per-region colour in the model)",
                    track.name, region.name
                ));
            }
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
        if let Some(strip) = strip {
            let track_name = p.tracks[ti].name.clone();
            let before = p.tracks[ti].sends.len();
            apply_routing(
                p,
                ti,
                &track_name,
                strip,
                &mut sidechain_feeds,
                &mut routing_notes,
            );
            sends_imported += p.tracks[ti].sends.len() - before;
            // The instrument slot is set apart: a Logic instrument has to become one of ours,
            // and a track that keeps the default synth says so. An Aux strip has no instrument.
            if p.tracks[ti].kind != TrackKind::Aux {
                if let Some(insert) = strip
                    .inserts
                    .iter()
                    .find(|insert| is_instrument_insert(insert))
                {
                    instrument_seen = true;
                    apply_instrument(p, ti, &bundle, track.kind, insert, catalog, &mut out);
                }
            }
            // Its effects go on the track with the identity they were saved with; anything that
            // cannot be put there is reported by name rather than dropped or shifted.
            for insert in &strip.inserts {
                // A stock plug-in's saved settings are decoded before matching: the reader
                // exposes the raw "GAMETSPP" preset and this side knows what its indices mean.
                // A decoded unit is put on the strip with its carried settings, so a converted
                // project no longer gets the right plug-in on defaults (ticket X2).
                if let Some(state) = StockState::from_insert(insert) {
                    out.stock_settings
                        .push(format!("{}: {}", track.name, state.describe()));
                    match &state.plugin {
                        crate::stock_plugin_state::StockPlugin::Arpeggiator(settings) => {
                            // The Arpeggiator is a MIDI effect: it goes into the track's MIDI FX
                            // chain, not the audio insert rack.
                            p.tracks[ti].midi_fx.push(crate::midi_fx::FxSlot {
                                fx: crate::midi_fx::MidiFx::Arpeggiator(settings.clone()),
                                on: true,
                            });
                            out.plugins_matched += 1;
                            continue;
                        }
                        _ => {
                            let Some(kind) = state.plugin.kind() else {
                                continue;
                            };
                            let Some(params) = state.plugin.params() else {
                                continue;
                            };
                            let mut ins = crate::model::Insert::new(kind);
                            ins.params = params;
                            let at = p.tracks[ti].inserts.len();
                            p.tracks[ti].inserts.push(ins);
                            placed.push((ti, insert.slot, at, 0));
                            out.plugins_matched += 1;
                            continue;
                        }
                    }
                }
                match match_insert(insert, catalog) {
                    Matched::Builtin(kind) => {
                        let at = p.tracks[ti].inserts.len();
                        p.tracks[ti].inserts.push(crate::model::Insert::new(kind));
                        placed.push((ti, insert.slot, at, 0));
                        out.plugins_matched += 1;
                    }
                    Matched::Hosted {
                        plugin,
                        substituted,
                        intel,
                    } => {
                        let at = p.tracks[ti].inserts.len();
                        p.tracks[ti]
                            .inserts
                            .push(crate::model::Insert::new_hosted(plugin));
                        placed.push((ti, insert.slot, at, plugin));
                        out.plugins_matched += 1;
                        if let Some(note) = substituted {
                            out.plugins_substituted
                                .push(format!("{}: {note}", track.name));
                        }
                        if intel {
                            out.intel_only.push(format!(
                                "{}: {} (Audio Unit) is Intel-only, so it runs under Rosetta",
                                track.name,
                                hosted_plugins::name(plugin)
                            ));
                        }
                    }
                    Matched::MidiFx => {
                        // No decodable state (or no preset envelope): still carry the unit into
                        // the MIDI FX chain on our defaults.
                        p.tracks[ti].midi_fx.push(crate::midi_fx::FxSlot {
                            fx: crate::midi_fx::MidiFx::Arpeggiator(Box::new(
                                crate::midi_fx::ArpSettings::default(),
                            )),
                            on: true,
                        });
                        out.plugins_matched += 1;
                    }
                    Matched::Instrument => {}
                    Matched::Unmatched(why) => out
                        .plugins_unmatched
                        .push(format!("{}: {} ({why})", track.name, insert.name)),
                }
            }
        }
        if p.tracks[ti].kind == TrackKind::Instrument && !instrument_seen {
            out.instruments.push(format!(
                "{}: no instrument identity readable, kept the default synth",
                track.name
            ));
        }
    }
    // Aux strips that never had an arrange track are still mixer channels: Logic's Mixer shows
    // them, and a send to their bus needs them. Add them in strip order after the arrange
    // tracks, with their routing and effect racks.
    for strip in &song.strips {
        if strip.kind != song::StripKind::Aux || !strip.active {
            continue;
        }
        if strip
            .channel
            .is_some_and(|channel| used_channels.contains(&channel))
        {
            continue;
        }
        let ti = p.add_track(TrackKind::Aux);
        out.tracks += 1;
        if let Some(channel) = strip.channel {
            used_channels.insert(channel);
        }
        if !strip.name.trim().is_empty() {
            p.tracks[ti].name = strip.name.trim().to_string();
        }
        let name = p.tracks[ti].name.clone();
        if strip.muted {
            p.tracks[ti].mute = true;
            out.muted.push(name.clone());
        }
        apply_routing(
            p,
            ti,
            &name,
            strip,
            &mut sidechain_feeds,
            &mut routing_notes,
        );
        for insert in &strip.inserts {
            apply_effect_insert(p, ti, &name, insert, catalog, &mut out);
        }
    }
    clear_aux_loops(p, &mut routing_notes);
    // A send to a bus no Aux listens for is audio Logic can only use as a plug-in side chain:
    // Pro Wave routes it to the bus and nothing hears it, and no model field can point an
    // insert at it.
    for (name, bus) in &sidechain_feeds {
        if !p.bus_has_aux(*bus) {
            routing_notes.push(format!(
                "{name}: send to Bus {bus}, which no Aux listens for — a plug-in side-chain feed; Pro Wave has no side-chain input, so nothing hears it"
            ));
        }
    }
    if sends_imported > 0 {
        routing_notes.push(
            "Sends: Logic's pre/post-fader flag is not decoded from the save, so every imported send is placed post-fader"
                .to_string(),
        );
    }
    out.routing_notes = routing_notes;
    apply_automation(p, &song, &channels, &placed, &mut out);
    if p.tracks.iter().all(|t: &Track| t.regions.is_empty()) {
        return Err(Error::Nothing);
    }
    if let Some(stem) = bundle.file_stem().and_then(|s| s.to_str()) {
        p.name = stem.to_string();
    }
    Ok(out)
}

/// Carries the project's automation lanes onto the tracks they belong to.
///
/// The strip's fader (dB) and its pan knob go into the track's
/// [`Automation`](crate::model::Automation) with their points in beats, and the strip's own
/// value is set to the lane's first point so the mixer shows and sounds right before playback
/// reaches the lane and in Off mode.
///
/// A plug-in parameter lane names the plug-in's own parameter id (an Audio Unit's
/// `AudioUnitParameterID`), while our lanes address a parameter by its index, and the index is
/// only known once the plug-in is loaded — which an import must not do (it would freeze the
/// window). Such a lane is *held* in the track's
/// [`Automation::imported`](crate::model::Automation::imported) and bound by
/// [`crate::automation::bind_imported`] on the first frame the loaded instance hands out that
/// id; the report says what is held, with the id. No index is ever invented for it. A lane on a
/// channel no arrange track drives (Stereo Out, an Aux) is reported the same way.
fn apply_automation(
    p: &mut Project,
    song: &Song,
    channels: &[(u32, usize)],
    placed: &[(usize, u16, usize, u32)],
    out: &mut Imported,
) {
    for lane in &song.automation.lanes {
        let Some(index) = song
            .tracks
            .iter()
            .position(|track| track.channel == lane.channel)
        else {
            out.automation_unplaced.push(format!(
                "channel {}: {} automation points not imported — no arrange track drives that channel",
                lane.channel,
                lane.points.len()
            ));
            continue;
        };
        let (track, ti) = (&song.tracks[index], channels[index].1);
        if lane.points.is_empty() {
            continue;
        }
        match lane.target {
            logic_automation::Target::Volume => {
                for point in &lane.points {
                    p.tracks[ti]
                        .auto
                        .set_point(AutoTarget::Volume, point.beat(), point.value as f32);
                }
                if let Some(first) = lane.points.first() {
                    p.tracks[ti].volume_db = (first.value as f32).clamp(-60.0, 6.0);
                }
                out.automation_lanes += 1;
                out.automation_points += lane.points.len();
            }
            logic_automation::Target::Pan => {
                for point in &lane.points {
                    p.tracks[ti]
                        .auto
                        .set_point(AutoTarget::Pan, point.beat(), point.value as f32);
                }
                if let Some(first) = lane.points.first() {
                    p.tracks[ti].pan = (first.value as f32).clamp(-1.0, 1.0);
                }
                out.automation_lanes += 1;
                out.automation_points += lane.points.len();
            }
            logic_automation::Target::Insert { slot, parameter } => {
                // A real Logic save numbers the first insert 2 in the raw slot field; the
                // fixtures the reader was built on number it 0 or 1. The real save's
                // `slot + 1` is tried first and the bare `slot` second — in that order, so a
                // neighbouring insert's raw slot cannot steal the lane.
                let raw = [u16::from(slot) + 1, u16::from(slot)];
                let insert = strip_of(song, track).and_then(|strip| {
                    strip
                        .inserts
                        .iter()
                        .find(|insert| insert.slot == raw[0])
                        .or_else(|| {
                            strip
                                .inserts
                                .iter()
                                .find(|insert| insert.slot == raw[1])
                        })
                });
                let named = insert
                    .map(|insert| format!(" \"{}\"", insert.name))
                    .unwrap_or_default();
                let points = lane.points.len();
                // The import's own record of which insert it put on this track for that slot,
                // and whether it is a hosted plug-in (0 = one of our built-in effects).
                let put = placed
                    .iter()
                    .find(|(track, raw_slot, _, _)| *track == ti && *raw_slot == raw[0])
                    .or_else(|| {
                        placed
                            .iter()
                            .find(|(track, raw_slot, _, _)| *track == ti && *raw_slot == raw[1])
                    });
                let hosted = put.and_then(|&(_, _, at, hosted)| {
                    (hosted != 0).then_some((at, hosted))
                });
                match hosted {
                    Some((at, plugin)) => {
                        let Ok(slot_index) = u8::try_from(at) else {
                            out.automation_unplaced.push(format!(
                                "Track \"{}\": insert {}{} parameter {} ({} points) not imported — \
                                 the insert is past the automation rack",
                                track.name, slot, named, parameter, points
                            ));
                            continue;
                        };
                        p.tracks[ti].auto.imported.push(ImportedFxLane {
                            slot: slot_index,
                            logic_slot: slot,
                            plugin,
                            parameter,
                            points: lane
                                .points
                                .iter()
                                .map(|point| AutoPoint::new(point.beat(), point.value as f32))
                                .collect(),
                        });
                        out.automation_unplaced.push(format!(
                            "Track \"{}\": insert {}{} parameter {} ({} points) not placed yet — \
                             binds when the plug-in is loaded",
                            track.name, slot, named, parameter, points
                        ));
                    }
                    None if put.is_some() => {
                        out.automation_unplaced.push(format!(
                            "Track \"{}\": insert {}{} parameter {} ({} points) not imported — \
                             our built-in effects do not carry Logic's parameter id",
                            track.name, slot, named, parameter, points
                        ));
                    }
                    None => {
                        out.automation_unplaced.push(format!(
                            "Track \"{}\": insert {}{} parameter {} ({} points) not imported — \
                             the insert was not placed on the strip",
                            track.name, slot, named, parameter, points
                        ));
                    }
                }
            }
        }
    }
    if song.automation.unknown_events > 0 {
        out.automation_unplaced.push(format!(
            "{} automation events not decoded (an event type or strip control this importer \
             does not know)",
            song.automation.unknown_events
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lane that came across used to be silent: the report only spoke about the ones it could
    /// not place. What landed belongs in the same group as the stock settings.
    #[test]
    fn carried_automation_lanes_are_reported_not_just_the_unplaced_ones() {
        let done = Imported {
            automation_lanes: 2,
            automation_points: 5,
            ..Default::default()
        };
        let sections = done.sections();
        assert_eq!(sections.len(), 1, "the carried group alone: {sections:?}");
        assert_eq!(sections[0].0, "Settings carried");
        assert_eq!(sections[0].1, vec!["Automation: 2 lanes, 5 points carried"]);
        // One lane, one point reads as singular.
        let one = Imported {
            automation_lanes: 1,
            automation_points: 1,
            ..Default::default()
        };
        assert_eq!(
            one.sections()[0].1,
            vec!["Automation: 1 lane, 1 point carried"]
        );
    }

    /// A save that names its Audio Unit by display name only, matching an installed AU of the
    /// same name, used to report `Pro-Q 4 → Pro-Q 4` — a line that says nothing.
    #[test]
    fn a_name_only_match_with_equal_names_says_what_happened() {
        assert_eq!(
            name_only_note("Pro-Q 4", "Pro-Q 4"),
            "Pro-Q 4: matched by display name only, not by its Audio Unit identity"
        );
        assert_eq!(name_only_note("Vocal Rider 2.1", "Vocal Rider 2.2"), "Vocal Rider 2.1 → Vocal Rider 2.2");
    }

    /// The status bar stays one line even when a project has many reasons to give: counts
    /// only, never the item lists, with the reasons in the Import Report (QC build 45, B).
    #[test]
    fn the_headline_counts_and_the_sections_carry_the_reasons() {
        let done = Imported {
            tracks: 11,
            regions: 19,
            notes: 138,
            plugins_matched: 11,
            plugins_unmatched: (0..7)
                .map(|i| format!("Track \"T{i}\", insert 1: X (abcd)"))
                .collect(),
            stock_settings: vec!["Track \"Pad\": ChromaVerb → Colour Verb: decay 2.500 s".into()],
            ..Default::default()
        };
        let head = done.headline();
        assert!(head.contains("11 tracks, 19 regions, 138 notes"), "{head}");
        assert!(head.contains("11 matched, 7 unmatched"), "{head}");
        assert!(
            !head.contains("Track \"T0\""),
            "the status line lists no items: {head}"
        );
        assert!(head.len() < 120, "one line fits a 1024-wide window: {head}");

        let sections = done.sections();
        assert_eq!(sections[0].0, "Could not be placed");
        assert_eq!(sections[0].1.len(), 7);
        assert_eq!(sections[1].0, "Settings carried");
        assert_eq!(sections.len(), 2, "no empty group is shown");
        // The old summary keeps the whole line, for callers that print it to a log.
        assert!(
            done.summary().contains("Track \"T0\""),
            "{}",
            done.summary()
        );
    }

    /// The reader's own fixture: one instrument track, one bar, three notes.
    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/F4b_midinotes.logicx")
    }

    /// The routing fixture: a track with two sends, a track that plays into the same bus, an
    /// Aux fed by both, an Aux with no arrange track, and a side-chain feed to a bus no Aux
    /// listens for. Written by `prowave-logicx-import`'s `make_synthetic_fixtures` example.
    fn routing_fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/SYNTHETIC_routing.logicx")
    }

    /// The synthetic fixture: three tracks whose strips (in a different order in the file)
    /// carry the donor's plug-ins plus a kit, a Quick Sampler and two Audio Units.
    fn synthetic() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/SYNTHETIC_strips.logicx")
    }

    /// The fixture whose strip record carries insert bytes (Logic's 253-byte shape) and whose
    /// environment object links by the strip's UUID, as the converted project's does.
    fn uuidstrip() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/SYNTHETIC_uuidstrip.logicx")
    }

    /// The synthetic arrangement fixture: a tempo point run (120 at bar 1, 60 at bar 2, 90 at
    /// bar 3), two markers ("Intro" at bar 1, "Chorus" at bar 3), Cycle on from bar 2 to bar 6,
    /// and one region carrying Logic's palette colour 36.
    fn arrangement() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/SYNTHETIC_arrangement.logicx")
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

    fn imported_arrangement() -> (Project, Imported) {
        let mut p = Project::empty();
        let done = import_with_catalog(
            &mut p,
            &arrangement(),
            &egui::Context::default(),
            &catalog(),
        )
        .expect("imports");
        (p, done)
    }

    /// The routing graph lands in the mixer: each track's output, its sends with their levels,
    /// the Aux strips on the buses they listen to, and an Aux that Logic gave no arrange track.
    /// What Pro Wave cannot hold is in the report, never dropped.
    #[test]
    fn the_routing_graph_lands_in_the_mixer() {
        let mut p = Project::empty();
        let done = import_with_catalog(&mut p, &routing_fixture(), &egui::Context::default(), &[])
            .expect("imports");
        // Three arrange tracks plus the two Aux channels: one had an arrange row, one did not.
        assert_eq!(done.tracks, 5, "{:?}", done.routing_notes);
        let pos = |name: &str| {
            p.tracks
                .iter()
                .position(|t| t.name == name)
                .unwrap_or_else(|| {
                    panic!(
                        "no track {name}: {:?}",
                        p.tracks.iter().map(|t| &t.name).collect::<Vec<_>>()
                    )
                })
        };
        // Track 0: two sends, Bus 1 at 0 dB and Bus 3 at -6 dB, post-fader (the save's
        // pre/post flag is not decoded).
        let inst1 = pos("Inst 1");
        assert_eq!(p.tracks[inst1].sends.len(), 2);
        assert_eq!(p.tracks[inst1].sends[0].bus, Some(1));
        assert!(
            (p.tracks[inst1].sends[0].level - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3,
            "0 dB is the unity point of the engine's knob: {:?}",
            p.tracks[inst1].sends[0].level
        );
        assert_eq!(p.tracks[inst1].sends[1].bus, Some(3));
        assert!(
            (p.tracks[inst1].sends[1].level - 0.5).abs() < 0.01,
            "-6 dB is half the knob's gain range: {:?}",
            p.tracks[inst1].sends[1].level
        );
        assert!(p.tracks[inst1].sends.iter().all(|send| !send.pre));
        // Track 1 plays into Bus 1: its output is a real bus route.
        let keys = pos("Keys");
        assert_eq!(p.tracks[keys].output, 1);
        // Aux 1 ("Reverb") listens to Bus 1, so it is fed by Inst 1's send and Keys's output.
        // Its Channel EQ came with it.
        let reverb = pos("Reverb");
        assert_eq!(p.tracks[reverb].kind, TrackKind::Aux);
        assert_eq!(p.tracks[reverb].aux_bus, 1);
        assert!(p.tracks[reverb]
            .inserts
            .iter()
            .any(|insert| insert.kind == prowave_engine::FxKind::ChannelEq));
        // The engine keeps a normal track's output on its bus, and an Aux's onward output too:
        // Aux 1 plays into Bus 3, where Aux 2 listens (a nested bus).
        assert_eq!(crate::engine_sync::route_of(&p, keys).output, 1);
        assert_eq!(crate::engine_sync::route_of(&p, reverb).bus_in, 1);
        assert_eq!(p.tracks[reverb].output, 3);
        assert_eq!(crate::engine_sync::route_of(&p, reverb).output, 3);
        // Aux 2 ("Delay") had no arrange track; the importer created it from its strip, on the
        // bus Aux 1 outputs to.
        let delay = pos("Delay");
        assert_eq!(p.tracks[delay].kind, TrackKind::Aux);
        assert_eq!(p.tracks[delay].aux_bus, 3);
        // The side-chain feed to Bus 7 (no Aux listens) is named, not silently routed nowhere.
        assert!(
            done.routing_notes
                .iter()
                .any(|note| note.contains("Bus 7") && note.contains("side-chain")),
            "{:?}",
            done.routing_notes
        );
        // The Aux->Bus 3 chain is carried, so it is not reported as a loss.
        assert!(
            !done
                .routing_notes
                .iter()
                .any(|note| note.contains("Reverb") && note.contains("Bus 3")),
            "{:?}",
            done.routing_notes
        );
        // The pre/post gap is stated once, not once per send.
        assert_eq!(
            done.routing_notes
                .iter()
                .filter(|note| note.contains("pre/post-fader"))
                .count(),
            1,
            "{:?}",
            done.routing_notes
        );
    }

    /// An Aux may play into another bus; the engine's route keeps it (the strips' dependency
    /// order is proved by the engine's own chain test). An Aux still does not *send*.
    #[test]
    fn an_aux_output_reaches_the_next_bus() {
        let mut p = Project::empty();
        let audio = p.add_track(TrackKind::Audio);
        let aux = p.add_track(TrackKind::Aux);
        p.tracks[aux].aux_bus = 1;
        p.tracks[aux].output = 3;
        let route = crate::engine_sync::route_of(&p, aux);
        assert_eq!((route.bus_in, route.output), (1, 3));
        assert!(!route.has_sends(), "an Aux still does not send");
        p.tracks[audio].output = 5;
        assert_eq!(crate::engine_sync::route_of(&p, audio).output, 5);
    }

    /// A bus loop has no end: the import clears the looped Aux outputs, so the mixer does not
    /// show a route that plays nowhere, and names every strip in it.
    #[test]
    fn an_aux_bus_loop_is_cleared_and_named() {
        let mut p = Project::empty();
        let a = p.add_track(TrackKind::Aux);
        let b = p.add_track(TrackKind::Aux);
        p.tracks[a].name = "A".to_string();
        p.tracks[a].aux_bus = 1;
        p.tracks[a].output = 3;
        p.tracks[b].name = "B".to_string();
        p.tracks[b].aux_bus = 3;
        p.tracks[b].output = 1;
        let mut notes = Vec::new();
        clear_aux_loops(&mut p, &mut notes);
        assert_eq!(p.tracks[a].output, 0);
        assert_eq!(p.tracks[b].output, 0);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes.iter().any(|note| note.starts_with("A:")));
        assert!(notes.iter().any(|note| note.starts_with("B:")));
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
        // One bar of 4/4 is one bar in the model, not four (the length used to be taken as
        // beats and labelled bars).
        assert_eq!((region.start_bar, region.len_bars), (1.0, 1.0));
    }

    /// The import fault's fixture: one-bar regions at bars 1, 2 and 3 (bars 1 and 3 on the same
    /// track, so a region that is too long overlaps its neighbour) and a repeating region at
    /// bars 5 and 7 whose child carries one bar of notes over a two-bar span. Every region must
    /// land on its own bar with its real length, so the imported pattern does not overlap.
    #[test]
    fn regions_sit_on_their_bars_and_do_not_overlap() {
        let (p, done) = imported();
        assert_eq!(done.tracks, 3);
        let spans = |name: &str| {
            p.tracks
                .iter()
                .find(|t| t.name == name)
                .unwrap_or_else(|| panic!("no track {name}"))
                .regions
                .iter()
                .map(|r| (r.start_bar, r.len_bars))
                .collect::<Vec<_>>()
        };
        // Bars 2 and 3 join the bar-1 region on one track (where a too-long region overlaps its
        // neighbour); the repeating two-bar region sits at bars 5 and 7, one child placed twice.
        assert_eq!(
            spans("Inst 1"),
            vec![(1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (5.0, 2.0), (7.0, 2.0)]
        );
        assert_eq!(spans("Keys"), Vec::<(f32, f32)>::new());
        assert!(
            spans("GTR").is_empty(),
            "an audio track has no MIDI regions"
        );
        // No region may overlap the next on a track: each begins where the previous ends or
        // later. (The old `length / ppq` gave every region four bars in 4/4, so bar 1 ran over
        // bar 3, bar 3 over bar 5, and the imported pattern looked overlapped and repeated.)
        for t in &p.tracks {
            for pair in t.regions.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                assert!(
                    a.start_bar + a.len_bars <= b.start_bar + 1e-4,
                    "{}: region at bar {} ({} bars) overlaps the region at bar {}",
                    t.name,
                    a.start_bar,
                    a.len_bars,
                    b.start_bar
                );
            }
        }
        // One child sequence feeds two placements: that is two regions, not one and not three.
        assert_eq!(done.regions, 5, "five regions, one per placement");
        // A repeating region keeps its content once: the notes play where they were stored, they
        // are not expanded over the loop span (a loop expanded twice would double them).
        let drums = p.tracks.iter().find(|t| t.name == "Inst 1").unwrap();
        let repeated: Vec<usize> = drums
            .regions
            .iter()
            .filter(|r| r.start_bar >= 5.0)
            .map(|r| r.notes.len())
            .collect();
        assert_eq!(repeated, vec![3, 3]);
    }

    /// Signature changes after bar 1 land on the bar their tick falls on: 3/4 from bar 1,
    /// 6/8 from bar 5 (4 bars of 3/4 = 12 beats in), 4/4 from bar 9 (4 bars of 6/8 = 12 beats
    /// later, 24 beats in).
    #[test]
    fn signature_changes_land_on_their_bars() {
        let mut p = Project::empty();
        let ppq = 960.0;
        let sigs = [(0, 3, 4), (12 * 960, 6, 8), (24 * 960, 4, 4)];
        import_signatures(&mut p, &sigs, ppq);
        assert_eq!(p.sig, (3, 4));
        let changes: Vec<(u32, u8, u8)> = p
            .sig_changes
            .iter()
            .map(|c| (c.bar, c.num, c.den))
            .collect();
        assert_eq!(changes, vec![(5, 6, 8), (9, 4, 4)]);
        // The map itself: bar 5 starts at beat 12, bar 9 at beat 24.
        assert_eq!(p.bar_to_beats(4.0), 12.0);
        assert_eq!(p.bar_to_beats(8.0), 24.0);
        assert_eq!(p.bar_to_beats(5.0), 15.0); // one 6/8 bar later
    }

    /// The synthetic 3/4 fixture: its bar-3 region is one bar long (2880 ticks = 3 beats). The
    /// conversion must go through the signature map, not assume four beats to the bar.
    #[test]
    fn a_region_in_three_four_lands_on_its_bar() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/SYNTHETIC_34.logicx");
        let mut p = Project::empty();
        import_with_catalog(&mut p, &path, &egui::Context::default(), &catalog()).expect("imports");
        // The song itself is 3/4 now, not the default 4/4.
        assert_eq!(p.sig, (3, 4));
        let regions = &p.tracks[0].regions;
        assert_eq!(
            regions.len(),
            2,
            "the donor's bar-1 region and the bar-3 one"
        );
        // Bar 3 of 3/4 starts 6 beats in; its 2880 ticks are exactly one 3/4 bar.
        assert_eq!((regions[1].start_bar, regions[1].len_bars), (3.0, 1.0));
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

    /// `plug-ins 0 matched, 0 unmatched` reads as a scan that failed. A project with no insert
    /// records says what was found instead; a project that had inserts keeps its counts, even
    /// when none of them matched.
    #[test]
    fn a_project_with_no_insert_records_says_so_in_words() {
        let empty = Imported {
            tracks: 3,
            regions: 2,
            notes: 5,
            ..Default::default()
        };
        assert!(
            empty.headline().contains("no plug-in inserts in this project"),
            "{}",
            empty.headline()
        );
        assert!(
            !empty.headline().contains("0 matched"),
            "{}",
            empty.headline()
        );
        assert!(empty
            .summary()
            .contains("no plug-in inserts in this project"));
        let seen = Imported {
            plugins_unmatched: vec!["Track \"Bass\", insert 1: Pro-C 2 (not installed)".into()],
            ..Default::default()
        };
        assert!(
            seen.headline().contains("0 matched, 1 unmatched"),
            "{}",
            seen.headline()
        );
    }

    /// The converted project's shape at the app level: a Quick Sampler on a strip whose `OCuA`
    /// record grew for its insert rack (Logic writes 253/257 bytes there, 205 bare), linked to
    /// its Environment channel by the UUID in the record's last 16 bytes. Reading that UUID at
    /// a fixed 0xbd used to miss the link, so the strip reached no track and its instrument
    /// slot read as absent — "no instrument identity readable, kept the default synth" — while
    /// the project's insert rack was counted as nothing at all.
    #[test]
    fn a_quick_sampler_on_a_strip_that_grew_for_its_inserts_becomes_our_quick_sampler() {
        let mut p = Project::empty();
        let done = import_with_catalog(&mut p, &uuidstrip(), &egui::Context::default(), &[])
            .expect("imports");
        let track = &p.tracks[0];
        assert_eq!(track.name, "Inst 1");
        assert_eq!(track.instrument.as_deref(), Some("Quick Sampler"));
        assert!(track.sampler.is_some(), "our Quick Sampler plays the sample");
        assert!(
            done.instruments
                .iter()
                .any(|line| line.contains("→ Quick Sampler (hat.wav)")),
            "{:?}",
            done.instruments
        );
        assert!(
            !done
                .instruments
                .iter()
                .any(|line| line.contains("no instrument identity readable")),
            "{:?}",
            done.instruments
        );
        assert!(
            done.samples_missing.is_empty(),
            "{:?}",
            done.samples_missing
        );
        // This project has no effect inserts, so the line says that rather than `0 matched,
        // 0 unmatched`.
        assert!(done.plugins_unmatched.is_empty());
        assert!(
            done.headline().contains("no plug-in inserts in this project"),
            "{}",
            done.headline()
        );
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
        // Keys: the Compressor that the owner strip (Inst 2) carries, and the stock
        // ChromaVerb the importer now builds as our Colour Verb with its saved decay (X2).
        let keys = track("Keys");
        assert_eq!(keys.inserts.len(), 2, "{:?}", keys.inserts);
        assert_eq!(keys.inserts[0].kind, prowave_engine::FxKind::Compressor);
        assert_eq!(keys.inserts[1].kind, prowave_engine::FxKind::ColourVerb);
        assert_eq!(
            keys.inserts[1].params[prowave_engine::verb::colour_idx::DECAY],
            2.5,
            "the saved ChromaVerb decay rides on the insert"
        );
        // GTR: its strip has the uninstalled UAD effect and a Channel EQ; only the EQ is put on.
        let gtr = track("GTR");
        assert_eq!(gtr.inserts.len(), 1);
        assert_eq!(gtr.inserts[0].kind, prowave_engine::FxKind::ChannelEq);
        // A plug-in that is not installed is reported by name and track, never shifted.
        assert_eq!(done.plugins_matched, 4);
        assert_eq!(
            done.plugins_unmatched.len(),
            1,
            "{:?}",
            done.plugins_unmatched
        );
        let unmatched = done
            .plugins_unmatched
            .iter()
            .find(|line| line.starts_with("GTR: Fairchild 66"))
            .expect("the uninstalled UAD effect is reported");
        assert!(
            unmatched.contains("Audio Unit aufx/Fair/UADx"),
            "{unmatched}"
        );
        // The Keys strip's stock ChromaVerb is no longer unmatched: it is on the strip as our
        // Colour Verb, and its saved settings were decoded on the way (ticket X2).
        assert!(
            !done
                .plugins_unmatched
                .iter()
                .any(|line| line.starts_with("Keys: ChromaVerb")),
            "{:?}",
            done.plugins_unmatched
        );
        assert_eq!(done.stock_settings.len(), 1, "{:?}", done.stock_settings);
        assert!(
            done.stock_settings[0].contains("decay 2.500 s"),
            "{:?}",
            done.stock_settings
        );
        assert!(
            done.summary().contains("stock plug-in settings: 1"),
            "{}",
            done.summary()
        );
    }

    /// Q19: a project that names an Intel-only Audio Unit says so in the Import Report: it
    /// loads and runs, but through Rosetta.
    /// A Logic 11 Quick Sampler `.pst`, as the parameter table the importer reads: a `TBOS`
    /// chunk list whose `01010004` chunk holds the ids.
    fn quick_sampler_pst(params: &[(u16, i16)]) -> Vec<u8> {
        let mut pst = vec![0u8; 0x58];
        // One "Default Param" chunk: 84-byte header, then n=0, the pair count, and the pairs.
        let mut chunk = vec![1u8, 1, 0, 4];
        let payload = {
            let mut data = Vec::new();
            data.extend_from_slice(&0u32.to_le_bytes());
            data.extend_from_slice(&(params.len() as u32).to_le_bytes());
            for (id, value) in params {
                data.extend_from_slice(&id.to_le_bytes());
                data.extend_from_slice(&value.to_le_bytes());
            }
            data
        };
        chunk.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        chunk.extend_from_slice(&[0u8; 8]);
        chunk.extend_from_slice(b"TBOS");
        chunk.extend_from_slice(&[0u8; 64]);
        chunk.extend_from_slice(&payload);
        pst.extend_from_slice(&chunk);
        pst
    }

    #[test]
    fn a_quick_sampler_keeps_the_root_tuning_and_play_mode_logic_saved() {
        let pst = quick_sampler_pst(&[(300, 1), (308, 60), (309, -1), (310, 1)]);
        let params = quick_sampler_params(&pst);
        assert_eq!(params.get(&300), Some(&1));
        assert_eq!(params.get(&308), Some(&60));
        assert_eq!(params.get(&309), Some(&-1));
        assert_eq!(params.get(&310), Some(&1));
        // A state that is not a Quick Sampler preset gives nothing (the defaults then stand).
        assert!(quick_sampler_params(&[0u8; 64]).is_empty());

        // The importer puts them on the track: root and tuning from the state, not the
        // hard-coded middle C.
        let dir = tempfile::tempdir().unwrap();
        let bundle = dir.path().join("Proj.logicx");
        std::fs::create_dir_all(bundle.join("Media").join("Samples")).unwrap();
        let wav = bundle.join("Media").join("Samples").join("kick.wav");
        let samples = vec![0.25f32; 4_800];
        prowave_engine::write_wav(&wav, &samples, 48_000).unwrap();
        let insert = PluginInsert {
            slot: 2,
            name: "Q-Sampler".into(),
            plugin: PluginKind::Native,
            preset: String::new(),
            samples: vec!["kick.wav".into()],
            state: None,
            native_state: Some(pst),
        };
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        let mut out = Imported::default();
        apply_instrument(
            &mut p,
            0,
            &bundle,
            prowave_logicx_import::song::TrackKind::Instrument,
            &insert,
            &[],
            &mut out,
        );
        let sampler = p.tracks[0].sampler.as_ref().expect("a Quick Sampler");
        assert_eq!(sampler.quick.mode, crate::model::QuickMode::OneShot);
        assert_eq!(sampler.quick.tune_cents, -1.0);
        assert!(sampler.quick.pitch_track);
        assert!(
            matches!(
                &sampler.source,
                crate::sampler_load::SamplerSource::Audio { root: 60, .. }
            ),
            "{:?}",
            sampler.source
        );
    }

    #[test]
    fn an_intel_only_audio_unit_is_named_in_the_import_report() {
        // The rack is shared by the whole test process; mark and read it in turn.
        let _rack = hosted_plugins::test_lock();
        let info = hosted_plugins::PluginInfo {
            format: Format::AudioUnit,
            id: "61756678:46513470:46616246".to_string(),
            name: "Pro-Q 4".to_string(),
            vendor: "FabFilter".to_string(),
            path: PathBuf::new(),
            instrument: false,
        };
        hosted_plugins::mark_intel_only_for_tests(&info);
        let inserted = audio_unit_insert("Pro-Q 4", "aufx", "FQ4p");
        assert!(
            hosted_plugins::is_intel_only(&info),
            "the mark is what the report reads"
        );
        let mut p = Project::demo();
        let mut out = Imported::default();
        apply_effect_insert(&mut p, 0, "Vox", &inserted, &[info], &mut out);
        assert_eq!(out.plugins_matched, 1, "it is still placed");
        assert_eq!(out.intel_only.len(), 1, "{:?}", out.intel_only);
        assert!(
            out.intel_only[0].contains("Pro-Q 4") && out.intel_only[0].contains("Rosetta"),
            "{}",
            out.intel_only[0]
        );
        let sections = out.sections();
        assert!(
            sections.iter().any(|(title, lines)| {
                title == "Intel-only plug-ins" && lines == &out.intel_only
            }),
            "{sections:?}"
        );
    }

    /// A reader insert of an Audio Unit, for the matching tests.
    fn audio_unit_insert(name: &str, kind: &str, subtype: &str) -> PluginInsert {
        PluginInsert {
            slot: 0,
            name: name.to_string(),
            plugin: PluginKind::AudioUnit {
                type_code: kind.to_string(),
                subtype: subtype.to_string(),
                manufacturer: "FabF".to_string(),
            },
            preset: String::new(),
            samples: Vec::new(),
            state: None,
            native_state: None,
        }
    }

    /// The three 4CC codes are the identity Logic loads by, so an exact match is the plug-in
    /// itself; a version that is not installed is loaded as the installed edition of the same
    /// product (reported), and an instrument is never loaded as an effect of the same name.
    #[test]
    fn an_installed_audio_unit_is_matched_by_its_identity_then_by_name() {
        // A scanned AU is listed by its component name, without the vendor ("FabFilter: Pro-Q 4"
        // becomes name "Pro-Q 4", vendor "FabFilter"); the project saves the same display name.
        let installed = vec![hosted_plugins::PluginInfo {
            format: Format::AudioUnit,
            id: "61756678:46513470:46616246".to_string(),
            name: "Pro-Q 4".to_string(),
            vendor: "FabFilter".to_string(),
            path: PathBuf::new(),
            instrument: false,
        }];
        let exact = audio_unit_insert("Pro-Q 4", "aufx", "FQ4p");
        let (info, how) = match_audio_unit(&exact, &installed).expect("the exact AU");
        assert_eq!((info.name.as_str(), how), ("Pro-Q 4", AuMatch::Exact));
        // The project saved an older Pro-Q whose subtype is not installed: the installed Pro-Q
        // of the same product is loaded instead, and the importer says so.
        let older = audio_unit_insert("Pro-Q", "aufx", "FQ30");
        let (info, how) = match_audio_unit(&older, &installed).expect("the same product");
        assert_eq!((info.name.as_str(), how), ("Pro-Q 4", AuMatch::ByName));
        // A name that matches only inside a word, or an instrument where the catalog has only
        // effects, is not a substitution.
        assert_eq!(
            match_audio_unit(&audio_unit_insert("Pro", "aufx", "FQ30"), &installed),
            None
        );
        assert_eq!(
            match_audio_unit(&audio_unit_insert("Pro-Q", "aumu", "FQ30"), &installed),
            None
        );
        assert_eq!(name_match("analog lab", "analog lab v"), Some(1));
        assert_eq!(name_match("serum", "serum 2"), Some(1));
        assert_eq!(name_match("pro-q", "pro-q 4"), Some(1));
        assert_eq!(
            name_match("fabfilter pro-q 4", "fabfilter pro-q 4"),
            Some(0)
        );
        assert_eq!(name_match("kick", "kickbox"), None);
        assert_eq!(name_match("pro-q", "pro-c 2"), None);
        assert_eq!(name_match("", "analog lab"), None);
        // Waves lists one plug-in twice, "(m)" mono and "(s)" stereo: a project that names
        // only "MV2" gets the stereo one, because the mono twin cannot be hosted on the strip.
        assert!(is_mono_name("MV2 (m)"));
        assert!(is_mono_name("Pro-Q 4 (mono)"));
        assert!(!is_mono_name("MV2 (s)"));
        let au = |name: &str, id: &str| hosted_plugins::PluginInfo {
            format: Format::AudioUnit,
            id: id.to_string(),
            name: name.to_string(),
            vendor: "Waves".to_string(),
            path: PathBuf::new(),
            instrument: true,
        };
        let both = vec![
            au("MV2 (m)", "aumu:4d56324d:57736b78"),
            au("MV2 (s)", "aumu:4d56324d:57736b79"),
        ];
        let insert = audio_unit_insert("MV2", "aumu", "Wskx");
        let (info, how) = match_audio_unit(&insert, &both).expect("matched");
        assert_eq!(info.name, "MV2 (s)", "the stereo twin is preferred");
        assert_eq!(how, AuMatch::ByName);
    }

    /// The Audio Unit's state the project saved is handed to the hosted plug-in, so the engine
    /// restores the project's settings instead of the plug-in's defaults.
    #[test]
    fn the_plug_ins_saved_state_is_handed_to_the_host() {
        let (p, _done) = imported();
        let drums = p.tracks.iter().find(|t| t.name == "Inst 1").unwrap();
        let hosted = drums.inserts[0].hosted;
        assert_ne!(hosted, 0);
        let state = hosted_plugins::state(hosted).expect("the state the project saved");
        let text = std::str::from_utf8(&state).expect("XML state");
        assert!(text.contains("ProQ4 saved settings"), "{text}");
    }

    /// A project saved with an Audio Unit version that is not installed here still gets its
    /// plug-in: the installed version of the same product is loaded and the report names the
    /// substitution (never silent, the way Traven's converter does it).
    #[test]
    fn a_plug_in_saved_under_another_version_is_loaded_and_reported() {
        let mut older = catalog();
        older[0].id = "61756678:46513330:46616246".to_string(); // aufx/FQ30/FabF
        older[0].name = "Pro-Q 4".to_string();
        let mut p = Project::empty();
        let done = import_with_catalog(&mut p, &synthetic(), &egui::Context::default(), &older)
            .expect("imports");
        let drums = p.tracks.iter().find(|t| t.name == "Inst 1").unwrap();
        assert_eq!(drums.inserts[0].name(), "Pro-Q 4");
        assert_eq!(done.plugins_matched, 4);
        assert!(
            done.plugins_substituted
                .iter()
                .any(|line| line.contains("Pro-Q 4")),
            "{:?}",
            done.plugins_substituted
        );
        // Only the uninstalled Fairchild is unmatched, and the Audio Unit says why.
        assert_eq!(
            done.plugins_unmatched.len(),
            1,
            "{:?}",
            done.plugins_unmatched
        );
        assert!(
            done.plugins_unmatched
                .iter()
                .any(|line| line.contains("not installed")),
            "{:?}",
            done.plugins_unmatched
        );
    }

    /// A tempo change after bar 1 reaches the engine's tempo map. The import used to keep only
    /// the first tempo, so every beat after a change ran at the old tempo.
    #[test]
    fn a_tempo_change_after_bar_one_reaches_the_tempo_map() {
        let (p, _done) = imported_arrangement();
        assert_eq!(p.tempo, 120.0);
        let changes: Vec<(f64, f32, bool)> = p
            .tempo_changes
            .iter()
            .map(|t| (t.beat, t.bpm, t.ramp))
            .collect();
        assert_eq!(changes, vec![(4.0, 60.0, false), (8.0, 90.0, false)]);
        let map = p.tempo_map();
        // By hand: 120 BPM for 4 beats is 2 s; 60 BPM for the next 4 is another 4 s (6 s at
        // beat 8); 90 BPM for the next 4 is 8/3 s (8 2/3 s at beat 12). A map that kept only
        // the first tempo would say 6 s at beat 12.
        assert!((map.seconds_at(2.0) - 1.0).abs() < 1e-9);
        assert!((map.seconds_at(4.0) - 2.0).abs() < 1e-9);
        assert!((map.seconds_at(6.0) - 4.0).abs() < 1e-9);
        assert!((map.seconds_at(8.0) - 6.0).abs() < 1e-9);
        assert!((map.seconds_at(12.0) - (8.0 + 2.0 / 3.0)).abs() < 1e-9);
    }

    /// A two-point tempo change is a step, not a line: at 120 BPM to 60 BPM at beat 4 the map
    /// says 2.0 s at beat 4 (4 × 60/120). A linear ramp would say 2.7725887 s
    /// (60/Δbpm × ln(bpm2/bpm1) = −4 × ln 0.5) — the importer must not turn the points into
    /// one, because Logic's own stored time words obey the step.
    #[test]
    fn a_two_point_tempo_change_matches_the_hand_computed_step_time() {
        let mut p = Project::empty();
        p.tempo = 120.0;
        p.tempo_ramp = false;
        p.tempo_changes = vec![TempoPoint {
            beat: 4.0,
            bpm: 60.0,
            ramp: false,
        }];
        let map = p.tempo_map();
        assert!((map.seconds_at(4.0) - 2.0).abs() < 1e-9);
        assert!((map.seconds_at(5.0) - 3.0).abs() < 1e-9);
        assert!((map.seconds_at(8.0) - 6.0).abs() < 1e-9);
        // The linear-ramp answer at beat 4 would be 4 × 60/120 × ... = 2.7725887 s.
        assert!((map.seconds_at(4.0) - 2.772_588_722_239_781).abs() > 0.7);
    }

    /// The marker track: names and positions in beats from bar 1, in time order.
    #[test]
    fn markers_reach_the_marker_track() {
        let (p, _done) = imported_arrangement();
        let markers: Vec<(f64, &str)> = p
            .markers
            .iter()
            .map(|m| (m.beat, m.name.as_str()))
            .collect();
        assert_eq!(markers, vec![(0.0, "Intro"), (8.0, "Chorus")]);
        // Logic's marker colour is not in the event; ours comes from the marker palette.
        assert!(p
            .markers
            .iter()
            .all(|m| m.color != egui::Color32::TRANSPARENT));
    }

    /// The cycle locators: Cycle on, from bar 2 (beat 4) to bar 6 (beat 20), as the fixture
    /// stores them (not the donor's bar 1–5 default).
    #[test]
    fn the_cycle_range_reaches_the_transport() {
        let (p, _done) = imported_arrangement();
        assert!(p.cycle);
        assert_eq!((p.cycle_start, p.cycle_end), (4.0, 20.0));
    }

    /// A region colour is a Logic palette index, not RGB. Pro Wave has no per-region colour,
    /// so the import carries the index into the report's "Could not be placed" group instead of
    /// dropping it: the line says both what Logic had and what the region kept.
    #[test]
    fn a_region_colour_is_carried_as_a_palette_index() {
        let (p, done) = imported_arrangement();
        assert_eq!(done.region_colours.len(), 1, "{:?}", done.region_colours);
        let line = &done.region_colours[0];
        assert!(line.contains("is colour 36 in Logic"), "{line}");
        assert!(line.contains("kept the track colour"), "{line}");
        assert!(line.contains("no per-region colour in the model"), "{line}");
        // It is placed in the existing group, not a new one: one group per team.
        let sections = done.sections();
        assert_eq!(sections[0].0, "Could not be placed");
        assert!(
            sections[0]
                .1
                .iter()
                .any(|line| line.contains("is colour 36 in Logic")),
            "{:?}",
            sections[0]
        );
        // The region still draws in its track's colour: no per-region colour exists to set.
        assert_eq!(p.tracks[0].regions[0].name, "Inst 1");
    }

    /// A region colour with no unplaced plug-in still opens the "Could not be placed" group:
    /// an import whose only loss is a colour must say so, not show an empty report.
    #[test]
    fn region_colours_alone_open_the_could_not_be_placed_group() {
        let done = Imported {
            region_colours: vec![
                "Track \"Keys\": region \"Verse\" is colour 36 in Logic; kept the track colour (no per-region colour in the model)"
                    .into(),
            ],
            ..Default::default()
        };
        let sections = done.sections();
        assert_eq!(sections.len(), 1, "{sections:?}");
        assert_eq!(sections[0].0, "Could not be placed");
        assert_eq!(sections[0].1.len(), 1);
    }

    /// The synthetic automation fixture: the one track's fader and pan lanes reach the model,
    /// its plug-in parameter lanes are held for binding, and what cannot be placed is reported.
    fn automation_fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/SYNTHETIC_automation.logicx")
    }

    /// The fixture imported with the catalog that has its hosted Pro-Q 4.
    fn automation_import() -> (Project, Imported) {
        let mut p = Project::empty();
        let done = import_with_catalog(
            &mut p,
            &automation_fixture(),
            &egui::Context::default(),
            &catalog(),
        )
        .expect("imports");
        (p, done)
    }

    #[test]
    fn automation_lanes_reach_the_track_and_what_cannot_is_reported() {
        let (p, done) = automation_import();
        assert_eq!(done.tracks, 1);
        assert_eq!(done.automation_lanes, 2, "the fader and the pan lane");
        assert_eq!(done.automation_points, 5);

        let track = &p.tracks[0];
        let db: Vec<f32> = track.auto.volume.iter().map(|point| point.value).collect();
        assert_eq!(db, vec![0.0, -3.0, 0.0]);
        let beats: Vec<f64> = track.auto.volume.iter().map(|point| point.beat).collect();
        assert_eq!(beats, vec![0.0, 1.0, 2.0]);
        assert_eq!(track.auto.pan.len(), 2);
        assert_eq!(track.auto.pan[0].value, 0.0);
        assert_eq!(track.auto.pan[1].value, -1.0);
        // The strip's own value is the lane's first point, so the mixer reads right before
        // playback reaches the lane and in Off mode.
        assert_eq!(track.volume_db, 0.0);
        assert_eq!(track.pan, 0.0);

        // The built-in Channel EQ lane cannot be addressed: our effects do not carry Logic's
        // parameter id. It is reported, not dropped.
        let builtin = done
            .automation_unplaced
            .iter()
            .find(|line| line.contains("Channel EQ"))
            .unwrap_or_else(|| panic!("{:?}", done.automation_unplaced));
        for want in ["insert 1", "parameter 32", "2 points", "not imported"] {
            assert!(builtin.contains(want), "{want} missing from {builtin}");
        }
        // The hosted Pro-Q 4 lane is held for binding instead: the id is kept and the report
        // says so, because the index is only known once the plug-in is loaded.
        let held = done
            .automation_unplaced
            .iter()
            .find(|line| line.contains("Pro-Q 4"))
            .unwrap_or_else(|| panic!("{:?}", done.automation_unplaced));
        for want in [
            "parameter 315",
            "2 points",
            "binds when the plug-in is loaded",
        ] {
            assert!(held.contains(want), "{want} missing from {held}");
        }
        assert_eq!(track.auto.imported.len(), 1);
        let lane = &track.auto.imported[0];
        assert_eq!(lane.logic_slot, 2);
        assert_eq!(lane.parameter, 315);
        assert_eq!(lane.points.len(), 2);
        assert_ne!(lane.plugin, 0);
        assert_eq!(lane.slot, 1, "the Pro-Q is the second insert on the track");

        // Both travel in the existing group, not a new one.
        let group = done
            .sections()
            .into_iter()
            .find(|(title, _)| title == "Could not be placed")
            .expect("the Could not be placed group");
        assert_eq!(group.1.len(), 2, "{:?}", group.1);
    }

    #[test]
    fn a_held_plug_in_lane_binds_when_its_parameter_id_is_found() {
        let (mut p, mut done) = automation_import();
        // The plug-in's parameter list once it is loaded: index 2 is AU parameter 315.
        let ids = [5u32, 32, 315];
        let names = ["Input", "Master Gain", "Output Level"];
        let bound = crate::automation::bind_imported_with(
            &mut p,
            |_| ids.len(),
            |_, index| ids.get(index).copied(),
            |_, index| names[index].to_string(),
        );
        assert_eq!(bound.len(), 1, "{:?}", p.tracks[0].auto.imported);
        let lane = &bound[0];
        assert_eq!(lane.track, "Inst 1");
        assert_eq!(lane.logic_slot, 2);
        // The mixer names the installed plug-in, not the name the project saved.
        assert_eq!(lane.insert, "FabFilter Pro-Q 4");
        assert_eq!(lane.parameter, 315);
        assert_eq!(lane.parameter_name, "Output Level");
        assert_eq!(lane.points, 2);

        // The model lane now moves parameter index 2 of the Pro-Q insert, with the points.
        let target = AutoTarget::Fx { slot: 1, param: 2 };
        assert_eq!(p.tracks[0].auto.lane(target).len(), 2);
        assert!((p.tracks[0].auto.lane(target)[1].value - 0.75).abs() < 1e-6);
        assert!(p.tracks[0].auto.imported.is_empty());

        // The report line names the parameter instead of the raw id.
        done.lane_bound(lane);
        let line = done
            .automation_unplaced
            .iter()
            .find(|line| line.contains("automation bound"))
            .unwrap_or_else(|| panic!("{:?}", done.automation_unplaced));
        assert!(line.contains("Output Level"), "{line}");
        assert!(!line.contains("parameter 315"), "{line}");
    }

    #[test]
    fn a_held_lane_whose_id_never_appears_stays_reported() {
        let (mut p, done) = automation_import();
        // The plug-in's parameter list has no parameter 315.
        let bound = crate::automation::bind_imported_with(
            &mut p,
            |_| 3,
            |_, index| [Some(5u32), Some(32), Some(9999)].get(index).copied().flatten(),
            |_, _| "?".to_string(),
        );
        assert!(bound.is_empty());
        assert_eq!(p.tracks[0].auto.imported.len(), 1);
        assert!(p.tracks[0].auto.fx.is_empty());
        // It stays in the report, with the id and the reason.
        assert!(done
            .automation_unplaced
            .iter()
            .any(|line| line.contains("parameter 315")
                && line.contains("binds when the plug-in is loaded")));
    }

    /// Walks a folder of Logic projects and tallies every plug-in the importer could not
    /// match, so the "what still has to be built" list comes from the user's own sessions:
    /// `PW_LOGICX_LIBRARY=~/Music/Logic cargo test -p prowave-app --offline
    /// the_library_tallies -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn the_library_tallies_which_plug_ins_we_cannot_import() {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.extension().is_some_and(|e| e == "logicx") {
                        out.push(path.clone());
                    } else {
                        walk(&path, out);
                    }
                }
            }
        }
        let Ok(root) = std::env::var("PW_LOGICX_LIBRARY") else {
            return;
        };
        let mut projects = Vec::new();
        walk(&PathBuf::from(root), &mut projects);
        projects.sort();
        let mut counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        let (mut ok, mut failed) = (0usize, 0usize);
        for path in &projects {
            let mut p = Project::empty();
            match import(&mut p, path, &egui::Context::default()) {
                Ok(done) => {
                    ok += 1;
                    for entry in &done.plugins_unmatched {
                        // "Some Song - Some Track: Beat Break (Logic plug-in, ...)": the plug-in
                        // is what comes after the last "track: " and before the reason.
                        let name = entry
                            .rsplit(": ")
                            .next()
                            .unwrap_or(entry)
                            .split(" (Logic plug-in")
                            .next()
                            .unwrap_or(entry)
                            .to_string();
                        *counts.entry(name).or_default() += 1;
                    }
                }
                Err(error) => {
                    failed += 1;
                    eprintln!("FAILED {}: {error}", path.display());
                }
            }
        }
        eprintln!("projects {ok} imported, {failed} failed, {} total", projects.len());
        let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (name, count) in &ranked {
            eprintln!("{count:4}  {name}");
        }
    }

    /// The acceptance check on a copy of a real Logic project (never the original). It needs
    /// the project's plug-ins installed on this machine, so it only runs when asked:
    /// `PW_REAL_LOGICX=/tmp/test3.logicx cargo test -p prowave-app --offline real_logic_project
    /// -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_real_logic_project_imports_with_its_plug_ins_and_samples() {
        let Ok(path) = std::env::var("PW_REAL_LOGICX") else {
            return;
        };
        let path = PathBuf::from(path);
        if !path.exists() {
            return;
        }
        let mut p = Project::empty();
        let done = import(&mut p, &path, &egui::Context::default()).expect("imports");
        eprintln!("real copy: {}", done.summary());
        // The Import Report as the window shows it, when asked:
        // `PW_REPORT=1 PW_REAL_LOGICX=... cargo test ... real_logic_project`.
        if std::env::var("PW_REPORT").is_ok() {
            for (title, lines) in done.sections() {
                eprintln!("[{title}]");
                for line in lines {
                    eprintln!("  {line}");
                }
            }
        }
        // The project as it lands, one line per track, when asked:
        // `PW_LOGICX_DUMP=1 PW_REAL_LOGICX=... cargo test ... real_logic_project`.
        if std::env::var("PW_LOGICX_DUMP").is_ok() {
            eprintln!("tempo={} key={:?} tracks={}", p.tempo, p.key, p.tracks.len());
            for (i, t) in p.tracks.iter().enumerate() {
                let regs: Vec<String> = t
                    .regions
                    .iter()
                    .map(|r| {
                        format!(
                            "{} start={:.2} len={:.2} notes={} audio={}",
                            r.name,
                            r.start_bar,
                            r.len_bars,
                            r.notes.len(),
                            r.audio.is_some()
                        )
                    })
                    .collect();
                let notes: usize = t.regions.iter().map(|r| r.notes.len()).sum();
                let quick = t.sampler.as_ref().map(|sampler| {
                    let root = match &sampler.source {
                        crate::sampler_load::SamplerSource::Audio { root, .. } => *root,
                        _ => 0,
                    };
                    format!(
                        "root={root} mode={:?} tune={} pitch_track={}",
                        sampler.quick.mode,
                        sampler.quick.tune_cents,
                        sampler.quick.pitch_track
                    )
                });
                eprintln!(
                    "track {i}: {:?} {:?} instrument={:?} plugin={} notes={} sampler={:?} regions=[{}]",
                    t.kind,
                    t.name,
                    t.instrument,
                    t.plugin_instrument.is_some(),
                    notes,
                    quick,
                    regs.join(" | ")
                );
            }
        }
        assert!(
            done.samples_missing.is_empty(),
            "samples missing: {:?}",
            done.samples_missing
        );
        // Every region that holds something has somewhere to hold it: a region with notes and no
        // span (the converted ZENOLOGY records had their length in a field the reader did not
        // read), or an audio region with no file, is a track that opens silent. This is the
        // check that would have caught that bug on the real project.
        let mut silent: Vec<String> = Vec::new();
        for (i, t) in p.tracks.iter().enumerate() {
            for r in &t.regions {
                let span = r.start_bar.is_finite() && r.len_bars.is_finite();
                if !span || r.start_bar < 0.0 || r.len_bars <= 0.0 {
                    silent.push(format!(
                        "track {i} {:?}: region {:?} starts at {} with a span of {}",
                        t.name, r.name, r.start_bar, r.len_bars
                    ));
                    continue;
                }
                if r.audio.is_none() && r.notes.is_empty() {
                    silent.push(format!(
                        "track {i} {:?}: region {:?} holds no notes and no audio",
                        t.name, r.name
                    ));
                }
            }
        }
        assert!(
            silent.is_empty(),
            "{} regions open silent:\n{}",
            silent.len(),
            silent.join("\n")
        );
        // A hosted AU instrument carries the state the project saved, which Logic writes as an
        // `aupreset` property list. (Not every real project has one: a converted project whose
        // source instruments have no AU identity keeps the default synth, and says so in the
        // report — that is an instrument substitution, not an import loss.)
        if let Some(id) = p.tracks.iter().find_map(|t| t.plugin_instrument) {
            let state = hosted_plugins::state(id).expect("the saved AU state");
            assert!(
                std::str::from_utf8(&state).is_ok_and(|text| text.contains("<plist")),
                "the AU state is the saved aupreset"
            );
            // The saved state is the plug-in's own: hosting the AU and handing it back must be
            // accepted, or the track opens on the plug-in's default patch instead of the one
            // the project saved.
            if let Some(info) = hosted_plugins::info(id) {
                match prowave_plugin_host::load(&info, 48_000.0, 64) {
                    Ok(instance) => assert!(
                        instance.load_state(&state),
                        "{} refused the state the project saved",
                        info.name
                    ),
                    // A plug-in that cannot start in this process (a sandbox-only AU, a demo
                    // that needs its own UI) says so; the state check above still stands.
                    Err(e) => eprintln!("not hosted here: {}: {e}", info.name),
                }
            }
        }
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
            color: 16,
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

    /// A bundle holding a Quick Sampler sample the way a real Logic 11 project does: the file
    /// under `Media/Samples/Quick Sampler`, and the saved state naming it. Each call gets its
    /// own `TempDir`: with one fixed path, the two sample tests ran `create`/`remove` over each
    /// other's directory in a parallel run and resolved the stale absolute path instead (or
    /// found nothing), so each passed alone and failed together.
    fn sample_bundle() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir
            .path()
            .join("Media")
            .join("Samples")
            .join("Quick Sampler");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("100 clip kick.wav");
        std::fs::write(&file, b"x").unwrap();
        let bundle = dir.path().to_path_buf();
        (dir, bundle, file)
    }

    /// A real Logic 11 save spells one sample four ways: a display name with a `TBOS` marker, a
    /// bare file name, the absolute path of the machine that saved the project, and a
    /// percent-encoded `gfile://`/`cfile://`/`bfile://` bookmark URL. All of them must find the
    /// copy in the bundle (the project is opened on a copy, so the absolute path is stale).
    #[test]
    fn a_saved_sample_reference_decodes_urls_percent_escapes_and_media_folders() {
        let (_holder, bundle, file) = sample_bundle();
        for reference in [
            "100 clip kick.wav",
            "Media/Samples/Quick Sampler/100 clip kick.wav",
            "Media/Samples/Quick%20Sampler/100%20clip%20kick.wav",
            "/Users/travenlee/Music/Logic/test 3.logicx/Media/Samples/Quick Sampler/100 clip kick.wav",
            "gfile:///Users/travenlee/Music/Logic/test%203.logicx/Media/Samples/Quick%20Sampler/100%20clip%20kick.wav",
            "cfile:///Users/travenlee/Music/Logic/test%203.logicx/Media/Samples/Quick%20Sampler/100%20clip%20kick.wav",
            "bfile:///Users/travenlee/Music/Logic/PR-Test%20QS%20loaded.logicx/Media/Samples/100%20clip%20kick.wav",
        ] {
            assert_eq!(
                resolve_sample(&bundle, reference),
                Some(file.clone()),
                "a saved reference did not resolve: {reference}"
            );
        }
        // Decoding does not invent a file: one the bundle does not have stays missing.
        assert_eq!(
            resolve_sample(
                &bundle,
                "gfile:///Users/travenlee/Music/Logic/test%203.logicx/Media/Samples/Quick%20Sampler/gone.wav"
            ),
            None
        );
        // Percent escapes are decoded, and UTF-8 survives multi-byte escapes.
        assert_eq!(percent_decode("100%20clip%20kick.wav"), "100 clip kick.wav");
        assert_eq!(percent_decode("caf%C3%A9.wav"), "café.wav");
        assert_eq!(percent_decode("50%.wav"), "50%.wav");
    }

    /// The same sample is written several ways and one spelling (`TBOS…`) is a display name,
    /// not a path: it must not be reported missing when a sibling copy of the same file name
    /// resolved, and a sample the copy really does not have is named once, without duplicates.
    #[test]
    fn a_sample_is_reported_missing_once_and_not_when_a_sibling_copy_resolved() {
        let (_holder, bundle, file) = sample_bundle();
        let references: Vec<String> = [
            "TBOS100 clip kick.wav",
            "100 clip kick.wav",
            "/Users/travenlee/Music/Logic/test 3.logicx/Media/Samples/Quick Sampler/100 clip kick.wav",
            "gfile:///Users/travenlee/Music/Logic/test%203.logicx/Media/Samples/Quick%20Sampler/100%20clip%20kick.wav",
            "gone.wav",
            "gone.wav",
            "gfile:///Users/travenlee/Music/Logic/test%203.logicx/Media/Samples/Quick%20Sampler/gone.wav",
        ]
        .iter()
        .map(|reference| (*reference).to_string())
        .collect();
        let (resolved, missing) = resolve_samples(&bundle, &references);
        assert_eq!(resolved, vec![file]);
        assert_eq!(missing, vec!["gone.wav".to_string()]);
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
