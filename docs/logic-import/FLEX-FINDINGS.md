# Flex / time-stretch: why the three `flex_edit` tests were red (item 6)

Team `flex`, branch `team/flex`, cut from `team/logicimport2` (`c87a799`). The three failures are
pre-existing on build 45 (`0c512ce`), not a regression from any merged team.

## The three tests

```
flex_edit::tests::quantize_moves_the_hits_to_the_grid_and_the_region_plays_the_result  (flex_edit.rs:1166)
flex_edit::tests::pitch_is_corrected_to_the_key_and_made_into_midi                        (flex_edit.rs:1211)
flex_edit::tests::a_region_can_follow_the_project_tempo                                   (flex_edit.rs:1243)
```

## What the render path does

`flex_edit.rs` keeps an edit as data on the region (`FlexEdit`: mode, Flex markers, pitch moves,
the recording it starts from, and `rendered`, the fingerprint of the sound already made).

1. A command (`start`) reads the recording on a worker thread and returns markers or pitch moves.
2. `poll_tasks` writes them into the region's `FlexEdit`. The edit's sound is now stale:
   `f.rendered != f.fingerprint()`.
3. `start_renders` (every frame, once per region) sees the stale edit, skips it while a render for
   the same fingerprint is already running, and otherwise spawns a thread that runs `render`.
4. `render` picks its output folder, computes `<fingerprint>.wav` in it, returns that file if it
   is already there, and otherwise runs `prowave_engine::warp` / `shift_pitch` and writes it with
   `prowave_engine::write_wav`.
5. `poll_renders` receives the file and swaps the region's `a.file` for the rendered file, keeping
   the edit. `a.flex.rendered = fingerprint`.

## Why the region kept playing the original

The render **ran**, and **failed when writing its output**. The three tests were reporting a real
defect, not a stale assertion:

```
DBG poll_renders fp=f412173ec645ae61 ERROR Operation not permitted (os error 1)
```

`FlexEdit::render` reported `EPERM` from the write. The folder is chosen by `cache_dir()`:

```rust
crate::recent_files::config_dir()                     // ~/Library/Application Support/prowave
    .map(|d| d.join("flex-cache"))
    .unwrap_or_else(|| temp_dir().join(...))          // only when there is NO config folder
```

The decision is wrong: it falls back only when there is **no** config folder, not when the folder
**cannot be written in**. On this machine the folder exists and refuses writes:

```
$ echo x > "$HOME/Library/Application Support/prowave/flex-cache/probe"
bash: .../flex-cache/probe: Operation not permitted
```

So `render` returned `Err`, `poll_renders` set a status line and moved on, the region kept the
original file, and `assert_ne!(a.file.path, original)` failed with the original on both sides —
exactly the reported symptom. Nothing was elided, and no fingerprint accidentally matched: the
render started (`DBG start_renders ... fp=... neutral=false markers=5`) and its result came back.

Consequences beyond the tests: on any Mac where the settings folder is not writable — a managed
Mac, a full disk, a read-only home, a sandboxed run — every Flex edit renders to nothing and the
region silently plays the unedited recording. A Flex edit "does nothing".

## Are the three the same cause? Yes

With the output folder made writable, all thirteen pre-existing `flex_edit` tests pass and the
render starts and lands (`DBG poll_renders ... GOT .../flex-cache/<fp>.wav`, then `MATCH ->
replacing`):

```
test flex_edit::tests::quantize_moves_the_hits_to_the_grid_and_the_region_plays_the_result ... ok
test flex_edit::tests::pitch_is_corrected_to_the_key_and_made_into_midi ... ok
test flex_edit::tests::a_region_can_follow_the_project_tempo ... ok
test result: ok. 13 passed; 0 failed
```

There is no second, independent defect behind them.

## What was ruled out

- **The render being skipped as "already made".** `start_renders` did not elide it: the debug trace
  shows the spawn and the result.
- **A path comparison.** `assert_ne!` compares the region's file with the recording; they were
  equal because nothing replaced the file, not because the comparison is wrong.
