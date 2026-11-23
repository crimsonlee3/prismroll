//! Reading the musical content of a real Logic project.
//!
//! `fixtures/F4b_midinotes.logicx` is sample data from LogicProFormatWriter (MIT; see
//! `fixtures/ATTRIBUTION.md`): one software-instrument track named `Inst 1` holding one 4/4 bar
//! with three notes — C1, C3 and C5 at velocities 32, 64 and 100 on beats 1, 2 and 3.

use prowave_logicx_import::automation::Target;
use prowave_logicx_import::song::{read_song, PluginKind, Song, SongError, Strip, TrackKind};
use std::path::PathBuf;

fn fixture() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/F4b_midinotes.logicx/Alternatives/000/ProjectData");
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A synthetic fixture built from the donor by `examples/make_synthetic_fixtures.rs`: it has
/// records the donor does not (three arrange tracks, channel strips with plug-ins, a drum kit
/// and a Quick Sampler).
fn synthetic(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .join("Alternatives/000/ProjectData");
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn song() -> Song {
    read_song(&fixture()).expect("the fixture decodes")
}

fn synthetic_song(name: &str) -> Song {
    read_song(&synthetic(name)).expect("the synthetic fixture decodes")
}

fn track_strip<'a>(song: &'a Song, name: &str) -> &'a Strip {
    let track = song
        .tracks
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no track {name}"));
    song.strips
        .iter()
        .find(|strip| strip.channel == Some(track.channel))
        .unwrap_or_else(|| panic!("track {name} has no channel strip"))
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

// ---------------------------------------------------------------------------------------------
// Channel strips and their insert racks (the "plug-ins on the correct strip" fault). The
// synthetic fixture's three strips sit in the file in a different order than its tracks, so a
// positional match shifts every insert; matching on the strip's Environment channel does not.

/// The import fault's fixture: one-bar regions at bars 1, 2 and 3 on the first track, and a
/// two-bar child sequence placed twice (bars 5 and 7). The reader reports one region per
/// placement and does not expand the repeated content: five regions, no duplicates.
#[test]
fn reads_every_placement_of_the_repeated_region() {
    let song = synthetic_song("SYNTHETIC_strips.logicx");
    let regions: Vec<(u32, u32)> = song.tracks[0]
        .midi
        .iter()
        .map(|r| (r.start, r.length))
        .collect();
    assert_eq!(
        regions,
        vec![
            (0, 3840),      // bar 1, one 4/4 bar
            (3840, 3840),   // bar 2
            (7680, 3840),   // bar 3
            (15_360, 7680), // bar 5, the two-bar repeating region
            (23_040, 7680), // bar 7, its second placement
        ]
    );
    // The repeated region's content is stored once and read once: three notes, not six.
    let repeated: Vec<usize> = song.tracks[0]
        .midi
        .iter()
        .filter(|r| r.length == 7680)
        .map(|r| r.notes.len())
        .collect();
    assert_eq!(repeated, vec![3, 3]);
}

#[test]
fn reads_the_strips_and_the_track_each_belongs_to() {
    let song = synthetic_song("SYNTHETIC_strips.logicx");
    assert_eq!(
        song.tracks
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Inst 1", "Keys", "GTR"]
    );
    let (drums, keys, gtr) = (
        track_strip(&song, "Inst 1"),
        track_strip(&song, "Keys"),
        track_strip(&song, "GTR"),
    );
    // The mixer strip pool's order is Audio 1, Inst 1, Inst 2 — not the tracks' order.
    assert_eq!((drums.ordinal, keys.ordinal, gtr.ordinal), (37, 38, 0));
    // A track's kind comes from its strip when it has no audio region of its own.
    let kind = |name: &str| {
        song.tracks
            .iter()
            .find(|t| t.name == name)
            .map(|t| t.kind)
            .unwrap()
    };
    assert_eq!(kind("Inst 1"), TrackKind::Instrument);
    assert_eq!(kind("Keys"), TrackKind::Instrument);
    assert_eq!(kind("GTR"), TrackKind::Audio);
}

