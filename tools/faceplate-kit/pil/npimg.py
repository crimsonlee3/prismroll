"""NumPy/Pillow helpers that replace the OpenCV calls of the faceplate-kit tools
(this checkout's Python has no cv2; the tools are plain scripts)."""
import numpy as np
from PIL import Image, ImageFilter


def load(fp):
    im = Image.open(fp).convert('RGBA')
    return np.asarray(im, np.float32), im.size


def save(a, fp):
    Image.fromarray(np.clip(a, 0, 255).astype(np.uint8), 'RGBA').save(fp)


def gray(rgba):
    """RGB luma of an RGBA array (same weights cv2 uses for BGR->GRAY)."""
    return 0.299 * rgba[..., 0] + 0.587 * rgba[..., 1] + 0.114 * rgba[..., 2]


def gaussian(a, sigma):
    """Gaussian blur of a float32 2-D array (via uint8 'L'; 8-bit headroom is enough for a blur)."""
    a = np.asarray(a, np.float32)
    lo, hi = a.min(), a.max()
    u = np.asarray((a - lo) * (255.0 / max(hi - lo, 1e-9)), np.uint8)
    b = np.asarray(Image.fromarray(u, 'L').filter(ImageFilter.GaussianBlur(sigma)), np.float32)
    return lo + b * (hi - lo) / 255.0


def median(a, k):
    """Median blur of a uint8/float 2-D array."""
    return np.asarray(Image.fromarray(np.asarray(a, np.uint8)).filter(ImageFilter.MedianFilter(k))).astype(np.float32)


def close_mask(mask, k=5):
    """Morphological close (dilate then erode) of a bool 2-D array."""
    u = np.asarray(mask, np.uint8) * 255
    d = np.asarray(Image.fromarray(u).filter(ImageFilter.MaxFilter(k)))
    e = np.asarray(Image.fromarray(d).filter(ImageFilter.MinFilter(k)))
    return e > 0


def dilate_mask(mask, k=5):
    u = np.asarray(mask, np.uint8) * 255
    return np.asarray(Image.fromarray(u).filter(ImageFilter.MaxFilter(k))) > 0


def ccl(mask):
    """Connected components (8-neighbourhood) of a bool array: labels int32, count (label 0 = bg)."""
    H, W = mask.shape
    lab = np.zeros((H, W), np.int32)
    parent = [0]
    nxt = 1
    for y in range(H):
        row = mask[y]
        if not row.any():
            continue
        lrow = lab[y]
        lprev = lab[y - 1]
        prev = lrow[0]
        for x in np.flatnonzero(row):
            up = lprev[x]
            left = lrow[x - 1]
            if up and left and up != left:
                lrow[x] = up
                a_, b_ = up, left
                while parent[a_] != a_:
                    a_ = parent[a_]
                while parent[b_] != b_:
                    b_ = parent[b_]
                if a_ != b_:
                    parent[max(a_, b_)] = min(a_, b_)
            elif up:
                lrow[x] = up
            elif left:
                lrow[x] = left
            else:
                lrow[x] = nxt
                parent.append(nxt)
                nxt += 1
    for i in range(1, nxt):
        r = i
        while parent[r] != r:
            r = parent[r]
        parent[i] = r
    root = np.array([0] + parent[1:], np.int32)
    return root[lab], nxt


def stats(labels, n):
    """Per-label bbox (x, y, w, h) and centroid (cx, cy), 1-based index = label."""
    out = {}
    idxs = np.arange(n)
    for i in range(1, n):
        ys, xs = np.where(labels == i)
        if len(xs) == 0:
            continue
        out[i] = (xs.min(), ys.min(), xs.max() - xs.min() + 1, ys.max() - ys.min() + 1,
                  xs.mean(), ys.mean(), len(xs))
    return out


def rotate(a, angle_deg, center):
    """Rotate a 2-D float32 array (or HxWxC, channel by channel) counter-clockwise about center."""
    a = np.asarray(a, np.float32)
    if a.ndim == 3:
        return np.stack([rotate(a[..., i], angle_deg, center) for i in range(a.shape[2])], axis=-1)
    im = Image.fromarray(a, 'F')
    return np.asarray(im.rotate(angle_deg, resample=Image.Resampling.BICUBIC, center=center, expand=False))


def resize(a, size, resample=Image.Resampling.BOX):
    a = np.asarray(a, np.float32)
    if a.ndim == 3:
        return np.stack([resize(a[..., i], size, resample) for i in range(a.shape[2])], axis=-1)
    im = Image.fromarray(a, 'F')
    return np.asarray(im.resize(size, resample=resample))
