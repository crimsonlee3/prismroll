# After 0.5.1 — open work, and what was found

Written 2026-11-28. **Nothing here is shipped**: 0.5.1 in `~/Downloads` is the last build, and
the next build waits on the list at the bottom.

## Landed since 0.5.1 (branch `team/logicimport2`)

| Commit | What |
|---|---|
| `cbbb7dd` | A converted project's ZENOLOGY regions had length 0 (the record's length field after the name is empty in daw2logic saves; the early field has it). Their nine 8-bar patterns now import. `analog_ab`-style dump tool `examples/dump_song`. |
| `d15540f` | Logic 11 Quick Samplers (`MELC` + `.pst`) keep the saved play mode, root key, fine tune and key tracking instead of the importer's guesses. |
| `65b3015` | Q30's last proof: a **real Audio Unit** fixture (AudioUnitSDK vendored under `prowave-plugin-host/tests`) — it plays, and when it aborts mid-block in its own process the host hears dry sound in under 5 ms and reports it. |
| `a770a85` | The Mixer: every strip moves — Bus/Aux and the Stereo Out included — in the project's own strip order, saved with the file; track strips dragged among tracks still move the arrangement. |
| `b320392` | The Import Audio dialog's boxes can be unchecked (they were rebuilt from the stored answers every frame), and the dialog no longer grows/slides under the pointer after opening. |
| `7d253c5` | The tempo field opens **empty** on a double-click (typing is the whole value) and dragging moves in whole BPMs. |

## The Tube EQ "−2.2 dB null" was a measurement bug, not a missing filter

Measured against his installed VST3 (`/tmp/tube_eq/RESULTS.md` has the scripts and numbers):

- `compare_units.py` rendered his plug-in in one `process()` call, which **pedalboard latency-
  compensates** (his side advanced by his reported 6 samples), and compared it to the raw Rust
  render. That 6-sample offset *was* the −2.2 dB.
- Aligned like a host (delay his render by the reported latency): step **−56.5 dB**, sine −12
  **−59.0 dB**, sine −3 **−58.2 dB**, harmonics within 0.01 dB. `audio/stock/compare_units.py`
  now does this alignment; the stale Tube EQ index in `render_tube_eq_settings.py` (10 kHz is
  3 after the six-position change) is fixed too.
- What genuinely remains is HF-only: the two oversamplers differ in **all-pass phase above
  ~8 kHz** (group delay +0.75 samples at 10 kHz, +7.4 at 20 kHz) and our elliptic rolls off
  from 22 kHz where his half-band is flat to 23.5 kHz. Magnitude in band is within 0.01 dB.
  Broadband null is −0.4 dB (noise), 20 Hz–8 kHz −21.7 dB, 20 Hz–4 kHz −38.5 dB.
- A bolt-on delay/all-pass **cannot** fix it (the correction needs a phase advance; no causal
  filter advances), so the only route to a broadband null is redesigning our 4× half-band pair
  to his measured composite — legal (fit to measured magnitude+phase, no JUCE code).
- An attempt was made: his oversampler is JUCE's **polyphase-IIR half-band** (two 2× stages,
  measured GD 6.07 → 11.93 samples, 1 kHz → 20 kHz, where ours goes 6.08 → 19.36). A model of
  that architecture was fitted to the measured ratio of the two small-signal impulse responses
  (`/tmp/tube_eq/hbfit3.py`). The multirate model and the fit did not converge to a usable
  coefficient set in the time available — the 8-parameter allpass pair cannot freely match the
  dispersive phase while keeping the anti-alias magnitude, and the optimisation is
  ill-conditioned at the top octave. **Requires a proper half-band design (elliptic-to-
  allpass decomposition) plus a multirate fit — a dedicated task, not an afternoon.** Until
  then the port keeps its own oversampler and its contract null (−56.5/−59 dB on his signals);
  a broadband null is not claimed.

## The converted project: what matches, and what to ask him

`NOTHING NEW 140` is an FL project converted by daw2logic. Verified on a copy in `/tmp`:

- **Notes and timing are faithful.** All 2461 notes match the converter's own
  `source-geometry-proof.json` pitch for pitch (global histogram identical), and the drum
  channels' bar-9 start matches the source's `start_beats = 32`.
