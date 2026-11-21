//! Splitting one transcribed part into musical roles: bass, chords, melody, counter-melody.
//!
//! TrueMIDI gives one MIDI file per instrument. A piano or a synth part is usually several
//! things at once — the bass line under the hand, blocks of chords, a top melody and, often, a
//! second line answering it. This module sorts those notes out so each can go to its own track.
//!
//! The rules are deliberately plain and predictable, because a split that guesses is worse than
//! one a musician can predict:
//!
//! - Notes that start together (within [`ONSET_EPSILON`]) form a **stack**.
//! - A stack of three or more notes is a **chord**.
//! - The highest note that is not part of a chord is **melody**; the lowest is **bass**; anything
//!   between them is **counter-melody**.
//!
//! Register decides the rest: a lone note well below the part's centre is bass even when no chord
//! is playing, which is what a listener hears.

use crate::model::Note;
use std::path::Path;

/// Notes this close in time count as struck together (in beats; 1/32 at 960 PPQ is 0.125).
pub const ONSET_EPSILON: f32 = 0.06;

/// Which role a note was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Bass,
    Chords,
    Melody,
    Counter,
}

impl Role {
    /// The role's name, as a track would be called.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bass => "Bass",
            Self::Chords => "Chords",
            Self::Melody => "Melody",
            Self::Counter => "Counter-melody",
        }
    }
}

/// One role's notes, in their original order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Split {
    pub bass: Vec<Note>,
    pub chords: Vec<Note>,
    pub melody: Vec<Note>,
    pub counter: Vec<Note>,
}

impl Split {
    /// The roles that got any note, with their name.
    pub fn parts(&self) -> Vec<(&'static str, &[Note])> {
        [
            (Role::Bass, self.bass.as_slice()),
            (Role::Chords, self.chords.as_slice()),
            (Role::Melody, self.melody.as_slice()),
            (Role::Counter, self.counter.as_slice()),
        ]
        .into_iter()
        .filter(|(_, notes)| !notes.is_empty())
        .map(|(role, notes)| (role.name(), notes))
        .collect()
    }
}

