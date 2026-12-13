#!/usr/bin/env python3
"""Unroll a dial into an ASCII polar map: rows = angle (-180..180, top = -180), cols = radius.
Ticks and printed labels become readable vertical/horizontal features.

usage: dial_view.py <plate.png> cx,cy,r0,r1 [--max R] [--levels N]
"""
import sys
import numpy as np

sys.path.insert(0, __file__.rsplit('/', 1)[0])
from npimg import load, gray

im, _ = load(sys.argv[1])
L = gray(im[..., :3])
A = im[..., 3]
cx, cy, r0, r1 = [float(t) for t in sys.argv[2].split(',')]
rmax = int(r1 + 6)
y0, y1 = max(0, int(cy - rmax)), min(L.shape[0], int(cy + rmax) + 1)
x0, x1 = max(0, int(cx - rmax)), min(L.shape[1], int(cx + rmax) + 1)
crop = L[y0:y1, x0:x1]
am = A[y0:y1, x0:x1]
yy, xx = np.mgrid[0:crop.shape[0], 0:crop.shape[1]]
rr = np.hypot(xx - (cx - x0), yy - (cy - y0))
th = np.degrees(np.arctan2(xx - (cx - x0), -(yy - (cy - y0))))  # 0 = up, cw +
th = np.where(np.isfinite(th), th, 0)
thm = np.where(th < -179.5, th + 360.0, th)
NA = 360  # rows: -180..180 top to bottom
NR = int(r1 - r0) + 1
out = np.zeros((NA, NR), np.float32)
cnt = np.zeros((NA, NR), np.int32)
ra = ((rr - r0)).astype(int)
ta = ((thm + 180) * (NA - 1) / 360.0).astype(int)
ok = (ra >= 0) & (ra < NR) & (ta >= 0) & (ta < NA) & (am > 200)
np.add.at(out, (ta[ok], ra[ok]), crop[ok])
np.add.at(cnt, (ta[ok], ra[ok]), 1)
prof = np.where(cnt > 0, out / np.maximum(cnt, 1), 0)
lo, hi = prof.min(), prof.max()
cols = 130
rows = min(NA, int((NA / 360.0) * (cols / 2.0) * 2.2))
step = max(1, NA // rows)
small = np.zeros((rows, cols), np.float32)
for i in range(rows):
    band = prof[i * step:(i + 1) * step].mean(0)
    rx = (np.arange(cols) + 0.5) * NR / cols
    small[i] = band[np.minimum(rx.astype(int), NR - 1)]
chars = " .:-=+*#%@"
print(f'-- dial at ({cx},{cy}) radius {r0}..{r1}  rows=-180(top)..+180(bottom) step {step} deg, cols={r0}..{r1} px')
for i in range(rows):
    ang = -180 + (i + 0.5) * step * 360 / NA
    row = ''.join(chars[min(9, int((v - lo) / (hi - lo + 1e-6) * 9.999))] for v in small[i])
    print(f'{ang:6.0f} |{row}|')
