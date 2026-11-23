//! MIDI Learn: a controller movement (a CC on a MIDI channel) moves one effect parameter,
//! remembered per track and saved with the project.
//!
//! The app's MIDI input path calls [`apply`] for every incoming controller message, with the
//! track whose MIDI is being handled:
//!
//! ```ignore
//! if let Some((slot, param, norm)) = midi_learn::apply(track, cc, channel, value) {
//!     let target = AutoTarget::Fx { slot, param };
//!     let value = automation::natural(&track_ref, target, norm);
//!     automation::moved(&mut track_ref, target, value);
//! }
//! ```
//!
//! `apply` returns the parameter's position along its range (0..=1) and leaves the write to the
//! existing automation path, so Touch, Latch and Write still record what the controller does.
//!
//! Learn mode is [`begin_learn`]: the first controller message that arrives while it is
//! pending becomes the mapping, and learning then stops. [`clear`] removes one mapping and
//! [`mappings`] lists them all (the project file keeps the list; see `crate::project_io`).
// The app's MIDI input path and the plug-in windows are the callers of this seam; they are
// wired separately, so not every entry point has a caller in a build without them.
#![allow(dead_code)]
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Most mappings kept (a controller surface has far fewer; the cap only bounds a damaged file).
pub const MAX_MAPPINGS: usize = 1024;

/// One learned mapping: controller `cc` on MIDI `channel` moves parameter `param` of the effect
/// in `slot` of `track`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mapping {
    /// The track's index in the project.
    pub track: usize,
    /// The effect's slot in the track's channel strip.
    pub slot: u8,
    /// The parameter's index in that effect.
    pub param: u8,
    /// The controller number, 0-127.
    pub cc: u8,
    /// The MIDI channel, 0-15 (the wire's channel 1-16 minus one).
    pub channel: u8,
}

/// The insert and parameter a pending Learn is waiting for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    track: usize,
    slot: u8,
    param: u8,
}

/// The mapping table and the pending Learn, independent of the global instance so the tests can
/// exercise it without touching process-wide state.
#[derive(Default)]
struct Table {
    mappings: Vec<Mapping>,
    pending: Option<Pending>,
}

impl Table {
    /// The mapping for this controller, if any.
    fn find(&self, track: usize, cc: u8, channel: u8) -> Option<Mapping> {
        self.mappings
            .iter()
            .find(|m| m.track == track && m.cc == cc && m.channel == channel)
            .copied()
    }

    /// Puts the list in a canonical order, drops invalid entries (a controller is 0-127 on a
    /// channel 0-15) and keeps at most one mapping per `(track, cc, channel)`.
    fn set_mappings(&mut self, mappings: impl IntoIterator<Item = Mapping>) {
        let mut next: Vec<Mapping> = mappings
            .into_iter()
            .filter(|m| m.cc <= 127 && m.channel <= 15)
            .collect();
        next.sort_by_key(|m| (m.track, m.cc, m.channel, m.slot, m.param));
        next.dedup_by(|a, b| a.track == b.track && a.cc == b.cc && a.channel == b.channel);
        next.truncate(MAX_MAPPINGS);
        self.mappings = next;
        self.pending = None;
    }

    /// The app's call for every controller message. While a Learn is pending for this track,
    /// the first message becomes its mapping and learning stops. Otherwise the message moves
    /// the parameter of the mapping for this `(track, cc, channel)`, if there is one.
    fn apply(&mut self, track: usize, cc: u8, channel: u8, value: u8) -> Option<(u8, u8, f32)> {
        let (cc, channel) = (cc.min(127), channel.min(15));
        let norm = f32::from(value.min(127)) / 127.0;
        if let Some(pending) = self.pending {
            if pending.track == track {
                self.pending = None;
                // One controller moves one parameter: the new mapping replaces the old one of
                // this controller and any other controller of the same parameter.
                self.mappings.retain(|m| {
                    !(m.track == track && m.cc == cc && m.channel == channel)
                        && !(m.track == track && m.slot == pending.slot && m.param == pending.param)
                });
                self.mappings.push(Mapping {
                    track,
                    slot: pending.slot,
                    param: pending.param,
                    cc,
                    channel,
                });
                self.mappings.sort_by_key(|m| (m.track, m.slot, m.param));
                return Some((pending.slot, pending.param, norm));
            }
        }
        self.find(track, cc, channel)
            .map(|m| (m.slot, m.param, norm))
    }

