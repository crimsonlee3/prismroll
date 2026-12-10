//! `note_times <project.logicx>` — every note's absolute position (ticks from bar 1 at
//! `song::PPQ`) per track, one line each: `track<TAB>tick<TAB>pitch<TAB>muted`. A reference grid
//! for timing measurements of a playback capture.
use prowave_logicx_import::song;
use std::path::Path;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: note_times <project.logicx>");
        std::process::exit(2);
    };
    let data = std::fs::read(Path::new(&path).join("Alternatives/000/ProjectData")).expect("ProjectData");
    let song = song::read_song(&data).expect("song");
    for t in &song.tracks {
        for r in &t.midi {
            for n in &r.notes {
                if n.tick >= r.length {
                    continue;
                }
                println!("{}\t{}\t{}\t{}", t.name, r.start + n.tick, n.pitch, r.muted as u8);
            }
        }
    }
}
