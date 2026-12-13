# Black Mode v3: UI handoff (Claude → DeepSeek / next session)

Updated 2026-12-13 19:25 KST. Branch: **`team/blackmode-v3`**. Latest commit: "Black Mode fixes from Traven's 18:44 list…" (7727cd4).

## 0. Status at a glance
- 🟡 **The test build is on Traven's Mac** at `~/Downloads/ProWave-BlackMode-v3/Pro Wave.app`, but nobody has seen it running there yet.
  - The first build closed straight away. That's fixed (see §4), but the fix hasn't been confirmed on his Mac yet.
  - **Ask Traven if it opens.** If it doesn't, read `~/Library/Logs/ProWave/slint-start.log` (needs his folder grant) or `~/Library/Logs/DiagnosticReports/prowave-*.ips` (read access already granted).
- 🟢 **CI builds it for him automatically.** Every push to `team/blackmode-v3` runs `.github/workflows/blackmode-v3-mac.yml`, which builds with `--features slint-ui` and publishes `ProWave-BlackMode-v3-macOS-arm64.zip` to the `builds/blackmode-v3` branch. That takes about 6 minutes.
- 🟡 **Mixer:** it now looks very close to Gemini's mixer board. Only checked in Linux/Xvfb pictures so far.
- 🔴 **The arrange window and piano roll are still egui.** They've only been recoloured. Traven wants them **rebuilt fully in Slint, 1:1 with the mockups**. That's the next job.

## 0b. Round 2: Traven's 18:44 list (2026-12-13)
Each item is checked in Xvfb pictures or by driving it with xdotool. None of it is seen on his Mac yet, so it's 🟡 until he has.

- **Smoothness / drags dropping / knobs jumping**
  - Cause: the 16 ms timer handed Slint a **new model** for every strip's inserts and sends, every frame, and a brand-new model for the inspector strips. Slint rebuilt the plates and knobs each tick, which cut drags off half-way.
  - Fix: `strip_update()` / `same_rows()` in `slint_ui.rs` keep the old inner models when the rows are unchanged, and only write a strip that changed. `insp` is now one persistent `VecModel`.
  - Verified: a fader drag tracks (-3.2 → -26.5) and the send knob moves.
- **Engine:** cherry-picked DeepSeek's garbage-ring fix (`e56edbc`, 32 → 512) so a busy project stops rejecting commands.
- **"Knobs move other knobs"**
  - The master strip's index (-1) went through `max(0)` and hit **track 0**. Now `ti()` maps a negative index to no track.
  - Verified: a Kardeaa face's GAIN drag moved only GAIN.
- **Inserts up to 50, Studio One style**
  - 3 slots show and the rest scroll: wheel or trackpad, plus a thin drag bar on the right and a "+N" count of what's below.
  - The "+" slot follows the last insert, and adding one scrolls to it.
  - Test switch: `PROWAVE_SLINT_MANY=50`.
- **COMP | EQ:** one segmented pill split down the middle, with each half's dot and label centred, as on the board.
- **Stereo/mono button:** two rings (stereo) or one ring (mono), centred, the same size as M and S.
- **Pan**
  - It worked: drag the goniometer sideways, use the wheel, or double-click to centre. But there was no visible feedback.
  - Hovering or dragging the scope now turns the readout into "Pan C / L32 / R32", in green.
- **Inspector**
  - The Library and Inspector never received the pointer: `embed::hit_rects` left out `lay.side`. Added, minus the Slint strip rectangle.
  - Region and Track now collapse, and Library categories open. A click anywhere on the Track bar toggles it.
- **Inspector strips:** a new `compact` mode of `Strip`, after Gemini's arrange board:
  - small-caps EQ / AUDIO FX / SENDS labels
  - an EQ thumbnail
  - plates with their names under them
  - small send knobs
  - M | S only
  - no input, COMP | EQ, or Read | Group rows
- **Plug-in windows**
  - Every window opened after the main one is its **child**: `child_hook` sets `with_parent_window` (feature `unstable-winit-030`). On the Mac that means it floats over Pro Wave, moves with it, stays in its full-screen Space, and never hides behind it.
  - Kardeaa faces open **centred over the main window**, at **one picture pixel per screen pixel** (sharp on Retina: about 700 pt for a 1400 px plate), capped at 75% of the window.
  - The **shape is locked** in the timer, so no dark side bars.
  - Stock (egui) effect windows were already drawn inside the main window. Verified that the mixer still works while one is open.
  - Escape hatch: `PROWAVE_NO_CHILD_WINDOWS=1`.
