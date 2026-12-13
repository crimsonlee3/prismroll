#!/usr/bin/env python3
"""Measure knob dials on a faceplate from their printed ticks/dots.

usage: measure.py <plate.png> <out_overlay.png> name:x,y,r [name:x,y,r ...]
x,y = your rough centre, r = rough knob radius (plate pixels). Prints the refined centre and the
angle of every tick found (0 = up, clockwise +); draws them on the overlay. LOOK at the overlay:
dense printed scales and labels can fool it. When it fails, read 5-10 tick/dot positions off a
ruler view (ruler.py) and fit them with fit_ticks.py instead.
Pillow/NumPy port of the cv2 tool (this checkout's Python has no OpenCV).
"""
import sys
import os

import numpy as np

sys.path.insert(0, __file__.rsplit('/', 1)[0])
from npimg import load, gray, median, ccl, stats


def analyse(fp, cx, cy, r_knob, r_in=1.02, r_out=1.75, dark_plate=None):
    """Tick marks around a knob: refined centre and the angle of each tick (0 = up, cw +)."""
    cx0, cy0 = cx, cy
    L = gray(fp[..., :3])
    A = fp[..., 3]
    H, W = L.shape
    R = int(r_knob * r_out) + 6
    x0, y0 = max(0, int(cx - R)), max(0, int(cy - R))
    x1, y1 = min(W, int(cx + R)), min(H, int(cy + R))
    P = L[y0:y1, x0:x1]
    A2 = A[y0:y1, x0:x1]
    bgm = median(P, 15)
    if dark_plate is None:
        dark_plate = np.median(P) < 110
    d = (P - bgm) if dark_plate else (bgm - P)
    mk = (d > 18) & (A2 > 200)
    lab, n = ccl(mk)
    pts = []
    if n > 1:
        st = stats(lab, n)
        for i in range(1, n):
            if i not in st:
                continue
            x, y, w, h, px, py, ar = st[i]
            if ar < 2 or ar > 120 or max(w, h) > 14:
                continue
            pxx, pyy = px + x0, py + y0
            rr = np.hypot(pxx - cx, pyy - cy)
            if r_knob * r_in < rr < r_knob * r_out:
                pts.append((pxx, pyy, ar, max(w, h)))
    if len(pts) < 3:
        return None
    # Separate thin radial ticks from printed digits: a tick is narrow in angle.
    P3 = np.array([(p[0], p[1]) for p in pts], float)
    ang = np.degrees(np.arctan2(P3[:, 0] - cx, -(P3[:, 1] - cy)))
    rad = np.hypot(P3[:, 0] - cx, P3[:, 1] - cy)
    angular_width = np.array([p[3] * 360.0 / (2 * np.pi * r) for p, r in zip(pts, rad)])
    keeps = angular_width <= 7.0
    if keeps.sum() < 3:
        keeps = np.ones(len(P3), bool)
    P2 = P3[keeps]
    if len(P2) < 3:
        return None
    Q = P2
    for it in range(6):
        rr = np.hypot(Q[:, 0] - cx, Q[:, 1] - cy)
        med = np.median(rr)
        if it > 0:
            Q = Q[np.abs(rr - med) < max(4, 0.12 * med)]
        if len(Q) < 5:
            break
        x, y = Q[:, 0], Q[:, 1]
        c = np.linalg.lstsq(np.c_[2 * x, 2 * y, np.ones(len(x))], x ** 2 + y ** 2, rcond=None)[0]
        if np.hypot(c[0] - cx0, c[1] - cy0) < r_knob * 0.4:
            cx, cy = c[0], c[1]
        rr = np.hypot(P2[:, 0] - cx, P2[:, 1] - cy)
        med = np.median(np.hypot(Q[:, 0] - cx, Q[:, 1] - cy))
        Q = P2[np.abs(rr - med) < max(4, 0.1 * med)]
    ang = np.degrees(np.arctan2(Q[:, 0] - cx, -(Q[:, 1] - cy)))
    rad = np.hypot(Q[:, 0] - cx, Q[:, 1] - cy)
    o = np.argsort(ang)
    return {'cx': float(cx), 'cy': float(cy), 'angles': [round(float(v), 1) for v in ang[o]], 'radius': float(np.median(rad))}


def main():
    from PIL import Image, ImageDraw
    fp, _ = load(sys.argv[1])
    vis = np.asarray(Image.fromarray(np.clip(fp[..., :3], 0, 255).astype(np.uint8)))
    img = Image.fromarray(vis)
    dr = ImageDraw.Draw(img)
    for arg in sys.argv[3:]:
        name, v = arg.split(':')
        x, y, r = [float(t) for t in v.split(',')]
        a = analyse(fp, x, y, r)
        if a:
            x, y = a['cx'], a['cy']
            print(name, 'centre %.1f %.1f ring %.0f' % (x, y, a['radius']), 'ticks', a['angles'])
            for ang in a['angles']:
                px = x + a['radius'] * np.sin(np.radians(ang))
                py = y - a['radius'] * np.cos(np.radians(ang))
                dr.ellipse([px - 3, py - 3, px + 3, py + 3], fill=(255, 0, 0))
        else:
            print(name, 'no ring found')
        dr.ellipse([x - r, y - r, x + r, y + r], outline=(0, 255, 0))
        dr.text((x - r, y - r - 14), name, fill=(0, 255, 255))
    img.save(sys.argv[2])
    print('overlay ->', sys.argv[2])


if __name__ == '__main__':
    main()
