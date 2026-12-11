# Pro Wave — handoff to DeepSeek (from Claude, 2026-12-11)

Traven is moving day-to-day work to DeepSeek. This file is the full state: where Pro Wave is,
what landed, what is open, the engine work, and the new Kardeaa plug-in faces (with the
method, as a skill, so you can repeat it on new plug-ins and later on synthesizers).

## 0. Rules that stay in force
- Work in worktrees under `~/Documents/deepseek-harness/default-workspace`. Claude's line is
  `pw-slint` on branch `team/slint` (the live UI line). Don't touch `pw-logicimport2`,
  `pw-delivery` unless you own it; merge into `delivery/main` only when Traven wants a build.
- Builds Traven tests go to `~/Downloads/Pro Wave 0.5.X.app` (version bump only for a build).
  Terminal: `cd ~/Documents/deepseek-harness/default-workspace && bash ./claude-slint.sh 2>&1 | tee claude-logs/build-latest.txt`
- Cargo rewrites `Cargo.lock` on every build; commit it only with a version bump.
- i18n is enforced by a test: every new `tr("…")` needs a line in all 16 `crates/prowave-app/locales/*`.
- No allocation, lock, log, file I/O or panic on the audio thread. The UI never touches the
  engine directly — it sends `Command`s (`engine_sync.rs`, `StateReader`, `Shared`).
- Measure, don't guess. Every claim carries a command output or a number.
- The git object dir has no delete permission from the sandbox: git leaves `*.lock` files;
  move them aside (`mv .git/index.lock .git/stale-index-lock-$(date +%s)`), never under refs.

