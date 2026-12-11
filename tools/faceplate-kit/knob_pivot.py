#!/usr/bin/env python3
"""Find the rotation centre of a knob sprite: a circle fitted to the round body's edge.

usage: knob_pivot.py <knob.png>
Prints the centre (image pixels and as a fraction of the canvas, for transform-origin) and the
body radius. Rotate around this point, not the canvas centre, or the knob wobbles.
"""
import sys, numpy as np
from PIL import Image
A = np.asarray(Image.open(sys.argv[1]).getchannel('A')) > 128
H, W = A.shape
rows = [y for y in range(H) if A[y].any()]
top, bot = rows[0], rows[-1]
pts = []
for y in range(top + (bot-top)//6, bot - (bot-top)//12, max(1, (bot-top)//60)):
    xs = np.where(A[y])[0]; pts += [(xs.min(), y), (xs.max(), y)]
P = np.array(pts, float); x, y = P[:, 0], P[:, 1]
c = np.linalg.lstsq(np.c_[2*x, 2*y, np.ones(len(x))], x**2+y**2, rcond=None)[0]
r = np.sqrt(c[2]+c[0]**2+c[1]**2)
print(f'pivot {c[0]:.1f} {c[1]:.1f}  ({100*c[0]/W:.2f}% {100*c[1]/H:.2f}%)  body radius {r:.1f}  canvas {W}x{H}')
