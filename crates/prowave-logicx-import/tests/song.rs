//! Reading the musical content of a real Logic project.
//!
//! `fixtures/F4b_midinotes.logicx` is sample data from LogicProFormatWriter (MIT; see
//! `fixtures/ATTRIBUTION.md`): one software-instrument track named `Inst 1` holding one 4/4 bar
//! with three notes — C1, C3 and C5 at velocities 32, 64 and 100 on beats 1, 2 and 3.

use prowave_logicx_import::song::{read_song, Song, SongError, TrackKind};
use std::path::PathBuf;

fn fixture() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/F4b_midinotes.logicx/Alternatives/000/ProjectData");
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn song() -> Song {
    read_song(&fixture()).expect("the fixture decodes")
}

#[test]
fn reads_the_tempo_map_and_time_signature() {
    let song = song();
    assert_eq!(song.tempos, vec![(0, 120.0)]);
    assert_eq!(song.signatures, vec![(0, 4, 4)]);
}

#[test]
fn reads_the_track_from_the_arrange_rows() {
    let song = song();
    assert_eq!(song.tracks.len(), 1);
    let track = &song.tracks[0];
    assert_eq!(track.name, "Inst 1");
    assert_eq!(track.kind, TrackKind::Instrument);
    assert!(track.audio.is_empty());
}

#[test]
fn reads_the_region_and_its_length() {
    let song = song();
    let track = &song.tracks[0];
    assert_eq!(track.midi.len(), 1);
    let region = &track.midi[0];
    assert_eq!(region.name, "Inst 1");
    assert_eq!(region.start, 0);
    // One bar of 4/4 at 960 ticks per quarter note.
    assert_eq!(region.length, 3840);
}

/// The notes are addressed through the placement's child sequence index (`+0x20 / 4`), not
/// through `+0x10` (a channel object): getting that wrong yields a region with no notes.
#[test]
fn reads_the_notes_of_the_region() {
    let song = song();
    let notes: Vec<(u8, u8, u32, u32)> = song.tracks[0].midi[0]
        .notes
        .iter()
        .map(|n| (n.pitch, n.velocity, n.tick, n.length))
        .collect();
    assert_eq!(
        notes,
        vec![
            (36, 32, 0, 240),     // C1, on beat 1
            (60, 64, 960, 480),   // C3, on beat 2
            (84, 100, 1920, 960), // C5, on beat 3
        ]
    );
    assert!(song.tracks[0].midi[0].controls.is_empty());
}

#[test]
fn a_file_without_the_signature_is_refused() {
    assert_eq!(read_song(b"not a Logic project"), Err(SongError::BadMagic));
}

/// A project is untrusted input: every truncation and every corruption must come back as an
/// error, never as a panic or a hang.
#[test]
fn truncated_and_corrupted_projects_are_errors_not_panics() {
    let data = fixture();
    for cut in [0usize, 4, 24, 25, 100, 4096, data.len() / 2, data.len() - 1] {
        assert!(read_song(&data[..cut]).is_err(), "truncated at {cut}");
    }
    let mut corrupted = data.clone();
    for index in (0..corrupted.len()).step_by(97) {
        corrupted[index] = corrupted[index].wrapping_add(1);
        let _ = read_song(&corrupted);
        corrupted[index] = corrupted[index].wrapping_sub(1);
    }
}
