# Faceplate kit — Gemini art to working plug-in faces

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


## Files
- `engine.html` — the standalone face engine (knobs, notched selectors, toggles, buttons, LEDs,
  meters, printed labels, stereo link, auto gain, multi-channel demo compressor, resizing).
- `units/NN.json` schema: see `examples/` (coordinates in the cleaned, *uncropped* faceplate's
  1x pixels; `build.py` crops and shifts). Plates are the `clean_plate.py` outputs (not in git).
- `relight_knob.py`, `knob_pivot.py`, `dial.py` — helpers used by the steps above.
- The app pack in `crates/prowave-app/assets/kardeaa/` was made from these with a layer export
  (Playwright: the page's scale/label layer and glass layer as transparent 2x PNGs).