- The drum Quick Samplers are **key-tracked in Logic too** (saved state: mode One Shot, root
  60, key tracking 1 — read from the `.pst` in the project, not guessed), so a key-tracking
  "fix" would *create* a mismatch. Apple's docs say One Shot still transposes by key.
- One real bug did make the project sound harmonically different: the **ZENOLOGY track
  imported with zero-length regions** (fixed in `cbbb7dd`), so a whole pad/chord part was
  silent where Logic plays it. A missing part is heard as "the wrong key" more readily than
  any transposition.
- Beyond that, "in a different key" cannot be the notes: it has to be a **track he can solo**.
  The most likely remaining candidate is the one track whose instrument is substituted —
  **Omnisphere is not installed as an AU, so it plays our default synth**; the other synths
  load their AUs with the saved state. Ask which solo sounds wrong, in Logic vs Pro Wave, and
  compare that track alone.
- The ignored `PW_REAL_LOGICX` acceptance check now audits every imported region on any real
  project (no notes without a span, no empty region, no missing sample, the AU state is a
  plist). Run over **all 40 projects** in `~/Music/Logic`: every one imports, and not a single
  region comes back with a zero span (the failure mode the ZENOLOGY bug produced). The
  projects that report zero MIDI regions are audio-only or empty sessions, spot-checked by
  hand. That audit is the regression test for the bug above.

## "MIDI patterns turned into WAV"

Not reproduced. In both projects on this Mac, every MIDI region in the `.logicx` imports as a
MIDI region and every audio region as audio; the tracks he may mean (`Pattern 1
(consolidated)`, `Pattern 1 80bpm`, `ElectraX #4/#3` in the Bigglockz test) hold **audio
regions in the `.logicx` itself**, created by the converter. Needs one concrete example:
project, track name, and what he expected there.

## An Audio Unit that will not start: the entitlement, not the host

**Resolved 2026-11-30.** Every third-party AU failed to instantiate with `-3000`
(`invalidComponentID`) — including our own NullLab components — while Apple's AUs loaded. That
was not a wedged system host (a restart changed nothing): since macOS 15/26 the system's
plug-in host refuses to instantiate a third-party AU into a process that does not declare it
may host Audio Units. Signing the process with
`com.apple.security.temporary-exception.audio-unit-host` makes every one of them load; a probe
signed with it instantiated NullLab, Arturia Analog Lab V, Kontakt 8 and ZENOLOGY, and Pro
Wave's own loader (`prowave_plugin_host::load`) then loaded Analog Lab V (446 parameters) and
Kontakt 8 (2049 parameters) and processed a block.

That is what "none of the plug-ins are doing anything" was: the whole shipped build was signed
without the entitlement, so **every hosted insert and instrument failed and passed the sound
through**. `dist/macos/prowave.entitlements` and the packaging recipe now carry it; a build is
needed for it to take effect.

Two consequences:

- The host now says which case it is instead of "refused", so the next project that opens
  with a silent synth points at the cause.
- The product still needs the **out-of-process fallback**: when `AudioComponentInstanceNew`
  answers `-3000`, call `AudioComponentInstantiate` (load out of process), pump the run loop
  for the callback and use that instance (with a bounded timeout). That is what makes
  sandboxed AUs — Arturia, Roland Cloud, UADx, i.e. three of the instruments in NOTHING NEW —
  work on a healthy machine, where this Mac cannot currently prove it.

- Registering the bundle ourselves (dlopen + `AudioComponentRegister` with the SandboxSafe
  flag, the trick that makes the AU fixture load) does not get around it either: the component
  is registered, and `AudioComponentInstanceNew` still answers `-3000`. The entitlement is the
  switch.

This is also why a converted project "sounded different / in a different key": Analog Lab V
and ZENOLOGY never started, so only the Quick Sampler drums and the audio loops played, and
none of the insert chains (compressors, saturators) processed anything. With the entitlement
the instruments and inserts load with their saved state, which the acceptance test verifies
(`load_state` on the saved `aupreset`).

## Still open

1. The Tube EQ broadband null (redesign our 4× half-band to his measured response) — the
   only open DSP item from §6.
2. The `nothing new` key question: one solo A/B (above).
3. The MIDI→WAV example (above).
4. The two open product asks from the handoff: **Q9 stacks** and the **latency explanation**.
5. Q11's lane zoom and the mixer order are in; nothing else from the queue is open.
