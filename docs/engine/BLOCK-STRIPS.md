# Block-based strips, then parallel strips — design and handoff

Written 2026-12-01 after Traven's "big project" order: make a 22-track / 51-plug-in project play
like it does in Logic. **Status 2026-12-03: steps 2–5 are in** (verified again 2026-12-06, see the end of this file) (sources per strip into block
buffers, complex strips' chains and the master chain a block at a time, and the complex strips
spread over worker threads; the mix is still per sample in strip order). Output is bit-identical
to 0.5.11 on the offline probe, and identical at 1, 2, 3 and 8 threads. Phases Mix went from
3.28 to about 1.05 core-loads of its 21.3 ms callback; the remaining over-budget callbacks are
the hosted plug-ins' own cost on the four performance cores. Settings > Audio > Processing
Threads now chooses the thread count (default: one per core, capped at eight) and restarts the
engine on the choice; a block path for the Aux strips is the next engine lever.

## What is actually slow (measured 2026-12-03 on Phases Mix)

`prowave --bench-song "~/Music/Logic/Phases Mix.logicx" --bench …`, 10 s from beat 0, 48 kHz,
1024-frame device buffer, 22 tracks, 38 audio regions. Two runs, because an unsigned build
cannot host Audio Units at all:

| Build | Hosted plug-ins | mean load | p99 | max | over budget | device xruns |
|---|---|---|---|---|---|---|
| 0.5.11 (`Pro Wave 0.5.11.app`, signed) | 26 loaded, in-process | **3.28** | 2.06 | 5.95 | 114 | 115 |
| this branch, block strips, serial | 26 loaded, in-process | **2.96** | 2.06 | 4.35 | 109 | 110 |
| this branch, block strips + threads | 26 loaded, in-process | **0.41–0.59** | 0.75–1.38 | 2.08–4.27 | 0–16 | 0–19 |
| 0.5.11 binary, unsigned | 26 refuse (no AU entitlement) | 0.634 | 0.94 | 1.08 | 1 | 2 |
| this branch, block strips, unsigned | 26 refuse | **0.338** | 0.50 | 0.60 | 0 | 0 |

So the hosted plug-ins alone cost about **2.6 core-loads** of a 21.3 ms callback: 26 AUs on one
thread are the whole problem, and every other strip and effect together is the 0.34 that block
processing halved.

Step 5 spreads those 26 chains over the worker threads. On an **idle** machine (the first
sweeps in this file were taken while builds and tests were running on the same 4P+4E Mac, which
is why they read about twice as high — a real `--bench-song` needs an idle machine):

| threads (audio thread included) | mean load | p99 | over budget (of ~330) |
|---|---|---|---|
| 1 (serial block strips) | 2.96 | 2.06 | 109 |
| 4 | 0.41, 0.46 | 0.75, 0.94 | 0 |
| 6 | 0.42, 0.42 | 0.75, 0.81 | 0 |
| 8 | 0.42, 0.51, 0.59 | 0.75, 1.38, 1.31 | 0, 13, 16 |

Four to eight threads all fit the 21.3 ms callback with room now; the default stays one per core
(capped at eight) and Settings > Audio > Processing Threads can lower it.

Where the callback's time goes with the stage timers in `CallbackStats` (8 threads, the run
above with `steady_chain_share=0.90`):

| stage | share of the callback |
|---|---|
| sources (transport, voices, clips, live input, region gains) | 3.4 % |
| the complex strips' block chains (on the pool) | **90.3 %** |
| the Aux strips (per sample, in the mix) | 2.7 % |
| the rest of the mix (fold, sends, fader, meters, PDC) | 3.4 % |
| the master effects (block) | 0.0 % |
| the master fader, fold, clamp, meters, capture | 0.2 % |

The hosted plug-ins are the whole cost and everything else is 10 % of a callback. That is also
why a block path for the Aux strips (2.7 %) and more work on the master are not worth doing
next; the remaining spikes are the plug-ins' own (a callback that lands two heavy ones on the
same thread misses even with work stealing).

## The shape to build

Per device callback of `frames`:

