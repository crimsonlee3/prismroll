# Pro Wave 0.5.1 — what landed, what is left

Written 2026-11-28 after the session that picked up `PRO-WAVE-MAIN-handoff.md`. Branch
`team/logicimport2`, head `273d6e2`, `delivery/main` fast-forwarded and pushed.
Build: `~/Downloads/ProWave-0.5.1-macOS-arm64.zip` (unzipped, `--version` and
`codesign --verify --deep --strict` checked: `Pro Wave 0.5.1`).

Suites at that head: app **1238 passed, 5 ignored**, engine **469 passed, 3 ignored**,
project **15 passed**. Release profile built before packaging.

## Handoff §5, item by item

1. **Bounce/offline render on the new DSP — done.** `engine_sync::tests`:
   `a_bounce_captures_the_master_and_the_new_units_delay_exactly_what_pdc_reports` (FET 76 +
   Tube EQ + Graphic EQ in Linear Phase; the capture ring is byte-identical to the master and
   the impulse comes out within one sample of `latency_of_with`), and
   `delay_compensation_lines_a_clean_track_up_with_the_new_units` (a clean strip waits the
   chain's measured delay, and the two impulses land on one sample).
2. **Q17 disable-unload — done.** `Insert.disabled`; the hosted instance is dropped with its
   state kept; the chain slot is a pass-through; PDC reports 0 for it; the slot menu has
   Disable/Enable Plug-in; a real CLAP plug-in is loaded, disabled (instance gone, state
   kept) and reloaded in the test; the file remembers it.
3. **Q18 instrument power — done.** `Track.instrument_off`, `Command::SetTrackInstrument`;
   off, no notes sound (timeline, keyboard, external) and the player is given up, while the
   strip's effects still run (a delay's tail keeps ringing in a test); the slot has a power
   glyph at its left, the editor is refused with a status reason, and the file remembers it.
4. **Q11 lane height / zoom menu — done.** View menu: Zoom In/Out/To Fit, Bigger/Smaller
   Tracks, Reset Track Heights; the zoom is saved in `appearance.txt` (at most every 750 ms)
   and restored at startup.
5. **Q9 stacks — skipped**, per Traven: "skip Q9 tonight". Nothing touched.
6. **Intel-only AU in the Import Report — done.** `Imported.intel_only`, an "Intel-only
   plug-ins" group after "Different version", one line per insert/instrument.
7. **Real crashing AU fixture — NOT done.** Still needs Apple's AudioUnitSDK vendored into
   `prowave-plugin-host`'s test tree (the installed SDK lacks `AudioComponentPlugInInterface`
   / `AUBase`). The CLAP fixture still proves only the mechanism.
8. **Stem read off the UI thread — done.** Rows appear at once and fill in from a reader
   thread; Import is disabled until every row is in.

## §6 decisions: what was done

1. **Latency truth — not changed** (ours reports the true 42/70 samples). Traven answered
   "i don't understand whats going on with this"; the question needs a plain-English
   explanation before he can decide. Nothing was touched, so projects stay in time.
2. **Tube EQ true null — not started.** He chose "chase it anyway". This is the one open
   piece of research: the −2.2 dB sample null is the all-pass phase of his oversampler. The
   legal route is a black-box one: measure his plug-in's impulse response phase and design a
   matching all-pass (or reproduce his half-band cascade from its measured response), never
   copying JUCE's GPL filter.
3. **Linear-phase cost — keep as is** (his answer). No work.
4. **Missing controls — added, appended** (his answer): Classic VCA ATTACK (0.1–10 ms, log,
   1 ms default) and Console 73 AUTO GAIN (off default). Both in the Advanced drawer.
5. **"Graphic EQ 4 kHz" — it was the Tube EQ**: its High Freq selector offered seven
   positions where his has six, which put every position above 4 kHz one place out. Now his
   six (3/5/8/10/12/16 kHz), with a file migration: `FORMAT_VERSION` is now 5 and
   `PULT_HIGH_FREQ_VERSION` moves old selector values and their automation lanes. **Any
   project saved by 0.5.0 is migrated when 0.5.1 opens it; a 0.5.1 file will not open in
   0.5.0 (newer version).**

## Traps met this session

- The golden-sound test (`the_effects_that_were_not_extended_sound_exactly_as_before`) pins
  every effect at 37 % of each parameter's range, so the Tube EQ's shorter High Freq range
  changed its checksum deliberately; the new value is in the comment with why. Every other
  effect's checksum is untouched.
- Adding a parameter to an analog unit breaks
  `every_parameter_is_either_on_the_faceplate_or_known_to_be_in_the_advanced_drawer` until the
  Advanced drawer drives it. Console 73 got a second drawer row; Classic VCA's ATTACK row
  became a live knob.
- `UiState::new` must read the zoom from `ViewPrefs::load()` (which is defaults under test),
  not from the in-memory global: the global is shared by the whole test process, and a menu
  test that zoomed made every later test start zoomed.
- The rack is process-global: tests that mark or read it must hold
  `hosted_plugins::test_lock()`, now reachable from other modules' tests.
- `cargo test` filters are substring matched; names with `::` are not filters.

## Next session's first moves

1. Run `analog_ab --ref tube_eq` and `--ref fet_76` once against his references (the HF
   change does not touch the A/B configs, but it is the cheap gate).
2. Q9 (his product call) and the latency explanation are the two open asks.
3. The Tube EQ true null (research) and the AU crash fixture (vendoring) are the two open
   pieces of work.
