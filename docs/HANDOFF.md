# HANDOFF — Traven's Audio Software Projects (read this first)

_Written 2026-11-02 19:15 KST by Claude (Opus 5.5) for whichever AI picks this up next (another AI while Claude's
usage resets Thursday, or Claude again afterwards). Everything needed to continue seamlessly is here or linked._

---

## 0. Who you're working with and how

- **Traven Lee** — music producer (FL Studio for years, now mixing/finishing in **Logic Pro 11** on a Mac; also has
  **Studio One 5.5**). Runs his software work "like a company" with teams. Not a programmer; no Terminal for him —
  everything ships as a Mac app with a GUI.
- **How he wants updates:** organized, short, color-coded by project/status (🟢 done · 🟡 built/not verified · 🔴 blocked ·
  🙋 waiting on Traven · ⏸️ parked). Explain *why* in plain words, then what to do next. Say exactly what he should check.
- **Hard rules (he set these):**
  1. Never touch his originals (FL projects, samples, Logic projects). Work on copies; outputs go to new folders.
  2. Never claim something works in Logic unless he heard/saw it — say "structurally verified only" otherwise.
  3. Keep repos and music **private**. Never upload his music anywhere else.
  4. Deletions only with his OK; prefer Trash; app "clean" features only touch app-created files, with confirmation.
  5. When closing his Logic project during automation: **Don't Save**.
  6. Every bug fixed = entry in `docs/KNOWN-BUGS.md` + a guard (check that fails loudly) + a line in
     `docs/LESSONS-LEARNED.md`.
  7. His usage is limited: prefer the cheapest step that produces something testable; pause for his test results.
  8. Keep sidebar projects on the Team Board until he drops them.

## 1. Where everything lives

| What | Where |
|---|---|
| Code (private) | GitHub **`crimsonlee3/prismroll`** |
| FL→Logic converter | branch **`fl2logic`** (HEAD `f448cd7`, v1.23) |
| Built Mac app | branch **`builds/fl2logic`** → `out/FL2Logic-v1-macOS.zip` (CI builds on every push to `fl2logic`) |
| Studio One ↔ Logic | branch **`s1-logic`** (`3a98561`, `87f42cb`, `2ed0e19`, `8c08a23`) |
| Mac Space Helper | branch `space-helper` → `builds/space-helper` |
| Analog Lab Bank Installer | branch `al-installer` → `builds/al-installer` |
| PrismRoll (piano roll plugin for Logic, C++/JUCE) | branch `claude/main` @ `f2777af` → `builds/claude-main`; GUI audit `claude/gui-audit` |
| Team status | Claude Project doc **`claude/TEAM-BOARD.md`** (single source of truth) |
| Lessons / bugs | `docs/LESSONS-LEARNED.md` (also project doc `claude/LESSONS-LEARNED.md`), `docs/KNOWN-BUGS.md` (22 entries) |
| Other docs | `docs/S1-LOGIC-PLAN.md` (s1-logic branch), project doc `claude/LEMON-ROUTING-SPEC.md` (Team Lemon) |

**On Traven's Mac** (user `travenlee`):
- Apps delivered to `~/Downloads/` — current: **`FL2Logic-v1.23-macOS.zip`** (keep v1.22 as fallback),
  `AnalogLabBankInstaller-v2-macOS.zip`, `MacSpaceHelper-v3-macOS.zip`. Unzip, right-click → Open first time.
- FL2Logic writes logs to `~/Library/Logs/FL2Logic.log`; settings `~/Library/Application Support/FL2Logic/settings.json`;
  work/cache `~/Library/Caches/FL2Logic/runs/` (failed runs keep only small logs).
- His converted Logic projects: output folder **`/Volumes/Ultimate Powerful/FL Conversions/…logic Projects`**; FL packages
  (FLP + collected samples) in `/Volumes/Ultimate Powerful/FL Conversions/<song>/` and `.zip`.
- External drives (NTFS via NTFS-for-Mac): **Ultimate Powerful** (4.6 TB) and **My Book** (1.9 TB). Old FL projects/samples
  live there (My Book: `KARDEAA IMPORTANT/…`, `Image-Line/FL Studio/…`, `Studio One/Songs` (~100 S1 5.5 songs)).
