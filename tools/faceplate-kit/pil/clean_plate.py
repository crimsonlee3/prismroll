#!/usr/bin/env python3
"""Clean a Gemini faceplate: keep only the plate (drops marks floating in the transparent
surround) and remove the sparkle watermark if it sits on the plate.

usage: clean_plate.py <in.png> <out.png> [--near X,Y] [--shift DX,DY] [--rmax R]
Pillow/NumPy port of the cv2 tool (this checkout's Python has no OpenCV).
--near: where you see the sparkle (plate pixels). Without it the lower-right quarter is searched.
ALWAYS look at the result around the sparkle: if the patch copied printing into it, rerun with
--shift DX,DY (the offset to copy clean panel from, e.g. 0,80 = from 80 px above).
"""
import sys
import numpy as np

sys.path.insert(0, __file__.rsplit('/', 1)[0])
from npimg import load, save, gray, gaussian, ccl, close_mask


def astroid(R):
    s = int(R * 2 + 3)
    y, x = np.mgrid[0:s, 0:s] - s // 2
    return ((np.abs(x) / R) ** (2 / 3) + (np.abs(y) / R) ** (2 / 3) <= 1).astype(np.float32)


def match(hp, t):
    """TM_CCOEFF_NORMED of hp against template t via FFT (full map, cropped to valid area)."""
    H, W = hp.shape
    h, w = t.shape
    pad = (H + h - 1, W + w - 1)
    F = np.fft.rfft2(hp, s=pad)
    num = np.fft.irfft2(F * np.fft.rfft2(np.flipud(np.fliplr(t - t.mean())), s=pad))
    num = num[h - 1:, w - 1:][: H - h + 1, : W - w + 1]
    ones = np.ones((h, w), np.float32)
    s1 = np.fft.irfft2(F * np.fft.rfft2(np.flipud(np.fliplr(ones)), s=pad))[h - 1:, w - 1:][: H - h + 1, : W - w + 1]
    s2 = np.fft.irfft2(np.fft.rfft2(hp ** 2, s=pad) * np.fft.rfft2(np.flipud(np.fliplr(ones)), s=pad))[h - 1:, w - 1:][: H - h + 1, : W - w + 1]
    den = np.sqrt(np.maximum(s2 - s1 ** 2 / t.size, 0) * ((t - t.mean()) ** 2).sum())
    return np.where(den > 1e-6, num / np.maximum(den, 1e-6), 0)


def main():
    a = sys.argv[1:]
    near = shift = None
    rmax = 40
    no_patch = '--no-patch' in a
    if no_patch:
        a.remove('--no-patch')
    if '--near' in a:
        i = a.index('--near')
        near = tuple(int(v) for v in a[i + 1].split(','))
        del a[i:i + 2]
    if '--shift' in a:
        i = a.index('--shift')
        shift = tuple(int(v) for v in a[i + 1].split(','))
        del a[i:i + 2]
    if '--rmax' in a:
        i = a.index('--rmax')
        rmax = int(a[i + 1])
        del a[i:i + 2]
    im, _ = load(a[0])
    al = im[..., 3]
    H, W = al.shape
    m = (al > 10).astype(bool)
    lab, n = ccl(m)
    if n <= 1:
        print('no floating marks: single component')
    else:
        areas = np.bincount(lab.ravel())
        big = 1 + np.argmax(areas[1:])
        keep = close_mask(lab == big)
        im[..., 3] = np.where(keep, al, 0)
        print('kept component %d of %d' % (big, n - 1))
    L = gray(im[..., :3])
    hp = L - gaussian(L, 12)
    best = None
    for R in range(10, rmax, 2):
        t = astroid(R)
        r = match(hp, t)
        h2 = t.shape[0] // 2
        if near:
            x0, y0 = max(0, near[0] - 60 - h2), max(0, near[1] - 60 - h2)
            sub = r[y0:near[1] + 60 - h2, x0:near[0] + 60 - h2]
        else:
            y0, x0 = int(H * 0.55), int(W * 0.6)
            sub = r[y0:, x0:]
        if sub.size == 0:
            continue
        v = sub.max()
        loc = np.unravel_index(sub.argmax(), sub.shape)
        if best is None or v > best[0]:
            best = (v, R, loc[1] + x0 + h2, loc[0] + y0 + h2)
    v, R, cx, cy = best
    print('sparkle score %.2f at %d,%d R %d' % (v, cx, cy, R))
    if no_patch:
        print('patch disabled (--no-patch)')
        v = 0.0
    if v > 0.45:
        Rm = R * 1.5
        yy, xx = np.mgrid[0:H, 0:W]
        d = (np.abs(xx - cx) / Rm) ** (2 / 3) + (np.abs(yy - cy) / Rm) ** (2 / 3)
        mask = gaussian(np.clip((1.45 - d) / 0.35, 0, 1), 3)
        img = im.astype(np.float32)
        img[..., 3] = np.where((mask > 0.05) & (img[..., 3] < 235), 0, img[..., 3])
        solid = img[..., 3] >= 235
        cands = [shift] if shift else [(dx * s, dy * s) for dx, dy in [(0, 1), (0, -1), (1, 0), (-1, 0)] for s in (int(Rm * 2.3), int(Rm * 3), int(Rm * 4))]
        def shift_into(a, dx, dy):
            """Shift a by (dx, dy) with zero fill (BORDER_CONSTANT), no wrap."""
            Hh, Ww = a.shape[:2]
            out = np.zeros_like(a)
            out[max(0, dy):min(Hh, Hh + dy), max(0, dx):min(Ww, Ww + dx)] = \
                a[max(0, -dy):min(Hh, Hh - dy), max(0, -dx):min(Ww, Ww - dx)]
            return out

        bestp = None
        for dx, dy in cands:
            src = shift_into(img, dx, dy)
            need = (mask > 0.1) & solid
            if (src[..., 3][need] < 250).any():
                continue
            ring = (mask > 0.02) & (mask < 0.5) & solid
            if not ring.any():
                continue
            err = np.abs(src[..., :3] - img[..., :3])[ring].mean()
            if bestp is None or err < bestp[0]:
                bestp = (err, src, (dx, dy))
        if bestp:
            m3 = (mask * solid)[..., None]
            img[..., :3] = img[..., :3] * (1 - m3) + bestp[1][..., :3] * m3
            print('patched from offset', bestp[2])
        im = np.clip(img, 0, 255).astype(np.uint8)
    save(im, a[1])


if __name__ == '__main__':
    main()