    /// Starts waiting for the first controller message on `track`.
    fn begin(&mut self, track: usize, slot: u8, param: u8) {
        self.pending = Some(Pending { track, slot, param });
    }

    /// Removes the mapping of one parameter; true when there was one.
    fn clear(&mut self, track: usize, slot: u8, param: u8) -> bool {
        if self.pending == Some(Pending { track, slot, param }) {
            self.pending = None;
        }
        let before = self.mappings.len();
        self.mappings
            .retain(|m| !(m.track == track && m.slot == slot && m.param == param));
        self.mappings.len() != before
    }

    /// Removes every mapping of `track`; returns how many there were.
    fn clear_track(&mut self, track: usize) -> usize {
        if self.pending.is_some_and(|p| p.track == track) {
            self.pending = None;
        }
        let before = self.mappings.len();
        self.mappings.retain(|m| m.track != track);
        before - self.mappings.len()
    }

    fn pending_target(&self) -> Option<(usize, u8, u8)> {
        self.pending.map(|p| (p.track, p.slot, p.param))
    }
}

/// The process-wide table. `mappings()` hands out a `&'static [Mapping]`; the table is tiny and
/// changes only on a Learn, a Clear or a project load, so each change publishes a new immutable
/// slice (a bounded, deliberately kept allocation) instead of handing out a lock guard.
#[derive(Default)]
struct Global {
    table: Table,
    published: &'static [Mapping],
}

fn global() -> MutexGuard<'static, Global> {
    static GLOBAL: OnceLock<Mutex<Global>> = OnceLock::new();
    let global = GLOBAL.get_or_init(|| Mutex::new(Global::default()));
    match global.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Publishes the table if it changed since the last publish.
fn publish(global: &mut Global) {
    if global.published == global.table.mappings.as_slice() {
        return;
    }
    let next: Vec<Mapping> = global.table.mappings.clone();
    global.published = Box::leak(next.into_boxed_slice());
}

/// Asks for the next controller message on `track` to become the mapping of `param` in the
/// track's effect `slot`. One Learn at a time; beginning another replaces it.
pub fn begin_learn(track: usize, slot: u8, param: u8) {
    ordered(|| global().table.begin(track, slot, param));
}

/// Whether a Learn is waiting for its first controller message.
pub fn pending() -> bool {
    ordered(|| global().table.pending.is_some())
}

/// The track, effect slot and parameter a pending Learn is waiting for, for the window's
/// "waiting for a controller" text.
pub fn pending_target() -> Option<(usize, u8, u8)> {
    ordered(|| global().table.pending_target())
}

/// Stops a pending Learn without making a mapping.
pub fn cancel_learn() {
    ordered(|| global().table.pending = None);
}

/// The app's call for every incoming controller message: the mapping of `(track, cc, channel)`
/// as `(effect slot, parameter index, position 0..=1)`. While a Learn is pending for `track`,
/// the message becomes its mapping first. The caller applies the position to
/// `AutoTarget::Fx { slot, param }` through the automation path, so Touch/Latch/Write record it.
pub fn apply(track: usize, cc: u8, channel: u8, value: u8) -> Option<(u8, u8, f32)> {
    ordered(|| {
        let mut global = global();
        let result = global.table.apply(track, cc, channel, value);
        publish(&mut global);
        result
    })
}

