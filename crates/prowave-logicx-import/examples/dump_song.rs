//! `dump_song <project.logicx>` — prints what `song::read_song` found: every arrange track,
//! its Environment channel, and its MIDI and audio regions with their start and length.
//!
//! The Import Report says what the app made of a project; this says what the reader saw, so a
//! region that lands on the wrong track or comes out zero-length can be traced to the parse or
//! to the conversion. Reads the project, never writes it.

use prowave_logicx_import::song;
use std::path::Path;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: dump_song <project.logicx>");
        std::process::exit(2);
    };
    let bundle = Path::new(&path);
    let alternative = std::fs::read_dir(bundle.join("Alternatives"))
        .ok()
        .and_then(|dir| dir.flatten().next())
        .map(|entry| entry.file_name())
        .unwrap_or_else(|| "000".into());
    let data_path = bundle.join("Alternatives").join(alternative).join("ProjectData");
    let data = match std::fs::read(&data_path) {
        Ok(data) => data,
        Err(e) => {
            eprintln!("cannot read {}: {e}", data_path.display());
            std::process::exit(1);
        }
    };
    let song = match song::read_song(&data) {
        Ok(song) => song,
        Err(e) => {
            eprintln!("cannot read the song: {e}");
            std::process::exit(1);
        }
    };
    println!("PPQ {} tempo points {}", song::PPQ, song.tempos.len());
    // The mixer strips: their kind, the bus an Aux listens to, and their sends. The Import
    // Report warns when an Aux listens to no bus; this says what the save actually holds.
    for (i, s) in song.strips.iter().enumerate() {
        let sends: Vec<String> = s
            .sends
            .iter()
            .map(|send| format!("slot{}→bus{}@{}", send.slot, send.bus, send.level_byte))
            .collect();
        println!(
            "strip {i}: name={:?} kind={:?} channel={:?} aux_bus={:?} sends=[{}] inserts={} muted={} out={}",
            s.name,
            s.kind,
            s.channel,
            s.aux_bus,
            sends.join(", "),
            s.inserts.len(),
            s.muted,
            s.output
        );
        for ins in &s.inserts {
            println!("    insert {}: {:?} {:?} preset={:?}", ins.slot, ins.name, ins.plugin, ins.preset);
        }
    }
    for (i, t) in song.tracks.iter().enumerate() {
        println!(
            "track {i}: name={:?} channel={} kind={:?} midi={} audio={}{}",
            t.name,
            t.channel,
            t.kind,
            t.midi.len(),
            t.audio.len(),
            if t.hidden { " hidden" } else { "" }
        );
        for r in &t.midi {
            let pitches: Vec<u8> = r.notes.iter().take(12).map(|n| n.pitch).collect();
            println!(
                "  midi {:?} start={} len={} notes={} pitches={:?}{}",
                r.name,
                r.start,
                r.length,
                r.notes.len(),
                pitches,
                if r.muted { " MUTED" } else { "" }
            );
        }
        for r in &t.audio {
            println!(
                "  audio {:?} start={} frames={} trim={} file={:?}",
                r.name, r.start, r.frames, r.trim_in, r.file_name
            );
        }
    }
}
