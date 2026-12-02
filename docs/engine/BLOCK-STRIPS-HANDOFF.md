# Handoff: block-based and parallel strips (the dedicated engine session)

**Read `docs/engine/BLOCK-STRIPS.md` first** — it holds the design, the invariants and the
six steps with their gates. This file is the brief for the session that executes it.

## The job in one sentence

Make Pro Wave play a 51-insert, 22-track project like Logic does: sources per sample, each
strip's insert chain per device block, then strips on worker threads with deterministic
mixing — with output **bit-identical** to today for anything without a threaded effect.

## Where things stand (2026-12-02)

- Branch `team/logicimport2`, head `9882184` (0.5.9), pushed; `delivery/main` fast-forwarded.
- `Fx::process_block` and `Chain::process_block` exist (`crates/prowave-engine/src/fx.rs`),
  with the test `a_block_through_a_chain_is_the_same_as_each_sample` over Channel EQ,
  Compressor, Delay, Gate, Pult EQ, FET 76, Colour Verb.
- The engine still processes strips **per sample** (`mix_strips` / `run_strip` in
  `crates/prowave-engine/src/core.rs`).
- Hosted plug-ins already run 64-frame blocks inside `PluginSlot`
  (`crates/prowave-engine/src/plugin.rs`); do not add a second buffer in front of them.
- The in-process switch (Settings → Audio → Processing → "Run plug-ins inside Pro Wave",
  `plugin_products::set_in_process_all_plugins`, applied immediately by
  `hosted_plugins::apply_policy_now`) removes the sandbox round trips. Traven reports it is
  still slow and glitchy with the switch on, so the remaining cost is believed to be raw
  single-thread DSP across 51 plug-ins.

## First hour: measure before changing anything

1. Open Phases (`~/Music/Logic/Phases Mix.logicx`) in 0.5.9, turn the in-process switch on,
   open **Window → Plug-in Status** and confirm every insert says `in-process`. If any says
   `sandboxed`, the switch did not reach it: that is a bug to fix before optimising.
2. `prowave --play-bench` (see `bench` module) on the project, and read
   `StateReader::read()`'s `worst_gap_frames`, `underruns`, `block_frames`.
3. Add temporary counters (or use the existing `bench::frame_timer`): time spent in
   `process_chain` (built-ins + hosted) vs the rest of `process`, per callback. That tells you
   whether 51 AUs alone exceed a 1024-frame budget on one core. Record the numbers in
   `BLOCK-STRIPS.md` under "What is actually slow" before starting step 2.

## Steps (from the design doc), with the concrete places

2. **Source buffers**: add `src_l/src_r: Vec<[f32; MAX_BLOCK]>)` (or a flat `Vec<f32>` of
   `MAX_TRACKS × MAX_BLOCK`) to `EngineCore`, allocated in `EngineCore::new`. In `process`'s
   frame loop, replace `self.in_l[t] += …` with writes into the strip's buffer at the frame
   index; leave the plain-strip path using `in_l` for one more step so its code is untouched.
3. **Complex strips block-wise**: split `run_strip` into `chain_block(t, frames)` (calls
   `self.chains[t].process_block(&mut src_l, &mut src_r)` once) and `mix_strip(t)` (the
   existing PDC/sends/fader/meters body, per sample, without `process_chain`). Run
   `chain_block` for every complex strip, then `mix_strip` for every complex strip, then the
   Aux strips in `sort_strips` order. Watch `fold_mono` and the bus sums.
4. **Master block-wise**: same split for `master_chain`; keep capture (`capture.frames.push`)
   and master meters in sample order.
5. **Parallel strips**: fixed worker pool sized from the Processing Threads setting (or cores).
   Each worker owns a disjoint slice of the complex strips and writes its own bus
   accumulators; the main thread sums them in (worker, strip) order before Aux strips. Gate:
   bounce of the same section is **bit-identical** to step 4.
6. Delete the per-sample strip chain path.

## Acceptance gates (do not skip)

- `cargo test -p prowave-engine --offline` green after every step (470 tests today).
- `cargo test -p prowave-app --offline` green (1248 today).
- A bounce of 8 bars of a project with built-in effects is **bit-identical** across steps 2–4
  (compare with `cmp` on the WAV), and step 5 identical to step 4 when no threaded effect is
  involved.
- PDC: `engine_sync` latency tests and the `latency_of_with` tests unchanged.
- The unit tests around `mix_strips`, sends, aux loops, and live monitoring must stay green.

## Environment (this machine)

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home
export CARGO_TARGET_DIR=/Users/travenlee/Documents/deepseek-harness/default-workspace/pw-logicimport2/target
export CARGO_INCREMENTAL=0
cd /Users/travenlee/Documents/deepseek-harness/default-workspace/pw-logicimport2
cargo test -p prowave-engine --offline
```

Packaging (needs clearance to write ~/Downloads):
`docs/logic-import/HANDOFF.md` §2, signing with `--entitlements dist/macos/prowave.entitlements`.
Push: `AUTH=$("$HOME/.config/prismroll/auth-header") && git -c http.extraheader="$AUTH" push origin team/logicimport2`.

## Traps

- `PluginSlot` gathers 64 frames already; a block path must feed it per sample as today, or
  give it a block entry point, never both.
- Bus accumulation order is part of the output: no two threads may add into one bus.
- `run_strip` resets `in_l/in_r` and reads `track_audible`, `auto_send`, the `pdc` lines and
  the `dirty` list; those resets must stay once per strip per block.
- The frame loop also advances transport, triggers notes, cycles, count-in, MTC/clock, the
  metronome click, live input and the bounce capture. Moving strip work out must not move
  those.
- A 51-AU session on one core may genuinely be over budget even in-process; if the profiling
  shows that, go straight to step 5 (parallel) after step 3, and tell Traven the expected
  headroom rather than chasing the last per-sample cost.
