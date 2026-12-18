#!/usr/bin/env python3
"""Measure a 1176 render against the DEEPSEEK-1176 pass-1 table.

python3 probe1176.py <capture.json> <dry.wav> <wet.f32> [--target RESULT.json]

Static GR per step (dBFS in), 1 kHz harmonics H2..H5 (dBc re fundamental) from the step
segments, and the burst timing from the .gr.f32 sidecar. Prints the target numbers next to
ours so the fit can be judged in one glance.
"""
import json, sys, wave
import numpy as np

def read_wav(path):
    w = wave.open(path, "rb")
    raw = w.readframes(w.getnframes()); ch = w.getnchannels(); sw = w.getsampwidth()
    if sw == 3:
        b = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
        x = (b[:, 0] | (b[:, 1] << 8) | (b[:, 2] << 24 >> 8)).astype(np.float64) / 8388608.0
    elif sw == 2:
        x = np.frombuffer(raw, dtype="<i2").astype(np.float64) / 32768.0
    else:
        x = np.frombuffer(raw, dtype="<i4").astype(np.float64) / 2147483648.0
    if ch == 2:
        x = (x[0::2] + x[1::2]) * 0.5
    return x

def main():
    js = json.load(open(sys.argv[1]))
    dry = read_wav(sys.argv[2])
    wet = np.fromfile(sys.argv[3], dtype="<f4").astype(np.float64)
    if wet.size == dry.size:
        pass  # already mono
    elif wet.size % 2 == 0:
        wet = (wet[0::2] + wet[1::2]) * 0.5  # stereo interleaved render
    wet = wet[: dry.size]
    segs = {s["name"]: s for s in js["segments"]}
    steps = [s for s in js["segments"] if s["name"] == "step"]
    tgt = {}
    if "--target" in sys.argv:
        t = json.load(open(sys.argv[sys.argv.index("--target") + 1]))
        tgt = {"static": {r["in_db"]: r["gr_db"] for r in t["static"]["rows"]},
               "harm": {h["level_db"]: h["h_dbc"] for h in t["harmonics_1k"]},
               "burst": t["attack_release"]}
    print("static (in dBFS: our GR / target GR):")
    low = None
    for s in steps:
        a, n = s["start"], s["length"]
        # Same window as analyze.py: skip 0.25 s at each edge (settle).
        seg = slice(a + 12000, a + n - 12000)
        g = 20 * np.log10(np.sqrt(np.mean(wet[seg] ** 2)) / np.sqrt(np.mean(dry[seg] ** 2)) + 1e-30)
        if s["level_db"] == -48:
            low = g
        print(f"  {s['level_db']:4d}: gain {g:+6.2f} dB", end="")
        if tgt:
            print(f"  target GR {tgt['static'].get(s['level_db'], float('nan')):5.2f}  ours GR {low - g:5.2f}  (after low-gain offset)")
        else:
            print()
    print("harmonics at 1 kHz (H2/H3/H4/H5 dBc re fundamental; ours / target):")
    for s in steps:
        if s["level_db"] not in (-30, -24, -18, -12, -6):
            continue
        a, n = s["start"] + s["length"] // 2, s["length"] // 2
        x = wet[a:a + n] * np.hanning(n)
        sp = np.abs(np.fft.rfft(x))
        f0 = int(round(1000.0 * n / 48000))
        fund = sp[f0]
        h = []
        for k in range(2, 6):
            h.append(20 * np.log10(sp[k * f0] / max(fund, 1e-30) + 1e-30))
        t = tgt["harm"].get(s["level_db"]) if tgt else None
        print(f"  {s['level_db']:4d}: " + " ".join(f"{v:6.1f}" for v in h) + (f"   target {t[0]:6.1f} {t[1]:6.1f}" if t else ""))
    # burst timing from the gr sidecar
    try:
        gr = np.fromfile(sys.argv[3] + ".gr.f32", dtype="<f4").astype(np.float64)
    except OSError:
        gr = None
    if gr is not None:
        for b in [s for s in js["segments"] if s["name"].startswith("burst")]:
            up, down = b["start"] + b["up_at"], b["start"] + b["down_at"]
            seg = gr[up:down]
            pk = seg.max()
            # attack: first time the GR crosses 90% of the burst's peak, from the up point
            idx = np.argmax(gr[up:up + 48000] > 0.9 * pk) if pk > 0 else 0
            att90 = idx / 48.0
            after = gr[down:down + 48000 * 4]
            rel = np.where(after < 0.37 * pk)[0]
            r63 = rel[0] / 48.0 if rel.size else float("nan")
            rel = np.where(after < 0.10 * pk)[0]
            r90 = rel[0] / 48.0 if rel.size else float("nan")
            print(f"  {b['name']}: peak {pk:5.2f} dB  att90 {att90:6.1f} ms  rel63 {r63:7.1f} ms  rel90 {r90:7.1f} ms")
        if tgt:
            bt = tgt["burst"]
            print(f"  target burst: peak {bt['gr_db']:5.2f} dB  att90 {bt['attack_90_ms']:6.1f} ms  rel63 {bt['release_63_ms']:7.1f} ms  rel90 {bt['release_90_ms']:7.1f} ms")

if __name__ == "__main__":
    main()
