#!/usr/bin/env python3
"""Crop the FET 76 kit window out of a screenshot and compare it with the kit's target picture.

The 1176 kit is drawn on an 892 x 390 logical surface: `panel@2x.png` is that surface at 2x,
and `reference_composite.png` is the kit design's own target render at the same 1784 x 780
pixels. A `--layout-shots` screenshot of the app is 2x too (Retina), and the faceplate is drawn
1:1 with its 2x art at the medium window size, so the faceplate in the picture is exactly the
same pixel size as the reference once the window is found.

The window is found without hand-measured offsets: the VU meter's cream face is the only large
cream block in the picture, and its position in the kit manifest (555, 128, 303 x 180) then gives
the panel's top-left corner. That makes the crop robust to the window moving, to the Dark/Light
theme and to a different app window size.

Usage:
    python3 compare_reference.py --shot /tmp/shot/layout-1600x1000.png \
        --out /tmp/compare --theme dark

Writes (into --out):
    window-<theme>.png          the whole plug-in window crop (design chrome around the kit)
    faceplate-<theme>.png       the 892 x 390 faceplate at 2x (1784 x 780, same as the reference)
    compare-reference.png       reference above, faceplate below, with labels
    overlay-50.png              the two pictures blended at 50%, to see misalignment
    difference-heatmap.png      mean RGB difference, amplified 6x
    comparison.txt              the numbers printed below
"""
import argparse
import json
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

# The kit manifest's VU face rect: the hook for finding the panel in a screenshot.
VU = (555, 128, 303, 180)
LOGICAL = (892, 390)
# The window's padding around the faceplate (analog_ui::{SIDE, PAD}, fx_look::TOP_BAR_H,
# BOTTOM_BAR_H). The window is the faceplate plus this chrome.
SIDE = 14
TOP_BAR = 44
BOTTOM_BAR = 34
PAD = 7

# Regions measured against the reference, in logical faceplate pixels (x0, y0, x1, y1).
REGIONS = [
    ("panel, empty upper plate", (120, 30, 420, 90)),
    ("panel, empty lower left", (55, 332, 300, 385)),
    ("INPUT knob and dial", (52, 178, 146, 270)),
    ("OUTPUT knob and dial", (200, 178, 294, 270)),
    ("ATTACK knob and dial", (340, 118, 426, 210)),
    ("RELEASE knob and dial", (340, 245, 426, 337)),
    ("silkscreen INPUT", (70, 302, 128, 326)),
    ("silkscreen OUTPUT", (218, 302, 276, 326)),
    ("silkscreen ATTACK", (356, 92, 410, 116)),
    ("silkscreen RELEASE", (352, 338, 414, 362)),
    ("silkscreen RATIO", (480, 84, 536, 108)),
    ("ratio buttons", (486, 108, 530, 328)),
    ("ratio labels", (446, 108, 492, 328)),
    ("VU meter", (543, 116, 870, 320)),
    ("silkscreen PEAK LIMITER", (655, 323, 755, 347)),
    ("meter switch (kept, not in kit)", (595, 340, 816, 376)),
]


def load_rgb(path):
    return np.asarray(Image.open(path).convert("RGB")).astype(np.float32)


def find_panel_origin(shot):
    """The screenshot's faceplate top-left corner in pixels, plus the picture's scale."""
    r, g, b = shot[..., 0], shot[..., 1], shot[..., 2]
    cream = (r > 185) & (r < 245) & (g > 165) & (g < 225) & (b > 90) & (b < 195)
    rows = cream.sum(axis=1)
    # The VU face is 303 logical pixels wide; at the 2x picture scale that is 606 of its 360
    # rows full of cream, an order of magnitude more than any other cream-coloured UI element.
    tall = np.where(rows > 300)[0]
    y0, y1 = longest_run(tall)
    if y0 is None:
        sys.exit("no VU face found: is the FET 76 window open in this picture?")
    band = cream[y0 : y1 + 1]
    cols = band.sum(axis=0)
    wide = np.where(cols > 150)[0]
    x0, x1 = longest_run(wide)
    if x0 is None:
        sys.exit("no VU face width found")
    scale = (x1 - x0 + 1) / VU[2]
    if abs((y1 - y0 + 1) - VU[3] * scale) > 4:
        sys.exit(f"the cream block is not the VU face: {x0},{y0}..{x1},{y1} scale {scale}")
    origin = (int(round(x0 - VU[0] * scale)), int(round(y0 - VU[1] * scale)))
    return origin, scale


