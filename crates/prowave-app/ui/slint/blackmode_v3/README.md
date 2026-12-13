# Pro Wave DAW — Flat Modern Matte Black-Mode Slint UI Asset Pack (v3)

Designed for **Rust + Slint** (wired by **Claude** / **DeepSeek**) to support **Logic Pro project conversion**, an **FL Studio–style Piano Roll**, and **Kardeaa hardware plugin integration**.

## What's Included
- **`slint/` — Ready-to-drop-in `.slint` components**:
  - `prowave_theme.slint` (`global ProWaveTheme` colors, spacing, radii)
  - `TopTransportBar.slint` (workspace toggles, Rewind/Forward/Stop/Play/Record/Cycle/`1234`/Metronome, LCD)
  - `MixerGlobalBar.slint` (top-right `Mute All`, `Solo All`, `Bypass`, `Disable`, `Stereo Field`, `Groups`)
  - `MixerChannelStrip.slint` (Input/FX mini-faceplate slots, Send knob, Goniometer housing, `-3.2 | 0.0` readout, sculpted Fader + `GR | L | R` meter, `OO`/`M`/`S`)
  - `PianoRoll.slint` (Logic left Quantize inspector + FL top tool strip + note grid)
  - `ProWaveMainPreview.slint` (complete runnable preview window importing the components above)
- **`assets_1x/` & `assets_2x/`** — Anti-aliased PNGs at `1×` and `2×` HiDPI (`transport/`, `workspace/`, `mixer/`, `mixer_global/`, `piano_roll/`, **18 `mini_faceplates/`**).
- **`assets_master/mixer/`** — Full-resolution transparent RGBA masters for `fader_cap.png`, `fader_track.png`, `knob_pan.png`, `knob_send.png`, `goniometer_bg.png`, and `goniometer_preview.png`.
- **`layout.json`** — Screen bounds, component hierarchy, and full `1x`/`2x` asset manifest.
- **`reference_mockups/`** — The three approved `1344×756` visual targets (`Arrange_Inspector`, `Mixer`, `FL_Logic_PianoRoll`).

---

## Renderer & Architecture Options for Claude / DeepSeek (Read First!)

> **To Claude / DeepSeek:** Review these options with the user before modifying the rendering backend. Do **not** fall back to the old flat layout—start from the drop-in `.slint` components in `slint/` and wire your Rust state/callbacks to them.

### Option A (Recommended): Slint + Skia Renderer (`renderer-skia`)
To achieve a **1-to-1 match** with `reference_mockups/`, enable Slint's **Skia** renderer instead of the default software or femtovg renderer. Skia gives crisp subpixel DAW typography, clean `1px` hairlines, smooth gradients, and sharp anti-aliased `Path` rendering for the goniometer & piano roll.

In `Cargo.toml`:
```toml
[dependencies]
slint = { version = "1.9", features = ["backend-winit", "renderer-skia"] }
```
*(Or set `SLINT_BACKEND=winit-skia` at runtime if using dynamic backend selection.)*

### Option B: Slint + `RenderingNotifier` (`wgpu` / OpenGL Underlay or Overlay)
If you need **60–120 fps custom GPU shaders** (e.g., glowing real-time Lissajous vectorscope trails inside `goniometer_bg.png`, high-density waveform rendering, or future **3D anodized hardware** lighting/reflections) without leaving Slint:
1. Keep the entire DAW shell in Slint (`slint/*.slint`).
2. Attach `window.set_rendering_notifier(...)` in Rust to render a custom `wgpu` / OpenGL texture into an `Image` or viewport region inside `MixerChannelStrip.slint` and the Arrange timeline.

### Option C: Alternative UI Stacks (If Slint Hits a Visual or Custom-Widget Ceiling)
If you and the user decide Slint is too constraining for custom DAW interactions or shader effects:
1. **Tauri (Rust DSP backend + HTML/CSS/Canvas/WebGPU UI):** Easiest path to exact 1-to-1 visual parity with any mockup (CSS shadows, blurs, SVG, WebGL/WebGPU), at the cost of a WebView memory footprint.
2. **Pure Rust (`vizia` / `iced` + custom `wgpu`):** Zero WebView overhead and full control over custom GPU shaders, though it requires writing more low-level widget boilerplate than Slint.

---

## Component Wiring Notes
1. **HiDPI Scaling:** Use `assets_2x/` for standard Retina/HiDPI displays (already wired in `slint/*.slint`), or `assets_master/mixer/` for custom 4K scaling.
2. **Stereo Panning Oscilloscope (`goniometer_bg.png`):** `goniometer_bg.png` has a clean dark interior + radial grid. Overlay the live mid/side L/R vectorscope in Slint `Path` (or `RenderingNotifier` `wgpu` texture) using cyan `#22D3EE` / `#34D399`.
3. **3-Column `GR | L | R` Metering (`meter_gr_lr_bg.png`):** `MixerChannelStrip.slint` already positions the `GR` (amber, top-down), `L`, and `R` (green/yellow/red, bottom-up) bars inside `meter_gr_lr_bg.png`.
4. **Audio FX Mini Faceplates:** Pass the matching `assets_2x/mini_faceplates/*_mini.png` to `fx_slot_1`, `fx_slot_2`, etc. For third-party VST3/AU plugins, fall back to a clean text pill or captured plugin thumbnail.
5. **Global Mixer Top-Right Controls (`MixerGlobalBar.slint`):**
   - `Bypass`: Bypasses DSP processing on all inserted plugins while keeping them loaded in RAM.
   - `Disable`: Unloads/uncaches all plugins to free CPU & memory on large Logic-imported sessions.
