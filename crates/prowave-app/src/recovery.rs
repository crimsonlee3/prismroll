//! Q30 — crash safety: the app says when it stopped responding, and a session that died offers
//! its work back.
//!
//! Two plug-ins killed his session in one night (SIGSEGV in `NUW x64`'s JUCE timer thread and in
//! `bx_crispytuner`'s mutex), and he was left with "mine kind of just froze". Three pieces, all
//! here:
//!
//! - [`Watchdog`]: the frame loop tells it when a frame starts; a frame that begins long after
//!   the last one ended means the window stopped drawing, and the app says so
//!   ("not responding — a plug-in may be blocking") instead of silently repainting late.
//! - [`snapshot`]: the project as edited is written to a **recovery copy beside the saved one**
//!   (`Song (recovered).prowave`) on a timer and when the arrangement changes, never on every
//!   keystroke. The saved project is never written by this module.
//! - [`pending`]/[`show`]: the next start after an unclean exit asks "Pro Wave quit
//!   unexpectedly. Reopen *project*?", and the recovered copy opens **as an untitled project**,
//!   so a Save can only ever write somewhere he chooses — the saved project is not overwritten
//!   by a recovery.
use crate::i18n::{tr, trf};
use crate::model::Project;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a frame may take before the app says it was not responding.
pub const STALL_SECONDS: f32 = 3.0;
/// How often the recovery copy is written while the project has unsaved changes.
pub const SNAPSHOT_EVERY: Duration = Duration::from_secs(60);

/// The frame watchdog: a stall is noticed when the next frame finally starts, and reported once
/// for that stall.
#[derive(Default)]
pub struct Watchdog {
    last: Option<Instant>,
}

impl Watchdog {
    /// A frame is starting at `now`. Returns the notice when the wait since the last frame was a
    /// stall: the window had stopped drawing, and the user is told why instead of being left with
    /// a frozen app that quietly resumes.
    pub fn tick(&mut self, now: Instant) -> Option<String> {
        let waited = self
            .last
            .map(|last| now.saturating_duration_since(last))
            .unwrap_or_default();
        self.last = Some(now);
        live_notice(waited.as_secs_f32())
    }
}

/// The notice for a stall, or none for a normal frame. Split out so the wording and the threshold
/// are testable without a frame loop.
pub fn live_notice(seconds: f32) -> Option<String> {
    (seconds >= STALL_SECONDS).then(|| {
        trf(
            "Pro Wave was not responding for {} seconds — a plug-in may be blocking. Your work is safe; it was being saved as a recovery copy.",
            &[&format!("{seconds:.0}")],
        )
    })
}

/// When the recovery copy is due: a timer while there are unsaved changes, and at once when the
/// arrangement changed (tracks, regions, the structure — not a knob or a keystroke).
#[derive(Default)]
pub struct Snapshots {
    last: Option<Instant>,
    song_rev: Option<u64>,
}

impl Snapshots {
    /// Whether to write the recovery copy now, for a project with `song_rev` that is `dirty`.
    /// Marks the snapshot as taken when it says yes, so a caller writes it once.
    pub fn due(&mut self, now: Instant, song_rev: u64, dirty: bool) -> bool {
        if !dirty {
            return false;
        }
        let structural = self.song_rev != Some(song_rev);
        let timed = self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) >= SNAPSHOT_EVERY);
        if !structural && !timed {
            return false;
        }
        self.last = Some(now);
        self.song_rev = Some(song_rev);
        true
    }
}

/// The recovery copy of `project`: beside it, named for it, and never the project itself.
pub fn recovery_path(project: &Path) -> PathBuf {
    let mut name = project
        .file_stem()
        .map(|stem| stem.to_os_string())
        .unwrap_or_default();
    name.push(" (recovered)");
    let mut path = project.to_path_buf();
    path.set_file_name(name);
    path.set_extension(prowave_project::EXTENSION);
    path
}

/// Writes `p` as the recovery copy of `project`. Best effort, like the other preferences: a
/// snapshot that cannot be written must not interrupt the edit.; it is tried again next time.
pub fn snapshot(p: &Project, project: &Path) -> Option<PathBuf> {
    let path = recovery_path(project);
    crate::project_io::save_project(p, &path).ok()
}

/// The recovery copy waiting for `project`, when there is one: the session that wrote it did not
/// come back to discard it, so the next start offers it.
pub fn pending(project: &Path) -> Option<PathBuf> {
    let path = recovery_path(project);
    path.is_file().then_some(path)
}

/// Forgets a project's recovery copy: it was saved, or the user chose not to reopen it.
pub fn discard(project: &Path) {
    let _ = std::fs::remove_file(recovery_path(project));
}

/// The prompt after an unclean exit: which saved project the copy belongs to, and the copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub saved: PathBuf,
    pub copy: PathBuf,
}

impl Pending {
    /// The project `saved`, with its recovery copy if one is waiting.
    pub fn for_project(saved: &Path) -> Option<Self> {
        pending(saved).map(|copy| Self {
            saved: saved.to_path_buf(),
            copy,
        })
    }

