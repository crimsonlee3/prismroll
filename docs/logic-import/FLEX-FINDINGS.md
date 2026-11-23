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
on the recording, nothing on screen. Two ways to hit it: a marker dragged while that region's
render is in flight (the render then lands with the old fingerprint), or two regions whose edits
differ while one render finishes. `a_sound_for_another_edit_does_not_throw_the_edit_away` fails on
the old code and passes now.

## The fix

`crates/prowave-app/src/flex_edit.rs` only.

1. `cache_dir()` delegates to `cache_dir_in()`: the settings folder is used **only when a probe
   file can actually be written there**, otherwise the user's temporary folder. `dir_is_writable`
   creates the folder, writes and removes a unique probe, and leaves nothing behind. This is the
   wrong decision corrected, not the symptom.
2. `poll_renders` checks `f.fingerprint() == fp` **before** taking the edit; a sound made for
   another edit leaves the region and its edit untouched, and the region's own sound is still
   made on the next frame.

Tests added (4):

- `a_cache_folder_that_cannot_be_written_falls_back_to_the_temporary_one` — the decision: a
  writable folder is used as-is, none at all and a read-only folder both fall back.
- `the_folder_the_sounds_go_in_can_actually_be_written` — the invariant, end to end through
  `cache_dir()`; this is the test that fails on the old code in this environment.
- `a_sound_for_another_edit_does_not_throw_the_edit_away` — the sibling defect.
- `a_sound_that_cannot_be_made_keeps_the_edit_and_says_why` — a failed render keeps the edit and
  the reason is shown (no silent drop).

No test was ignored, weakened or removed.

## Found, not fixed (item 6 later, or a decision)

- **Cache eviction ignores live references.** `clean_cache` deletes `.wav` files older than 14 days
  once per run. A project opened with an edit whose rendered file is older than that keeps
  `rendered == fingerprint` in memory, so nothing re-renders, and the file the region plays can be
  deleted under it. A real fix needs reference tracking (or touching a file when a project uses
  it); not this order.
- **The fingerprint's file time is whole seconds.** `a_replaced_recording_is_another_sound` covers
  a different length; a same-length replacement under the same name within the same second is
  still "the same sound" to the fingerprint. Real but narrow, and a nanosecond-based test would be
  filesystem-dependent.
- **A thread that cannot be spawned is not reported.** `start_renders` ignores `spawn` failure and
  retries every frame. Not reachable in the tests.
- Item 6's larger scope (importing a Logic flex edit from a converted project) is untouched: this
  order was the three failing tests and the path they exercise.
