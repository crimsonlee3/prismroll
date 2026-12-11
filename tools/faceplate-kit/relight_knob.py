# Turn a knob sprite with baked lighting into a filmstrip whose lighting stays fixed:
# split it into broad shading (stays put) and surface detail (turns), then recombine per angle.
import sys, numpy as np, cv2
src, out_png, frame_px, a0, a1, step, px, py = sys.argv[1], sys.argv[2], int(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5]), float(sys.argv[6]), float(sys.argv[7]), float(sys.argv[8])
im = cv2.imread(src, cv2.IMREAD_UNCHANGED).astype(np.float32) / 255.0   # BGRA
bgr, a = im[..., :3], im[..., 3]
m = (a > 0.5).astype(np.float32)
L = bgr @ np.array([0.114, 0.587, 0.299], np.float32)
sig = 40
num = cv2.GaussianBlur(L * m, (0, 0), sig); den = cv2.GaussianBlur(m, (0, 0), sig)
S = np.where(den > 1e-3, num / np.maximum(den, 1e-3), 0)
S[den <= 1e-3] = (L * m).sum() / m.sum()
S = np.maximum(S, 0.02)
albedo = bgr / S[..., None]
H, W = a.shape
angles = np.arange(a0, a1 + 1e-6, step)
cols = 16; rows = int(np.ceil(len(angles) / cols))
sheet = np.zeros((rows * frame_px, cols * frame_px, 4), np.uint8)
for i, ang in enumerate(angles):
    M = cv2.getRotationMatrix2D((px, py), -ang, 1.0)
    alb = cv2.warpAffine(albedo, M, (W, H), flags=cv2.INTER_CUBIC, borderValue=(0, 0, 0))
    al = cv2.warpAffine(a, M, (W, H), flags=cv2.INTER_CUBIC, borderValue=0)
    rgb = np.clip(alb * S[..., None], 0, 1)
    fr = np.dstack([rgb, np.clip(al, 0, 1)])
    fr = cv2.resize(fr, (frame_px, frame_px), interpolation=cv2.INTER_AREA)
    r, c = divmod(i, cols)
    sheet[r*frame_px:(r+1)*frame_px, c*frame_px:(c+1)*frame_px] = (fr * 255 + 0.5).astype(np.uint8)
cv2.imwrite(out_png, sheet)
print(len(angles), 'frames', cols, 'x', rows, sheet.shape)
