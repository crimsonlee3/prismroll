#!/usr/bin/env python3
"""Tick-energy profile of a dial: bright-mark energy per 1 deg of angle in a radius band.

usage: tick_profile.py <plate.png> cx,cy,r0,r1 [dark|light]
Prints every angle with energy, as a bar chart and a peak list.
"""
import sys
import numpy as np

sys.path.insert(0, __file__.rsplit('/', 1)[0])
from npimg import load, gray, median

im, _ = load(sys.argv[1])
L = gray(im[..., :3])
A = im[..., 3]
cx, cy = [float(t) for t in sys.argv[2].split(',')]
r0, r1 = [float(t) for t in sys.argv[3].split(',')]
dark = sys.argv[4] if len(sys.argv) > 4 else 'dark'
R = int(r1) + 6
y0, y1 = max(0, int(cy - R)), min(L.shape[0], int(cy + R) + 1)
x0, x1 = max(0, int(cx - R)), min(L.shape[1], int(cx + R) + 1)
P = L[y0:y1, x0:x1]
A2 = A[y0:y1, x0:x1]
bgm = median(P, 15)
d = (P - bgm) if dark == 'dark' else (bgm - P)
mk = (d > 18) & (A2 > 200)
yy, xx = np.mgrid[0:mk.shape[0], 0:mk.shape[1]]
rr = np.hypot(xx - (cx - x0), yy - (cy - y0))
th = np.degrees(np.arctan2(xx - (cx - x0), -(yy - (cy - y0))))
th = np.where(th < -179.5, th + 360.0, th)
ok = (rr >= r0) & (rr <= r1) & mk
energy = np.bincount(np.clip(th[ok].astype(int), 0, 359), minlength=360)
print('angles with energy (deg, energy):')
for a in np.flatnonzero(energy):
    print(f'{a-180:+d} {energy[a]}')
# peaks: local maxima above 2
peaks = [a for a in range(360) if energy[a] >= 2 and energy[a] >= energy[(a - 1) % 360] and energy[a] >= energy[(a + 1) % 360]]
print('peaks:', [(a - 180) for a in peaks])
print('total energy', int(energy.sum()))
