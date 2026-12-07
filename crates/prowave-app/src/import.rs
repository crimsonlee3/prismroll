//! Import audio files as new audio tracks (Logic Pro: File > Import > Audio File, or drag-and-drop).
use crate::model::{AudioRegion, Project, Region, RegionParams, Track, TrackKind, TrackParams};
use prowave_engine::{AudioError, AudioFile};
use std::path::Path;
use std::sync::{Arc, OnceLock};

pub(crate) const PEAK_BINS: usize = 4096;

pub fn is_audio_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "wav"
                | "wave"
                | "aif"
                | "aiff"
                | "aifc"
                | "flac"
                | "mp3"
                | "caf"
                | "ogg"
                | "oga"
                | "m4a"
                | "mp4"
        )
    })
}

/// Wraps an audio file as a region source and computes its waveform overview on a
/// background thread (the region shows a flat line until it is ready).
pub fn audio_region(file: AudioFile, ctx: &egui::Context) -> AudioRegion {
    let peaks = Arc::new(OnceLock::new());
    {
        let (file, peaks, ctx) = (file.clone(), peaks.clone(), ctx.clone());
        std::thread::spawn(move || match file.peaks(PEAK_BINS) {
            Ok(v) => {
                let _ = peaks.set(v);
                ctx.request_repaint();
            }
            Err(e) => tracing::warn!("waveform overview failed for {}: {e}", file.path.display()),
        });
    }
    AudioRegion::whole(file, peaks)
}

/// The name a file's region takes: its stem.
fn region_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Audio")
        .to_string()
}

/// The region an audio file makes when it starts at `start_bar` (1-based): its name is the
/// file's stem and its length follows the Tempo track from that bar.
fn region_at(
    p: &Project,
    path: &Path,
    start_bar: f64,
    ctx: &egui::Context,
) -> Result<Region, AudioError> {
    let file = AudioFile::open(path)?;
    let map = p.tempo_map();
    let start = p.bar_to_beats(start_bar - 1.0);
    let end = map.advance(start, file.duration_secs());
    let len_bars = p.beats_to_bar(end) - (start_bar - 1.0);
    Ok(Region {
        name: region_name(path),
        start_bar: start_bar as f32,
        len_bars: len_bars as f32,
        notes: vec![],
        controls: Vec::new(),
        folder: None,
        generated: None,
        audio: Some(audio_region(file, ctx)),
        params: RegionParams::default(),
    })
}

/// Inserts the audio file as a region on the existing audio `track`, at `start_bar` (1-based):
/// exactly where a drop preview showed it. Returns the new region's index in the track.
pub fn place_audio_region(
    p: &mut Project,
    path: &Path,
    track: usize,
    start_bar: u32,
    ctx: &egui::Context,
) -> Result<usize, String> {
    if !p
        .tracks
        .get(track)
        .is_some_and(|t| t.kind == TrackKind::Audio)
    {
        return Err("not an audio track".to_string());
    }
    let region = region_at(p, path, f64::from(start_bar.max(1)), ctx).map_err(|e| e.to_string())?;
    let regions = &mut p.tracks[track].regions;
    // Keep the track's regions in start order, so the drawn order matches the timeline.
    let at = regions.partition_point(|r| r.start_bar < region.start_bar);
    regions.insert(at, region);
    p.selected_track = track;
    // A track with nothing on it yet takes the file's format; a track that already has one
    // keeps it — a drop does not rewrite the strip (a stereo file on a mono track is summed
    // and reported instead, see `drop_import::import`).
    if p.tracks[track].format.is_none() && p.tracks[track].source_format.is_none() {
        crate::channel_format::set_source_format(&mut p.tracks[track]);
    }
    p.song_rev += 1;
    Ok(at)
}

/// Adds a new audio track with one region starting at the bar under the playhead.
pub fn import_audio(p: &mut Project, path: &Path, ctx: &egui::Context) -> Result<(), AudioError> {
    let start_bar = p.beats_to_bar(p.position_beats).floor() as u32 + 1;
    import_audio_at(p, path, start_bar, ctx).map(|_| ())
}

/// Adds a new audio track with one region starting at `start_bar` (1-based), and returns the
/// track's index. The file is opened before the track is made: a file that cannot be read adds
/// nothing, so a multi-file drop never leaves a half-made track (see `drop_import`).
pub fn import_audio_at(
    p: &mut Project,
    path: &Path,
    start_bar: u32,
    ctx: &egui::Context,
) -> Result<usize, AudioError> {
    let start_bar = f64::from(start_bar.max(1));
    let region = region_at(p, path, start_bar, ctx)?;
    p.tracks.push(Track {
        name: region_name(path),
        kind: TrackKind::Audio,
        format: None,
        source_format: None,
        color: egui::Color32::from_rgb(0x3f, 0x5f, 0xc0),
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
        regions: vec![region],
        params: TrackParams::default(),
        category: None,
        sends: Vec::new(),
        auto: crate::model::Automation::default(),
        group: None,
        height: 1.0,
        indent: 0,
        folded: false,
        hidden: false,
        vca: None,
        midi_port: None,
        soundfont: None,
        sampler: None,
        epiano: None,
        plugin_instrument: None,
        drums: None,
        icon: None,
        midi_channel: 1,
        midi_program: None,
        midi_bank: None,
        midi_fx: Vec::new(),
        summing_stack: false,
        freeze: None,
    });
    let ti = p.tracks.len() - 1;
    p.selected_track = ti;
    // A new track takes its channel format from the file it was made from.
    crate::channel_format::set_source_format(&mut p.tracks[ti]);
    p.song_rev += 1;
    Ok(ti)
}
