# Our DAW — plan on the Pro Wave base

> Exported from the claude.ai project "Audio Software Development" (`claude/OUR-DAW-PLAN.md`,
> written 2026-11-20). Status as of that date; `HANDOFF.md` at the repo root is the live status.

Decided 2026-11-20 (Traven): **Pro Wave is the base** ("feels a lot smoother off the bat than ML Studio", but early).
ML Studio (branch `our-daw`) stays as a parts bin; its audit is `claude/OUR-DAW-PERF-AUDIT.md`.

- Code: crimsonlee3/prismroll, branch **`pro-wave`** (from fabox-os/Pro-Wave `ce5bdc5`, 0.3.0, GPL-3.0).
- Mac build: GitHub Actions on every push → `builds/pro-wave` → `ProWave-macOS-arm64.zip` (ad-hoc signed; right-click > Open).
- Pro Wave today: egui (GPU-drawn), Logic look and workflow, lock-free engine, Logic-style stock instruments/effects,
  AU/VST3/CLAP **effects** (each plugin in its own process on Mac, own windows), automation, sends, bounce,
  imports: MIDI, MusicXML, GarageBand, Hydrogen, SFZ/EXS/SF2, REX, Guitar Pro, a small .logicx reader.
  The effects picker already has a search box.

## Order of work (status: 🟢 Traven heard/saw it · 🟡 built, not confirmed · 🔵 in progress · 🔴 not started)
1. 🟢 **Instrument plugins — Audio Units (Pro Wave build 2, 2026-11-20).** Traven 2026-11-20: "it's working,
   definitely smoother; we still need a lot of the core functionality built in." Notes travel to the plugin's own
   process in shared memory; AU instruments (`aumu`) get them via `MusicDeviceMIDIEvent` at their frame; the engine
   plays the plugin's 128-frame block one block late (2.7 ms at 48 kHz). Instrument slot: searchable menu by maker,
   Show Plug-in Window (or double-click); saved in projects with the plugin's state.
   🔴 Next: **VST3 and CLAP instruments** (event lists), instrument latency compensation, multi-output instruments.
2. 🔴 **FL Studio .flp import** — port ML Studio's `os-flp` reader (lossless, measured gain laws) and the FL2Logic
   lessons (mvMeter2 pre-gain, channel/fader laws, normalize, mixer routing, automation).
3. 🔴 **Logic .logicx import** — extend `prowave-logicx-import` with our decoded ProjectData (CAP-L captures:
   routing, buses, automation records, plugin slots).
4. 🔴 **Routing:** Logic-style buses/auxes + **sidechain** for plugins; then mixer styles (Logic / Pro Tools /
   Studio One / FL).
5. 🔴 **Channel-strip view** for Traven's most-used plugins (Evertone, noshigeSound, FabFilter, some Waves).
6. 🔴 **Studio One 5.5 .song import**, then DAWproject last.
7. 🟡 **Plugin search:** effects picker (Pro Wave) and instrument menu (build 2) have search.
8. 🔴 **Remote collab** built in (lossless, low latency).
9. 🔴 **Performance:** Apple audio workgroups / all cores, measured against Logic.
10. 🔴 **Interface styles:** Logic / Studio One / FL / Pro Tools / build-your-own, mix and match (Craft Anything may
    help study layouts; own artwork only).
11. 🔴 PrismRoll as a sidebar (piano roll), FL2Logic stays standalone.

## Rules carried over
Never claim it works until Traven hears/sees it · work on copies of his projects · repos and music private ·
deletions only with his OK · every fix gets a guard (test) and a LESSONS-LEARNED line.
Pro Wave rule: every on-screen text needs all 16 translations (`crates/prowave-app/locales/*.txt`) or the tests fail.