- Logic **test captures** (ground truth, KEEP): `~/Music/Logic/_captures/` — `CAP-L0…L5` (buses/sends/automation),
  `CAP-PA-ST` (bx_digital V3 + PanMan), plus older `PR-Test QS loaded/oneshot`, `PR-Test AU inserts` in `~/Music/Logic`.

## 2. How to build, test and deliver (the loop)

1. Clone: `git clone -b fl2logic https://github.com/crimsonlee3/prismroll` (private; needs Traven's GitHub access).
2. Code is in `fl-logic-tests/` (pipeline), `app/` (Tk GUI + helper dispatch), `flpack/` (packager),
   `.github/workflows/fl2logic-mac.yml` (macOS-15 runner: Python 3.12, ffmpeg-full with rubberband via dylibbundler,
   PyInstaller onedir `--windowed`, ad-hoc codesign, smoke tests, publishes zip to `builds/fl2logic`).
3. Local test (Linux/mac): Python venv with `lxml numpy chardet attrs packaging varint mido rpp ply` + ffmpeg (with
   rubberband). Run a package:
   `FL2LOGIC_APP=1 FL2LOGIC_WORK=/tmp/runs FL2LOGIC_SAMPLE_RATE=48000 FL2LOGIC_AU_INVENTORY=<au_inventory.json> python fl-logic-tests/test_fl_project.py "<package folder with .flp + Audio/Samples>" --allow-partial --allow-audio-approximation`
   Output: run folder with `<Song>.logicx`, `Conversion Report.txt`, `conversion-checks.json`, `source-geometry-proof.json`.
   `pytest -q fl-logic-tests/tests` → **2 failures are pre-existing** (PyAV probe name; one regex message). Don't add new ones.
4. Push to `fl2logic` → CI builds (~3–5 min) → check `builds/fl2logic` commit message contains your HEAD sha.
5. Deliver to the Mac (if you have Mac access): the zip is ~98 MB; previous sessions split it into 25 MB parts, copied into
   `~/Downloads/_fl2logic_transfer/`, then `cat part_0* > FL2Logic-v1.NN-macOS.zip`, verify sha256, delete parts and the
   oldest zip. If you have no Mac access: tell Traven to download `out/FL2Logic-v1-macOS.zip` from the `builds/fl2logic`
   branch on GitHub (or give him the CI artifact).
6. Version naming is informal (v1.12 … v1.23); bump by one per delivered build and say what changed.

## 3. FL2Logic — how it works (architecture)

`.flp` → **flpack** (finds samples inside-out: project folder → parent → drives; handles `%FLStudioUserData%`, C:\ paths,
FL12 factory data) → package folder + zip → **DawVert** (GPL-3; reads FLP → DAWproject; patched) →
`guarded_source_adapter.repair_intermediate` (rebuilds MIDI/audio geometry from the FLP; stretch/pitch with Rubber Band;
one project sample rate; pre-plugin gain baked into audio) → **daw2logic** (writes `.logicx`; LogicProFormatWriter
reverse-engineered ProjectData; format notes `daw2logic/third_party/LogicProFormatWriter/PROJECTDATA_FORMAT.md`) →
`graft_quick_sampler.py` (own channel strip per track + Quick Sampler per FL sampler channel; guard
`shared_channel_strips`) → **`bus_writer.py`** (real Logic auxes/buses/sends from FL mixer routing) → `au_loader.py`
(inserts Audio Units; plugin state via aupreset plist) with **`settings_rules.py`** (per-brand FL→AU settings) →
Conversion Report (+ bar-1 markers). Key helpers: `plugin_identity.py` (parses FL "Fruity Wrapper" data: product, vendor,
VST2/VST3 state blobs), `plugin_matcher.py` (installed AU scan, exact/edition/version matching, newest version wins,
JUCE/Symbiosis detection), `migration_guardrails.py` (profile: channels, mixer routes/names, plugins), `flp_scan.py`
(readable routing/plugin chain report for one FLP — base for an in-app "Scan FLP" feature).
App mode env: `FL2LOGIC_APP=1`, `FL2LOGIC_WORK`, `FL2LOGIC_AU_INVENTORY`, `FL2LOGIC_SAMPLE_RATE` (48000 default, 44100, auto),
`FL2LOGIC_NO_SETTINGS=1` (turn off settings copying). Progress lines `@@STAGE <pct> <label>`.

## 4. Status (what works / what's open)

🟢 **Verified by Traven in Logic:** packager; batch GUI with progress; conversions of Bigglockz, Bad Things, NOTHING NEW 140,
not waiting 4 u, We limitless, icy_2 (FL21), Insomnia_2 (FL12), Whatever_5, My Sins, **Sad Boi** (after sample-rate fix),
**bAE WAIT** (Purity loads "FM Sticky"); Quick Sampler; own channel strip per track; FL mixer fader levels; automatic AU
loading; 48 kHz setting.

🟡 **Built, NOT yet verified in Logic (Traven to test v1.23 on Sad Boi):**
- v1.20 real buses: 31 auxes named after FL inserts with their plugin chains; tracks output to buses; chains like
  Lead → "sadboi - Lead" → Main Vocals Bus → All Vocals → PRINT → Stereo Out; FX returns → All EFX; bus faders from FL.
  **Only one send per strip** (others listed in the report under "SENDS TO ADD BY HAND"). Master insert plugins not loaded.
- v1.20 gain staging: FL channel-rack volume × playlist clip volume baked into audio (pre-plugin); Logic faders = FL mixer
  faders. (Instrument tracks: channel volume still on fader.)
- v1.21–1.23 plugin settings copied: Waves (`Waves_XPst`), FabFilter same-version (`FabFilterPluginState`), JUCE plugins
  (Valhalla, soothe2, Cableguys, SIR, …: `jucePluginState`), Symbiosis (Purity: `vstdata`), Plugin Alliance (BXCk),
  Soundtoys (WIDGET text), UAD legacy (translator), Eventide, Arturia Analog Lab, Roland ZENOLOGY, Kontakt (6.7 → 8,
  riskiest). Sad Boi: 57 plugins with FL settings.
- Plugins never auto-loaded unless real settings are copied (they crash on an empty preset): ADA Flanger, Purity,
  Plugin Alliance. App button "Plugins to never auto-load…" lets Traven add more.

🙋 **Waiting on Traven:** test v1.23 (checklist §6); which track/bar in "About Last night" stretched to ~4,000 bars (the
file itself has no region > 8 bars — likely a loop/display setting, unresolved); Fruity Send targets in FL (inserts
40/42/44 — inferred).

## 5. Next steps (in priority order) — the "meat and potatoes"

1. **Finish routing:** multiple sends per strip + Logic **automation** (volume/pan from FL automation clips; FL has 10 in
   Sad Boi). Needs 2 more Logic captures: (a) a track with **two** sends to different buses; (b) volume automation on
   **two** tracks (ties automation to its track). Make them in `~/Music/Logic/_captures/` starting from `CAP-L0`
   (method: open, change ONE thing, Save As `CAP-L6`, `CAP-L7`; diff ProjectData records with
   `logicx.projectdata.ProjectData.parse`). Decoded so far (KNOWN-BUGS 18): channel strips form one numbered list;
   output field 0 = Stereo Out, 0x10+N = Bus N; aux input 0x0F+N = Bus N; send = 80-byte record, level byte 0x5a = 0 dB,
   destination 0x21+N. Also: master insert plugins → Stereo Out; Summing Stacks (optional, visual grouping).
2. **More plugin settings:** captures needed — Pro-Q 4 with 2–3 known bands (for Pro-Q 3→4 translator; layouts in
   KNOWN-BUGS 22: Pro-Q 3 = 358 floats, Pro-Q 4 = 600), Kilohearts plugin, UAD BAX EQ, EMT 140. Then **version
   translators** (Pro-Q 2/3 → newest; at least band freq/gain/Q/shape), then Pro-Q 1, Pro-C/Pro-L families.
3. **FL gain plugins** (Fruity Balance/Gain) → Logic Gain plugin; instrument-track channel volume pre-plugin.
4. **808 slides** (FL slide notes are skipped today) → pitch bend or Quick Sampler glide; align with PrismRoll.
5. Stretch fixes (stretch multiplier; Flex + Transpose for pitched clips), Pitch & Time notes file, clip fades,
   Logic **Track Notes** instead of bar-1 markers (needs capture).
6. GUI: **Settings tab** (sample folders + search order, drives to skip, drive-letter mapping, plugin skip list, settings
   copy on/off, substitutes, missing-sample behaviour — list in LESSONS-LEARNED §7); **Scan FLP** feature (from
   `flp_scan.py`); plugin survey across all his FL projects; clean tools (packages / converted projects / per-row
   delete & reconvert → Trash, app-created only, confirm); optional routing view.
7. Sample consolidation helper (old kits / FL12 backup → Image-Line folder); "2 Shots" coverage error; retest
   MovinThrough, 98 shots, MY COME UP, Deep in the soul, listen t your Heart.
8. **Studio One ↔ Logic (Team S1)** after routing lands: Traven has **Studio One 5.5** → no native DAWproject; must write
   `.song` files (zip of XML) for the way back; DAWproject output as a second path for 6.5+/Fender Studio. Prototype
   S1→Logic exists (reads 5.5 songs; Pocket Rocket placed exactly, structurally only). Needs from Traven: Pocket Rocket
   via File → Save To New Folder (with audio), a song with instrument/MIDI tracks, tiny S1 test songs.

## 6. Traven's test checklist for v1.23 (give him this)
Reconvert Sad Boi with v1.23, open in Logic:
1. Opens with no plugin warnings (SPL Attacker Plus / bx_digital used to warn).
2. Mixer shows auxes named like the FL inserts (sadboi - Lead, Main Vocals Bus, All Vocals, PRINT, Melody Bus, All Drums…).
3. Lead vocal path: tracks → sadboi - Lead → Main Vocals Bus → All Vocals → PRINT → Stereo Out, plugins on auxes.
4. Plugin settings match FL: Pro-Q 3 + C1 Gate + DeEsser on the lead aux, Valhalla verbs, UAD 1176/LA-2A, PanMan,
   ZENOLOGY / Analog Lab patches, Kontakt instrument (may ask for library).
5. Levels feel right (compressors on the vocal auxes; gain is now pre-plugin).
Report back: what loads wrong/blank, any warning dialogs (plugin name), anything off-beat/off-key.

## 7. Other projects (status, one line each)
- 🎛️ **Analog Lab Bank Installer** (v2): batch-installs .labx/.mtlx banks + pictures from folders/zip/rar, one password;
  17 banks waiting in `~/Downloads/Analog Lab Banks 2 (not installed yet)` — Traven to run it.
- 🧹 **Mac Space Helper** (v3): scan/clean/move to `Ultimate Powerful/MacBook/`; open items: Acustica **Stagearea 55 GB**
  (change in Aquarius → Settings → Installation, then delete old folder), drone videos 41 GB → `Ultimate Powerful/Videos`
  (Finder ⌘-drag), Downloads installers.
- 🎹 **PrismRoll** 0.1.13 alpha works (drag instrument + sound to Logic); next: one-drag via Apple Loop.
- 🍋 **Team Lemon**: routing UI spec for Michael Lane's Lemon Studio build (GPL); waiting for Michael's YouTube link.
- ⏸️ Sidebars: batch track-label helper, local/cheap AI workflow, Lemon stretch research, ProWave, Organizer, find newer
  Sad Boi mix on Ultimate Powerful / Windows C: (vocal chain IS in Sad boi_2/_3/_3_2 — it was routing that dropped it).

## 8. Tips that save time
- **Learn Logic's format from Logic's own saves** (tiny captures, one change each, or Traven's real projects in
  `~/Music/Logic` — e.g. Dxno ISO 110, 4Krisp, LAX Remix contain many plugin states). Never guess a format: a wrong
  plugin state makes Logic say "reported a problem… unstable".
- FL version quirks: FL12 playlist = 200 lines (newer 500); FL12 "no cut" = 4294967295; some FL21 builds store
  `stretchingtime` as plain integers; only Resample mode couples pitch and speed.
- Logic plays audio at the project rate → one sample rate per project (Quick Sampler samples excepted).
- Logic hosts **AU only** — VST2/VST3 can't load; the matcher finds the AU of the same product (newest version).
- Long Logic GUI automation: Mac screen must be awake/unlocked; computer-use approvals expire after 30 min idle.
- His NTFS drives: no symlinks inside copies, watch Windows-illegal names, copy → verify → delete, always eject.

## 9. Handing back to Claude
Update this file + `claude/TEAM-BOARD.md` with what you changed (branch, commit sha, version delivered, what Traven
verified). Keep KNOWN-BUGS / LESSONS-LEARNED current. Claude will read the Team Board first.