def longest_run(indexes):
    """The longest contiguous run in a sorted index array, as (first, last)."""
    if len(indexes) == 0:
        return None, None
    best = (indexes[0], indexes[0])
    start = prev = indexes[0]
    for x in indexes[1:]:
        if x == prev + 1:
            prev = x
            continue
        if prev - start > best[1] - best[0]:
            best = (start, prev)
        start = prev = x
    if prev - start > best[1] - best[0]:
        best = (start, prev)
    return int(best[0]), int(best[1])


def crop_face(shot, origin, scale, theme, out):
    w, h = int(LOGICAL[0] * scale), int(LOGICAL[1] * scale)
    x, y = origin
    face = shot[y : y + h, x : x + w]
    Image.fromarray(face.astype(np.uint8)).save(os.path.join(out, f"faceplate-{theme}.png"))
    # The whole plug-in window: the faceplate plus the design-system chrome (top bar with the
    # power switch, bottom bar), on the same 2x grid.
    wx = x - int(SIDE * scale)
    wy = y - int((TOP_BAR + PAD) * scale)
    ww = w + int(2 * SIDE * scale)
    wh = h + int((TOP_BAR + BOTTOM_BAR + 2 * PAD) * scale)
    Image.fromarray(shot[wy : wy + wh, wx : wx + ww].astype(np.uint8)).save(
        os.path.join(out, f"window-{theme}.png")
    )
    return face


def mean_diff(ref, ours):
    d = np.abs(ref - ours)
    return d.mean(axis=(0, 1)), d.mean()


def cap_centroid(img, cx, cy, radius, scale):
    """The centre of the knob's bright cap, in logical pixels, from a window around `cx, cy`."""
    x0 = int((cx - radius) * scale)
    y0 = int((cy - radius) * scale)
    size = int(2 * radius * scale)
    win = img[y0 : y0 + size, x0 : x0 + size]
    mask = win.mean(axis=2) > 175
    ys, xs = np.where(mask)
    if len(xs) == 0:
        return None
    return (x0 + xs.mean()) / scale, (y0 + ys.mean()) / scale


def pointer_angle(img, cx, cy, skirt, scale):
    """The pointer's angle in degrees from straight up, from the knob's white line."""
    radius = skirt / 2
    x0 = int((cx - radius) * scale)
    y0 = int((cy - radius) * scale)
    size = int(2 * radius * scale)
    win = img[y0 : y0 + size, x0 : x0 + size]
    mask = (win[..., 0] > 228) & (win[..., 1] > 228) & (win[..., 2] > 228)
    ys, xs = np.where(mask)
    if len(xs) == 0:
        return None
    dx = x0 + xs - cx * scale
    dy = y0 + ys - cy * scale
    # The cap's highlight is white too; the pointer lives from 0.53 to 0.95 of the skirt radius
    # (the cap's bright part ends at about 0.51), so look outside 0.6 of it only. The centroid of
    # the pointer's bright pixels lies on the line, which is cap-shape independent (the
    # reference's PIL line has square ends, whose corners would bias a "farthest pixel" angle by
    # about 2 degrees; the centroid does not care).
    outside = dx * dx + dy * dy > (0.6 * radius * scale) ** 2
    if not outside.any():
        return None
    return np.degrees(np.arctan2(dx[outside].mean(), -(dy[outside].mean())))


def button_extent(img, scale):
    """The ratio column's dark button bodies, as their bounding box in logical pixels."""
    x0, y0 = int(486 * scale), int(100 * scale)
    x1, y1 = int(530 * scale), int(334 * scale)
    win = img[y0:y1, x0:x1]
    mask = win.mean(axis=2) < 42
    ys, xs = np.where(mask)
    if len(xs) == 0:
        return None
    return (
        (x0 + xs.min()) / scale,
        (y0 + ys.min()) / scale,
        (x0 + xs.max()) / scale,
        (y0 + ys.max()) / scale,
    )


def lit_button_bbox(img, scale):
    """The lit ratio button's orange face, as a bounding box in logical pixels."""
    x0, y0 = int(486 * scale), int(105 * scale)
    x1, y1 = int(530 * scale), int(160 * scale)
    win = img[y0:y1, x0:x1]
    mask = (win[..., 0] > 170) & (win[..., 1] > 40) & (win[..., 1] < 140) & (win[..., 2] < 100)
    ys, xs = np.where(mask)
    if len(xs) == 0:
        return None
    return (
        (x0 + xs.min()) / scale,
        (y0 + ys.min()) / scale,
        (x0 + xs.max()) / scale,
        (y0 + ys.max()) / scale,
    )


def ink_centroid(img, cx, cy, half_w, half_h, scale):
    """The centre of a printed label's light ink, in logical pixels."""
    x0, y0 = int((cx - half_w) * scale), int((cy - half_h) * scale)
    win = img[y0 : y0 + int(2 * half_h * scale), x0 : x0 + int(2 * half_w * scale)]
    mask = win.mean(axis=2) > 140
    ys, xs = np.where(mask)
    if len(xs) == 0:
        return None
    return (x0 + xs.mean()) / scale, (y0 + ys.mean()) / scale


