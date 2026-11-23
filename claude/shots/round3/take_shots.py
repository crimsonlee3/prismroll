"""Take and crop the round-3 window pictures (Dark and Light) and inspect them with Pillow.

Five windows: Colour Verb main, Colour Verb Details, Silk Verb, Flanger, Arpeggiator.
Every picture is the whole plug-in window at 1:1 points, cropped from the app's 2 px/point
layout picture; the app is placed at a fixed position (PROWAVE_SHOT_FX_POS) so the crop is
exact.

Run from the worktree root after `cargo build -p prowave-app` (debug):
    python3 claude/shots/round3/take_shots.py
"""
import os
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
APP = os.path.join(ROOT, "target", "debug", "prowave")
OUT = os.path.dirname(os.path.abspath(__file__))
POS = (20, 20)
SCREEN = (1600, 1000)

# name -> (PROWAVE_SHOT_SCENE, window width, window height, extra env)
SHOTS = [
    ("colour-verb", "mixfx:Colour Verb", 900, 584, {}),
    ("colour-verb-details", "mixfxdetails:Colour Verb", 900, 584, {}),
    ("silk-verb", "mixfx:Silk Verb", 860, 500, {}),
    ("flanger", "mixfx:Flanger", 860, 548, {"PROWAVE_FX_SHOT_ANALYZER": "1"}),
    ("arpeggiator", "arp", 900, 580, {}),
]


def shoot(name, scene, width, height, extra, theme):
    work = os.path.join(OUT, "raw", f"{name}-{theme}")
    os.makedirs(work, exist_ok=True)
    env = dict(os.environ)
    env.update(
        {
            "PROWAVE_SHOT_SCENE": scene,
            "PROWAVE_FX_THEME": theme,
            "PROWAVE_SHOT_SIZE": f"{SCREEN[0]}x{SCREEN[1]}",
            "PROWAVE_SHOT_FX_POS": f"{POS[0]},{POS[1]}",
        }
    )
    env.update(extra)
    subprocess.run([APP, "--layout-shots", work], env=env, check=True)
    raw = os.path.join(work, f"layout-{SCREEN[0]}x{SCREEN[1]}.png")
    return raw


def main():
    from PIL import Image

    if not os.path.exists(APP):
        sys.exit(f"no app binary at {APP}; run cargo build -p prowave-app first")
    results = []
    for name, scene, width, height, extra in SHOTS:
        for theme in ("dark", "light"):
            raw = shoot(name, scene, width, height, extra, theme)
            img = Image.open(raw)
            scale = img.width // SCREEN[0]
            left, top = POS[0] * scale, POS[1] * scale
            crop = img.crop((left, top, left + width * scale, top + height * scale))
            dest = os.path.join(OUT, f"{name}-{theme}.png")
            crop.save(dest)
            # Inspect: the chrome follows the theme, the board body does not; the window has the
            # expected proportions; the top strip is the design system's bar.
            top_strip = crop.crop((0, 0, crop.width, 8 * scale))
            body = crop.crop((crop.width // 4, crop.height // 3, crop.width * 3 // 4, crop.height * 2 // 3))
            top_mean = tuple(round(v) for v in top_strip.resize((1, 1)).getpixel((0, 0))[:3])
            body_mean = tuple(round(v) for v in body.resize((1, 1)).getpixel((0, 0))[:3])
            results.append((name, theme, crop.size, top_mean, body_mean))
            print(
                f"{name:22s} {theme:5s} {crop.size} top={top_mean} body={body_mean} scale={scale}"
            )
    # The dark/light pairs must differ in the chrome and the body must stay the theme's board.
    for name, *_ in SHOTS:
        dark = Image.open(os.path.join(OUT, f"{name}-dark.png")).convert("RGB")
        light = Image.open(os.path.join(OUT, f"{name}-light.png")).convert("RGB")
        d = tuple(round(v) for v in dark.crop((8, 4, dark.width - 8, 14)).resize((1, 1)).getpixel((0, 0)))
        l = tuple(round(v) for v in light.crop((8, 4, light.width - 8, 14)).resize((1, 1)).getpixel((0, 0)))
        print(f"chrome {name:22s} dark={d} light={l} differs={sum(abs(a - b) for a, b in zip(d, l)) > 60}")


if __name__ == "__main__":
    main()
