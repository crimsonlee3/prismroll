#!/usr/bin/env python3
"""Region-by-region mean RGB: the pre-design look vs the Pro Wave Classic palette.

Reads the four PNGs in this folder (taken as described in README.md) and prints the tables
there. Needs Pillow and numpy; run from this folder: `python3 rgb_compare.py`.
"""
import numpy as np
from PIL import Image


def load(name):
    return np.asarray(Image.open(name).convert("RGB")).astype(np.int16)


old_main = load("before-main-1280x800.png")
new_main = load("classic-main-1280x800.png")
old_mix = load("before-mixer-1280x800.png")
new_mix = load("classic-mixer-1280x800.png")


def flat(im, colour, min_w=120, max_w=220, max_h=12, tol=1):
    """Mean RGB of a flat patch of `colour`: the longest horizontal run, widened a little."""
    c = np.array(colour, dtype=np.int16)
    m = np.all(np.abs(im - c) <= tol, axis=2)
    H = m.shape[0]
    best = None
    for y in range(H):
        row = m[y]
        if not row.any():
            continue
        d = np.diff(np.concatenate(([0], row.astype(np.int8), [0])))
        s = np.where(d == 1)[0]
        e = np.where(d == -1)[0]
        if len(s) == 0:
            continue
        i = int(np.argmax(e - s))
        x0, x1 = int(s[i]), int(e[i])
        if x1 - x0 < min_w:
            continue
        if best is None or (x1 - x0) > (best[1] - best[0]):
            best = (x0, x1, y)
    if best is None:
        return None
    x0, x1, y = best
    top = bot = y
    while top > 0 and m[top - 1, x0:x1].all():
        top -= 1
    while bot < H - 1 and m[bot + 1, x0:x1].all():
        bot += 1
    w = min(x1 - x0, max_w)
    h = max(min(bot - top + 1, max_h), 4)
    cx, cy = (x0 + x1) // 2, (top + bot) // 2
    xa, xb = max(x0, cx - w // 2), min(x1, cx - w // 2 + w)
    ya, yb = max(top, cy - h // 2), min(bot + 1, cy - h // 2 + h)
    return im[ya:yb, xa:xb].reshape(-1, 3).mean(axis=0)


rows = []


def cmp(label, oi, oc, ni, nc, min_w=120, tol=1):
    o = flat(oi, oc, min_w, tol=tol)
    n = flat(ni, nc, min_w, tol=tol)
    if o is None or n is None:
        print(f"{label:30s} MISSING old={o is not None} new={n is not None}")
        return
    d = n - o
    rows.append((label, o, n, d))
    print(
        f"{label:30s} old ({o[0]:5.1f},{o[1]:5.1f},{o[2]:5.1f})  "
        f"classic ({n[0]:5.1f},{n[1]:5.1f},{n[2]:5.1f})  "
        f"d({d[0]:+5.1f},{d[1]:+5.1f},{d[2]:+5.1f})"
    )


print("== main window, flat element fills ==")
cmp("control bar", old_main, (71, 71, 71), new_main, (71, 71, 71))
cmp("LCD read-out", old_main, (28, 28, 30), new_main, (28, 28, 30))
cmp("tracks toolbar", old_main, (60, 60, 60), new_main, (71, 71, 71))
cmp("tracks ruler", old_main, (56, 56, 56), new_main, (58, 58, 60))
cmp("track header unselected", old_main, (65, 65, 65), new_main, (58, 58, 60))
cmp("track header selected", old_main, (88, 88, 88), new_main, (73, 73, 73), tol=2)
cmp("lane unselected", old_main, (42, 42, 42), new_main, (42, 42, 42))
cmp("lane selected", old_main, (48, 48, 48), new_main, (60, 60, 60), tol=2)
cmp("inspector panel", old_main, (58, 58, 58), new_main, (58, 58, 60))
cmp("library panel", old_main, (56, 56, 56), new_main, (58, 58, 60), min_w=80)
print("== mixer, flat element fills ==")
cmp("mixer backdrop", old_mix, (51, 51, 51), new_mix, (51, 51, 51))
cmp("mixer toolbar", old_mix, (60, 60, 60), new_mix, (71, 71, 71))
cmp("mixer strip body", old_mix, (62, 62, 62), new_mix, (62, 62, 62), min_w=40)
cmp("plug-in slot (blue)", old_mix, (54, 111, 210), new_mix, (54, 111, 210), min_w=30)
cmp("empty effect slot", old_mix, (44, 44, 44), new_mix, (44, 44, 44), min_w=30)
cmp("fader groove", old_mix, (36, 36, 36), new_mix, (43, 43, 43), min_w=20)
cmp("slot ring grey", old_mix, (85, 85, 85), new_mix, (90, 90, 92), min_w=15)
print()
print("== region bodies: whole band (body + header + note ink) ==")
for nm, im, lo, hi in [
    ("OLD green", old_main, (35, 140, 40), (55, 170, 60)),
    ("CLASSIC green", new_main, (65, 145, 60), (85, 175, 80)),
]:
    m = np.all((im >= np.array(lo)) & (im <= np.array(hi)), axis=2)
    counts = m.sum(axis=1)
    ys = np.where(counts > 300)[0]
    groups, s, p = [], ys[0], ys[0]
    for y in ys[1:]:
        if y - p > 4:
            groups.append((s, p))
            s = y
        p = y
    groups.append((s, p))
    y0, y1 = max(groups, key=lambda g: g[1] - g[0])
    colcount = m[y0 : y1 + 1].sum(axis=0)
    x0 = int(np.argmax(colcount > 5))
    x1 = int(len(colcount) - np.argmax(colcount[::-1] > 5))
    patch = im[y0 : y1 + 1, x0:x1].reshape(-1, 3)
    print(
        f"{nm:14s} rows {y0}-{y1} x {x0}-{x1}  "
        f"mean ({patch[:,0].mean():.1f},{patch[:,1].mean():.1f},{patch[:,2].mean():.1f})"
    )
print()
print("== whole window ==")
for label, o, n in [("main window", old_main, new_main), ("mixer window", old_mix, new_mix)]:
    om = o.reshape(-1, 3).mean(axis=0)
    nm = n.reshape(-1, 3).mean(axis=0)
    d = nm - om
    rows.append((label, om, nm, d))
    print(
        f"{label:30s} old ({om[0]:5.1f},{om[1]:5.1f},{om[2]:5.1f})  "
        f"classic ({nm[0]:5.1f},{nm[1]:5.1f},{nm[2]:5.1f})  "
        f"d({d[0]:+5.1f},{d[1]:+5.1f},{d[2]:+5.1f})"
    )
print()
print(f"mean |delta| over the 17 element regions: "
      f"{np.mean([np.abs(r[3]).mean() for r in rows[:-2]]):.2f}/255 per channel")
