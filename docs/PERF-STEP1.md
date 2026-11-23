# Step 1 — the live-track buffer

Status: implemented, tested, measured. Branch `team/perf-live` (2026-11-23).

## What "the live-track buffer" is in this engine

Logic processes the track you are playing through (armed / selected / record-enabled / editor
open) at the I/O buffer and everything else at a larger internal block ("Process Buffer
Range"). The engine's **only block-granular layer is the hosted plug-in slot**: stock effects
are per-sample DSP (`Fx::process(l, r)` is called once per frame), so their cost does not depend
on the callback size at all. A hosted plug-in is different: `PluginSlot` gathers a block of
frames and calls the plug-in once, so its per-block overhead, its GPU path and its latency are
set by that block.

That is what this step changes, per track:

| | before | after |
|---|---|---|
| live track's hosted plug-ins | `PLUGIN_BLOCK` (1024) | the device callback size (e.g. 128) |
| every other track's hosted plug-ins | `PLUGIN_BLOCK` 1024 | `PLUGIN_BLOCK` 1024 (unchanged) |
| stock effects (EQ, compressor, reverb, …) | per-sample | per-sample (unchanged) |

Consequences:

- A hosted chain on the live track is now **one callback late instead of one plug-in block
  late** (128 vs 1024 frames at 48 kHz: 2.7 ms instead of 21.3 ms) — and the mix's delay
  compensation follows it (see `pdc_plan_with`), so a project whose worst latency was the live
  chain becomes playable/recordable at roughly the callback's latency.
- The live chain's work is **spread over every callback** instead of bursting once per 1024
  frames. On the M1 below, a chain that costs 8 ms per 1024-frame block made one callback in
  eight take 304–317 % of its budget (guaranteed dropouts). After the change the same chain's
  worst callback is 43–60 % — no dropouts.
- Average CPU is **not** lower, and cannot be: the same arithmetic runs on the same samples.
  Small blocks even add a little per-call overhead (measured below, +1.2 points of a core for
  the 8 ms chain). The audit's "4–8× less per-block overhead for background tracks" was already
  collected by commit `839519e` (all hosted plug-ins at 1024); what is left is the split this
  step makes — which is about latency and burstiness, not average.

## What changed

Engine (`crates/prowave-engine`):

- `plugin.rs`: `PluginSlot` has a **switchable block** (`block` 1..=`PLUGIN_BLOCK`) while its
  four buffers stay `PLUGIN_BLOCK` long, so switching cannot allocate. Latency reported by
  `Fx::latency_samples` is `block + plug-in's own`.
- `Command::SetLiveTracks { mask: [u64; LIVE_TRACK_WORDS] }`: the engine is told which tracks
  are live (bit per track, 1024 tracks). On receipt the blocks of every hosted slot are
  re-pointed in place on the audio thread (`apply_live_blocks`); a chain installed afterwards
  gets the right block in `SetInserts`. The master bus is never live.
- The live block is the device callback size last reported (`EngineState::block_frames`),
  clamped to `1..=PLUGIN_BLOCK`; no new command carries it.

App (`crates/prowave-app`):

- `live_mask_of` (in `engine_sync.rs`): live = record-armed (`Track::rec`), input-monitored
  (`Track::monitor`), the selected track, or the track a hosted plug-in's editor window is open
  on (`UiState::mixer::plugin_editor`, resolved to its track in `main.rs::live_focus`).
- `EngineSync::push_live_tracks` sends the mask (and re-sends when the callback size changes);
  nothing is sent when neither changed.
- `latency_of_with` / `pdc_plan_with`: delay compensation uses the live block for a live
  track's hosted inserts, so the other strips are aligned to the shorter latency.
- Bounces run suspended (`EngineSync::set_live_suspended`): no track is live during a bounce,
  so the file is exactly what the previous version wrote (the live buffer would move the mix by
  the block difference of the bounced track). The app sets that flag where it starts a bounce.

Plug-in loading: unchanged — plug-ins are still loaded with `PLUGIN_BLOCK` as their maximum
block (`MaximumFramesPerSlice` / equivalent), and every backend already calls them with
`nframes = left.len()` capped at that maximum (AU, CLAP, VST3 and the sandboxed process all do
this), so a live plug-in receives 128-frame calls without being reloaded. The deliberate trade
from `839519e` stays: a plug-in that only engages its GPU at 1024 (noshigeSound) may take its
CPU path on the live track; that is the latency-vs-GPU choice Logic's Process Buffer Range also
makes.

## Allocation behaviour on the audio thread

- **No allocation, no locks, no syscalls added.** The live switch is a fixed-size `Command`
  (128-byte mask, `Copy`) drained in the normal command queue. `PluginSlot::set_block` only
  changes a `usize` and zeroes buffers that were allocated with the chain; `Chain` and all
  chains are built on the UI thread (`SetInserts`), as before.
- Buffers per hosted slot are still `4 × PLUGIN_BLOCK × f32` (16 KiB), sized at graph rebuild,
  never resized on the audio thread.
- Proven by `switching_the_live_track_does_not_allocate_on_the_audio_thread` (whole callbacks,
  including the command drain and two mask changes, inside `assert_no_alloc`), plus the
  existing no-alloc tests for the engine.

## Measurements (this machine, M1, 48 kHz)

Harness: `crates/prowave-engine/examples/live_track_bench.rs` (`--reps N [--frames 128|512]`).
It renders a project offline through `EngineCore::process`, times each callback with **thread
CPU time** (`clock_gettime(CLOCK_THREAD_CPUTIME_ID)`), not wall time, and runs both sides
**alternately on the same engine** (only the live mask toggled), so allocator layout, caches
and the machine's clock/heat state are the same for both columns. First callbacks dropped.
Numbers below: mean and p99 of per-callback CPU as a share of the callback's real-time budget;
"max" is the single worst callback (µs).

`--frames 128 --reps 4` (budget 2666.7 µs/callback; 4×10 s per side):

| scenario | before mean | after mean | before p99 | after p99 | before max µs | after max µs |
|---|---|---|---|---|---|---|
| one stock heavy chain (1 track) | 63.0 % | 62.9 % | 142.6 % | 143.4 % | 4184 | 4121 |
| stock heavy chain + 20 light tracks | 74.6 % | 74.1 % | 156.8 % | 156.9 % | 5046 | 5393 |
| **8 ms hosted chain on 1 track** | **40.3 %** | **41.5 %** | **303.8 %** | **43.4 %** | **8158** | **2008** |
| **8 ms hosted chain + 20 light tracks** | **51.5 %** | **53.1 %** | **317.4 %** | **59.6 %** | **8730** | **3221** |
| cheap hosted chain (0.6 ms/block) + 20 light | 14.3 % | 15.2 % | 21.6 % | 22.0 % | 772 | 955 |
| 20 light stock tracks only | 13.5 % | 13.6 % | 19.9 % | 20.3 % | 646 | 669 |

`--frames 512 --reps 2` (budget 10666.7 µs/callback):

| scenario | before mean | after mean | before p99 | after p99 |
|---|---|---|---|---|
| 8 ms hosted chain | 40.1 % | 40.4 % | 78.2 % | 41.1 % |
| 8 ms hosted chain + 20 light tracks | 52.4 % | 52.7 % | 94.9 % | 57.8 % |
| 20 light stock tracks only | 14.1 % | 14.1 % | 19.4 % | 19.4 % |

Reading it:

- **The stock path is untouched.** Rows 1–2 and 6 are the same work either way; the small
  differences are measurement noise (~1 %). Row 6 is exactly equal at both sizes. So the change
  is invisible to projects without hosted plug-ins.
- **The hosted-path burst is gone.** Before, the 8 ms chain lands in the callback that closes
  each 1024-frame block: p99 304 % / 317 % of budget is a dropout by construction. After, it is
  spread over 8 callbacks: p99 43 % / 60 %.
- **Average is flat (+1.2 / +1.6 points)** — the per-call overhead of 8× more plug-in calls;
  a 512-frame callback halves that overhead (40.1 → 40.4 %).
- **The 20 light tracks still cost what they cost** (marginal 11.2 → 11.6 points of a core at
  128 frames, 12.3 → 12.3 at 512). They are per-sample instrument DSP; no block schedule can
  make them cheaper. That gain needs step 2 (multi-core) or silence-skip (step 4 in
  `docs/PERF-STEP0.md`).
- The live chain's latency drops 1024 → 128 samples (21.3 → 2.7 ms) for the same chain; the
  PDC plan then aligns the rest of the project to that.

The "heavy chain" is 2 hosted synthetic plug-ins' worth of CPU in the bench (no third-party
plug-ins are installed on this machine); the stock heavy chain is 2× 12-band Channel EQ + 2×
4×-oversampled Compressor + Space Designer. What matters for the comparison is the shape: a
plug-in that costs ~8 ms per 1024-frame block (~38 % of a core) bursts once per 8 callbacks
before the change.