## 1. Where Pro Wave is (team/slint)
Latest: `23061b8` Cargo.lock for 0.5.27 — **0.5.27 is built and installed** (`~/Downloads/Pro Wave 0.5.27.app`).
| Commit | What |
|---|---|
| `25fc915` | Timing measurement tools: `PROWAVE_BENCH_CAPTURE=<file>` (raw master output) and `track_delay=` lines (per-track PDC + every hosted plug-in's latency) in `--bench-song`; `note_times`, `region_notes` examples; `tools/timing/onsets.py` |
| `d724735` | 0.5.27: Inspector channel strips show in the Slint interface (Library/Inspector are full-height columns beside the dock; the egui inspector no longer paints over the Slint strips) |
| `6c5ca8b` | 0.5.26: **engine return-slot leak fixed** (`Garbage::Empty` for retiring commands that replaced nothing) — 747 "queue full; command dropped" in 35 s → 0. Silent strips sleep (QUIET_FRAMES 16384, SILENCE 1e-7) |
| `d2938fe` | 0.5.25: lighter playback, Logic bus routing, R3 Import Report, inspector strips, loading panel |

Note for the PMO office: your 2026-12-09…11 dailies audit `delivery/main` (0.5.13). The
dropped-command flood you root-caused (GARBAGE_CAPACITY / drain stall) is **fixed on
team/slint in 6c5ca8b** (the leak was retiring commands that returned no garbage slot).
`delivery/main` needs team/slint merged to get it.

## 2. Open engine work (priority order)
1. **My Sins drums off-beat on the Mac** (Quick Sampler drums; audio files are on time).
   Measured in the cloud: render is sample-exact at every buffer (snare sd 0.01 ms, vocal 0
   samples, 128–1024 identical). So the cause is Mac-only — the drum tracks' hosted inserts
   (UAD 1176, Pro-Q 3, H-Comp, L1). Code defects found, not yet fixed:
   - Hosted **instruments get no transport** (`InstrumentWork` has no transport; adapter
     `hosted_plugins.rs ~462` never calls `set_transport`) → ppq 0, not playing.
   - Hosted **effects get the playhead of the callback start**, not of their own 1024-frame
     block (`plugin.rs ~431/438` vs `core.rs:3412`) → synced effects up to a block off.
   - PDC ignores an instrument AU's own reported latency (`instrument_latency`, engine_sync.rs).
   - **Next step**: run on the Mac (0.5.27 has the tools) and analyse:
     ```
     cd ~/Documents/deepseek-harness/default-workspace/claude-logs && PROWAVE_BENCH_SECS=60 PROWAVE_BENCH_CAPTURE=$PWD/mysins.f32 "$HOME/Downloads/Pro Wave 0.5.27.app/Contents/MacOS/"* --bench $PWD/mysins-report.txt --bench-song "$HOME/Music/Logic/My Sins 120 Fmin (2)/My Sins 120 Fmin.logicx"
     python3 tools/timing/onsets.py mysins.f32 notes.tsv "<project>/Media/Samples" 44100 120 "Goated Ass Snare=Goated Ass Snare.wav" "Metronome Perc=Metronome Perc.wav"
     ```
     (`notes.tsv` from `cargo run -p prowave-logicx-import --example note_times -- <project>`.)
     Compare snare vs perc (perc has no hosted inserts) and read `track_delay=` lines.
     Fix only with a failing test first; engine fixes go on `fix/mysins-timing` for review.
2. Virtual Mix Rack crash in AudioUnitRender on a `prowave-ahead` helper thread.
3. Interface CPU (egui frame every 16 ms), per-track CPU meter idea.
4. Import Report (R3) verification on the Mac; My Sins 808 (Quake preset restore) check.
5. CPU parity with Logic (Fondue bench: mean 0.084, p99 0.31, 19 over budget at 240 frames).

## 3. Kardeaa analog suite (side project, ready to integrate)
Traven designs faceplates with Gemini (Nano Banana); 14 units are built as working standalone
faces and approved. Everything is in this commit:
- `tools/faceplate-kit/` — the toolkit (see §4) and `examples/NN.json` (all 14 units, source
  coordinates).
- `crates/prowave-app/assets/kardeaa/` — the app pack: `img/NN_plate.webp` (cropped,
  watermark-cleaned), `img/NN_print.webp` (meter scales + labels drawn in code, 2x, transparent,
  same size ×2 as the plate), `img/NN_glass.webp` (meter glass, over the needles),
  sprites (`knob_*.webp`, `btn_*`, `toggle_*`, `led_*`, `rocker_*`, `needle_*`) and knob
  filmstrips `strip_knob_*.webp` (120 frames, 3° apart from −180°, 16×8 grid of 320 px,
  pivot = frame centre). `units/NN.json` = coordinates **relative to the cropped plate**;
  `units/index.json` = list with plate sizes.
- The 14 standalone pages are rebuilt with `build.py` (they are the reference behaviour).

### Mapping to Pro Wave engine units (engine `analog.rs`, `fx.rs`)
| Face | Engine unit | Notes |
|---|---|---|
| 01 KA-2A+ | Opto 2A | default face for Opto 2A |
| 03 KA-76LN | FET 76 | default FET face |
| 14 KA-76+ | FET 76 → **becomes a second FET unit** (Traven: two FETs, different sounds, later) | |
| 02 K-G Comp | Bus VCA | **default bus comp; the Logic importer maps bus comps to it** (Traven) |
| 07 KA-Bus Comp, 10 KA-4000+ | Bus VCA | alternate faces |
| 05 KA-160 | Classic VCA | default |
| 06 KA-260 VU | Classic VCA ×2 (dual) | |
| 08 KA-EQP-1AM | Tube EQ (Pult EQ) | |
| 04 Red 3, 09 670, 11 3A+, 12 1B, 13 1A | none yet | new engine units |

Every face control the engine lacks, and every engine parameter a face lacks, is listed in
Claude's last report to Traven (copied at the end of this file). Rule: everything must match;
engine-only parameters go in an **Advanced** drawer under the face (input/output trims, Mix,
OverEasy, Drive, Mid/Side, FET "ALL" — or ALL by pressing all four ratio buttons, like the
hardware — plus whatever Logic conversion needs). Every unit gets **AUTO GAIN** (output +=
smoothed GR, τ ≈ 0.6 s), dual units get **stereo LINK** (pairs move together; turning it on
copies L→R), mid/side where it makes sense. Sound is the real job: follow schematics, check
open-source models, measure against references (`analog_ab`), then improve.

### Integration spec (what to build in the app)
Open the face instead of the egui window for analog kinds (`slint_ui.rs`, `on_open_plug`,
before the `s.app.is_some()` egui branch). One generic Slint window `KardeaaWindow`:
- Layers, in plate pixels, all scaled by one zoom (resizable 50–150 %, Fit; keep aspect):
  `NN_plate` → `NN_print` (drawn at plate size) → knobs/switches/LEDs → needles (each in a
  `Rectangle { clip: true; border-radius }` at the meter window) → `NN_glass`.
- Knob: `Image { source: strip; source-clip-x/y/width/height: 320px frame; rotation-angle: rest;
  rotation-origin: centre }`, frame = round((angle+180)/3) mod 120, rest = angle − frame angle.
  Draw size `d`, centre `x,y`. A soft dark radial "contact" ellipse under it (body × d, +3 % down).
- Continuous knob: vertical drag, full sweep ≈ 260 px, Shift = ×0.2, wheel, double-click =
  default; shown angle follows the value with ~30 ms damping. Angle = sweep[0] + (sweep[1] −
  sweep[0]) × (v − min)/(max − min).
- Notched (`type: step`): value = position index; 50 px drag per notch; lean ≤ 2.5° toward the
  next notch; spring k 1900, ζ 0.62 (a slight overshoot); **no sound**.
- `toggle`/`button` (two images, same centre; `group` = one-of-N radio), `led` (lit by rule).
- Meter: needle sprite pivot (519.5, 840) [black] / (520, 831) [white] of 1040, length 741 /
  731; scale = `vu` (angle = sw0 + (sw1−sw0)·(10^(dB/20)/10^(3/20)), GR mode shows −GR dB)
  or `gr` (`zeroLeft` = 0 at the left). VU ballistics τ ≈ 65 ms. GR from
  `EngineSync::gain_reduction(n)[track]` (or `master_fx_meters` on the Stereo Out); input ≈
  output + GR; output from track RMS.
- Param bridge per face: control id → engine param index + value mapping (e.g. KA-2A+ `gain`
  → `idx::opto::GAIN`, `pr` → `PEAK_REDUCTION`, `limit` → `MODE`). Face-only controls keep
  their state in the UI for now (meter selectors, power, auto gain, mode) until the engine has
  them; they must be saved with the insert once they become engine parameters.
- Face per insert: default face per engine unit; alternates (Bus VCA: K-G / KA-Bus / KA-4000+;
  FET: 76LN / 76+; Classic VCA: 160 / 260) chosen in the window header until they are separate
  engine kinds.
- Embed with `include_bytes!` (≈10 MB) and decode with the `image` crate (enable its `webp`
  feature) into `slint::Image::from_rgba8`.

## 4. The skill — turning Gemini faceplates into working faces
(Same as `tools/faceplate-kit/README.md`; it also works for synthesizer panels — add control
types such as sliders/keys with the same measuring approach.)

**Principle: keep Gemini's art exactly; change only what must change.** Asking Gemini for flat,
stripped, "engineering" parts made it look cheap — never again. Gemini's numbers (layout.json)
are wrong; measure everything from the pixels.

Tools (Python 3 + OpenCV + Pillow + NumPy; Node + Playwright for screenshots):
| Step | Command | Check |
|---|---|---|
| 1 Clean each faceplate | `clean_plate.py in.png out.png [--near X,Y] [--shift DX,DY]` | look at the sparkle spot; if the patch copied printing, rerun with a `--shift` |
| 2 Sprites + knob frames | `prep_sprites.py <controls_dir> assets/` | sprite contact sheet; knobs pointing up, centred |
| 3 Where controls are | `register.py plate.png reference_mockup.png reg.png` | mockup→plate = (m − offset)/scale; a guide only |
| 4 Read positions | `ruler.py plate.png view.png [crop] [zoom]` | |
| 5 Dials | `measure.py plate.png ov.png name:x,y,r …` | look at the overlay; if wrong, read 5–10 dots off the ruler view and `fit_ticks.py x,y x,y …` |
| 6 Write `units/NN.json` | see `examples/` | |
| 7 Build + look | `build.py units/NN.json out.html --assets assets` then `node shot.js out.html s.png` | knobs land on min/max, nothing covers labels, meter scale clear of logos |

Lessons that cost time:
- Printed sweeps are often **300° (±150)**, not 270°. Take min/max from the end ticks.
- A knob must turn on its round body's centre; the body must end inside the inner tick ring
  (body r < tick r, with a gap).
- Gemini prints duplicate or garbled values (two "3"s on a ratio, ".2 .2" on release) — use
  the real hardware's values in the notes and send the art back.
- Meter faces must be blank; the scale is drawn in code concentric with the needle pivot;
  the needle is clipped to the window (hides the hub); glass goes on top of the needle.
- Baked knob lighting rotates with the knob — the filmstrip fix keeps the light still
  (`relight_knob.py`: blur the luminance into a light field, rotate only the detail).
- Dual units need LINK; every unit gets AUTO GAIN; METER selector (IN/GR/OUT) where there's a VU.
- Check on a phone-width viewport too; Fit uses height as well (tall 500-series units).

### Gemini prompt (short on purpose)
> Design a photoreal studio-hardware plug-in faceplate in the same style and quality as the
> Kardeaa SA-2A+ you made (brand "Kardeaa Audio Engineering"). Keep your own look; only split
> the files: 1) no watermark/sparkle anywhere; 2) transparent PNG outside the hardware;
> faceplate at 1x and 2x; 3) faceplate with every moving part left off (scales/labels stay);
> 4) each knob/selector its own image, straight on, pointer up, centred on a square canvas;
> each toggle/button state its own image, same canvas; 5) meter faces blank, needle its own
> image pointing up; 6) one assembled reference picture. Unit: … Controls (exactly these): …

