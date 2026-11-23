# Everything Traven has asked for, and its real state

Kept by the PMO. Traven: "I asked a bunch of issues earlier and I don't know if all those got done."
This is the answer, item by item. ✅ shipped (in an installed build) · 🔵 a team is on it now ·
⏸ parked by Traven · ❌ not started. "Shipped" means in a build, not "confirmed on his machine" —
anything he has not confirmed is marked *(unconfirmed)*.

Updated 2026-11-22 01:05, build 38 installed (`6346894`).

## Recording, playback, the DAW itself
| Ask | State |
|---|---|
| Record from the microphone | ⏸ fix + diagnostic in build 38 *(still failing for him; parked)* |
| CPU use close to Logic | ❌ performance programme not started (one-core DSP graph, no live-track buffer, no audio workgroups, no silence-skip, no freeze) |
| "Disk too slow: 5 underruns" on an imported project | ❌ unmeasured |
| Typing a BPM replaces the old value | ✅ build 38 |
| Loop/cycle easier: arrows, one-drag loop, visible highlight | 🔵 team `gui` |
| Smart Tool visible on audio / step-sequencer regions (handles drawn on hover, proper cursors, findable zones) | 🔵 team `gui` (severity A) |
| Main toolbar structural overhaul | ❌ |
| Mixer reflow below ~1280 px; mixer/inspector row overlaps | ❌ (fold into `gui` audit) |
| Offline bounce, MP3, stems | ❌ |

## Third-party plug-ins
| Ask | State |
|---|---|
| Plug-in GUIs open (in-process hosting, like Logic) | ✅ build 31+ |
| Closing a plug-in window lets you reopen it | ✅ build 34 *(unconfirmed)* |
| noshige plug-ins use the GPU | ✅ confirmed by Traven (1024-sample blocks) |
| GR bar not pinned at full scale on load | ✅ build 33 |
| GR shows for third-party compressors | ✅ build 34 reads the live meter *(unconfirmed)* |
| Logic projects restore their plug-ins | ❌ (reader has no AU list yet) |

## Stock plug-ins — look
| Ask | State |
|---|---|
| Look exactly like Claude's mockups | ✅ chrome and layout (build 34+); **polish/fonts** 🔵 `gui` (Inter + JetBrains Mono were never bundled — main reason it looks cheap) |
| Whole-DAW dark mode; black palette with coloured mixer as an option | ❌ ticket F |
| GUI audit of every window, TrueMIDI first | 🔵 team `gui` |
| Quick Sampler window overhaul | ❌ ticket G |

## Stock plug-ins — EQ
| Ask | State |
|---|---|
| Analyzer, draggable nodes, click to add a band, Sketch | ✅ build 35–37 |
| One EQ — drop Multi-Band EQ | 🔵 team `eq` |
| Starts empty like Pro-Q, feels like Pro-Q | 🔵 team `eq` (+ `research` measuring Pro-Q 4) |
| Dynamic bands fixed and simple | 🔵 team `eq` — top priority of that branch |
| Boost/cut beyond ±18 dB | 🔵 team `eq` — ±30 dB (Pro-Q 4's range), with automation migration |
| Per-band stereo placement | ❌ ticket A |

## Stock plug-ins — compressor and meters
| Ask | State |
|---|---|
| −88.5 dB GR shown with no audio | 🔵 team `dynamics` |
| Only the red lines go; everything else stays | 🔵 team `dynamics` |
| Cap at 25–30 dB | 🔵 team `dynamics` |
| GR meters slower, readable | 🔵 team `dynamics` |
| Three meter boxes aligned, GR beside its needle | 🔵 team `dynamics` |
| Things to add (Pro-C class) | 🔵 `dynamics` gap list + cheap items |
| Limiter oversampling | ❌ ticket B (pinned: ship with residual documented) |

## Stock plug-ins — delay, modulation, others
| Ask | State |
|---|---|
| Oversampling as a selector, not a knob: Off/2×/4×/8×/16× | ✅ build 38 |
| Tape Delay tempo sync | ✅ build 38 (1/1 clamps below ≈88 BPM — your call) |
| Delay echoes animated across the stereo field | 🔵 team `motion` |
| Chorus/phaser that visibly move | 🔵 team `motion` |
| Display shows what the effect does to the sound | 🔵 team `motion` |
| Filter type as a dropdown | 🔵 team `gui` |
| Fill out the stock menus (names pinned) | ❌ ticket E |
| Synth window, De-esser | ❌ (ticket E batch 1) |

## Instruments, piano roll, imports
| Ask | State |
|---|---|
| Quick Sampler as a pickable instrument, with a window | ✅ build 26–28 |
| Auto Sampler overhaul (core done, window not on the design system) | 🔵 queued: team `autosampler` |
| Quick Sampler filter | ❌ (engine has no filter stage; ticket G) |
| Mute tool in the piano roll | ✅ build 21 |
| Piano roll: ghost notes, per-note pan/release/fine pitch, Stamp, key/scale boxes | ❌ |
| TrueMIDI Record button | ✅ build 21 |
| File browser remembers its folder; deep paths readable | ✅ build 24 |
| Open Logic projects (with audio) | ✅ build 22 |
| Open FL projects | ✅ via FL2Logic → `.logicx` |

## Parked by Traven, decided by the PMO
Names pinned; limiter oversampling ships documented; Amp Room family style; installs after green +
inspected renders; Anthropic models now in use for the teams.