    /// The name shown in the prompt.
    pub fn name(&self) -> String {
        self.saved
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// What the user chose in the recovery prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Open the recovered copy (as an untitled project: it never overwrites the saved one).
    Reopen,
    /// Leave it: the recovery copy goes.
    Discard,
}

/// The prompt after an unclean exit, while `s.pending` is set. Returns the user's choice, if one
/// was made this frame. The window cannot be dismissed by clicking beside it: the choice is his to
/// make, and both answers are safe (one opens the copy, the other says leave it).
pub fn show(ctx: &egui::Context, pending: Option<&Pending>) -> Option<Choice> {
    let pending = pending?;
    let mut choice = None;
    let mut open = true;
    egui::Window::new(tr("Pro Wave quit unexpectedly"))
        .id(egui::Id::unique("recovery_prompt"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.label(trf("Reopen {}?", &[&pending.name()]));
            ui.add_space(4.0);
            ui.weak(trf(
                "The recovered copy is beside the project: {}",
                &[&pending.copy.display().to_string()],
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Reopen Recovered Copy")).clicked() {
                    choice = Some(Choice::Reopen);
                }
                if ui.button(tr("Discard")).clicked() {
                    choice = Some(Choice::Discard);
                }
            });
        });
    // Closing the window is a choice too, and it is the safe one: leave the saved project alone.
    if !open && choice.is_none() {
        choice = Some(Choice::Discard);
    }
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_that_waited_seconds_is_a_stall_and_a_normal_one_is_not() {
        assert_eq!(live_notice(0.016), None);
        assert_eq!(live_notice(2.9), None, "a slow frame is not a freeze");
        let notice = live_notice(12.0).expect("a 12-second stall says so");
        assert!(notice.contains("12"), "the notice says how long: {notice}");
        assert!(
            notice.contains("plug-in"),
            "and what to suspect: {notice}"
        );
        let mut watchdog = Watchdog::default();
        let start = Instant::now();
        assert_eq!(watchdog.tick(start), None, "the first frame has no gap");
        assert_eq!(
            watchdog.tick(start + Duration::from_millis(16)),
            None,
            "a frame at 60 Hz"
        );
        assert!(
            watchdog.tick(start + Duration::from_secs(9)).is_some(),
            "the window stopped drawing for nine seconds"
        );
        assert_eq!(
            watchdog.tick(start + Duration::from_secs(9) + Duration::from_millis(16)),
            None,
            "and the stall is reported once"
        );
    }

    #[test]
    fn a_recovery_copy_is_written_beside_the_project_and_never_over_it() {
        let dir = std::env::temp_dir().join(format!("prowave-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let saved = dir.join("Song.prowave");
        let mut p = Project::empty();
        p.name = "Song".into();
        crate::project_io::save_project(&p, &saved).unwrap();
        let before = std::fs::read(&saved).unwrap();

        // He edits, and a snapshot is due.
        p.tracks[0].name = "Edited after the last save".into();
        let copy = snapshot(&p, &saved).expect("the snapshot is written");
        assert_eq!(copy, dir.join("Song (recovered).prowave"));
        assert_eq!(
            std::fs::read(&saved).unwrap(),
            before,
            "the saved project was not touched"
        );
        assert_eq!(
            pending(&saved),
            Some(copy.clone()),
            "the next start offers it"
        );
        // The recovered copy is the edited project.
        let (back, _) = crate::project_io::open_project(&copy, &egui::Context::default()).unwrap();
        assert_eq!(back.tracks[0].name, "Edited after the last save");
        // Discarding leaves the saved project alone too.
        discard(&saved);
        assert_eq!(pending(&saved), None);
        assert!(saved.is_file(), "the saved project is still there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_snapshot_is_due_on_the_timer_and_on_a_structural_change_only_when_dirty() {
        let mut snapshots = Snapshots::default();
        let start = Instant::now();
        assert!(
            !snapshots.due(start, 7, false),
            "nothing was edited: no snapshot"
        );
        assert!(
            snapshots.due(start, 7, true),
            "the first edit with no copy yet"
        );
        assert!(
            !snapshots.due(start + Duration::from_secs(5), 7, true),
            "not on every keystroke"
        );
        assert!(
            snapshots.due(start + Duration::from_secs(10), 8, true),
            "a structural change (song_rev moved) writes at once"
        );
        assert!(
            !snapshots.due(start + Duration::from_secs(20), 8, true),
            "then nothing until the timer"
        );
        assert!(
            snapshots.due(start + SNAPSHOT_EVERY + Duration::from_secs(20), 8, true),
            "and the timer brings the next one"
        );
    }

    #[test]
    fn the_prompt_names_the_project_and_the_recovered_copy() {
        let pending = Pending {
            saved: PathBuf::from("/Music/Logic/All Angels C#min.prowave"),
            copy: PathBuf::from("/Music/Logic/All Angels C#min (recovered).prowave"),
        };
        assert_eq!(pending.name(), "All Angels C#min");
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.record_widgets();
        let mut choice = None;
        h.settle(|ui| {
            choice = show(ui.ctx(), Some(&pending));
        });
        assert!(choice.is_none(), "nothing is chosen before he clicks");
        assert!(
            h.find_label_rect("Reopen Recovered Copy").is_some(),
            "the prompt offers the recovered copy"
        );
        assert!(h.find_label_rect("Discard").is_some(), "and a way to leave it");
    }
}