- **A fingerprint collision / stale cache reuse.** The failure was `Err(EPERM)` from the write, not
  a wrong but successful file.
- **A bad marker/quantize result.** It was correct: 5 markers, all on the grid; the assertion that
  failed is the file replacement, which comes after the marker assertions.

## The sibling defect this path had (fixed, tested)

`poll_renders` removed the edit **before** checking it was this region's edit:

```rust
let Some(mut f) = a.flex.take().filter(|f| f.fingerprint() == fp) else { continue };
```

When a sound for a *different* fingerprint arrived, `take()` had already removed the edit, the
filter said no, and the region was left with **no Flex edit at all** — markers gone, playback back
on the recording, nothing on screen to say why.

This was **not a latent, test-only situation: it was a way to lose an edit by using the app.** Two
reachable paths, both confirmed against the old code:

- **Moving a marker while that region's render is in flight.** The edit's fingerprint changes the
  moment a marker moves or the Flex mode changes, but `poll_renders` is not gated by
  `FlexState::dragging` (only `start_renders` is). The render that lands mid-drag was made for the
  previous fingerprint, so it no longer matched and the edit was erased. This is not a narrow
  race: measured in the debug test build on a 30 s recording, one render takes 342 ms in Slicing,
  6.5 s in Rhythmic and 12.8 s in Polyphonic. These are debug figures and the shipped app is a
  release build, but even a tenth of the Slicing figure is several frames of a 60 fps drag.
  Changing the Flex mode during a render does the same thing.