1. **Sources (per sample, as now)** — transport, note triggers, voices, clip reads, monitor
   input, automation ramps. Instead of summing into `EngineCore::in_l/in_r` scalars, write each
   strip's source into its own block buffer: `src_l[t][frame]`, `src_r[t][frame]`
   (`MAX_TRACKS × frames` f32, a few MB at 512 frames, allocated with the engine).
2. **Chains (per block)** — for every complex strip in order: `chain.process_block(&mut
   src_l[t][..frames], &mut src_r[t][..frames])`. Effect 0 runs over the whole block, then 1 over
   its output, exactly as `Chain::process` does per frame (see the equivalence test
   `a_block_through_a_chain_is_the_same_as_each_sample`). Aux strips read their bus **after**
   the strips that feed it have been summed, in the order `sort_strips` already computes.
3. **Mix (per sample)** — PDC `before`, `fold_mono`, pre-fader sends, fader/pan ramp, meters,
   post-fader sends, PDC `after`, into the output bus or `out`. This is the current `run_strip`
   body with its two `process_chain` calls removed; it is cheap and stays per sample so PDC and
   ramps keep sample accuracy.
4. **Master** — `master_chain.process_block` over the summed mix, then the master fader and
   meters.

### Invariants (break any of these and the mix changes)

- **Determinism**: bus sums are accumulated in strip order. If strips run on threads, each
  thread writes to its own per-strip output, and the main thread sums them in the fixed order.
  No two threads may add into the same bus.
- **PDC**: per strip, unchanged: `before` before sends/fader, `after` after the fader. Because a
  strip's chain is now block-wise, the `before` delay must be applied to the block's samples in
  order (it is a per-sample line), not skipped.
- **Automation**: parameter changes are applied per sample today (`update_automation` per
  `AUTO_BLOCK`). A block-wise chain call must not let an effect see the whole block at one
  parameter value unless that is what the effect does today; the existing `Fx::process` reads
  `self.params` per sample, so `process_block` keeps that property.
- **Hosted plug-ins**: `PluginSlot::tick` already batches 64 frames; `process_block` must not
  add a second buffer in front of it (feed the slot per sample as today, or give the slot a
  block entry point that fills its buffers directly — a follow-up optimisation).
- **Captures (bounce)**: the capture sink takes the master buffer; a block master path writes
  the same samples in order.
- **Live monitoring**: the input feed is advanced per sample in `hear_input`; its block buffer
  fill moves into step 1 unchanged.

## Steps, in order, each with its gate

1. **Block chain API** — `Fx::process_block`, `Chain::process_block`. *Done:* implemented as a
   per-sample loop, with the equivalence test above. Gate: engine suite green.
2. **Block buffers for sources** — add `src_l/src_r` to the engine, write them in the frame
   loop instead of `in_l/in_r`, keep `in_l/in_r` for the plain (chain-less) strips so their path
   is untouched. Gate: engine suite green (the suite covers clips, voices, sends, aux loops).
3. **Complex strips block-wise** — `run_strip` splits into `chain_block(t)` +
   `mix_strip(t)`; strips still run in order on the one thread. Gate: engine suite green; then
   A/B a real project against the previous commit (null test on a bounce).
4. **Master block-wise** — same split as 3 for `master_chain`. Gate: bounce null test, and the
   PDC tests (`engine_sync::tests`) green.
5. **Parallel strips** — *Done 2026-12-03.* A `StripPool` of parked helpers (created off the
   audio thread by `EngineCore::set_processing_threads`, which the app calls from
   `Engine::start` with one thread per core, capped at [`MAX_PROCESSING_THREADS`]; Settings >
   Audio > Processing Threads overrides it through `prowave_engine::set_processing_threads`). The complex
   strips' jobs are published as raw pointers to disjoint strips; the helpers claim them from a
   shared atomic index, so a heavy strip never leaves a thread idle. The audio thread claims a
   smaller quota than a helper (it also runs the sources and the mix) and then spin-waits for
   `done`. A panicking plug-in is caught so it cannot strand the audio thread. The gate below
   holds at every thread count. Build a fixed worker pool (size from Settings > Processing Threads,
   or cores). Each worker takes a slice of the complex-strip list, writes per-strip output
   buffers plus per-strip send contributions into *per-worker* bus accumulators; the main thread
   sums workers' buses in a fixed order (worker index, then strip index) and then runs the Aux
   strips (which may themselves be parallelised by bus dependency level). Gate: output must be
   **bit-identical** to step 4 for a session with no threaded effects (deterministic order),
   plus the engine suite.