## Tests

Engine (`cargo test -p prowave-engine`):

- `the_live_track_buffer_does_not_change_the_project_output` — null test: a 5-track project
  with EQ, compressor, delay and Pult EQ inserts, rendered 400 callbacks × 128 frames, with
  and without live tracks: **bit-identical output**.
- `a_live_plugin_is_one_callback_late_not_one_plugin_block` — an impulse through a hosted
  effect comes out at frame 128 on a live track (device callback) and at frame 1024 on a
  background track: the live track gets no added latency, the background track keeps the old
  position.
- `a_live_track_does_not_change_a_background_tracks_hosted_plug_in` — the same hosted effect on
  a background track is bit-identical with or without a live track elsewhere ("background
  tracks stay in sync").
- `a_live_plugin_processes_the_callback_block_and_a_background_plugin_the_plugin_block` — the
  plug-in actually receives 128-frame calls on the live track and 1024-frame calls on the
  background one.
- `switching_the_live_track_does_not_allocate_on_the_audio_thread` — two mask changes and a
  device-size change inside `assert_no_alloc`.
- `a_smaller_block_is_a_shorter_latency_and_the_plugin_sees_that_block`,
  `changing_the_block_keeps_the_buffers_and_does_not_allocate_while_it_runs` (slot level).

App (`cargo test -p prowave-app`, 928 tests green):

- `the_live_tracks_are_the_armed_selected_monitored_and_editor_ones`.
- `a_live_hosted_chain_is_made_up_for_by_the_callback_not_the_plugin_block` — PDC uses 128 for
  a live hosted chain, `PLUGIN_BLOCK` for a background one, and the other strips are delayed to
  match.

## The budget (and why it is step 2, not step 1)

The task asked for a budget: "never process more background blocks in one callback than a
stated fraction". It cannot be implemented at this layer, for a causality reason:

- a background track's hosted block *k* is completed by the callback that renders its last input
  sample — the last callback of the 1024-frame span — and its output is needed at the first
  sample of the next callback. There is no earlier window to spread it into, so all background
  blocks due in a span must run on the same callback. Deferring one adds a whole block of
  latency to that track (and would have to be added to the PDC plan for the whole project).
- The engine's stock DSP has no per-block work to budget at all (per-sample, the work is already
  spread evenly by the callback).