def needle_angle(img):
    """The VU needle's angle in degrees from straight up (median of its ink, left of centre)."""
    fx, fy, fw, fh = VU
    px = (fx + fw / 2) * 2
    py = (fy + fh + 0.16 * fh) * 2
    face = img[fy * 2 : (fy + fh) * 2, fx * 2 : (fx + fw) * 2].mean(axis=2)
    ys, xs = np.where(face < 70)
    ang = np.degrees(np.arctan2(xs + fx * 2 - px, -((ys + fy * 2) - py)))
    r = np.hypot(xs + fx * 2 - px, ys + fy * 2 - py) / (fh * 2)
    sel = (r > 0.5) & (r < 1.1) & (ang < 0)
    return float(np.median(ang[sel])) if sel.sum() else None


def red_band(ours):
    """The red zone's radius range, in face heights, to check its depth against the target."""
    fx, fy, fw, fh = VU
    px = (fx + fw / 2) * 2
    py = (fy + fh + 0.16 * fh) * 2
    face = ours[fy * 2 : (fy + fh) * 2, fx * 2 : (fx + fw) * 2]
    mask = (face[..., 0] > 150) & (face[..., 1] < 110) & (face[..., 2] < 95)
    ys, xs = np.where(mask)
    if len(xs) == 0:
        return None
    r = np.hypot(xs - (px - fx * 2), ys - (py - fy * 2)) / (fh * 2)
    return float(r.min()), float(r.max())