6. **Remove the per-sample strip path** for chain strips once 5 is trusted: the only per-sample
   chain left in production is the Aux strips' (they read the buses, which are per frame). Making
   them block-wise needs the buses as per-frame buffers and a second pass after the complex mix;
   it is the next engine change, together with a Processing Threads setting for the UI.

## What to measure before and after

- `bench` play probe (`--play-bench`): CPU % and worst gap per callback on Phases. The numbers
  above are that probe (2026-12-03).
- `StateReader::read().worst_gap_frames` and `underruns`, printed by the status window.
- The null test: `cargo run --release -p prowave-engine --example bounce_probe -- /tmp/x.f32`
  renders a fixed scene (voices, Channel EQ, DeEsser, Compressor, Delay, a send into an Aux
  Reverb, PDC on both sides of a fader, a Mono fold, automation on a fader and on an effect
  parameter, a fader ramp and a master ramp started mid-render, a master Limiter, and 512/300
  frame callbacks) and prints an FNV-1a of the samples. At the current head it prints
  `fnv1a=5636979544856352`, the same as 0.5.11's engine — the block pipeline is bit-identical
  for built-ins. A second argument sets the strip threads: `bounce_probe /tmp/x.f32 8` prints
  the same hash at 1, 2, 3 and 8. Hosted plug-ins cannot be loaded offline; their identity follows from the slot
  being fed the same samples in the same order (the chains still tick it per sample).

## Do not do

- Do not add per-block latency to hosted plug-ins by buffering them a second time.
- Do not let threads share bus accumulators.
- Do not change PDC lengths: `latency_samples` must stay the sum of the chain's reported
  latencies, so projects keep their alignment.

## Verified 2026-12-06 (DeepSeek): the pool is there, and now measurable

The worker pool needed no new rendering code: `EngineCore::new_with_threads` already spreads
the complex strips' chains (`chain_pass_parallel`), the device path takes the thread count from
Settings > Audio > Processing Threads (default: one per core, capped at eight), and
`parallel_strips_render_the_same_samples_as_one_thread` pins the 1-thread and 4-thread output to
the same samples. What was missing was a way to *see* the count and the scaling in a build:

- `prowave_engine::strip_threads()` and `EngineCore::processing_threads()` report the count the
  engine actually runs with; `--bench-song` writes it as `strip_threads=N`, so a measurement
  says which engine it measured.
- `--bench` now renders a chain-heavy scene (eight instrument tracks, each with Channel EQ +
  Compressor + Space D + Tape Delay) at the device's 1024-frame block on one strip thread and on
  the engine default, and writes `dsp_chains_load_1`, `dsp_chains_load_parallel` and
  `dsp_chains_speedup` (plus `dsp_chains_tracks`, `dsp_chains_block`).

First numbers on the 4P+4E Mac, taken while several other builds were running on the same
machine (load average 135–200; these are a busy-machine floor, not the idle figures at the top
of this file):

| scene | 1 thread | 8 threads | same-run speedup |
|---|---|---|---|
| 8 × (EQ + Comp + Space D + Delay), 1024-frame blocks | 1.23–1.41 | 0.70–0.88 | 1.4–1.7× |
| the same without the convolution (EQ + Comp + Delay + Chorus) | 0.36 | 0.17 | 2.1× |

Read: the pool is engaged (the convolution-free scene doubles), but Space D is memory-bandwidth
bound and the machine was contended, so the absolute target for a real project still has to be
taken on an **idle** machine with a **signed** build: an unsigned build cannot host the 26 AUs
of Phases Mix at all, and the idle 2026-12-03 run reached 0.41–0.59 mean load at 4–8 threads.
Until then, `dsp_chains_speedup` near the thread count means the pool is carrying the chains;
near 1 means it is not.

The stem-import test's 10-second wait is known to fail under this kind of load and is unrelated
to the engine (it passed in the idle suite).
