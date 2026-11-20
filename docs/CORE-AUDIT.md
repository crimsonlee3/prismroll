# Core audit — the one chain that has to work

Traven, 2026-11-20: *"If I can't jump in now and record, produce, mix and master, we are wrong."*

This is that chain, and nothing else matters until each link passes. Every row is a **pass/fail action
in the app**, not a feature name. A row is ✅ only when Traven has done it on his Mac (rule 1).

## How to run this audit

Each step is one sentence he can do in under a minute. Mark a row 🔴 the moment it does not do what
the sentence says — do not continue down the chain, because a broken link hides the next one.

## 1. Open, and get sound out

| # | Action | Pass means | Status |
|---|---|---|---|
| 1.1 | Open Pro Wave, double-click the demo song | window opens, no Gatekeeper block | 🟡 build 8 installed, unconfirmed |
| 1.2 | Press Space | playhead moves, demo song plays | 🔴 unverified |
| 1.3 | Pick the Apollo as output in Settings > Audio | the list shows the device, choosing it does not freeze | 🔴 unverified |
| 1.4 | Press Space again | sound comes out of the Apollo | 🔴 unverified |

## 2. Record

| # | Action | Pass means | Status |
|---|---|---|---|
| 2.1 | Arm an audio track, press Record, sing | a region appears and audio is captured | 🔴 unverified |
| 2.2 | Arm a software-instrument track, play the keyboard | notes are captured | 🔴 unverified |
| 2.3 | Stop, press Play | what was just recorded plays back | 🔴 unverified |
| 2.4 | Record a second take over the same bar | a take folder, not a lost first take | 🔴 unverified |
| 2.5 | Enable monitoring on an armed track | you hear yourself without recording | 🔴 unverified |

## 3. Produce

| # | Action | Pass means | Status |
|---|---|---|---|
| 3.1 | Double-click a region | piano roll opens with its notes | 🔴 unverified |
| 3.2 | Draw a note, drag its length, change velocity | all three edit the note | 🔴 unverified |
| 3.3 | View > Show Step Sequencer on an instrument track | **step grid opens** (wired 2026-11-20, `f5af013`) | 🔴 unverified |
| 3.4 | Load an AU instrument into a track (instrument slot) | its UI opens and it sounds | 🟢 build 2 confirmed |
| 3.5 | Copy a region to another bar, edit the copy | copy is independent, original unchanged | 🔴 unverified |
| 3.6 | Undo twice | both actions are undone | 🔴 unverified |

## 4. Mix

| # | Action | Pass means | Status |
|---|---|---|---|
| 4.1 | Drag a fader on one track | that track's level changes, others do not | 🔴 unverified |
| 4.2 | Pan a track | it moves in the stereo field | 🔴 unverified |
| 4.3 | Send a track to a bus, put a reverb AU on the bus | the send is audible | 🔴 unverified |
| 4.4 | Solo one track, then Mute another | solo/mute behave as expected | 🔴 unverified |
| 4.5 | Load a Channel EQ on a track | the plug-in UI opens, the sound changes | 🔴 unverified |
| 4.6 | Watch the meter while playing | meters move, and match what you hear | 🔴 unverified |

## 5. Master and deliver

| # | Action | Pass means | Status |
|---|---|---|---|
| 5.1 | Put a limiter/compressor on the Stereo Out | it affects the whole mix | 🔴 unverified |
| 5.2 | File > Bounce | a WAV lands on disk and plays elsewhere | 🔴 unverified |
| 5.3 | Export stems / MP3 | **not implemented** (plan item, `mp3` appears only as an import extension) | 🔴 known gap |
| 5.4 | Save the project, quit, reopen | everything comes back | 🟡 AU instruments confirmed saved in build 2 |

## Mechanical audit (run 2026-11-20, every app module)

Every module was checked for three things: does anything call it, does it have tests, do those tests
pass (624 app tests pass locally).

| Finding | Detail |
|---|---|
| **~100 modules, all reachable except one** | `takes.rs` (324 lines, 8 tests) has **no caller anywhere** — the take-folder UI code is unreachable, so "record a second take" cannot work through the interface |
| **Only three tests behind the piano roll** | `piano_roll.rs` is 2,296 lines with **3 tests** — the surface Traven actually uses most is the least guarded |
| **Mixer: 3,162 lines, 11 tests** | faders, pans, sends, buses, groups, VCA all in this file; 11 tests cover none of the audio routing |
| **No integration test exists** | not one test drives project -> record -> edit -> mix -> bounce -> reopen. That is why "it compiles and the units pass" never meant "it works", and why this audit cannot be answered from the test suite either |

## What is verifiable without Traven

- Code that exists but is unreachable (the pattern engine was one; the Logic reader was another).
- Tests, builds, and the app's own screenshots at four window sizes (layout defects are visible:
  at 1024×700 the mixer runs off the right edge and the ruler clips).
- Dead menu entries (`cargo xtask status`: 122 of 180 today).

## Known structural gaps (already evidenced, not guesses)

1. **No stems / MP3 / offline bounce.** WAV bounce exists; the rest is a plan item.
2. **Layout does not reflow below ~1280 px** — mixer and ruler clip.
3. **Features written but unconnected** — pattern engine (now wired), Logic reader (still unwired),
   and an unknown number more; that sweep is the highest-value work in the repo.
4. **Nothing below is proven on real hardware.** Every 🔴 above needs Traven at the Apollo, because
   the sandbox cannot open an audio device.
