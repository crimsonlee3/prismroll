# Our DAW — performance audit ("unclunkify")

> Exported from the claude.ai project "Audio Software Development" (`claude/OUR-DAW-PERF-AUDIT.md`,
> started 2026-11-19). This audit is of **ML Studio** (branch `our-daw`), before the base moved to Pro Wave;
> its lessons still apply.

Branch `our-daw` in crimsonlee3/prismroll (ML Studio fork). Started 2026-11-19. Status legend: 🟢 fixed and heard/seen by
Traven · 🟡 fixed, built, not yet confirmed by Traven · 🔴 open.

## Measured (headless, x86, Retina 3024x1964 @2x — `crates/os-app/src/perf_bench.rs`)
| What | Cost |
|---|---|
| Main window full frame | 9.8 ms |
| Idle frame | 0.1 ms |
| Hover repaint | 0.15 ms |
| Full canvas → window copy | 10.8 ms |
| Stock EQ editor frame (2240x1400) | 7.9 ms paint + 2 ms copies |

## Measured on Traven's M1 (timing logs in ~/Downloads/OurDAW-logs/)
- Build 4: stock EQ frames image 0.5 ms but waited 33 ms avg (max 95) for the main thread; main paint ~2.5 ms.
- Build 5 (breakdown): **noshige76 "housekeeping" took 60–200 ms per UI tick, 1,865 times in one session**; stock-EQ
  frames waited 46 ms avg (max 442). Painting was never the problem.

## Findings
1. 🟢 **Mac screen updates (build 2).** softbuffer's macOS backend copied the whole window per frame (~11 ms) into a new
   CGImage. Fix: patched `vendor/softbuffer` — persistent pixels, two IOSurfaces, only damaged rects. Traven: third-party
   plugins "going better".
2. 🟡 **Stock editors at ~30 fps while dragging (build 3).** Merge piled-up mouse moves, 16 ms tick, EQ drags to 120 fps.
   Traven: "a lot faster, still slightly laggy" (the remaining lag was finding 4).
3. 🟡 **Timing switch (builds 4–5).** `~/Downloads/OurDAW-timing.on` → `OurDAW-timing.log` (slow main-loop steps with a
   breakdown, slow plugin calls named) and `OurDAW-plugin-timing.log` (stock-editor frames).
4. 🟡 **AU latency polled every UI tick (build 6).** `AudioUnit::idle` read `kAudioUnitProperty_Latency` each tick; the AU
   SDK serializes property calls with Render, so the main thread waited for the plugin's audio block (heavy analog
   models: 60–200 ms). Fix: `kAudioUnitProperty_Latency` listener sets a flag; latency read only then. VST3 was already
   change-driven. Lesson: never make a per-frame call into third-party plugin code on the UI thread.
5. 🔴 **Everything drawn on the CPU.** tiny-skia canvas for the app and stock editors. Plan: Metal renderer behind os-ui
   `Canvas`, CPU canvas kept for tests. Stock editors could present from their own thread instead of the main thread.
6. 🔴 **Audio workers not in Apple's audio workgroup.** QoS only; no `os_workgroup_join`; jobs via one `Mutex<Receiver>`
   and std mpsc; a feeder thread renders ahead of the device (extra latency).
7. ✅ Checked, fine: plugin housekeeping uses `try_lock` on the instance; editor frames reach the main thread by a run-loop
   block in common modes.

## Usability issues Traven hit (builds 4–5)
- 🔴 Plugins won't load into the **master** (or first) mixer slots from the picker until another track is added / a "+"
  is clicked. Needs a repro.
- 🔴 Plugin picker has **no search**.
- 🔴 Stock EQ: adding bands seemed not to work (double-click the graph, right-click → Add EQ band, or Cmd-click; 7 max).
  Likely lost clicks during the AU freezes — recheck on build 6.
- 🔴 Metronome hard to find/turn off; seemed delayed at first.
- 🔴 Needs an in-app helper / guide.

## Next
- Traven tests build 6 (Noshige open + stock EQ) → read log.
- Master-slot loading bug, plugin search, then Metal canvas, interface styles, audio workgroups.
