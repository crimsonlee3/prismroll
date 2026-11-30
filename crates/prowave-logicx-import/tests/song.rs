//! Reading the musical content of a real Logic project.
//!
//! `fixtures/F4b_midinotes.logicx` is sample data from LogicProFormatWriter (MIT; see
//! `fixtures/ATTRIBUTION.md`): one software-instrument track named `Inst 1` holding one 4/4 bar
//! with three notes — C1, C3 and C5 at velocities 32, 64 and 100 on beats 1, 2 and 3.

use prowave_logicx_import::automation::Target;
use prowave_logicx_import::song::{
    read_song, PluginKind, Song, SongError, Strip, TempoPoint, TrackKind,
};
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
    assert_eq!(
        song.tempos,
        vec![TempoPoint {
            tick: 0,
            bpm: 120.0,
            ramp: false,
        }]
    );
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

/// The converted project's shape: the strip record grew for its insert rack while the
/// environment object links by the strip's UUID. Logic keeps that UUID as the record's last 16
/// bytes however long the record is (205 bytes bare, 253/257 with inserts on a real Logic 11
/// save), so reading it at a fixed 0xbd only works on the bare record. When it is misread, the
/// strip links to no channel, and an instrument slot on it reads as absent — the import's
/// "no instrument identity readable, kept the default synth".
#[test]
fn a_strip_that_grew_for_its_inserts_still_links_by_its_trailing_uuid() {
    let song = synthetic_song("SYNTHETIC_uuidstrip.logicx");
    let strip = track_strip(&song, "Inst 1");
    assert_eq!(strip.ordinal, 37);
    assert_eq!(strip.channel, Some(song.tracks[0].channel));
    let insert = &strip.inserts[0];
    assert_eq!(insert.name, "Q-Sampler");
    assert_eq!(insert.plugin, PluginKind::Native);
    assert_eq!(insert.samples, ["hat.wav"]);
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

// ---------------------------------------------------------------------------------------------
// The synthetic arrangement project: a tempo point run, two markers, the cycle locators and a
// region colour. Every one is read whole, not just the first item of its list.

/// The tempo track keeps every point: 120 at bar 1, 60 at bar 2 (beat 4) and 90 at bar 3
/// (beat 8). The old 32-byte walk stopped after the first event because a tempo event is
/// head + data line + an optional curve line (32, 48 or 64 bytes), not a fixed stride.
#[test]
fn reads_every_tempo_point_of_a_curve_not_only_the_first() {
    let song = synthetic_song("SYNTHETIC_arrangement.logicx");
    let points: Vec<(u32, f64, bool)> = song
        .tempos
        .iter()
        .map(|t| (t.tick, t.bpm, t.ramp))
        .collect();
    assert_eq!(
        points,
        vec![(0, 120.0, false), (3840, 60.0, false), (7680, 90.0, false)]
    );
}

/// The marker track: the sequence right after the one whose events are type 0x11. "Intro" is
/// a plain text record, "Chorus" the RTF document a rename writes; ticks count from bar 1.
#[test]
fn reads_the_markers_with_their_names_positions_and_lengths() {
    let song = synthetic_song("SYNTHETIC_arrangement.logicx");
    let markers: Vec<(u32, &str, u32)> = song
        .markers
        .iter()
        .map(|m| (m.tick, m.name.as_str(), m.length))
        .collect();
    assert_eq!(markers, vec![(0, "Intro", 0), (7680, "Chorus", 1)]);
}

/// The cycle locators are ticks from bar 1 in the song record (+400/+408), and the Cycle
/// switch is its byte +194. Logic's mirror copies at +1100/+1108 hold the same pair.
#[test]
fn reads_the_cycle_locators_and_the_cycle_switch() {
    let song = synthetic_song("SYNTHETIC_arrangement.logicx");
    assert_eq!(
        song.cycle,
        Some(prowave_logicx_import::song::Cycle {
            left: 3_840,
            right: 19_200,
            on: true,
        })
    );
    // A project with no cycle range (the donor's default pair is kept, but the reader takes
    // what the record says): the donor's own record carries bar 1 to bar 5.
    let donor = song_of("F4b_midinotes.logicx");
    assert_eq!(
        donor.cycle,
        Some(prowave_logicx_import::song::Cycle {
            left: 0,
            right: 15_360,
            on: false,
        })
    );
}

/// A region's colour is a palette index, not RGB: the ninth byte past the padded name of its
/// `qeSM`. The fixture gives the bar-1 region 36 = 24 + 12, the value a Color-window swatch
/// writes.
#[test]
fn reads_a_region_colour_palette_index() {
    let song = synthetic_song("SYNTHETIC_arrangement.logicx");
    let region = &song.tracks[0].midi[0];
    assert_eq!(region.name, "Inst 1");
    assert_eq!(region.color, 36);
    // A single track's other regions keep Logic's automatic colour 9.
    assert!(song.tracks[0].midi.iter().skip(1).all(|r| r.color == 9));
}

/// The fixture read straight from its `ProjectData`.
fn song_of(name: &str) -> Song {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .join("Alternatives/000/ProjectData");
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    read_song(&data).expect("the fixture decodes")
}

// Routing: the strip's output, its sends, and the Aux strips that listen to a bus. The bytes are
// the Logic 11 shape measured in the `fl2logic-ref` captures (`CAP-L2`/`CAP-L3` have one send,
// destination 0x23 = Bus 2, level 0x00 then 0x5a; `routing-donors.bin` has the same record) and
// written by `examples/make_synthetic_fixtures.rs`; no Logic project bytes are committed.

#[test]
fn reads_a_tracks_output_and_its_two_sends_with_their_levels() {
    let song = synthetic_song("SYNTHETIC_routing.logicx");
    let strip = |ordinal: u32| {
        song.strips
            .iter()
            .find(|strip| strip.ordinal == ordinal)
            .unwrap_or_else(|| panic!("no strip {ordinal}"))
    };
    // Track 0 (Inst 1, strip 37): Stereo Out, two sends at different levels.
    let inst1 = strip(37);
    assert_eq!(inst1.output, 0);
    assert_eq!(
        inst1.sends,
        vec![
            prowave_logicx_import::song::Send {
                slot: 0,
                bus: 1,
                level_byte: 0x5a,
                pre: None
            },
            prowave_logicx_import::song::Send {
                slot: 1,
                bus: 3,
                level_byte: 0x3f,
                pre: None
            },
        ]
    );
    assert_eq!(inst1.sends[0].level_db(), 0.0);
    assert_eq!(inst1.sends[1].level_db(), -6.0);
    // The calibration points, and -inf at byte 0.
    let db = |byte| {
        prowave_logicx_import::song::Send {
            slot: 0,
            bus: 1,
            level_byte: byte,
            pre: None,
        }
        .level_db()
    };
    assert!(db(0).is_infinite() && db(0) < 0.0, "byte 0 is -inf");
    assert_eq!(db(0x1b), -20.5);
    assert_eq!(db(0x4b), -3.0);
    assert_eq!(db(0x7f), 6.0);
    // Track 1 (Keys, strip 38) plays into Bus 1, which Logic writes as the number itself.
    let keys = strip(38);
    assert_eq!((keys.output, keys.output_bus()), (1, Ok(1)));
}

#[test]
fn reads_an_aux_strip_fed_by_a_bus_that_two_tracks_feed() {
    let song = synthetic_song("SYNTHETIC_routing.logicx");
    let aux = |ordinal: u32| {
        song.strips
            .iter()
            .find(|strip| strip.ordinal == ordinal)
            .unwrap_or_else(|| panic!("no strip {ordinal}"))
    };
    // Aux 1 listens to Bus 1 and outputs to Bus 3; track 0 sends to Bus 1 and track 1 outputs
    // to it, so both tracks reach the same Aux.
    let reverb = aux(35);
    assert_eq!(reverb.kind, prowave_logicx_import::song::StripKind::Aux);
    assert!(reverb.active);
    assert_eq!(reverb.aux_bus, Some(1));
    assert_eq!((reverb.output, reverb.output_bus()), (3, Ok(3)));
    let feeds: Vec<u32> = song
        .strips
        .iter()
        .filter(|strip| strip.ordinal == 37 || strip.ordinal == 38)
        .filter(|strip| strip.output_bus() == Ok(1) || strip.sends.iter().any(|s| s.bus == 1))
        .map(|strip| strip.ordinal)
        .collect();
    assert_eq!(feeds.len(), 2, "both tracks feed Bus 1");
    // Aux 2 listens to Bus 3 (Aux 1's output) and has no arrange track: the importer creates
    // it from the strip.
    let delay = aux(36);
    assert_eq!(
        (delay.kind, delay.aux_bus),
        (prowave_logicx_import::song::StripKind::Aux, Some(3))
    );
    // Track 2 (GTR) has a send to Bus 7 at 0 dB with no Aux listening: a side-chain-only feed.
    let gtr = aux(0);
    assert!(gtr
        .sends
        .iter()
        .any(|send| send.bus == 7 && send.level_db() == 0.0));
    // A Bus object is not a mixer channel: Logic's "No Output" code.
    let bus = song
        .strips
        .iter()
        .find(|strip| strip.kind == prowave_logicx_import::song::StripKind::Bus)
        .expect("a Bus strip");
    assert_eq!(bus.output, 0xffff);
    assert_eq!(bus.output_bus(), Err("No Output".to_string()));
    // Three sends in the whole project: two on Inst 1 and one on GTR.
    let sends: usize = song.strips.iter().map(|strip| strip.sends.len()).sum();
    assert_eq!(sends, 3);
}

/// The real project, measured on a copy (never the original), confirms the empty case: the
/// project uses no buses, no sends and no active Aux. The copy is not committed, so this runs
/// only when asked: `PW_REAL_LOGICX=/tmp/test3-routing.logicx cargo test
/// -p prowave-logicx-import --offline real_copy -- --ignored --nocapture`.
#[test]
#[ignore]
fn a_real_copy_of_test_3_uses_no_routing() {
    let Ok(bundle) = std::env::var("PW_REAL_LOGICX") else {
        return;
    };
    let path = PathBuf::from(bundle).join("Alternatives/000/ProjectData");
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let song = read_song(&data).expect("the copy decodes");
    let strips = song.strips.len();
    let sends: usize = song.strips.iter().map(|strip| strip.sends.len()).sum();
    let active_auxes = song
        .strips
        .iter()
        .filter(|strip| strip.kind == prowave_logicx_import::song::StripKind::Aux && strip.active)
        .count();
    let routed = song
        .strips
        .iter()
        .filter(|strip| strip.output != 0 && strip.output != 0xffff)
        .count();
    eprintln!(
        "test 3 (copy): {strips} strips, {sends} sends, {active_auxes} active aux, \
         {routed} strips with an output of their own"
    );
    assert_eq!(strips, 281);
    assert_eq!(sends, 0);
    assert_eq!(active_auxes, 0);
    // Every Audio/Instrument/Aux strip is on Stereo Out; Bus and Input strips say No Output.
    for strip in &song.strips {
        match strip.kind {
            prowave_logicx_import::song::StripKind::Bus
            | prowave_logicx_import::song::StripKind::Input => {
                assert_eq!(strip.output_bus(), Err("No Output".to_string()));
            }
            _ => assert_eq!(strip.output_bus(), Ok(0), "strip {}", strip.ordinal),
        }
    }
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
