# Black Mode v3: UI handoff (Claude → DeepSeek / next session)

Updated 2026-12-13 14:40 KST. Branch: `team/blackmode-v3`.

## What Traven decided (2026-12-13)
- **The source of truth for the whole UI is the v3 pack:** Google Drive › `ProWave_BlackMode_Slint_UI_Pack_v3.zip`.
  - It's copied into the repo at `crates/prowave-app/ui/slint/blackmode_v3/`: the pack's `.slint` files, README and layout.json.
  - Its images are in `crates/prowave-app/ui/slint/img/blackmode/`: the 2x assets, plus `master/`, which holds the full-resolution masters downscaled for the app.
  - The three reference mockups (Arrange_Inspector, Mixer, FL_Logic_PianoRoll) are the visual target. Match them 1:1.
- **Renderer: Skia now.** `slint` is built with `renderer-skia-opengl`.
  - Skia runs over OpenGL, so the egui layer (`egui_glow` in `slint_ui.rs`) still draws while screens are being moved to Slint. This is verified live under Xvfb.
  - Caveat: `--slint-shot`, which uses `take_snapshot`, no longer includes the egui layer. To get a full picture, take a screen capture instead (see "How to look at it" below).
- **The arrange window and piano roll get rebuilt fully in Slint from the v3 components.** Restyling the egui versions is only a stop-gap.
- **Mixer strip: v3 look, keep every feature.** No control loses its wiring.

## Done on this branch (🟡 = built and seen in Linux/Xvfb pictures, but Traven hasn't seen it on his Mac yet)
- 🟡 **The `Black` palette is now "Black Mode"** (`palette.rs`), using the pack's tokens. Slint uses radius 6 and gutter 6 for it.
  - Pick it from the look pill on the top bar.
  - The palette test was updated to match.
- 🟡 **Top bar** (`main.slint`, `TBtn` / `Pod` / `MasterLevel`):
  - workspace pods
  - transport pod: blue Play, red Record, purple Cycle, 1234, metronome
  - the egui LCD slot
  - look pill, light/undo/redo/settings
  - master level slider and stereo meter, bound to the Stereo Out strip
  - All buttons run the same `ui-cmd` as before.
- 🟡 **Mixer strip** (`Strip` in `main.slint`), from top to bottom:
  - Input header: click picks the input, right-click opens Setting, the "A" is Auto Gain.
  - COMP | EQ with lit dots.
  - Inserts: Kardeaa units show their **mini faceplate**. `PlugData.face` is set in Rust by `plug_face()`, which uses `Insert.face` or else `kardeaa::default_face`.
  - Channel EQ preview.
  - Sends with the pack's knob, plus output on the Sends line.
  - Read | Group.
  - Goniometer: the pack's housing, with the live wedges over it.
  - Level | peak read-out.
  - Fader: the pack's cap, the scale, and the GR | L | R meters.
  - Link / M / S.
  - Full-colour name plate: double-click to rename, drag to reorder, F to freeze.
  - Inspector strips use a narrow mode.
- 🟡 **Mixer header:** global pills (Mute All, Solo All, Bypass, Disable, Stereo Field, Groups) and a **Full** button that puts the mixer over the whole body.
  - `overlay_layout` hides the egui tracks area while Full is on.
  - Dev env var: `PROWAVE_SLINT_MIXER_FULL=1`.
- 🟡 **egui stop-gap restyle (Black Mode only):**
  - solid regions with white names and a light-tint waveform
  - track icons without a tile
  - hairlined M/S/R/I buttons
  - green level fill
  - piano-roll pill notes in mint → cyan → amber
  - teal velocity lollipops
- 🟢 **Build fixes:**
  - `prowave-plugin-host`: `mod au` is now macOS-only, so Linux builds again.
  - Linux-only `fontique` feature fix.
  - `Cargo.lock`: bindgen 0.73.2 is pinned to syn 2, which the Skia build needs.

## Still to do, in order
1. **Traven checks the branch on his Mac:** build it, pick Black Mode, and open the mixer and Full.
2. **Arrange in Slint**, to match `ProWave_BlackMode_Arrange_Inspector.png`.
   - Start from the round-3 `TrackHeader` and `Lane` components in `main.slint`. Their region callbacks (select, move, trim, fade) are already wired in `slint_ui.rs`.
   - Track rows are 86 px tall. Each row has the icon, the name, M S R I, a green mini fader and a meter.
   - The secondary action bar has: Undo, Redo, New, Create Marker, Capture Recording | Zoom In / Out / Fit | Snap.
   - Then the left inspector: Region (MIDI Defaults) and Track sections, with the two strips.
   - Port the logic from `tracks_area.rs` piece by piece. Keep the egui version until the Slint one does everything.
3. **Piano roll in Slint**, from `blackmode_v3/PianoRoll.slint` and `ProWave_BlackMode_FL_Logic_PianoRoll.png`:
   - Logic's quantize inspector on the left.
   - FL's tool strip, using the `piano_roll/tool_*` sprites.
   - Pill notes with names, ghost notes, and the velocity lollipop lane.
   - The logic comes from `piano_roll.rs`, and the existing `dock/piano_roll.slint` is a start.
4. **LCD in Slint** (still egui): bar.beat, timecode, tempo, signature, key, CPU/DSK.
5. Once no egui is drawn in the main window: drop the egui layer, then consider `renderer-skia`, which on macOS means Metal.
6. Polish:
   - track icons on the mixer name plates
   - the goniometer as a real L/R vectorscope (the pack's `goniometer_preview.png` shows the look)
   - the v3 sprite buttons for M/S/link

## How to look at it (no Mac needed)
- Build: `cargo build -p prowave-app --features slint-ui`. On Linux this needs `libfontconfig1-dev`, `libxkbcommon-dev`, `libudev-dev` and `libasound2-dev`.
- Picture, run under Xvfb:
  ```sh
  Xvfb :77 -screen 0 1440x900x24 &
  PROWAVE_PALETTE=black DISPLAY=:77 target/debug/prowave --slint &
  sleep 12
  DISPLAY=:77 import -window root out.png
  ```
  Add `PROWAVE_SLINT_MIXER_FULL=1` for the mixer board, or `PROWAVE_SLINT_DOCK=1` for the editors.

## Rules
- Don't claim Traven has seen or heard anything he hasn't.
- Never push or merge without his OK.
- Use our own art only: no original brand names on panels.