## 5. Report to Traven: what doesn't match (face ↔ engine)
- KA-2A+/Opto 2A: face extra Vintage/Standard/Modern, meter IN/GR/OUT, power, auto gain; engine extra Input trim.
- KA-76LN/FET 76: face extra meter GR/+8/+4/OFF, attack OFF, auto gain; engine extra ALL ratio.
- KA-76+/FET 76: face extra Revision A/D/F/G, S-C HPF (7), Blend, 2:1 ratio, Select (GR/OUT/BYPASS/OFF), lamp; engine extra ALL.
- KA-Bus Comp/Bus VCA: ratio 1.5/2/3/4/10 (engine 2/4/10), HPF off+5 freqs (engine on/off 100 Hz), make-up +20 (engine +15), comp in/out, ext SC, transformers, power.
- K-G Comp: as Bus Comp + IN; printed release (.2/.2/.4/.8/1.6/AUTO) is a Gemini error (engine .1/.3/.6/1.2/Auto).
- KA-4000+: as Bus Comp + Series E/D/M, Width, Blend, 6 ratios, make-up +24.
- KA-160/Classic VCA: compression to ∞ (engine 20:1), threshold printed in volts, meter buttons, lamps, power; engine extra OverEasy, Stereo, Input.
- KA-260 VU: dual channels, link, RMS, meters, power; engine extra OverEasy.
- KA-EQP-1AM/Tube EQ: HF 7 steps incl. 4 kHz (engine 6), I/O ±5 (engine ±12), Off/Tube/SS vs engine Off/Stereo/Mid/Side, whole mid band, IN; engine extra Drive, Stereo/Mid/Side.