/// Removes the mapping of `param` in `track`'s effect `slot`; true when there was one.
pub fn clear(track: usize, slot: u8, param: u8) -> bool {
    ordered(|| {
        let mut global = global();
        let removed = global.table.clear(track, slot, param);
        publish(&mut global);
        removed
    })
}

/// Removes every mapping of `track` (when its effects or the track itself go away); returns how
/// many were removed.
pub fn clear_track(track: usize) -> usize {
    ordered(|| {
        let mut global = global();
        let removed = global.table.clear_track(track);
        publish(&mut global);
        removed
    })
}

/// Removes every mapping (a new project, or before restoring another project's).
pub fn clear_all() {
    ordered(|| {
        let mut global = global();
        global.table.mappings.clear();
        global.table.pending = None;
        publish(&mut global);
    });
}

/// Every mapping, in a stable order (by track, then effect, then parameter).
pub fn mappings() -> &'static [Mapping] {
    ordered(|| global().published)
}

/// Replaces the whole table (the project loader). Invalid controllers (a CC above 127 or a
/// channel above 15) are dropped, duplicates of a `(track, cc, channel)` keep the first, and a
/// pending Learn is cancelled.
pub fn replace(mappings: impl IntoIterator<Item = Mapping>) {
    ordered(|| {
        let mut global = global();
        global.table.set_mappings(mappings);
        publish(&mut global);
    });
}

/// Runs `f` under the table's test lock unless the current test already holds it. Every entry
/// point above uses this, so another test's project load (`replace`) or File > New
/// (`clear_all`) in a parallel run waits for a test that is exercising the table instead of
/// changing it underneath — the order-dependent failures this seam used to have.
#[cfg(test)]
#[inline]
fn ordered<R>(f: impl FnOnce() -> R) -> R {
    test_lock_support::serial(f)
}

/// A normal build has no test lock: the table's own mutex is the only serialisation.
#[cfg(not(test))]
#[inline]
fn ordered<R>(f: impl FnOnce() -> R) -> R {
    f()
}

/// The test-only lock behind [`test_lock`]. It is re-entrant for the thread that holds it, so a
/// test can hold it for a whole save/reopen sequence and still call the table's API.
#[cfg(test)]
pub(crate) mod test_lock_support {
    use std::cell::Cell;
    use std::sync::{Mutex, MutexGuard, OnceLock};

    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    thread_local! {
        /// Whether this thread already holds the lock (so [`serial`] must not take it again).
        static HELD: Cell<bool> = const { Cell::new(false) };
    }

    /// The lock [`test_lock`] returns: dropping it releases the lock and clears the flag.
    pub(crate) struct TestGuard(#[allow(dead_code)] MutexGuard<'static, ()>);

    impl Drop for TestGuard {
        fn drop(&mut self) {
            HELD.with(|held| held.set(false));
        }
    }

    fn mutex() -> &'static Mutex<()> {
        LOCK.get_or_init(|| Mutex::new(()))
    }

    pub(super) fn lock() -> TestGuard {
        let guard = match mutex().lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        HELD.with(|held| held.set(true));
        TestGuard(guard)
    }

    pub(super) fn serial<R>(f: impl FnOnce() -> R) -> R {
        if HELD.with(|held| held.get()) {
            return f();
        }
        let _guard = lock();
        f()
    }
}

