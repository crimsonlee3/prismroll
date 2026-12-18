#!/usr/bin/env python3
"""Fit Fet76 per-ratio static + harmonic targets (Access Analog 2026-12-17, UA 1176LN #2).

Targets: DEEPSEEK-1176-MODEL-HANDOFF.md s6 table + RESULT_1176LN2_ratio-set.json harmonics.
Each ratio button is fitted separately with the FETFIT_* overrides in analog.rs:
  ratio 4  release 5 (as loaded)  run6
  ratio 8  run5, ratio 12 run4, ratio 20 run3
(units: all #2, input 24 / output 24, attack as loaded.)

python3 fit1176_ratio.py <ratio:4|8|12|20> [rounds]
"""
import json, math, os, sys
from concurrent.futures import ProcessPoolExecutor
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fit1176_set as fs

TARGETS = {
    4: {"onset": -27.1, "gr": {-24: 3.2, -18: 8.3, -12: 13.5, -6: 18.8, 0: 24.1},
        "burst": 14.9, "r63": 337, "r90": 1269,
        "harm": {-30: (-66.6, -67.5), -24: (-58.6, -57.6), -18: (-58.8, -55.1),
                 -12: (-59.6, -55.2), -6: (-50.8, -56.5)}},
    8: {"onset": -25.1, "gr": {-24: 1.6, -18: 7.0, -6: 18.1, 0: 23.7},
        "burst": 14.1, "r63": 333, "r90": 1276,
        "harm": {-30: (-66.9, -67.5), -24: (-58.5, -56.0), -18: (-56.5, -52.5),
                 -6: (-50.2, -54.6)}},
    12: {"onset": -23.7, "gr": {-24: 0.8, -18: 6.3, -12: 12.0, -6: 17.7, 0: 23.4},
         "burst": 13.6, "r63": 330, "r90": 1273,
         "harm": {-30: (-66.6, -67.8), -24: (-58.9, -55.9), -18: (-55.5, -51.2),
                  -12: (-56.8, -51.7), -6: (-50.2, -53.8)}},
    20: {"onset": -22.5, "gr": {-24: 0.0, -18: 4.9, -12: 10.7, -6: 16.6, 0: 22.4},
         "burst": 12.4, "r63": 318, "r90": 1248,
         "harm": {-30: (-66.5, -67.7), -24: (-60.2, -56.4), -18: (-54.2, -48.8),
                  -12: (-56.4, -48.9), -6: (-50.8, -51.1)}},
}
RATIO_INDEX = {4: 0, 8: 1, 12: 2, 20: 3}
PARAMS = [
    ("threshold", "FETFIT_THRESHOLD", -17.5, 0.5, -32.0, -8.0),
    ("slope", "FETFIT_SLOPE", 1.1625, 0.15, 0.5, 5.0),
    ("curv", "FETFIT_CURVATURE", 0.05, 0.02, 0.0, 1.0),
    ("drive", "FETFIT_DRIVE", 0.5, 0.08, 0.1, 4.0),
    ("bias", "FETFIT_BIAS", 0.15, 0.04, 0.0, 0.6),
    ("knee", "FETFIT_KNEE", 4.0, 1.0, 0.0, 14.0),
    ("predrive", "FETFIT_PREDRIVE", 0.3, 0.12, 0.0, 3.0),
    ("prebias", "FETFIT_PREBIAS", 0.25, 0.08, 0.0, 1.0),
]
STARTS = {
    4:  {"threshold": -17.5, "slope": 1.5, "curv": 0.045, "drive": 0.44, "bias": 0.11, "knee": 4.0, "predrive": 0.3, "prebias": 0.25},
    8:  {"threshold": -14.75, "slope": 1.525, "curv": 0.05, "drive": 0.64, "bias": 0.06, "knee": 2.0, "predrive": 0.3, "prebias": 0.25},
    12: {"threshold": -13.1, "slope": 2.6, "curv": 0.13, "drive": 0.62, "bias": 0.06, "knee": 1.0, "predrive": 0.3, "prebias": 0.25},
    20: {"threshold": -11.9, "slope": 3.3, "curv": 0.13, "drive": 0.77, "bias": 0.04, "knee": 1.0, "predrive": 0.3, "prebias": 0.25},
}


