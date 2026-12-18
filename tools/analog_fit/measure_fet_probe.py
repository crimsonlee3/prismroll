#!/usr/bin/env python3
"""Measure a Fet76 render on the short synthetic probe and compare to the 1176 pass-1 table.

python3 measure_fet_probe.py <probe.f32> <wet.f32> <RESULT.json>

Probe layout: 17 one-second 1 kHz steps at -48..0 dBFS, then a 6 s burst:
1 s at -30, 2 s at -10, 3 s at -30. Prints static GR / harmonics / burst and a loss score.
"""
import json, sys
import numpy as np

LEVELS = list(range(-48, 1, 3))
STEP = 48000
BURST_AT = len(LEVELS) * STEP

def main():
    dry = np.fromfile(sys.argv[1], dtype="<f4").astype(np.float64)[0::2]
    wet = np.fromfile(sys.argv[2], dtype="<f4").astype(np.float64)
    wet = (wet[0::2] + wet[1::2]) * 0.5 if wet.size > dry.size else wet
    n = min(wet.size, dry.size)
    dry, wet = dry[:n], wet[:n]
    t = json.load(open(sys.argv[3]))
    tgt = {r["in_db"]: r["gr_db"] for r in t["static"]["rows"]}
    tharm = {h["level_db"]: h["h_dbc"] for h in t["harmonics_1k"]}
    bt = t["attack_release"]

    def gain(a, b):
        return 20 * np.log10(np.sqrt(np.mean(wet[a:b] ** 2)) / np.sqrt(np.mean(dry[a:b] ** 2)) + 1e-30)
    low = gain(24000, STEP)
    out, loss = {}, 0.0
    for i, lv in enumerate(LEVELS):
        a = i * STEP
        g = gain(a + 24000, a + STEP)
        gr = low - g
        out[lv] = gr
        if lv in tgt:
            loss += (gr - tgt[lv]) ** 2
    print("static GR (ours / target):")
    for lv in LEVELS:
        if lv in tgt:
            print(f"  {lv:4d}: {out[lv]:5.2f} / {tgt[lv]:5.2f}  (err {out[lv]-tgt[lv]:+.2f})")
    print(f"  onset(target -26.3 dBFS, ours see curve above)   low gain {low:.2f}")
    harm_err = 0.0
    print("harmonics H2/H3 dBc (ours / target):")
    for lv in (-30, -24, -18, -12, -6):
        a = (LEVELS.index(lv)) * STEP + 24000
        seg = wet[a:a + 24000] * np.hanning(24000)
        sp = np.abs(np.fft.rfft(seg))
        f0 = int(round(1000.0 * len(seg) / 48000))
        fund = max(sp[f0], 1e-30)
        h = [20 * np.log10(sp[k * f0] / fund + 1e-30) for k in (2, 3)]
        th = tharm.get(lv, [float("nan")] * 2)
        print(f"  {lv:4d}: H2 {h[0]:6.1f} / {th[0]:6.1f}   H3 {h[1]:6.1f} / {th[1]:6.1f}")
        harm_err += (h[0] - th[0]) ** 2 + (h[1] - th[1]) ** 2
    # burst timing from the gr sidecar
    try:
        gr = np.fromfile(sys.argv[2] + ".gr.f32", dtype="<f4").astype(np.float64)
    except OSError:
        gr = None
    rel_err = 0.0
    if gr is not None and gr.size > BURST_AT + 6 * STEP:
        up, down = BURST_AT + STEP, BURST_AT + 3 * STEP
        peak = float(gr[up:down].max())
        att = int(np.argmax(gr[up:down] >= 0.9 * peak)) if peak > 0 else 0
        after = gr[down:min(down + 4 * STEP, gr.size)]
        r63 = np.where(after <= 0.37 * peak)[0]
        r90 = np.where(after <= 0.10 * peak)[0]
        r63 = r63[0] / 48.0 if r63.size else float("nan")
        r90 = r90[0] / 48.0 if r90.size else float("nan")
        print(f"burst: peak {peak:5.2f} (target {bt['gr_db']:.2f})  att90 {att/48.0:4.1f} ms  "
              f"rel63 {r63:6.1f} (target {bt['release_63_ms']:.1f})  rel90 {r90:6.1f} (target {bt['release_90_ms']:.1f})")
        rel_err = (r63 - bt["release_63_ms"]) ** 2 + (r90 - bt["release_90_ms"]) ** 2
        loss += (peak - bt["gr_db"]) ** 2 + rel_err
    loss += harm_err * 0.05
    print(f"LOSS {loss:.3f}  (static {sum((out[l]-tgt[l])**2 for l in tgt):.3f}, harm_err {harm_err:.2f}, rel_err {rel_err:.0f})")

if __name__ == "__main__":
    main()