- **Still open**
  - the fader scale in the narrow inspector strips (the board has one)
  - the send knob's cyan ring at level 0 (the board always shows it)
  - arrange and piano roll still egui (see §3)

## 1. What Traven wants (his words, 2026-12-13)
- The UI has to look **"95% like Gemini's"** mockups. It can differ only where our wiring needs something extra.
- Use the **highest-quality renderer**: Skia, once it can run (see §4).
- Every control must actually work. Nothing faked: the goniometer shows only measured data.
- **Pro Wave starts with an empty project.** No demo, nothing playing.
- Plug-in inserts show **picture faceplates**, not text.
- The source of truth is Google Drive › the Pro Wave rack folder (id `1AkphF9M5w5g-Hackoi0BXysbMKNSe_pr`). The files that matter:
  - `ProWave_BlackMode_Slint_UI_Pack_v3.zip`: the pack. Its `.slint` files, README and layout.json are copied into the repo at `crates/prowave-app/ui/slint/blackmode_v3/`.
  - `reference_mockups/ProWave_BlackMode_{Arrange_Inspector,Mixer,FL_Logic_PianoRoll}.png`, all 1344×756. These are the targets.
  - `Mini_Faceplates_4x/`: Gemini's 1104×240 minis for 18 Kardeaa units plus 19 stock effects.
  - `Stock_Plugin_Screenshots_for_Minis/`: our stock plug-in windows, plus `GEMINI-MINI-FACEPLATE-SPEC.txt`, the size spec for Gemini.

## 2. What's done on the branch
- **Palette:** `Black` is now **"Black Mode"** (`palette.rs`), with colours **measured off the mockups** for higher contrast:
  - app #111419, panel #21242B, ctrl #333741, text #F5F7FA, accent #2563EB.
  - Slint uses radius 6 and gutter 6 for it.
  - `overlay_layout()` reads the gutter from Theme and assumes a top bar 54 px tall.
- **Top bar** (`main.slint`: `TBtn`, `Pod`, `MasterLevel`, `GPill`):
  - workspace pods
  - transport: blue Play, red Rec, purple Cycle, 1234, metronome
  - the egui LCD slot
  - the master slider bound to the Stereo Out strip
  - in Full mixer view, the mixer's global pills (Mute All, Solo All, Bypass, Disable, Stereo Field, Groups) move onto this bar
