#!/usr/bin/env python3
"""A faceplate with a pixel ruler on the edges, for reading positions by eye.
usage: ruler.py <plate.png> <out.png> [x0,y0,x1,y1 crop] [zoom]  (Pillow/NumPy port)"""
import sys

import numpy as np
from PIL import Image, ImageDraw

im = Image.open(sys.argv[1]).convert('RGB')
ox = oy = 0
if len(sys.argv) > 3:
    x0, y0, x1, y1 = [int(v) for v in sys.argv[3].split(',')]
    im = im.crop((x0, y0, x1, y1))
    ox, oy = x0, y0
z = float(sys.argv[4]) if len(sys.argv) > 4 else 1
if z != 1:
    im = im.resize((int(im.width * z), int(im.height * z)), Image.Resampling.NEAREST)
dr = ImageDraw.Draw(im)
step = 10 if z >= 2 else 50
for v in range(0, int(im.width / z), step):
    X = int(v * z)
    dr.line([(X, 0), (X, 6 if v % (step * 2) else 12)], fill=(0, 255, 255))
    if v % (step * 2) == 0:
        dr.text((X + 2, 22), str(v + ox), fill=(0, 255, 255))
for v in range(0, int(im.height / z), step):
    Y = int(v * z)
    dr.line([(0, Y), (6 if v % (step * 2) else 12, Y)], fill=(0, 255, 255))
    if v % (step * 2) == 0:
        dr.text((14, Y + 4), str(v + oy), fill=(0, 255, 255))
im.save(sys.argv[2])
print('ruler ->', sys.argv[2])