## 6. Update — 0.5.28 (`50d9379`): the faces are wired in (first pass)
Done (Claude): `src/kardeaa.rs` (face per unit, param bridge `link()`, bypass switch, angles,
filmstrip frames, needle angles), `src/kardeaa_assets.rs` (embedded pack: nine faces),
`ui/slint/fx/kardeaa.slint` (`KardeaaWindow`), and the open/update hooks in `slint_ui.rs`
(`open_kardeaa`, `k_controls_model`, `k_needles_model`, the timer block). Opto 2A → KA-2A+,
FET 76 → KA-76LN, Bus VCA → K-G Comp, Classic VCA → KA-160, Tube EQ → KA-EQP-1AM.
Built in the cloud (profiling, slint-ui); not yet tried on the Mac — first thing to check.
Left for DeepSeek:
1. Try each face in 0.5.28 on the Mac: knobs land on the printed min/max, engine values move,
   needles read GR. Fix any offset in `units/NN.json` (same numbers as the standalone pages).
2. Smoothing/notch spring (currently values jump straight to the angle) — port from engine.html.
3. Face choice per insert (alternates KA-76+, KA-Bus Comp, KA-4000+, KA-260) and save it with
   the insert; Shift-drag fine control; tooltips with values.
4. Face-only controls → engine parameters (see §5), Advanced drawer, AUTO GAIN in the engine,
   stereo LINK / M-S for the dual units; then the five new engine units.
5. Fonts in the print layers are the Linux fallback (rendered in the cloud); re-export with
   `tools/faceplate-kit/export_layers.js` on the Mac to get Futura/Avenir.

