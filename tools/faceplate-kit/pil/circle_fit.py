#!/usr/bin/env python3
"""Fit a printed circle (knob recess / bezel ring) on the plate: robust circle fit on strong
edge pixels. usage: circle_fit.py <plate.png> cx,cy,r0 [rmin,rmax] [name]"""
import sys
import numpy as np

sys.path.insert(0, __file__.rsplit('/', 1)[0])
from npimg import load, gray, gaussian

im, _ = load(sys.argv[1])
L = gray(im[..., :3])
A = im[..., 3]
cx, cy, r0 = [float(t) for t in sys.argv[2].split(',')]
rmin, rmax = (float(sys.argv[3].split(',')[0]), float(sys.argv[3].split(',')[1])) if len(sys.argv) > 3 else (r0 * 0.7, r0 * 1.3)
name = sys.argv[4] if len(sys.argv) > 4 else ''
# edges: gradient magnitude of blurred luma, where alpha solid
sx = gaussian(L, 1.0)
gx = np.gradient(sx, axis=1)
gy = np.gradient(sx, axis=0)
G = np.hypot(gx, gy)
R = int(rmax) + 10
y0, y1 = max(0, int(cy - R)), min(L.shape[0], int(cy + R) + 1)
x0, x1 = max(0, int(cx - R)), min(L.shape[1], int(cx + R) + 1)
Gc = G[y0:y1, x0:x1]
Ac = A[y0:y1, x0:x1]
yy, xx = np.mgrid[0:Gc.shape[0], 0:Gc.shape[1]]
rr = np.hypot(xx - (cx - x0), yy - (cy - y0))
sel = (rr >= rmin) & (rr <= rmax) & (Ac > 200)
thr = np.percentile(Gc[sel], 93)
edge = sel & (Gc > thr)
ys, xs = np.where(edge)
P = np.c_[xs + x0, ys + y0]
print(f'{name} candidates {len(P)} thr {thr:.1f}')
if len(P) < 8:
    sys.exit(1)
# iterative trimmed circle fit
for it in range(8):
    x, y = P[:, 0], P[:, 1]
    c = np.linalg.lstsq(np.c_[2 * x, 2 * y, np.ones(len(x))], x ** 2 + y ** 2, rcond=None)[0]
    r = np.sqrt(max(c[2] + c[0] ** 2 + c[1] ** 2, 1e-9))
    d = np.abs(np.hypot(x - c[0], y - c[1]) - r)
    keep = d < max(2.5, r * 0.04)
    if keep.sum() < 8:
        break
    P = P[keep]
print(f'{name} circle centre {c[0]:.2f} {c[1]:.2f} r {r:.2f}  kept {len(P)}')
