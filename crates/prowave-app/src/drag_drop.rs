//! A file dragged into the Tracks area: what the drag carries and where it would land.
//!
//! The browser carries a [`DragFile`] payload. The Tracks area works out the track row and the
//! bar under the pointer every frame, so a drop from the operating system (which arrives with
//! no position of its own) still lands where the pointer is. The Quick Sampler question and the
//! drop preview read the same `DropTarget`.
use crate::model::Project;
use egui::{Pos2, Rect, Vec2};

/// The payload a file drag from the browser carries.
///
/// It is its own type rather than bare paths because the TrueMIDI dock also drags a path (as a
/// `String`) and the two drops do different things. The list is in selection order, so a
/// multi-file drop makes its tracks in the order the user picked the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DragFile {
    pub paths: Vec<std::path::PathBuf>,
}

impl DragFile {
    /// A drag of one file.
    pub fn new(path: impl Into<std::path::PathBuf>) -> Self {
        Self {
            paths: vec![path.into()],
        }
    }

    /// A drag of several files, in selection order.
    pub fn files(paths: Vec<std::path::PathBuf>) -> Self {
        Self { paths }
    }

    /// The one file, when the drag carries exactly one (the Quick Sampler question).
    pub fn single(&self) -> Option<&std::path::Path> {
        match self.paths.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }
}

/// Where a dragged file will land: the track row under the pointer and the bar its start snaps
/// to. `bar` is 1-based, as Logic counts bars.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropTarget {
    pub track: usize,
    pub bar: u32,
    /// The start of `bar` in quarter notes: where the region's start goes.
    pub beat: f64,
}

/// The target under `pointer` in the lanes, or `None` when the pointer is not over a track.
///
/// `rows` is the tracks area's row layout (top and height of each track, from the top of the
/// first lane), `scroll` is where the lanes are scrolled to, and `beat_px` is the width of one
/// quarter note.
pub fn target_at(
    p: &Project,
    rows: &[(f32, f32)],
    lanes: Rect,
    scroll: Vec2,
    beat_px: f32,
    pointer: Pos2,
) -> Option<DropTarget> {
    if !lanes.contains(pointer) || !(beat_px > 0.0) {
        return None;
    }
    let y = pointer.y - lanes.top() + scroll.y;
    let track = rows
        .iter()
        .position(|&(top, h)| h > 0.0 && y >= top && y < top + h)?;
    let beat = ((pointer.x - lanes.left() + scroll.x) / beat_px).max(0.0) as f64;
    // The bar the pointer is in, and the line it would start on: bars in Logic are 1-based.
    let bar = p.beats_to_bar(beat).floor() + 1.0;
    let bar = bar.max(1.0);
    Some(DropTarget {
        track,
        bar: bar as u32,
        beat: p.bar_to_beats(bar - 1.0),
    })
}

/// The dragged audio file's length in bars from the start of the song, for the ghost's width.
/// `None` when the file cannot be read (a MIDI file, or a missing one).
pub fn length_bars(p: &Project, path: &std::path::Path) -> Option<f64> {
    let file = prowave_engine::AudioFile::open(path).ok()?;
    let end = p
        .tempo_map()
        .advance(p.bar_to_beats(0.0), file.duration_secs());
    Some((p.beats_to_bar(end)).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    fn lanes() -> Rect {
        Rect::from_min_max(Pos2::new(264.0, 60.0), Pos2::new(1264.0, 460.0))
    }

    /// Four tracks of 80 points, the default zoom: 62 points a bar, four beats a bar.
    fn rig() -> (Project, Vec<(f32, f32)>) {
        let mut p = Project::empty();
        p.tracks.clear();
        for kind in [
            TrackKind::Audio,
            TrackKind::Instrument,
            TrackKind::Audio,
            TrackKind::Audio,
        ] {
            p.add_track(kind);
        }
        let rows = (0..4).map(|i| (i as f32 * 80.0, 80.0)).collect();
        (p, rows)
    }

    #[test]
    fn the_pointer_names_the_track_and_the_bar_under_it() {
        let (p, rows) = rig();
        let beat_px = 62.0 / 4.0;
        // Track 1 (instrument), third bar: 264 + 2*62 points into the lanes.
        let t = target_at(
            &p,
            &rows,
            lanes(),
            Vec2::ZERO,
            beat_px,
            Pos2::new(264.0 + 2.0 * 62.0 + 5.0, 60.0 + 80.0 * 1.0 + 10.0),
        )
        .expect("over a track");
        assert_eq!((t.track, t.bar), (1, 3), "track 1, bar 3");
        assert_eq!(t.beat, p.bar_to_beats(2.0), "the line is the bar's start");

        // Scrolled down one row, the same screen point is one track earlier.
        let t2 = target_at(
            &p,
            &rows,
            lanes(),
            Vec2::new(0.0, 40.0),
            beat_px,
            Pos2::new(264.0 + 5.0, 60.0 + 10.0),
        )
        .expect("over a track");
        assert_eq!(t2.track, 0);
    }

    #[test]
    fn a_pointer_outside_the_lanes_or_below_the_last_track_lands_nowhere() {
        let (p, rows) = rig();
        let beat_px = 62.0 / 4.0;
        assert!(
            target_at(
                &p,
                &rows,
                lanes(),
                Vec2::ZERO,
                beat_px,
                Pos2::new(10.0, 100.0)
            )
            .is_none(),
            "over the track headers"
        );
        assert!(
            target_at(
                &p,
                &rows,
                lanes(),
                Vec2::ZERO,
                beat_px,
                Pos2::new(400.0, 470.0)
            )
            .is_none(),
            "below the last track"
        );
    }

    #[test]
    fn a_drag_carries_the_files_it_came_from_in_order() {
        let one = DragFile::new("/tmp/kick.wav");
        assert_eq!(one.paths, vec![std::path::PathBuf::from("/tmp/kick.wav")]);
        assert_eq!(one.single(), Some(std::path::Path::new("/tmp/kick.wav")));
        let three = DragFile::files(vec![
            "/tmp/kick.wav".into(),
            "/tmp/snare.wav".into(),
            "/tmp/hat.wav".into(),
        ]);
        assert_eq!(three.paths.len(), 3, "the whole selection travels, in order");
        assert_eq!(three.single(), None, "a multi-drag has no single file");
    }
}
