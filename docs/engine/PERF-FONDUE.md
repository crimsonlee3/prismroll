# Fondue: why a mixed session crackled, what changed, what is next (2026-12-06, Claude)

Traven mixed "Fondue - dxnokrisp" in Logic on his M1 the same day; in Pro Wave it crackled and
under-ran, and **Disable all** did not help. Reproduced headless with
`prowave --bench-song "Fondue - dxnokrisp.logicx" --bench out.txt` (46 tracks, 77 audio regions,
~10 700 notes; built-in instruments only, a Linux machine cannot host AUs), and profiled with
samply on a `profiling` build (debug lines, no strip).

## What the profile showed

1. **The strip pool never ran.** Two things kept every chain on the audio thread:
   - `PARALLEL_MIN_FRAMES = 256`: a 128- or 240-frame device buffer was always below it.
   - **Automation split every batch at 32 frames** (`next_batch`), so any project with one
     automation lane — every real mix — processed in 32-frame batches, always below the
     threshold, i.e. single-core. (The 2026-12-03 numbers were taken with a 1024-frame buffer.)
   - An open plug-in window (analyzer tap) also turned the *whole* chain pass serial.
2. **Silk/Colour Verb was 36 % of the audio thread**: per sample and per line it computed a
   `sin` (modulation), two `powf` (feedback gains), three `exp` (filter coefficients), integer
   modulo in every delay read/write, and `floorf`.
3. With the pool running, the audio thread **spin-waited for a helper that had not been
   scheduled** (35 % of its time): it took a fixed quota of jobs and then waited for every
   helper to check in, scheduled or not. The helpers were also ordinary-priority threads, which
   macOS may put on an efficiency core or behind other work (Traven: playback got worse while
   AI agents were busy in the background).

## What changed (bit-identical output: `bounce_probe` hash unchanged at 1/2/3/8 threads)

- Automation no longer ends a batch: the source pass records **marks** (frame + beat) every 32
  frames; effect-parameter changes are queued per strip and the chains split their block at
  those frames (`process_segmented`); the mix pass applies fader/pan/send updates and the Aux
  strips' parameter changes at the same frames.
- `PARALLEL_MIN_FRAMES` 256 → 64.
- A strip with an open analyzer runs on the audio thread; all other strips still go to the pool.
- Pool handshake: the audio thread claims jobs until none is left and waits only for jobs
  already running (`done` counts jobs); an odd/even generation + `active` count make a late
  helper harmless. A panicking plug-in's job still counts as done.
- Helpers ask for the Mach **time-constraint (real-time) policy** and user-interactive QoS on
  macOS (`rt_thread.rs`), as Logic's workers are.
- Verb: coefficients cached until a control moves, modulation at a 16-sample control rate with a
  linear glide, power-of-two delay lines with masks, no modulo in the allpasses.
- Disable all also unloads hosted effects and turns the instruments off (it left the hosted
  instruments — Scorch 2, Analog Lab V, MonoPoly… — running, which is most of the load).

## Fondue, before → after (2-core cloud VM, 240-frame buffer, software GL competing)

| | load mean | p99 | over budget (≈10 000 callbacks) |
|---|---|---|---|
| before | 0.355 | 1.19 | 649 |
| after the automation/threshold fix + verb | 0.348 | 1.13 | 144 |
| after the pool handshake | **0.214** | **0.69** | **45** |

An M1 has 8 cores and a GPU for the UI; it should do much better than this VM.

## How Logic does it (what to copy next)

- **Live vs playback tracks.** Only the selected / record-armed track runs at the I/O buffer
  ("live"); every other track is rendered ahead in large blocks (Process Buffer Range) on worker
  threads. A heavy moment is absorbed by the read-ahead instead of costing a callback. For us:
  an *anticipative* render of non-live strips into per-strip ring buffers one or two batches
  ahead, the callback only mixing. This is the big engine step; the block strips are its base.
- **Audio workgroups** (macOS 11+): workers join the device's `os_workgroup`
  (`kAudioDevicePropertyIOThreadOSWorkgroup`) so the scheduler treats them as part of the I/O
  deadline. The time-constraint policy above is the first half; joining the workgroup is next.
- **Per-channel-strip granularity, summing buses serial**: a bus that everything feeds (Fondue
  routes every track to Bus 6) is one serial job — keep the bus chains light or block-process
  them (the Aux strips still run per sample in the mix: `aux_share` ≈ 14 %).
- **Hosted plug-ins at the process buffer, not the I/O buffer**, for playback tracks (we have the
  `PLUGIN_BLOCK` path; with the read-ahead it stops landing inside one callback).