- **Mixer strip** (`Strip` in `main.slint`). Every callback is unchanged.
  - **Input header:** a click picks the input; a right-click opens Setting; the "A" is Auto Gain.
  - **COMP | EQ** pills, each with a lit dot.
  - **Inserts:** 3 slots in a 4.6:1 shape. Pictures come from `img/blackmode/mini_faceplates/` (Kardeaa, face 1..19) and `img/blackmode/mini_stock/` (stock effects, face 100+n where n is the effect's place in `FxKind::ALL`). `plug_face()` in `slint_ui.rs` picks the face. An empty slot shows a recess with "+". Right-click a slot for: Bypass, Disable, Remove, Move up, Move down, Add insert.
  - **Channel EQ** plate.
  - **Sends:** the bus pill plus the pack's knob with a cyan value ring.
  - **Read | Group.**
  - **Goniometer:** the pack's housing, drawn from data only (pan, measured width, energy). It shows nothing when the track is silent.
  - **Readout** "-3.2 | 0.0".
  - **Fader:** the scale is evenly spaced like the mockup (`f2u`/`u2f` map between scale and fader value), with an upright slate cap and a cyan line.
  - **Meters:** GR | L | R as three slim bars.
  - **Buttons:** link (stereo/mono), M, S.
  - **Name plate:** full colour. Double-click renames, drag reorders, F freezes, right-click picks the **output**.
  - The strip pitch widens to fit, between 166 and 194 px. A narrow mode is used for the inspector's pair of strips.
- **Full** button on the mixer header: the mixer covers the whole body and the egui tracks area is hidden.
- **Startup:** an empty project. `PROWAVE_DEMO=1` opens the demo, which is what the pictures use.
- **egui stop-gap restyle**, Black Mode only:
  - solid regions with white names
  - track icons with no tile
  - green level fill on the track volume sliders
  - pill notes in mint → cyan → amber
  - teal velocity lollipops
- **Build fixes:**
  - `prowave-plugin-host`: `mod au` is macOS-only.
  - Linux `fontique` dlopen feature.
  - `Cargo.lock`: bindgen 0.73.2 is pinned to syn 2, which the Skia build needs.

## 3. Next, in order
1. **Confirm the build opens on Traven's Mac.** Then fix whatever he reports.
2. **Rebuild the arrange window in Slint**, 1:1 with `ProWave_BlackMode_Arrange_Inspector.png`:
   - 86 px track rows: icon, name, M S R I, a green mini fader, a meter.
   - Solid colour regions with a bright header and a light-tint waveform.
   - The action bar: Undo, Redo, New, Create Marker, Capture Recording | Zoom In / Out / Fit | Snap.
   - The inspector on the left: Region, then Track, then the two strips.
   - Start from the round-3 `TrackHeader`/`Lane` in `main.slint`. Their region callbacks (select, move, trim, fade) are already wired in `slint_ui.rs`.
   - Port the logic from `tracks_area.rs`. Keep the egui version until the Slint one does everything.
3. **Rebuild the piano roll in Slint** from `blackmode_v3/PianoRoll.slint` and the piano-roll mockup:
   - Logic's quantize panel on the left.
   - FL's tool strip, using the sprites in `img/blackmode/piano_roll/`.
   - Pill notes with their names, ghost notes, and the lollipop velocity lane.
   - The logic is in `piano_roll.rs`.
4. **Rebuild the LCD in Slint.**
5. Once no egui is drawn in the main window: make **Skia the default** (`select_renderer()` in `slint_ui.rs`). Also put `--slint-shot` back for full-window pictures.
6. **Polish:**
   - track icons on the mixer name plates (the mockup has them)
   - a real L/R vectorscope inside the goniometer (sample data; `goniometer_preview.png` shows the look)
   - a bottom status bar like the mixer mockup's: "7 Tracks | Stereo | Latency | 48 kHz | Mixer View"
   - two Gemini minis to redo: Noise Gate's "RELEAS" label is cut off, and Colour Verb's last label reads just "W"

## 4. The renderer: important
- `slint` is built with `renderer-skia`, `renderer-skia-opengl` and `renderer-femtovg`.
- **The default is FemtoVG** (`select_renderer()`).
  - Reason: the egui layer draws into the renderer's OpenGL context (`egui_glow`, rendering notifier).
  - With Skia, that corrupts the next frame or stops the window with "flush failed". That's what closed Traven's first build.
- `PROWAVE_RENDERER=skia` (or `femtovg`) forces one for testing.
- If the window stops within 20 s, the app re-launches itself once on Skia.
- Every launch writes the chosen renderer and any error or panic to `~/Library/Logs/ProWave/slint-start.log` (on Linux: `~/.cache/prowave/slint-start.log`).

## 5. How to look at it (no Mac needed)
- Linux build: `cargo build -p prowave-app --features slint-ui`.
  - Needs `libfontconfig1-dev`, `libxkbcommon-dev`, `libudev-dev` and `libasound2-dev`.
  - Skia's prebuilt binaries download from GitHub during the build.
- Take a picture with Xvfb plus `import`:
  ```sh
  Xvfb :77 -screen 0 1344x782x24 &
  PROWAVE_DEMO=1 PROWAVE_PALETTE=black DISPLAY=:77 target/debug/prowave --slint &
  sleep 25
  DISPLAY=:77 import -window root out.png
  ```
  The debug build is slow to start, so give it 20–30 s.
- Picture switches:
  - `PROWAVE_SLINT_MIXER_FULL=1`: the mixer board.
  - `PROWAVE_SLINT_KARDEAA=1`: every track gets 3 Kardeaa units.
  - `PROWAVE_SLINT_INSERT=<n>` plus `PROWAVE_SLINT_FX=0:0`: opens stock effect n's window.
  - `PROWAVE_SLINT_DOCK=1`: the editors.
- **Always compare against the mockup at 1344×756, side by side.** Crop the same region from both and check them against each other. That's how the mixer got close.

## 6. Rules
- Don't claim Traven has seen or heard anything he hasn't.
- Push or merge only when he says so. He OK'd pushes to `team/blackmode-v3`. Never touch `pro-wave` or `builds/pro-wave`.
- Our own art only. **No original product names on panels.** The KA-76LN mini said "1176LN", and we fixed it to "KA-76LN". Gemini's 4x folder copy still says "1176LN"; keep the repo's fixed copy.
- Don't delete files without his OK.
- Report status with 🟢 done, 🟡 built but unverified, 🔴 blocked, 🙋 waiting on Traven.