- **Two regions with Flex edits.** `poll_renders` walks *every* region for every finished render,
  so when one region's sound arrived it matched itself and erased the edit on every other region
  whose fingerprint differed — i.e. every other Flex-edited region. No drag, no timing: two edits
  are enough. `a_sound_that_lands_on_one_region_does_not_take_another_regions_edit` fails on the
  old code (the second region's edit is gone, `expect("its edit is still there")` panics) and
  passes now, while still checking that the first region did get its sound.

`a_sound_for_another_edit_does_not_throw_the_edit_away` fails on the old code and passes now.

## The fix

`crates/prowave-app/src/flex_edit.rs` only.

1. `cache_dir()` delegates to `cache_dir_in()`: the settings folder is used **only when a probe
   file can actually be written there**, otherwise the user's temporary folder. `dir_is_writable`
   creates the folder, writes and removes a unique probe, and leaves nothing behind. This is the
   wrong decision corrected, not the symptom.
2. `poll_renders` checks `f.fingerprint() == fp` **before** taking the edit; a sound made for
   another edit leaves the region and its edit untouched, and the region's own sound is still
   made on the next frame.

**Decided behaviour, 2026-11-23 (phase delivery lead): the temporary-folder fallback is the
product answer, and it is deliberately silent — no status line.** A cache that cannot be written
where it prefers belongs in the temporary folder; telling the user about a cache location is
noise. What must *not* be silent is a render that fails: that keeps the edit and reports
(`a_sound_that_cannot_be_made_keeps_the_edit_and_says_why`). A later session should not "fix" the
fallback by adding a message or by making the settings folder mandatory.

Tests added (5):

- `a_cache_folder_that_cannot_be_written_falls_back_to_the_temporary_one` — the decision: a
  writable folder is used as-is, none at all and a read-only folder both fall back.
- `the_folder_the_sounds_go_in_can_actually_be_written` — the invariant, end to end through
  `cache_dir()`; this is the test that fails on the old code in this environment.
- `a_sound_for_another_edit_does_not_throw_the_edit_away` — the sibling defect, one region.
- `a_sound_that_lands_on_one_region_does_not_take_another_regions_edit` — the same defect with
  two Flex-edited regions: the sound still lands where it belongs and the other edit survives.
- `a_sound_that_cannot_be_made_keeps_the_edit_and_says_why` — a failed render keeps the edit and
  the reason is shown (no silent drop).

No test was ignored, weakened or removed.

## Tickets — found here, ranked, unstaffed (2026-11-23, phase delivery lead)

These are for whoever picks up item 6 proper. Each has the diagnosis so it does not have to be
redone. None is fixed on this branch.

### FLEX-1 (rank 1) — Cache eviction deletes a file a project is still playing

`render()` writes each sound to `cache_dir()/<fingerprint>.wav`; `clean_cache(dir, CACHE_DAYS)`
deletes every `.wav`/`.part` in that folder older than `CACHE_DAYS` (14 days), once per run (the
`CLEANED` `Once` in `start_renders`). It has no idea which sounds are in use.

How it loses audio: open a project whose Flex edit was rendered more than 14 days ago. The region
plays that file and, in memory, `flex.rendered == flex.fingerprint()`, so `start_renders` never
re-renders it. The first time this run makes *any* sound, `clean_cache` deletes it. The region now
points at a file that is gone, and nothing re-renders because the fingerprint still matches.

Where: `crates/prowave-app/src/flex_edit.rs` — `clean_cache`, `start_renders`, `poll_renders`,
`render`. `FlexEdit::rendered` is not saved (`FlexDoc` keeps mode, markers and pitch only;
`flex_from_doc` builds with `..FlexEdit::new(..)`, so `rendered` comes back 0), so *reopening* the
project re-renders and hides the bug. The failure is within a single long session: open, then do
anything that makes a sound.

Fix shape: track live references before eviction (collect every `AudioFile.path` under a region
plus the renders in `s.flex.renders`, skip those), and/or refresh the file's mtime whenever a
project opens with it, and/or evict only on open rather than mid-session. A test can be written
without the app: build two cache files, reference one, run `clean_cache`, assert it survives.
`clean_cache` already takes `days`, so a test calls it directly with a small cutoff instead of
waiting 14 days; `CACHE_DAYS` itself need not become configurable.

### FLEX-2 (rank 2) — The fingerprint's file time has one-second resolution

`FlexEdit::fingerprint` mixes `metadata(original.path).modified()` as `d.as_secs()`. The promise
in its own comment is "a file that was replaced under the same name is another sound". That holds
when the replacement has a different length (`a_replaced_recording_is_another_sound`, 2 s vs 3 s),
but not when a same-length, same-rate, same-channel recording is written over the old one **within
the same second**: same fingerprint, so the cached render is reused and the region plays the old
take. Real, narrow (overwriting a take under the same name inside one second).

Fix shape: mix nanoseconds (`as_nanos`) instead of seconds. Caution: a test must not depend on
filesystem timestamp granularity — on a coarse-timestamp filesystem two writes in the same second
still collide, so either assert only when the two mtimes differ, or make the test set the mtime
explicitly. Changing the hash changes every cache key once (one re-render), which is harmless.

### FLEX-3 (rank 3) — A render thread that cannot be spawned is not reported

`start_renders` does `if spawned.is_ok() { push }` and otherwise nothing: no status, no backoff.
Because the region's `rendered` was not set, it retries on the next frame and tries to spawn
another thread every frame while thread creation keeps failing. Not reachable in the tests (thread
creation succeeds); reached in the field under memory/thread exhaustion, where the retry loop is
the opposite of what is wanted.

Fix shape: on spawn failure set a status once and record the fingerprint as attempted (a
`failed: u64` on `Render`, or keep the job with a sentinel result), and retry on a timer rather
than every frame.

### Not here: the analysis path's counted-work guard

The `prowave-engine` test that made "the suites are green" machine-dependent (`build-45`'s
`analysis::tests::the_work_is_bounded`, item 6's underlying Smart Tempo/Flex analysis) was fixed
on branch `team/engine-timing`: it now asserts *growth* — four times the material takes about
four times as long — so the machine's speed cancels out. The one thing a ratio cannot catch is a
uniform constant-factor slowdown; the ticket to get that back without a clock (count multiply-adds
in `estimate_tempo`/`track_beats`, compare against the block count) is
[`docs/PERF-TICKETS.md`](../PERF-TICKETS.md), PERF-1, unstaffed, for `lead-performance`.

## Larger scope, still item 6's later order

Importing a Logic flex edit from a converted project is untouched. This order was the three
failing tests and the path they exercise; the user-visible feature is item 6's later scope and is
not on Traven's desk yet.
