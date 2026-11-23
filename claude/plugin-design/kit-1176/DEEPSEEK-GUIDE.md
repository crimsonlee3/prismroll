# 1176-style compressor — build guide for DeepSeek (working name "Peak Limiter 76")

Status: 🟡 assets built, not yet built into the plug-in or seen by Traven in egui.

## What you get (this folder)
| File | What it is |
|---|---|
| `panel@2x.png` | Finished faceplate, 1784x780 = 2x of the 892x390 logical window. No controls, no text. Draw first, stretched to the window. |
| `knob_body@3x.png` | One knob body, 640x640, transparent. Skirt diameter 612 px, centred. **Unrotated, no pointer.** Reuse for all four knobs. |
| `layout.json` | Every position/size in logical px (892x390). Single source of truth. |
| `reference_composite.png` | Target picture. Knobs, panel, pointers, buttons and labels are right. **The VU face and needle in it are rough placeholders** - build the VU to the spec below, not to the composite. |
| `assemble_reference.py` | How the composite was made (PIL). Shows the draw order and pointer maths. |

## Draw order (egui Painter, per frame)
1. `panel@2x.png` as a texture over the full window rect (load once, keep the TextureHandle).
2. VU: black rounded bezel, cream face (gradient `#e8d9a8` -> `#cdb87a`), dB scale (-20 -10 -7 -5 -3 -1 0, red zone from 0), needle (dark, long, pivots below the face, smooth with ~300 ms ballistics), small cross screw at bottom centre. All code.
3. Each knob: `knob_body@3x.png` scaled so skirt diameter = `skirt_diameter` from layout.json. Never rotate the sprite (the lighting would rotate with it).
4. Pointer: white line from 0.53 to 0.95 of skirt radius, width 4.5% of skirt diameter, round caps, angle = -135 deg + 270 deg * value (0 deg is straight up). Must be clearly visible - Traven asked for it longer.
5. Dial ticks and numbers around each knob, in code (layout.json `dial`).
6. Ratio buttons: radio group of 5, top to bottom ALL, 20, 12, 8, 4. Body `#101012`, lit face `#e0522d` with a soft glow (draw 2-3 wider, fainter strokes behind it; egui has no blur).
7. Silkscreen text via `tr()` (every string needs all 16 translations). Font: Inter Medium, `#d8d8d8`. Not any other brand's font.

## Hit targets
Knob hit area = skirt circle + 6 px. Drag vertical = value change, shift = fine, double-click = reset. The silver cap is small on purpose (0.5 of skirt) but the whole skirt is the grab area.

## Verify (do this, then attach)
1. Run the plug-in, screenshot at 892x390 @2x.
2. Overlay the screenshot on `reference_composite.png` at 50% and check knob centres and button positions are within 2 px.
3. Rotate each knob min/mid/max and confirm the pointer moves and the sprite does not.
4. Check no text is baked into any image.

## Rules
- Own artwork, own font, own names. Nothing from FabFilter or Apple art. Reference photos are look-only and stay out of the repo and build.
- Add a test for anything you fix and a line in LESSONS.
- Do not say it works until Traven has seen and heard it.