## 7. 0.5.28 on the Mac: the faces do NOT open yet (Traven, first test) — fix this first
Built and installed (`~/Downloads/Pro Wave 0.5.28.app`, `eabeb3c`), but opening an Opto 2A /
FET 76 / Bus VCA / Classic VCA / Tube EQ still shows the old egui window. The Kardeaa hook is
only in `on_open_plug` (`slint_ui.rs` ~3044, before the egui branch), so the window Traven
sees is opened by another path. Suspects, check in this order:
1. The egui mixer state: `mixer.rs` `open_or_insert` / `apply_insert` set
   `v.fx_window = Some((track, slot))` when an effect is added or changed, and the embedded
   egui app (`fx_ui::show`, run every frame in `run_overlay`) opens its window from that —
   it never goes through `on_open_plug`. Fix: in Slint mode, where the egui frame runs
   (`run_overlay` after `app.frame_ui`), take `app.ui.mixer.fx_window`; if that insert's kind
   has `kardeaa::default_face`, clear it and open the Kardeaa window instead (same code as the
   `on_open_plug` branch; move it into a helper both call).
2. Detached egui windows (`open_egui_window` with `EguiKind::Fx`, ~5648/5739) — same check.
3. The Slint strip's slot click may raise `insert-menu` rather than `open-plug`; confirm with a
   log line in both callbacks.
Add a test that adding each analog kind and opening it yields a `KardeaaWindow`
(not `mixer.fx_window`). Also: the build warns that `rotation-angle` is deprecated in Slint
1.19 — use `transform-rotation` in `ui/slint/fx/kardeaa.slint`.

## 8. Traven's notes after mixing in 0.5.29 (2026-12-12) — task list for DeepSeek
Claude's last change (uncommitted build-check needed): `slint_ui.rs` face update loop now writes
only changed rows (needles quantised to 0.25°). Before, every open face rewrote every control
and needle each frame → full-rate repaints → the CPU spike Traven hit. **Build and verify first.**

P1 — do now
1. **CPU with faces open**: verify the fix above (Activity Monitor / `--bench` with 3 faces open).
   Then: decode face images once and cache them app-wide (today each open decodes again);
   make sure the glide/spring timer (0.5.29) only runs while something is moving.
2. **KA-EQP-1AM: only INPUT/OUTPUT seem to do anything.** Check the face→param path for
   `lfb lfa hfb hfa bw lf hf asel tube` (`kardeaa::link("08", …)`) reaches the insert and
   `sync_effects`; check Mode is not Off; then render the Tube EQ with LOW BOOST 10 @ 60 Hz
   and HIGH BOOST 10 @ 10 kHz and measure the response (expect several dB). Also audit the
   other EQs (Console EQ, Graphic EQ) the same way — Traven hears little change.
3. **AUTO GAIN on every face**: click → 3-second countdown shown on the face (label/lamp blinks
   3-2-1) → measure input RMS and output RMS over those 3 s → set output gain so output =
   input (clamp ±24 dB) → hold. Needs per-insert in/out level taps in the engine (like
   `fx_input` for Space Designer). An automatic output-gain mode can come later.
4. **Faces as their own plug-ins**: in the plug-in picker, Dynamics lists every Kardeaa
   compressor (KA-2A+, KA-76LN, KA-76+, K-G Comp, KA-Bus Comp, KA-4000+, KA-160, KA-260 VU) and
   EQ lists KA-EQP-1AM, each its own entry; the Compressor module's model drop-down offers them
   too. Save the face with the insert (`InsertDoc.face`), so alternates survive reload.
   Importer default for bus comps: K-G Comp; two FET units (76LN, 76+) with different sounds later.

P2 — usability
5. Plug-in windows get lost behind the main window: keep them above it (owner/parent window or
   always-on-top while the app is active) and bring an already-open one to front on click.
6. Inspector: Region/Track sections collapsible; the channel strips must fit the height
   (pan/stereo field always visible) — shrink or collapse sections instead of scrolling.
7. File import: multi-select in the open dialog (rfd `pick_files`); use the R3 import look.
8. Menus QC: Recording and Project settings move into Pro Wave ▸ Settings; review every menu.

P3 — sound (pull schematics; tune by measurement, then by ear)
9. Gain staging for all analog units: 0 VU = −18 dBFS (+4 dBu nominal). Traven gets
   distortion early on FET 76 and Opto 2A — check each unit's drive at −18 dBFS input.
10. KA-160 / Classic VCA: at ∞ the snare transient must choke; GR must climb fast as
    COMPRESSION goes up (dbx 160 feed-forward RMS detector, true ∞:1 and beyond).
11. FET 76: faster and grabbier on transients (attack 20–800 µs), cleaner at sane levels.
12. Opto 2A: hold the waveform; program-dependent T4 release — fast first stage (~60 ms) then a
    slow tail (1–15 s) that gets longer with more/longer reduction.
Bus comps sound right to Traven — leave them.
