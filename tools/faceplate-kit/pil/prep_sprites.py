#!/usr/bin/env python3
"""Clean every control sprite (keep the object, drop stray marks such as a corner sparkle),
measure knob pivots, and render the fixed-light filmstrip for every knob.

usage: prep_sprites.py <controls_dir> <assets_dir>
Writes <assets_dir>/<name>.png, strip_<knob>.webp (120 frames, 3 deg, 320 px) and info.json.
Pillow/NumPy port of the cv2 tool (this checkout's Python has no OpenCV).
"""
import os
import sys
import json
import glob

import numpy as np

sys.path.insert(0, __file__.rsplit('/', 1)[0])
from npimg import load, save, gray, gaussian, ccl, stats, dilate_mask, rotate, resize


def pivot_of(alpha):
    """The round body's centre (circle fitted to the side edges), like knob_pivot.py."""
    H, W = alpha.shape
    rows = [y for y in range(H) if alpha[y].any()]
    top, bot = rows[0], rows[-1]
    pts = []
    for y in range(top + (bot - top) // 6, bot - (bot - top) // 12, max(1, (bot - top) // 60)):
        xs = np.where(alpha[y])[0]
        pts += [(xs.min(), y), (xs.max(), y)]
    P = np.array(pts, float)
    x, y = P[:, 0], P[:, 1]
    c = np.linalg.lstsq(np.c_[2 * x, 2 * y, np.ones(len(x))], x ** 2 + y ** 2, rcond=None)[0]
    r = np.sqrt(c[2] + c[0] ** 2 + c[1] ** 2)
    return float(c[0]), float(c[1]), float(r)


def relight(im, frame_px, px, py):
    """Fixed-light filmstrip: broad shading stays put, surface detail turns (relight_knob)."""
    a = im[..., 3] / 255.0
    m = (a > 0.5).astype(np.float32)
    rgb = im[..., :3] / 255.0
    L = 0.114 * rgb[..., 0] + 0.587 * rgb[..., 1] + 0.299 * rgb[..., 2]  # BGR luma of BGRA
    sig = 40.0
    num = gaussian(L * m, sig)
    den = gaussian(m, sig)
    S = np.where(den > 1e-3, num / np.maximum(den, 1e-3), 0.0)
    S[den <= 1e-3] = (L * m).sum() / m.sum()
    S = np.maximum(S, 0.02)
    albedo = rgb / S[..., None]
    H, W = a.shape
    angles = np.arange(-180.0, 178.0, 3.0)
    cols = 16
    rows = int(np.ceil(len(angles) / cols))
    sheet = np.zeros((rows * frame_px, cols * frame_px, 4), np.uint8)
    for i, ang in enumerate(angles):
        alb = rotate(albedo, -ang, (px, py))          # detail turns
        al = rotate(a, -ang, (px, py))
        fr_rgb = np.clip(alb * S[..., None], 0, 1)
        fr = np.dstack([fr_rgb, np.clip(al, 0, 1)])
        fr = resize(fr, (frame_px, frame_px))         # INTER_AREA
        r, c = divmod(i, cols)
        sheet[r * frame_px:(r + 1) * frame_px, c * frame_px:(c + 1) * frame_px] = (fr * 255 + 0.5).astype(np.uint8)
    return sheet, len(angles)


def main():
    src, dst = sys.argv[1], sys.argv[2]
    os.makedirs(dst, exist_ok=True)
    info = {}
    for f in sorted(glob.glob(os.path.join(src, '*.png'))):
        n = os.path.basename(f)[:-4]
        im, _ = load(f)
        a = im[..., 3]
        m = (a > 20).astype(bool)
        lab, k = ccl(m)
        keep = np.zeros_like(m)
        if k > 1:
            st = stats(lab, k)
            big = max(st, key=lambda i: st[i][6])
            x, y, w, h = st[big][:4]
            for i in range(1, k):
                if i not in st:
                    continue
                xi, yi, wi, hi = st[i][:4]
                if xi < x + w and xi + wi > x and yi < y + h and yi + hi > y:
                    keep[lab == i] = 1
        else:
            keep = m
        im[..., 3] = np.where(dilate_mask(keep), a, 0)
        out = os.path.join(dst, n + '.png')
        save(im, out)
        ys, xs = np.where(im[..., 3] > 128)
        x, y, w, h = xs.min(), ys.min(), xs.max() - xs.min() + 1, ys.max() - ys.min() + 1
        info[n] = {'bbox': [int(x), int(y), int(w), int(h)], 'canvas': int(im.shape[1])}
        if n.startswith('knob'):
            px, py, pr = pivot_of(im[..., 3] > 128)
            info[n].update(pivot=[px, py], body_r=pr)
            sheet, nframes = relight(im, 320, px, py)
            from PIL import Image
            Image.fromarray(sheet, 'RGBA').save(os.path.join(dst, 'strip_' + n + '.webp'), quality=86, method=4)
            print(n, info[n], nframes, 'frames strip %dx%d' % (sheet.shape[1], sheet.shape[0]))
        else:
            print(n, info[n])
    json.dump(info, open(os.path.join(dst, 'info.json'), 'w'), indent=1)


if __name__ == '__main__':
    main()