def loss(m, t):
    ls = 0.0
    if m["onset"] is not None:
        ls += (m["onset"] - t["onset"]) ** 2
    for lv, tv in t["gr"].items():
        ls += (m["gr"][lv] - tv) ** 2
    lb = (m["burst"] - t["burst"]) ** 2
    lh = 0.0
    for lv, (h2, h3) in t["harm"].items():
        our = m["harm"][lv]
        lh += (our[0] - h2) ** 2 + (our[1] - h3) ** 2
    return ls + lb + 0.08 * lh, ls, lb, lh


def evaluate(args):
    ratio, vals, tag = args
    envs = {env: v for (n, env, *_), v in zip(PARAMS, vals)}
    try:
        m = fs.measure(envs, tag, RATIO_INDEX[ratio], 4)
        l, ls, lb, lh = loss(m, TARGETS[ratio])
        if not math.isfinite(l):
            return 1e9, m, (ls, lb, lh)
        return l, m, (ls, lb, lh)
    except Exception as e:
        return 1e9, {"err": str(e)}, (0, 0, 0)


def main():
    ratio = int(sys.argv[1])
    rounds = int(sys.argv[2]) if len(sys.argv) > 2 else 8
    fs.make_probe()
    vals = [STARTS[ratio][p[0]] for p in PARAMS]
    steps = [p[3] for p in PARAMS]
    lo = [p[4] for p in PARAMS]; hi = [p[5] for p in PARAMS]
    base, bm, bparts = evaluate((ratio, vals, "base"))
    print(f"ratio {ratio}: start loss {base:.2f}", flush=True)
    ex = ProcessPoolExecutor(max_workers=8)
    for rnd in range(rounds):
        moved = False
        for pi, p in enumerate(PARAMS):
            cand = []
            for sgn in (1, -1):
                v = list(vals); v[pi] = min(max(v[pi] + sgn * steps[pi], lo[pi]), hi[pi])
                cand.append(v)
            res = list(ex.map(evaluate, [(ratio, c, f"r{ratio}_{rnd}_{pi}_{k}") for k, c in enumerate(cand)]))
            best = min(res, key=lambda r: r[0])
            if best[0] < base - 1e-6:
                vals = cand[res.index(best)]
                base, bm, bparts = best
                moved = True
        if not moved:
            steps = [s * 0.5 for s in steps]
            if max(steps) < 1e-3:
                break
        print(f"  round {rnd}: loss {base:.2f}  " + " ".join(f"{n}={v:.4f}" for (n, *_), v in zip(PARAMS, vals)), flush=True)
    ex.shutdown()
    t = TARGETS[ratio]
    l, m, parts = evaluate((ratio, vals, "final"))
    print("best:", {n: round(v, 4) for (n, *_), v in zip(PARAMS, vals)})
    print("  parts static/burst/harm", tuple(round(x, 2) for x in parts))
    print(f"  onset ours {m['onset']}, target {t['onset']}")
    for lv, tv in t["gr"].items():
        print(f"  GR@{lv}: ours {m['gr'][lv]:.2f} / {tv}")
    print(f"  burst {m['burst']:.2f} / {t['burst']}  rel {m['r63']:.0f}/{t['r63']} {m['r90']:.0f}/{t['r90']}")
    for lv, (h2, h3) in t["harm"].items():
        print(f"  H@{lv}: H2 {m['harm'][lv][0]:.1f} / {h2}   H3 {m['harm'][lv][1]:.1f} / {h3}")


if __name__ == "__main__":
    main()
