# Step 0 — measuring Pro Wave against Logic (M1)

Written before any performance change. Two kinds of statement below, kept apart: **measured**
(things I can establish from the code and the shipped binary) and **needs your machine**
(things only Instruments on your projects can answer). Nothing here is a guess dressed as a
number.

## What is established

| Fact | Value | Where |
|---|---|---|
| Binary architecture | `arm64` only — native, no Rosetta | `lipo -archs` on the shipped app |
| Hosted block size | **128 frames, constant** | `crates/prowave-engine/src/plugin.rs:17` (`PLUGIN_BLOCK`) |
| Engine threads doing DSP | **one** — the audio callback; no `rayon`, no `thread::scope`, no worker pool in the processing path | `core.rs`, `output.rs` |
| Locks on the audio path | none in `core.rs` (ring buffers only) | no `Mutex`/`RwLock`/`.lock()` in `core.rs` |
| Denormals | flushed per thread (`flush_denormals`) | `core.rs:2442` |
| Audio Workgroups | **not used at all** (`os_workgroup` appears nowhere) | whole tree |
| Plug-in hosting | in-process by default since build 30; sandbox is the opt-in | `hosted_plugins.rs` |
| AU slice declared | 4096 frames (was 1024) | `plugin-host/src/au.rs` |
| GUI drawing | egui over **wgpu → Metal**; not a CPU rasteriser | `prowave-app/Cargo.toml` (`wgpu`) |
| Live-track buffer | **none** — every track runs at the 128-frame I/O size | engine has one block size |

## Ranked bottlenecks (highest expected gain first)

1. **The whole graph runs on one core.** Logic spreads tracks and buses across cores and only
   serialises what must be serial (sends, sidechains, PDC boundaries). Pro Wave does every
   chain, every plug-in and every stock effect on the callback thread. On a 32-track project
   that is the difference between one core at 100 % and five cores at 20 %. *Expected: the
   largest single gain. Largest change too — a dependency-ordered job graph with a work-stealing
   pool, and PDC-safe boundaries.*
2. **No live-track buffer.** Logic processes the selected/record-armed track at the I/O buffer
   and everything else at a larger internal block ("Process Buffer Range"), which cuts
   per-block overhead by 4–8× for the non-live tracks. Pro Wave runs all of them at 128.
   *Expected: large, and cheaper than (1) — it is a scheduling change, not a new engine.*
3. **No Audio Workgroups.** Worker threads that are not joined to the device's workgroup get
   scheduled as ordinary threads and can be descheduled mid-block. Plug-ins that ask for the
   workgroup (many GPU AUs) get nothing from us. *Expected: removes dropouts more than it
   lowers average CPU — which is what "no dropouts at 128 on 32 tracks" needs.*
4. **No silence-skip.** Every plug-in in every chain processes silence, at full cost, for the
   whole session. Logic skips chains whose input is silent and whose tail has finished.
   *Expected: big on sparse arrangements; small on dense ones.*
5. **No freeze / bounce-in-place per track.** The only remedy for a heavy track today is to
   delete the plug-in. Logic lets you freeze it. *Expected: decisive for 100-track projects.*
6. **Per-block overhead of 128 vs Logic's 512** — real but now secondary, since in-process
   hosting removed the process round-trip that multiplied it.

## GPU, stated honestly

A host cannot move a plug-in's **audio** processing to the GPU. The plug-in decides that, and
an AU that says "block size" and then falls back to CPU is the plug-in's own decision path.
What a host controls:

- **whether the plug-in's view gets a GPU-backed, layer-backed NSView at Retina scale on the
  right screen** (ours is a plain `NSView` added to our window — it needs `wantsLayer`,
  `contentsScale` and a CAMetalLayer-friendly setup, and the plug-in must be asked to draw in
  that context);
- **whether GUI work can reach the audio thread** (ours cannot: no locks on the audio path);
- **whether the plug-in's render thread can get GPU time** — workgroups matter here.

The 1024 → 4096 slice change was made because a GPU AU sizes its GPU work buffers from that
property; if the message persists, the next thing to check is the **view**, not the block.

## What I need from your machine

1. Instruments **Time Profiler** + **System Trace**, 20 s playback, on: 8 tracks stock, 32
   tracks stock, 100 tracks stock, and the Noshige project. `.trace` files are enough.
2. The same projects in Logic, CPU meter reading and dropouts per minute at 128 samples.
3. **Metal System Trace** while a Noshige plug-in window is open and playing — that decides
   whether its drawing reaches the GPU.
4. `sudo powermetrics --samplers cpu_power -i 1000 -n 30` while playing, for energy.

From those I can turn items 1–6 above into measured percentages instead of an order of
magnitude, and prove each fix against the same trace.

## Order I would take

1. Live-track buffer (item 2) — smallest change with a large, explainable gain.
2. Audio Workgroups (item 3) — makes the above stable rather than faster.
3. Silence-skip (item 4) — cheap, measurable.
4. Dependency-ordered multi-core graph (item 1) — the big one, done after the above so the
   numbers attribute cleanly.
5. Freeze (item 5).

Each with a null test: same project bounced before and after must be identical.
