# Morning handoff — 0.4.3 is installed

`/Applications/Pro Wave.app`, **0.4.3**, built from `delivery/main` at `056266d`, signed, smoke-tested
(import of a `test 3` copy, Import Report drawn). Suites at that tree: **app 1202 passed, 0 failed,
5 ignored**, engine 449, project 15. The two order-dependent tests are gone (five consecutive parallel
runs plus a serial run).

An instance from before (pid 75444) may still be running; it was left alone because it might hold
unsaved work. Quit it and open the installed app.

## What to try first, in the order that would find trouble fastest

1. **A converted project** (`We limitless (2)` — copy it, never the original). Its Quick Sampler tracks
   (Rim - Glokk, Kick - Artistic, Hihats) should now load with their samples, and the report should say
   "no plug-in inserts in this project" rather than `0 matched, 0 unmatched`.
2. **The leaked sound**: drop a wav, delete the track, File ▸ New. It should be silent. If it is not,
   check whether two Pro Wave instances are open before anything else.
3. **Import questions**: a 44.1 kHz file into a 48 kHz project asks about sample-rate conversion (and
   about stretching when a tempo is detected); "Don't ask again" is remembered and can be turned back
   on in Project Settings › General.
4. **Freeze**: select a track with a heavy instrument, **⇧⌘F**. The strip shows F, the plug-ins dim and
   stop answering, and it plays its rendered file. ⌥⌘F thaws. It refuses Sampler, Drum Machine and
   audio tracks with the reason on the strip.
5. **Mixer**: Solo All / Mute All in the toolbar; the Stereo Out footer switches the whole mix to mono;
   Output on a track opens a bus menu (Option-click navigates); 50 inserts and 200 buses both scroll.
6. **Drag**: several files from the browser in one gesture; tracks reorder by dragging their headers.
7. **Crash safety**: if the window stops responding for three seconds, the status line says so; if the
   app is killed, the next launch offers the recovered copy as a separate project — it never overwrites
   what you saved.

## Known, and stated rather than hidden

- **A plug-in can still end the session.** Two did tonight: `NUW x64` (SIGSEGV in its JUCE timer thread)
  and `bx_crispytuner` (SIGSEGV in `pthread_mutex_lock`). Audio Units run in-process; the sandbox that
  CLAP/VST3 already use is not the default for AUs yet. That is the next order (Q30 part 1) and it needs
  a crashing-AU fixture plus a check that Purity and two custom-UI plug-ins still draw their editors
  through the child.
- **The "x64" in those plug-in names is product naming, not architecture.** Measured with `lipo` on his
  machine: `TH5 x64` (Acustica, `aumu TL06 Acst`), `TH8 x64`, `TH5T/TH8T x64`, `HalfTime` (Cableguys,
  `aufx CHT1 Cabl`) and `Scorch2` (Sauceware, `aumu Sc2s Swre`) are **all universal — x86_64 + arm64**,
  in both their AU and VST3 builds. So the Intel-only marking correctly marks none of them, and an earlier
  note here that called them Intel-only was wrong.
- **What actually fails is instantiation, not architecture.** The app logs
  `plugin=TH8 x64 … refused to make the Audio Unit`, i.e. `AudioComponentInstanceNew` returned an error.
  And `NUW x64` — the binary in `TH5.vst3` — is the plug-in that **crashed** the app twice (SIGSEGV in
  `juce::Timer::TimerThread`). `bx_crispytuner` is the other crash. `HalfTime` is the plug-in that was
  retried 1,565 times in 15 s. So the protection that matters for these three is the sandbox, not an
  architecture check.
- **A cycle wrap is gapless** (0 gaps across 13 wraps); **an arbitrary playhead move still costs one
  buffer, 21.3 ms** and is not claimed otherwise.
- **Freeze renders on the UI thread**: freezing a heavy instrument pauses the frame for the render.
- Freeze is refused for Sampler/Drum Machine/audio tracks; reordering does not move a track into or out
  of a stack; TrueMIDI is a window from the View menu, not a button on each strip.

## Still queued

Q23 several knobs at once · Q24 the stem import screen (identify, bulk rename, colour) · Q26 linear
phase for the EQs · Q27 output/input gain and "No input" on the stock units · Q30 part 1 (AUs out of
process, crash notice for AUs, the escape hatch) · the AU arch marking with a measured `plutil` pass.

## Added after the first handoff (0.4.3)

- **Input and Output trims on every stock unit that lacked them** — Channel EQ, Multi-Band EQ, Compressor,
  Multi-Band Compressor, Gate, Limiter, Opto 2A, Bus VCA, Classic VCA, Graphic 560. Appended after each
  unit's old parameters and Auto Gain, so **no saved automation index moved**, and the golden test pins
  them neutral to prove the old sound is byte-identical. Measured: +6 dB of output gain is +6.0 dB on the
  unit's own output. 50 % of the range is 0 dB by design (−20…+20).
- **"No Input"** on the Input slot for stem tracks: the strip is not a record target, its meter stays
  silent, its effects and regions still play, and the choice is saved.
- **A per-plug-in "In-process" switch** in the Plugin Manager (off by default): untick it on a crashing
  plug-in and it runs in its own process, where a crash is named instead of ending the session. The
  window goes through the child; if a plug-in's window needs In-process, the editor says so.
- **Several strips at once**: Cmd-click to select, drag one fader/pan/send and they move by the same
  delta, keeping their offsets, clamping individually, in one undo step.
