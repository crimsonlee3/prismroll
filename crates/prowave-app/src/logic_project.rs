//! Opening a Logic project: `prowave-logicx-import` decodes the bundle, this turns what it reads
//! into Pro Wave's own model — tempo and signature maps, tracks, MIDI regions with their notes.
//!
//! Audio regions are named in the project but their audio files are not copied or read here: a
//! Logic project points at files inside its own folder, and importing them needs the same
//! "where is the media" question the GarageBand import answers. Until then the import reports
//! them as missing rather than silently dropping them.

use crate::model::{Note, Project, Region, RegionParams, Track, TrackKind};
use std::path::Path;

/// What an import produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imported {
    pub tracks: usize,
    pub notes: usize,
    /// Audio regions the project names; their files are not read yet.
    pub audio_regions: usize,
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

/// The `.logicx` bundle itself: the path, or the single bundle inside a folder project.
fn bundle_of(path: &Path) -> Option<std::path::PathBuf> {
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

/// Reads a Logic project into `p`, adding its tracks.
pub fn import(p: &mut Project, path: &Path) -> Result<Imported, Error> {
    let bundle = bundle_of(path)
        .ok_or_else(|| Error::Read("the path is not a Logic project bundle".to_string()))?;
    let info = prowave_logicx_import::read(&bundle).map_err(|e| Error::Read(e.to_string()))?;
    let data_path = bundle
        .join("Alternatives")
        .join(format!("{:03}", info.alternative))
        .join("ProjectData");
    let data = std::fs::read(&data_path)
        .map_err(|e| Error::Read(format!("{}: {e}", data_path.display())))?;
    let song =
        prowave_logicx_import::song::read_song(&data).map_err(|e| Error::Read(e.to_string()))?;

    // Logic's tempo map, in beats from bar 1.
    let ppq = f64::from(prowave_logicx_import::song::PPQ);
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
            prowave_logicx_import::song::TrackKind::Audio => TrackKind::Audio,
            prowave_logicx_import::song::TrackKind::Instrument => TrackKind::Instrument,
        };
        let ti = p.add_track(kind);
        p.tracks[ti].name = if track.name.is_empty() {
            format!("Track {}", index + 1)
        } else {
            track.name.clone()
        };
        out.tracks += 1;
        for region in &track.midi {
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
        out.audio_regions += track.audio.len();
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
    fn fixture() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-logicx-import/tests/fixtures/F4b_midinotes.logicx")
    }

    #[test]
    fn a_logic_project_becomes_tracks_and_notes() {
        let mut p = Project::empty();
        let done = import(&mut p, &fixture()).expect("imports");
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

    #[test]
    fn a_folder_that_is_not_a_bundle_is_refused() {
        let dir = std::env::temp_dir().join("pro-wave-not-a-project");
        let _ = std::fs::create_dir_all(&dir);
        assert!(matches!(
            import(&mut Project::empty(), &dir),
            Err(Error::Read(_))
        ));
    }
}