#[test]
fn reads_the_insert_rack_of_each_strip_by_its_identity() {
    let song = synthetic_song("SYNTHETIC_strips.logicx");
    let names = |strip: &Strip| {
        strip
            .inserts
            .iter()
            .map(|insert| insert.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(track_strip(&song, "Inst 1")),
        ["Drum Kit Des", "Pro-Q 4"]
    );
    assert_eq!(
        names(track_strip(&song, "Keys")),
        ["Quick Sample", "Compressor", "ChromaVerb"]
    );
    assert_eq!(
        names(track_strip(&song, "GTR")),
        ["Fairchild 66", "Channel EQ"]
    );

    let proq = &track_strip(&song, "Inst 1").inserts[1];
    assert_eq!(proq.slot, 1);
    assert_eq!(
        proq.plugin,
        PluginKind::AudioUnit {
            type_code: "aufx".to_string(),
            subtype: "FQ4p".to_string(),
            manufacturer: "FabF".to_string(),
        }
    );
    // The id the plug-in host scans an Audio Unit under: the codes as hexadecimal.
    assert_eq!(
        proq.plugin.audio_unit_id().as_deref(),
        Some("61756678:46513470:46616246")
    );
    // A native Logic plug-in carries only its name.
    let kit = &track_strip(&song, "Inst 1").inserts[0];
    assert_eq!(kit.plugin, PluginKind::Native);
    assert_eq!(kit.plugin.audio_unit_id(), None);
    assert_eq!(kit.preset, "SoCal Kit.pst");
    // The inserted slot is the strip's slot, not the track's position.
    let eq = &track_strip(&song, "GTR").inserts[1];
    assert_eq!((eq.slot, eq.plugin.clone()), (1, PluginKind::Native));
    // A stock plug-in's "GAMETSPP" state envelope is exposed whole: 24-byte header, then the
    // parameter floats (the hand-written fixture has decay 2.5 s at index 6 of 81).
    let chromavern = &track_strip(&song, "Keys").inserts[2];
    assert_eq!(chromavern.plugin, PluginKind::Native);
    let state = chromavern.native_state.as_deref().expect("its saved state");
    assert_eq!(state.len(), 24 + 4 * 81);
    assert_eq!(&state[0..4], &((24 + 4 * 81) as u32).to_le_bytes());
    assert_eq!(&state[4..8], &1u32.to_le_bytes());
    assert_eq!(&state[8..12], &81u32.to_le_bytes());
    assert_eq!(&state[12..20], b"GAMETSPP");
    assert_eq!(
        f32::from_le_bytes(state[24 + 4 * 6..24 + 4 * 7].try_into().unwrap()),
        2.5
    );
    // Only a native insert can carry it; an Audio Unit's state is its `.aupreset`.
    assert_eq!(proq.native_state, None);
    assert_eq!(kit.native_state, None);
    // Exactly the three channel strips an arrange track points at are the ones a track gets;
    // the mixer's other strips (Master, Outputs, the metronome's Click) have channels too, but
    // no track names them, so nothing can attach their plug-ins to a track.
    let attached = song
        .strips
        .iter()
        .filter(|strip| {
            strip.channel.is_some() && song.tracks.iter().any(|t| Some(t.channel) == strip.channel)
        })
        .count();
    assert_eq!(attached, 3);
    assert!(song
        .strips
        .iter()
        .filter(|strip| strip.channel.is_none())
        .all(|strip| strip.inserts.is_empty()));
}

#[test]
fn reads_the_samples_an_instrument_names() {
    let song = synthetic_song("SYNTHETIC_strips.logicx");
    let kit = &track_strip(&song, "Inst 1").inserts[0];
    assert_eq!(kit.samples, ["kick.wav", "snare.wav", "hat.wav", "tom.wav"]);
    let quick = &track_strip(&song, "Keys").inserts[0];
    assert_eq!(quick.samples, ["vox.wav"]);
    assert_eq!(quick.preset, "vox.aupreset");
}

/// An Audio Unit insert keeps its saved state (the `.aupreset` property list Logic stores after
/// the record's fixed fields) so the importer can restore the plug-in's settings. Logic's own
/// plug-ins keep their state opaque, so they expose none; a saved XML sample list is not an AU
/// state.
#[test]
fn reads_the_saved_state_of_an_audio_unit_insert() {
    let song = synthetic_song("SYNTHETIC_strips.logicx");
    let strip = track_strip(&song, "Inst 1");
    let proq = &strip.inserts[1];
    let state = proq.state.as_deref().expect("the AU's saved state");
    let text = std::str::from_utf8(state).expect("XML state");
    assert!(text.starts_with("<?xml"), "{text}");
    assert!(text.contains("pro-wave-test-state"), "{text}");
    assert!(text.contains("ProQ4 saved settings"), "{text}");
    // The Fairchild AU has no saved state (a fresh insert) and the native kit's state is
    // Logic's own, so neither exposes one even though the kit's state names samples.
    assert_eq!(track_strip(&song, "GTR").inserts[0].state, None);
    assert_eq!(strip.inserts[0].state, None);
}

/// The real Logic 11 shape: the environment object links to its strip by the 1-based channel
/// number stored right after its name (no `ivnE` UUID), and a Quick Sampler is named `Q-Sampler`
/// and identified by its own `MELC` 4CC rather than `GAME`.
#[test]
fn reads_the_channel_number_link_and_a_logic_11_quick_sampler() {
    let song = synthetic_song("SYNTHETIC_logic11.logicx");
    let strip = track_strip(&song, "Inst 1");
    // The donor's `Inst 1` carries channel number 38 (= strip 37 + 1); its UUID was removed,
    // so the link must come from the channel number, not the UUID.
    assert_eq!(strip.ordinal, 37);
    assert_eq!(strip.name, "Inst 1");
    let insert = &strip.inserts[0];
    assert_eq!(insert.name, "Q-Sampler");
    assert_eq!(insert.plugin, PluginKind::Native);
    assert_eq!(insert.samples, ["100 clip kick.wav"]);
}

// ---------------------------------------------------------------------------------------------
// The synthetic 3/4 project: the reader reports ticks, and the importer turns them into bars.

#[test]
fn reads_a_three_four_project() {
    let song = synthetic_song("SYNTHETIC_34.logicx");
    assert_eq!(song.signatures, vec![(0, 3, 4)]);
    let midi = &song.tracks[0].midi;
    assert_eq!(midi.len(), 2);
    // Bar 3 in 3/4 starts 2 bars in: 2 × 3 × 960 ticks.
    assert_eq!(midi[1].start, 5760);
    assert_eq!(midi[1].length, 2880);
    assert_eq!(midi[1].notes.len(), 3);
}

/// The synthetic automation fixture: the donor's one track (Environment channel 0x58) carries
/// a fader lane 0 dB → -3 dB → 0 dB, a pan lane centre → hard left, and two-point parameter
/// lanes on the Channel EQ in insert 1 (Logic's "Master Gain", parameter 32) and the hosted
/// Pro-Q 4 in insert 2 (its "Output Level", parameter 315). The donor's other automation list
/// is empty and must not become a lane.
#[test]
fn automation_lanes_are_read_and_linked_to_their_track() {
    let song = synthetic_song("SYNTHETIC_automation.logicx");
    assert_eq!(song.tracks.len(), 1);
    assert_eq!(song.tracks[0].channel, 0x58);
    assert_eq!(song.automation.sequences, 2, "one empty list and one with points");
    assert_eq!(song.automation.lanes.len(), 4);
    assert_eq!(song.automation.points(), 9);
    assert_eq!(song.automation.unknown_events, 0);

    let lane = |target| {
        song.automation
            .lanes
            .iter()
            .find(|lane| lane.target == target)
            .unwrap_or_else(|| panic!("no {target:?} lane"))
    };
    let volume = lane(Target::Volume);
    assert_eq!(volume.channel, 0x58);
    let db: Vec<f64> = volume.points.iter().map(|p| p.value).collect();
    assert_eq!(db, vec![0.0, -3.0, 0.0]);
    let beats: Vec<f64> = volume.points.iter().map(|p| p.beat()).collect();
    assert_eq!(beats, vec![0.0, 1.0, 2.0]);

    let pan = lane(Target::Pan);
    assert_eq!(pan.points[0].value, 0.0);
    assert_eq!(pan.points[1].value, -1.0);

    let eq = lane(Target::Insert {
        slot: 1,
        parameter: 32,
    });
    assert_eq!(eq.channel, 0x58);
    assert_eq!(eq.points.len(), 2);
    assert!((eq.points[0].value - 0.5).abs() < 1e-6);
    assert!((eq.points[1].value - 0.75).abs() < 1e-6);

    // The hosted Audio Unit's lane keeps its own parameter id (315 = Pro-Q 4 Output Level).
    let au = lane(Target::Insert {
        slot: 2,
        parameter: 315,
    });
    assert_eq!(au.channel, 0x58);
    assert_eq!(au.points.len(), 2);
}

/// The measurement the phase is built on, pinned to a project copy rather than described:
/// `test 3.logicx` holds 13 automation sequences — one each for Stereo Out, Output 2 and the
/// 11 arrange tracks — and **every one is empty**. It has no volume, pan, mute or plug-in
/// automation points at all, so the import has nothing to place for it.
///
/// Run it on a copy the way the phase measures the importer:
/// `PW_REAL_LOGICX=/tmp/test3-auto.logicx cargo test -p prowave-logicx-import --offline \
///  the_test_project_copy -- --ignored --nocapture`
#[test]
#[ignore]
fn the_test_project_copy_has_thirteen_empty_automation_sequences() {
    let Ok(bundle) = std::env::var("PW_REAL_LOGICX") else {
        return;
    };
    let bundle = PathBuf::from(bundle);
    if !bundle.exists() {
        return;
    }
    let project = prowave_logicx_import::read(&bundle).expect("the project bundle reads");
    let data = std::fs::read(
        bundle
            .join("Alternatives")
            .join(format!("{:03}", project.alternative))
            .join("ProjectData"),
    )
    .expect("ProjectData");
    let song = read_song(&data).expect("the project decodes");
    eprintln!(
        "automation: {} sequences, {} lanes, {} points, {} unknown events",
        song.automation.sequences,
        song.automation.lanes.len(),
        song.automation.points(),
        song.automation.unknown_events
    );
    assert_eq!(song.automation.sequences, 13, "one list per automatable strip");
    assert_eq!(song.automation.points(), 0, "the sample holds no points");
    assert!(song.automation.lanes.is_empty());
    assert_eq!(song.automation.unknown_events, 0);
}

/// Decodes a real project copy that carries plug-in parameter lanes and prints each lane's
/// track, insert slot, parameter id and point count — the ids the deferred binding has to
/// resolve. The copy is named by `PW_AUTOMATION_LOGICX`; pass a **copy**, never the original:
/// `PW_AUTOMATION_LOGICX=/tmp/auto-allangels.logicx cargo test -p prowave-logicx-import
///  --offline a_real_project_copy_decodes -- --ignored --nocapture`
///
/// Measured on 2026-11-23: `All Angels C#min.logicx` holds 633 points on insert 1 (fader and
/// two plug-in parameter ids), `Last Mile 150 E min.logicx` 62 on inserts 1 and 3, and
/// `Navbiii 115.logicx` 9,717 on insert 3.
#[test]
#[ignore]
fn a_real_project_copy_decodes_its_plugin_parameter_lanes() {
    let Ok(bundle) = std::env::var("PW_AUTOMATION_LOGICX") else {
        return;
    };
    let bundle = PathBuf::from(bundle);
    if !bundle.exists() {
        return;
    }
    let project = prowave_logicx_import::read(&bundle).expect("the project bundle reads");
    let data = std::fs::read(
        bundle
            .join("Alternatives")
            .join(format!("{:03}", project.alternative))
            .join("ProjectData"),
    )
    .expect("ProjectData");
    let song = read_song(&data).expect("the project decodes");
    eprintln!(
        "project: {}",
        bundle
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("?")
    );
    let track_name = |channel: u32| {
        song.tracks
            .iter()
            .find(|track| track.channel == channel)
            .map(|track| track.name.clone())
            .unwrap_or_else(|| format!("channel {channel}"))
    };
    let (mut lanes, mut points) = (0, 0);
    for lane in &song.automation.lanes {
        let Target::Insert { slot, parameter } = lane.target else {
            continue;
        };
        lanes += 1;
        points += lane.points.len();
        eprintln!(
            "{}: insert {slot} parameter {parameter}: {} points",
            track_name(lane.channel),
            lane.points.len()
        );
    }
    eprintln!(
        "{lanes} plug-in lanes, {points} points, {} automation sequences",
        song.automation.sequences
    );
    assert!(lanes > 0, "the project has no plug-in parameter lanes");
    assert!(points > 0);
}
