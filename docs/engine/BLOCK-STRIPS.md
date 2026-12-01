# Block-based strips, then parallel strips — design and handoff

Written 2026-12-01 after Traven's "big project" order: make a 22-track / 51-plug-in project play
like it does in Logic. **Status: started, not finished.** Step 1's API exists and is tested;
the engine still runs strips per sample.

## What is actually slow (measured from the code, not guessed)

| Layer | How it runs today | Cost |
|---|---|---|
| Built-in effects (Channel EQ, Compressor, delay…) | `Fx::process` on **one sample**, per card, per frame | cheap; a few dozen float ops each |
| Hosted plug-ins (AU/VST3/CLAP), in-process | `PluginSlot` gathers 64 frames and calls the plug-in **once per 64-frame block** (`PLUGIN_BLOCK`) | one FFI call per 64 frames per plug-in; fine |
| Hosted plug-ins, sandboxed (the default) | the same 64-frame block, but each block is a **process round trip**: write shared memory, post a semaphore, **spin-wait** on the audio thread for the child | one IPC round trip *per 64 frames per plug-in*, spin-waited. 51 inserts at 48 kHz ≈ **38,000 round trips/s**, each a context switch — this is the glitching |
| Strip mixing (faders, pan, sends, PDC, meters) | per sample, arithmetic only | cheap |

So the first lever is **where the plug-ins run** (the 0.5.8 switch "Run plug-ins inside Pro
Wave"), not block processing. Block strips are what makes *parallel* strips possible, which is
the lever after that.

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
5. **Parallel strips** — build a fixed worker pool (size from Settings > Processing Threads,
   or cores). Each worker takes a slice of the complex-strip list, writes per-strip output
   buffers plus per-strip send contributions into *per-worker* bus accumulators; the main thread
   sums workers' buses in a fixed order (worker index, then strip index) and then runs the Aux
   strips (which may themselves be parallelised by bus dependency level). Gate: output must be
   **bit-identical** to step 4 for a session with no threaded effects (deterministic order),
   plus the engine suite.
6. **Remove the per-sample strip path** for chain strips once 5 is trusted.

## What to measure before and after

- `bench` play probe (`--play-bench`): CPU % and worst gap per callback on Phases.
- `StateReader::read().worst_gap_frames` and `underruns`, printed by the status window.
- The null test: bounce the same section in both builds, subtract; must be −inf (bit identical)
  for built-ins and within the plug-in's own repeatability for hosted ones.

## Do not do

- Do not add per-block latency to hosted plug-ins by buffering them a second time.
- Do not let threads share bus accumulators.
- Do not change PDC lengths: `latency_samples` must stay the sum of the chain's reported
  latencies, so projects keep their alignment.
