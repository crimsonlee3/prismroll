use prowave_logicx_import::song;
use std::path::Path;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let want = std::env::args().nth(2).unwrap_or_default();
    let data = std::fs::read(Path::new(&path).join("Alternatives/000/ProjectData")).unwrap();
    let song = song::read_song(&data).unwrap();
    for t in song.tracks.iter().filter(|t| want.is_empty() || t.name == want) {
        println!("track {}", t.name);
        for r in &t.midi {
            let ticks: Vec<String> = r.notes.iter().map(|n| format!("{}{}", n.tick, if n.tick >= r.length {"!"} else {""})).collect();
            println!("  start {:6} ({:6.2}b) len {:6} ({:5.2}b) muted {} notes [{}]", r.start, r.start as f64/960.0, r.length, r.length as f64/960.0, r.muted, ticks.join(","));
        }
    }
}