/// Serialises the tests that touch the process-wide table (the other tests use a local
/// [`Table`]): every entry point above takes this lock in a test build, so a test holding it
/// cannot be disturbed by another test's project load or File > New. Shared with `project_io`'s
/// save/reopen test and the file-command tests.
#[cfg(test)]
pub(crate) fn test_lock() -> test_lock_support::TestGuard {
    test_lock_support::lock()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn mapping(track: usize, slot: u8, param: u8, cc: u8, channel: u8) -> Mapping {
        Mapping {
            track,
            slot,
            param,
            cc,
            channel,
        }
    }

    #[test]
    fn learning_captures_the_first_cc_and_then_stops() {
        let mut table = Table::default();
        table.begin(2, 1, 3);
        assert_eq!(table.pending_target(), Some((2, 1, 3)));

        // The first controller message becomes the mapping and learning stops.
        let first = table.apply(2, 74, 5, 127).unwrap();
        assert_eq!(first.0, 1);
        assert_eq!(first.1, 3);
        assert!((first.2 - 1.0).abs() < 1e-6);
        assert_eq!(table.pending_target(), None, "learn stopped");
        assert_eq!(table.mappings, [mapping(2, 1, 3, 74, 5)]);

        // A second controller message does not overwrite the learned one.
        assert_eq!(table.apply(2, 75, 5, 64), None);
        assert_eq!(table.mappings, [mapping(2, 1, 3, 74, 5)]);

        // The learned controller now moves the parameter.
        let moved = table.apply(2, 74, 5, 100).unwrap();
        assert_eq!((moved.0, moved.1), (1, 3));
        assert!((moved.2 - 100.0 / 127.0).abs() < 1e-6);
    }

    #[test]
    fn a_mapping_is_per_channel_and_clear_removes_it() {
        let mut table = Table::default();
        table.set_mappings([mapping(0, 0, 1, 74, 0)]);
        assert!(table.apply(0, 74, 0, 127).is_some());
        assert_eq!(table.apply(0, 74, 1, 127), None, "another channel");
        assert_eq!(table.apply(1, 74, 0, 127), None, "another track");
        assert_eq!(table.apply(0, 75, 0, 127), None, "another controller");

        assert!(table.clear(0, 0, 1));
        assert!(!table.clear(0, 0, 1), "already gone");
        assert_eq!(table.apply(0, 74, 0, 127), None);
    }

    #[test]
    fn learning_replaces_the_old_mapping_of_its_parameter() {
        let mut table = Table::default();
        table.set_mappings([mapping(0, 2, 4, 20, 0), mapping(0, 0, 0, 21, 0)]);
        table.begin(0, 2, 4);
        assert_eq!(table.apply(0, 22, 1, 64).unwrap().0, 2);
        assert_eq!(
            table.mappings,
            [mapping(0, 0, 0, 21, 0), mapping(0, 2, 4, 22, 1)],
            "the parameter's old controller is replaced, other mappings kept"
        );
    }

    #[test]
    fn a_new_mapping_for_the_same_controller_replaces_the_old_one() {
        let mut table = Table::default();
        table.set_mappings([mapping(0, 0, 0, 40, 0)]);
        table.begin(0, 3, 7);
        table.apply(0, 40, 0, 1);
        assert_eq!(table.mappings, [mapping(0, 3, 7, 40, 0)]);
    }

    #[test]
    fn mappings_from_a_file_are_validated_and_ordered() {
        let mut table = Table::default();
        table.set_mappings([
            mapping(3, 1, 2, 30, 4),
            mapping(0, 0, 0, 10, 0),
            // Invalid: a controller above 127 and a channel above 15.
            mapping(1, 0, 0, 200, 0),
            mapping(1, 0, 0, 20, 16),
            // A duplicate controller keeps the first.
            mapping(0, 0, 0, 10, 0),
        ]);
        assert_eq!(
            table.mappings,
            [mapping(0, 0, 0, 10, 0), mapping(3, 1, 2, 30, 4)]
        );
    }

    #[test]
    fn the_global_table_wraps_the_same_behaviour() {
        let _guard = test_lock();
        clear_all();
        begin_learn(1, 2, 5);
        assert!(pending());
        assert_eq!(pending_target(), Some((1, 2, 5)));
        let moved = apply(1, 74, 0, 64).unwrap();
        assert_eq!((moved.0, moved.1), (2, 5));
        assert!(!pending());
        assert_eq!(mappings(), [mapping(1, 2, 5, 74, 0)]);

        cancel_learn();
        assert!(!pending());
        assert!(clear(1, 2, 5));
        assert!(mappings().is_empty());
        clear_all();
    }
}