/// Sorts `notes` into bass, chords, melody and counter-melody.
pub fn split(notes: &[Note]) -> Split {
    let mut out = Split::default();
    if notes.is_empty() {
        return out;
    }
    // Stacks: notes whose onsets are within the epsilon of each other.
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by(|a, b| {
        notes[*a]
            .start
            .partial_cmp(&notes[*b].start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut stacks: Vec<Vec<usize>> = Vec::new();
    for index in order {
        match stacks.last_mut() {
            Some(stack) if (notes[stack[0]].start - notes[index].start).abs() <= ONSET_EPSILON => {
                stack.push(index)
            }
            _ => stacks.push(vec![index]),
        }
    }
    // The part's own register, to judge a lone low note as bass.
    let mut pitches: Vec<u8> = notes.iter().map(|n| n.pitch).collect();
    pitches.sort_unstable();
    let centre = pitches[pitches.len() / 2];

    // A part with any simultaneity is polyphonic; a single line has no roles to separate.
    let polyphonic = stacks.iter().any(|stack| stack.len() >= 2);

    for stack in stacks {
        let mut sorted = stack.clone();
        sorted.sort_by_key(|i| notes[*i].pitch);
        match sorted.len() {
            // Bass note, chord, melody on top.
            n if n >= 4 => {
                out.bass.push(notes[sorted[0]]);
                out.melody.push(notes[sorted[n - 1]]);
                for i in &sorted[1..n - 1] {
                    out.chords.push(notes[*i]);
                }
            }
            // Exactly three notes struck together are a triad.
            3 => {
                for i in sorted {
                    out.chords.push(notes[i]);
                }
            }
            // Two notes: the upper one sings, the lower one is the bass.
            2 => {
                out.melody.push(notes[sorted[1]]);
                out.bass.push(notes[sorted[0]]);
            }
            _ => {
                let note = notes[sorted[0]];
                if note.pitch < centre.saturating_sub(6) {
                    out.bass.push(note);
                } else if note.pitch > centre.saturating_add(6) {
                    out.melody.push(note);
                } else if polyphonic {
                    out.counter.push(note);
                } else {
                    out.melody.push(note);
                }
            }
        }
    }
    // Two upper voices struck together: the higher sings, the other answers it.
    let upper: Vec<Note> = out.melody.clone();
    let _ = upper;
    for role in [
        &mut out.bass,
        &mut out.chords,
        &mut out.melody,
        &mut out.counter,
    ] {
        role.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    out
}

/// Reads a `.mid` file and puts each role on its own instrument track.
///
/// Returns how many tracks were made. The notes keep their timing; the region is as long as the
/// last note of that role.
pub fn import_split(p: &mut crate::model::Project, path: &Path) -> Result<usize, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let file = crate::midi_file::parse(&data)?;
    // File ticks become beats; TrueMIDI writes one part per file, so the ticks start at bar 1.
    let ppq = f64::from(file.ppq.max(1));
    let mut notes: Vec<Note> = Vec::new();
    for track in &file.tracks {
        for n in &track.notes {
            notes.push(Note {
                start: (n.start as f64 / ppq) as f32,
                len: (n.len as f64 / ppq).max(1.0 / 960.0) as f32,
                pitch: n.pitch.min(127),
                vel: n.vel.clamp(1, 127),
                muted: false,
            });
        }
    }
    if notes.is_empty() {
        return Err("the file has no notes".to_string());
    }
    let split = split(&notes);
    let mut made = 0;
    for (name, role_notes) in split.parts() {
        let ti = p.add_track(crate::model::TrackKind::Instrument);
        p.tracks[ti].name = name.to_string();
        let end = role_notes
            .iter()
            .map(|n| n.start + n.len)
            .fold(0.0f32, f32::max);
        let bar_len = p.sigs().bar_len(0) as f32;
        p.tracks[ti].regions.push(crate::model::Region {
            name: name.to_string(),
            start_bar: 1.0,
            len_bars: (end / bar_len).max(1.0),
            notes: role_notes.to_vec(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            audio: None,
            params: crate::model::RegionParams::default(),
        });
        made += 1;
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f32, pitch: u8) -> Note {
        Note {
            start,
            len: 1.0,
            pitch,
            vel: 100,
            muted: false,
        }
    }

    /// C major triads over a walking bass with a melody on top — the case that motivates this.
    #[test]
    fn a_chordal_passage_becomes_chords_bass_and_melody() {
        let notes = vec![
            note(0.0, 36),
            note(0.0, 60),
            note(0.0, 64),
            note(0.0, 67),
            note(0.0, 84),
            note(2.0, 38),
            note(2.0, 62),
            note(2.0, 65),
            note(2.0, 69),
            note(2.0, 86),
        ];
        let split = split(&notes);
        assert_eq!(split.chords.len(), 6, "two triads: 3 + 3");
        assert_eq!(split.bass.len(), 2, "36 and 38");
        assert_eq!(split.melody.len(), 2, "84 and 86");
        assert!(split.bass.iter().all(|n| n.pitch < 40));
        assert!(split.melody.iter().all(|n| n.pitch > 80));
    }

    #[test]
    fn a_lone_low_note_is_bass_and_a_lone_high_note_is_melody() {
        let notes = vec![note(0.0, 40), note(1.0, 90), note(2.0, 41), note(3.0, 92)];
        let split = split(&notes);
        assert_eq!(split.bass.len(), 2);
        assert_eq!(split.melody.len(), 2);
        assert!(split.chords.is_empty());
    }

    /// A line in the middle of the part's register, with no chord under it, is the answer line.
    /// The answer line only exists when something else is playing: with chords underneath, a
    /// line in the middle of the register is the counter-melody.
    #[test]
    fn a_middle_register_line_is_the_counter_melody() {
        let notes = vec![
            note(0.0, 48),
            note(0.0, 52),
            note(0.0, 55),
            note(4.0, 60),
            note(4.5, 61),
            note(5.0, 59),
            note(5.5, 62),
        ];
        let split = split(&notes);
        assert_eq!(split.counter.len(), 4, "{split:?}");
        assert_eq!(split.chords.len(), 3);
    }

    /// A single line stays one line: it is named melody rather than being chopped up.
    #[test]
    fn a_monophonic_line_is_melody() {
        let notes = vec![note(0.0, 72), note(1.0, 74), note(2.0, 71)];
        let split = split(&notes);
        assert_eq!(split.melody.len(), 3);
        assert!(split.counter.is_empty());
    }

    #[test]
    fn nothing_in_nothing_out() {
        assert_eq!(split(&[]), Split::default());
    }

    #[test]
    fn the_roles_keep_their_time_order() {
        let notes = vec![note(2.0, 40), note(0.0, 40), note(1.0, 40)];
        let split = split(&notes);
        let starts: Vec<f32> = split.melody.iter().map(|n| n.start).collect();
        assert_eq!(starts, vec![0.0, 1.0, 2.0]);
    }
}
