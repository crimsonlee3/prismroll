# Analog plug-ins: the 3D-render pipeline (decision 2026-11-23)

**Goal (Traven):** the analog plug-ins (1176, LA-2A, then the rest of the analog set) must reach the quality of the best third-party plug-ins. Own artwork only, no vendor art. Do not go back and forth; build it, hand it over, DeepSeek assembles it.
**Decision:** photoreal parts are **3D-rendered in Blender** (the `bpy` Python module, scripted, no GPU needed) and delivered as image sprites. egui draws the sprites and only the moving parts in code. Skia is the last-resort fallback for something egui cannot draw. A full toolkit rebuild is not planned.
Status: 🟡 one test done (the 1176 chrome knob), not yet approved by Traven.

## What was proven
- `pip install bpy --break-system-packages` works in the workspace (about 430 MB, Blender 5.3). Cycles on CPU, no GPU.
- `plugin-design/blender/knob_chrome.py` builds the 1176-style knob (130-tooth knurled chrome skirt, turned cap with concentric finish) and renders it in about 40 s at 768 px (72 samples + denoise).
- First pass (coarse teeth, grey cap, stray shadow box) was rejected; second pass (finer knurl, brighter studio environment, no shadow plane) is clearly better than the SVG version. Compare: `knob_chrome_compare_svg_vs_3d.png`. Not yet at "best third-party" level (cap lacks fine anisotropic brushing, no wear or fingerprint-level micro detail, pointer is a flat overlay).

## Update 09:50 (v4, checked against the Noshige 76 reference photo)
- The real 1176 knob is a **black knurled skirt with a brushed silver cap and a white pointer line that runs from the cap out over the skirt**. The first test (all chrome) was wrong. `knob_1176_v4.py` fixes the build: brushed anisotropic aluminium cap (radial sheen, matches the reference well), black satin skirt, fine knurl.
- **Still wrong:** the skirt renders mid-grey instead of black (the studio environment and the specular on a dielectric lift it). Fix next: lower the skirt's specular level (Principled "Specular IOR Level" about 0.15), dim the world strength for that part or render it with a separate low-reflection environment, and add the faint concentric ring on the skirt face that the reference has. The pointer line (white, from cap edge across the skirt) is a code-drawn overlay.
- Comparison: `knob_1176_v4_vs_reference.png`. Cap: close. Skirt: not yet. Status stays 🟡, not approved.

## Update 10:10 (v5)
- **Knob v5: direction approved by Traven** ("looks good, more unique"). His note: the silver cap was too big for finger or mouse grip, so the cap radius is now 0.5 of the skirt (was 0.7). Skirt is darker (low specular) but still reads dark grey, not black: lower the world strength for the skirt or render the skirt on its own. Dial ticks and numbers stay drawn in code on the dial plate. File: `knob_1176_v5.py/.png`.
- **Ratio buttons and lamp: first renders FAILED the quality bar, do not use.** Contact sheet: `parts_v5_contact_sheet.png`. Problems: the recess plate under the buttons renders light grey (too much reflection of the bright world), the lit button is overexposed pale yellow (emission too strong; the reference shows a deep orange-red lit face on a black button), the lamp reads lit even when "off", and `lamp_on` did not finish. Fixes: a dimmer world for dark parts (render them with a separate low-key environment), emission about 0.6 with a deep red-orange colour, black recess with low specular, darker unlit lens. Script: `parts_1176_WIP.py`.

- **Pointer (Traven, 10:11): must be longer so the setting is easy to read.** Spec: white line (about 4.5 % of the skirt diameter wide, round caps, 1 px soft shadow) from the edge of the silver cap (0.53 × skirt radius) out to 0.95 × skirt radius, drawn in code and rotated to the value. Preview: `knob_1176_v5_pointer.png`.

## Sprite rules (so egui can use them)
- **Static body, lit once**, no pointer baked in. The pointer is a separate overlay rotated in code, so a rotated sprite never carries a rotated highlight.
- Knobs with strongly directional detail (knurl, brushed rings) are rotationally symmetric; if one is not, export a filmstrip (about 64 frames).
- Contact shadow is its own soft sprite (not a shadow-catcher plane, which leaves a box).
- Switch, button and lamp **states** are separate sprites (button in/out, lamp on/off, toggle up/down). The lamp glow is a pre-blurred sprite.
- VU: static glass + dial plate as sprites, the needle drawn in code.
- Export 1×, 2×, 3×. Layout positions come from the same generator as the boards (manifest JSON per unit).
- **Text:** stock plug-ins carry no baked text (labels go through `tr()`, 16 languages). Analog faceplates keep their silkscreen lettering baked, like real hardware (hardware labels are fixed English by design); any label that varies with Logic parity (for example the Advanced drawer) stays in code.

## Next session, in order
1. **1176 (FET 76):** model and render the chrome knob set (input, output, small attack/release), the four vertical ratio buttons (in/out), the meter-select buttons, the toggle, the lamp (on/off), the VU glass with bezel, the brushed black faceplate texture with silkscreen, rack ears and screws. Export sprites plus manifest. Layout = `generators/gen4_analog.py` `fet76()` (positions are in that function).
2. **LA-2A (Opto 2A):** black Bakelite-style knobs with white markings, the maroon silkscreen on grey hammertone, the big VU, the limit/comp toggle.
3. Show Traven both side by side with the SVG versions for approval before doing the rest of the analog set (Bus VCA, Classic VCA, Console 73, Graphic 560, Tube EQP, Tube MEQ).
4. Write the painting guide for DeepSeek: sprite atlas format, manifest, the code-drawn parts (pointer, VU needle, value arcs, glow by 2–3 widening strokes), the overlay check (DeepSeek screenshot at the PNG's size, diffed against the master render).
5. Stock family kit (flat glassy look) stays on the SVG generator.
6. Flanger as the first stock-family proof screen.

## Notes
- Knob and faceplate generator sites (for example KnobMan-style tools) can be used for quick references only; check any licence before using their parts, and never copy other makers' artwork.
- Render times: knob 40 s. A full unit (about 15 parts) is estimated at 10–20 min of CPU render; do it in the background.
- Reference photos for the look stay out of the repo and the build (look-only), as before.

## Update v6 (2026-11-23) - 1176 kit assembled
- 🟢 Faceplate v3 (brushed black anodized, rack ears, silver trim) rendered at the plug-in aspect (892x390 logical, 1784x780 file). Fixes vs v2: plate was a mirror-like metal reflecting a gradient world (hotspots) -> near-dielectric charcoal, flat world, grain also drives base colour; screws darker; stray slot marks removed. `blender/faceplate_1176.py`.
- 🟢 Knob v5 cropped to a 640 px square (`kit-1176/knob_body@3x.png`).
- 🟡 Buttons, lamp, VU, silkscreen are drawn in code (the 3D button/lamp renders failed the quality bar and were dropped). Spec in `kit-1176/layout.json` and `DEEPSEEK-GUIDE.md`.
- 🟡 `kit-1176/reference_composite.png` is the target for DeepSeek (VU in it is a placeholder).
- Lesson: for a metal plate that should look dark, do not use metallic ~0.6 under a gradient environment; it mirrors the gradient. Use low metallic and a flat world.
- Next: DeepSeek builds 1176 in egui from the guide -> Traven looks -> LA-2A with the same pipeline.