def annotate_pair(ref_img, ours_img, scale, path):
    """The two pictures one above the other, with labels, for the report."""
    gap = 30
    w = ref_img.width
    combo = Image.new("RGB", (w, ref_img.height + ours_img.height + gap), (18, 18, 20))
    combo.paste(ref_img, (0, 0))
    combo.paste(ours_img, (0, ref_img.height + gap))
    draw = ImageDraw.Draw(combo)
    try:
        font = ImageFont.truetype("/System/Library/Fonts/Helvetica.ttc", 22)
    except OSError:
        font = ImageFont.load_default()
    draw.text((12, 8), "reference_composite.png (kit target)", fill=(240, 240, 240), font=font)
    draw.text(
        (12, ref_img.height + gap + 8),
        "prowave FET 76 window (faceplate crop)",
        fill=(240, 240, 240),
        font=font,
    )
    combo.save(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--shot", required=True, help="the app screenshot png")
    parser.add_argument("--reference", required=True, help="reference_composite.png")
    parser.add_argument("--out", required=True, help="folder for the pictures and report")
    parser.add_argument("--theme", default="dark")
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)

    shot = load_rgb(args.shot)
    origin, scale = find_panel_origin(shot)
    if abs(scale - 2.0) > 0.01:
        print(f"note: the screenshot is {scale} px per point, not 2; the art is resampled")
    face = crop_face(shot, origin, scale, args.theme, args.out)
    ref = load_rgb(args.reference)
    if ref.shape != face.shape:
        sys.exit(f"the reference is {ref.shape[1]}x{ref.shape[0]}, the crop is {face.shape[1]}x{face.shape[0]}")

    lines = []
    lines.append(f"shot: {args.shot}")
    lines.append(
        f"panel origin in the screenshot: ({origin[0]}, {origin[1]}) px, "
        f"faceplate {face.shape[1]}x{face.shape[0]} px"
    )
    # The window's own top-left, for the picture crop and the record: the faceplate sits
    # (SIDE, TOP_BAR + PAD) inside it by construction, so this is the window's position.
    win_origin = (origin[0] / scale - SIDE, origin[1] / scale - (TOP_BAR + PAD))
    lines.append(
        f"window content top-left in the app: ({win_origin[0]:.1f}, {win_origin[1]:.1f}) points; "
        f"faceplate inside it at ({SIDE}, {TOP_BAR + PAD}) points"
    )

    overall_rgb, overall = mean_diff(ref, face)
    lines.append("")
    lines.append(f"whole faceplate mean |RGB difference|: ({overall_rgb[0]:.2f}, {overall_rgb[1]:.2f}, {overall_rgb[2]:.2f}), mean {overall:.2f} / 255")
    lines.append("")
    lines.append("region                          mean dR   mean dG   mean dB   mean")
    for name, (x0, y0, x1, y1) in REGIONS:
        a = ref[int(y0 * scale) : int(y1 * scale), int(x0 * scale) : int(x1 * scale)]
        b = face[int(y0 * scale) : int(y1 * scale), int(x0 * scale) : int(x1 * scale)]
        rgb, mean = mean_diff(a, b)
        lines.append(f"{name:31s} {rgb[0]:8.2f} {rgb[1]:8.2f} {rgb[2]:8.2f} {mean:7.2f}")

    lines.append("")
    lines.append("control alignment (logical px; reference -> ours)")
    for knob_id, cx, cy, skirt in [
        ("INPUT", 99, 226, 62),
        ("OUTPUT", 247, 226, 62),
        ("ATTACK", 383, 163, 46),
        ("RELEASE", 383, 290, 46),
    ]:
        half = skirt / 2 - 6
        a = cap_centroid(ref, cx, cy, half, scale)
        b = cap_centroid(face, cx, cy, half, scale)
        pa = pointer_angle(ref, cx, cy, skirt, scale)
        pb = pointer_angle(face, cx, cy, skirt, scale)
        if a and b:
            lines.append(
                f"  {knob_id:8s} cap centre  ref ({a[0]:.2f}, {a[1]:.2f})  ours ({b[0]:.2f}, {b[1]:.2f})  "
                f"delta ({b[0] - a[0]:+.2f}, {b[1] - a[1]:+.2f})"
            )
        if pa is not None and pb is not None:
            lines.append(
                f"  {knob_id:8s} pointer     ref {pa:+.2f} deg  ours {pb:+.2f} deg  delta {pb - pa:+.2f}"
            )
    # The five ratio buttons: their bodies are dark except the lit one, so measure the column's
    # dark bbox and the lit button's coloured bbox separately.
    for who, img in (("ref", ref), ("ours", face)):
        ext = button_extent(img, scale)
        lines.append(
            f"  ratio column ({who})  dark bbox "
            f"{tuple(round(v, 2) for v in ext) if ext else None}"
        )
        lit = lit_button_bbox(img, scale)
        lines.append(
            f"  ratio ALL   ({who})  lit bbox  "
            f"{tuple(round(v, 2) for v in lit) if lit else None}"
        )
    # Each printed label's ink centroid, to check the silkscreen sits on its manifest position.
    for text, cx, cy, half_w, half_h in [
        ("INPUT", 99, 314, 28, 10),
        ("OUTPUT", 247, 314, 28, 10),
        ("ATTACK", 383, 104, 28, 10),
        ("RELEASE", 383, 350, 32, 10),
        ("RATIO", 508, 95, 22, 10),
        ("PEAK LIMITER", 705, 335, 55, 10),
    ]:
        a = ink_centroid(ref, cx, cy, half_w, half_h, scale)
        b = ink_centroid(face, cx, cy, half_w, half_h, scale)
        if a and b:
            lines.append(
                f"  silk {text:12s} ref ({a[0]:.2f}, {a[1]:.2f})  ours ({b[0]:.2f}, {b[1]:.2f})  "
                f"delta ({b[0] - a[0]:+.2f}, {b[1] - a[1]:+.2f})"
            )
    na = needle_angle(ref)
    nb = needle_angle(face)
    if na is not None and nb is not None:
        lines.append(
            f"  VU       needle      ref {na:+.2f} deg  ours {nb:+.2f} deg  delta {nb - na:+.2f}"
        )
    rb = red_band(face)
    if rb:
        lines.append(
            f"  VU       red zone    ours radius {rb[0]:.3f}..{rb[1]:.3f} face heights (target 0.960..1.004)"
        )
    lines.append("")
    lines.append(
        "known, deliberate differences: the kit manifest has no dial numbers and no meter-switch "
        "geometry, so ours draws the numbers the guide asks for and keeps the hardware's four "
        "meter buttons under the VU; the reference has neither."
    )

    report = "\n".join(lines)
    with open(os.path.join(args.out, "comparison.txt"), "w") as f:
        f.write(report + "\n")
    print(report)

    ref_img = Image.fromarray(ref.astype(np.uint8))
    ours_img = Image.fromarray(face.astype(np.uint8))
    annotate_pair(ref_img, ours_img, scale, os.path.join(args.out, "compare-reference.png"))
    Image.blend(ref_img, ours_img, 0.5).save(os.path.join(args.out, "overlay-50.png"))
    diff = np.abs(ref - face).mean(axis=2)
    heat = np.clip(diff * 6.0, 0, 255).astype(np.uint8)
    Image.fromarray(heat).save(os.path.join(args.out, "difference-heatmap.png"))
    with open(os.path.join(args.out, "comparison.json"), "w") as f:
        json.dump(
            {
                "shot": args.shot,
                "panel_origin": origin,
                "scale": scale,
                "overall_mean_abs_rgb": [float(v) for v in overall_rgb],
                "overall_mean_abs": float(overall),
            },
            f,
            indent=1,
        )


if __name__ == "__main__":
    main()