A real budget needs background work that **can be computed ahead**, i.e. the per-track chunked
graph of step 2: render a track's voices/clips/effects for frame range `[F, F+PLUGIN_BLOCK)`
before the playhead reaches `F`, then spend at most a fraction of each callback on those chunk
jobs (Logic's workers do exactly this). That also unlocks spreading several tracks' hosted
blocks over different callbacks, which this layer cannot do without extra latency.

## What step 2 (the multi-core / dependency-ordered graph) will need

1. **Per-track chunk rendering ahead of the playhead.** The engine today renders every track
   interleaved per sample in one loop, so there is no per-track unit of work to schedule. It
   needs per-track preallocated output buffers of `PLUGIN_BLOCK` (the block sizes now exist:
   `PLUGIN_BLOCK` for background, callback size for live) and a shadow playhead for the
   chunk range (notes and clips are deterministic; parameter changes apply at chunk borders).
2. **Live-domain closure over routing.** A background chunk can only be rendered ahead if its
   inputs are known ahead: any strip sharing a bus with a live strip (sends in either
   direction, Aux strips) must stay in the live domain. This step's mask is the seed for that
   closure; `pdc_plan_with` already computes per-track latency from it.
3. **A work-item scheduler with the budget.** Items: (track, chunk) jobs in bus order, with the
   budget measured as a fraction of the callback's remaining time after the live domain; a
   chunk not finished by its deadline falls back to `PLUGIN_BLOCK` for that track (the current
   path, so it can never underrun). The job graph needs the dependency order that sends and
   sidechains define — plus Audio Workgroups (item 3 of `docs/PERF-STEP0.md`) so the workers are
   not descheduled mid-block.
4. **Transport interactions**: seek, cycle wrap, tempo changes and `SetSong` must invalidate
   pre-rendered chunks; the chunk cursor has to follow the live playhead's wrap exactly (today
   the wrap re-seeks and re-triggers notes at the cycle start).
5. **The live path stays as it is now**: the live track renders synchronously at the callback
   size, so its latency/PDC behaviour does not change when the graph goes multi-core.

## Known limits / left for later

- **Hosted instruments** (`SfPlayer::hosted`, `soundfont.rs`) still render at `PLUGIN_BLOCK`
  for every track, so a selected MIDI track's hosted instrument is still 1024 frames late when
  played. They are not in the PDC plan, so making one track's instrument block smaller without
  the others would put them out of sync; this needs the instrument player to join delay
  compensation first. Left out of step 1 deliberately (vocal/audio chains are what Traven hit).
- **Switching a track live re-points its hosted slots and drops the in-flight block** (the
  slot is cleared). That is a short discontinuity when the user arms/selects/edits; tails of the
  live track's hosted effects restart from silence. The pre-existing behaviour on a chain
  rebuild is the same; a crossfade can be added when the graph work lands.
- **A project with a hosted chain on the selected track gets a PDC re-plan when the selection
  moves** (one `SetPdc` swap). No hosted plug-ins → no mask difference and no churn.
- Stock DSP (stock effects, instruments, the convolver/spectral FFT bursts) is per-sample and
  unaffected; the stock heavy chain's p99 of ~143 % at 128 frames is its own reverb's 512-frame
  FFT bursts, before and after.
