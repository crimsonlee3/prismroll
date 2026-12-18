#!/usr/bin/env python3
"""Fit the Fet76 release knob and the two-stage release shape (UA 1176LN #2, 2026-12-17).

Targets (DEEPSEEK-1176-MODEL-HANDOFF.md 6b, ratio 4, input 24 / output 24):
  stop 1 (slowest): r63 1207, r90 2229, GR@-24 4.0, onset -28.2
  stop 5 (loaded):  r63 337,  r90 1269, GR@-24 3.2, onset -27.1
  stop 7 (fastest): r63 158,  r90 1061, GR@-24 2.8, onset -26.6

Fits: the release table anchors at stops 1/5/7 (the other stops interpolated in log
frequency), the fixed floor of the slow stage (FET_RELEASE_SLOW_FLOOR_S), the slow/fast
factors, the slow share duration and the hold time. Uses the FETFIT_* env hooks.

python3 fit1176_release.py [rounds]
"""
import math, os, sys
from concurrent.futures import ProcessPoolExecutor
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fit1176_set as fs

TARGETS = [
    (0, 1, {"r63": 1207, "r90": 2229, "gr24": 4.0, "onset": -28.2}),
    (4, 5, {"r63": 337, "r90": 1269, "gr24": 3.2, "onset": -27.1}),
    (6, 7, {"r63": 158, "r90": 1061, "gr24": 2.8, "onset": -26.6}),
]
# name, env, start, step, lo, hi
PARAMS = [
    ("a1", "ANCH1", 650.0, 80.0, 150.0, 2000.0),
    ("a5", "ANCH5", 165.0, 30.0, 40.0, 600.0),
    ("a7", "ANCH7", 44.0, 12.0, 10.0, 200.0),
    ("floor", "FETFIT_SLOWFLOOR", 0.6, 0.2, 0.0, 2.5),
    ("slow", "FETFIT_SLOW", 2.0, 0.5, 0.5, 8.0),
    ("fast", "FETFIT_FAST", 0.9, 0.15, 0.2, 3.0),
    ("sdur", "FETFIT_SDUR", 0.45, 0.08, 0.05, 0.85),
    ("hold", "FETFIT_HOLD", 1.5, 0.3, 0.3, 3.5),
]


def release_table(a1, a5, a7):
    """7 table values from the three anchors; log interpolation between them."""
    def interp(x, y, n):
        return [float(np.exp(np.log(x) + (np.log(y) - np.log(x)) * i / n)) for i in range(n)]
    t = interp(a1, a5, 4)          # indices 0..3 (stop 1..4)
    t2 = interp(a5, a7, 2)         # indices 4..5
    return t + t2 + [a7]


def envs_of(vals):
    d = {p[1]: v for p, v in zip(PARAMS, vals)}
    tab = release_table(d["ANCH1"], d["ANCH5"], d["ANCH7"])
    e = {
        "FETFIT_RELTAB": ",".join(f"{x:.3f}" for x in tab),
        "FETFIT_SLOWFLOOR": d["FETFIT_SLOWFLOOR"],
        "FETFIT_SLOW": d["FETFIT_SLOW"],
        "FETFIT_FAST": d["FETFIT_FAST"],
        "FETFIT_SDUR": d["FETFIT_SDUR"],
        "FETFIT_HOLD": d["FETFIT_HOLD"],
        "FETFIT_RS": 1.0,          # the table is already the base time in ms
        "FETFIT_SB": 0.0,
        "FETFIT_SD": 0.005,
    }
    return e


def measure_one(args):
    ratio, ridx, vals, tag = args
    envs = envs_of(vals)
    m = fs.measure(envs, tag, ratio, ridx)
    return m


def loss(ms, vals):
    tot = 0.0
    parts = []
    for (ridx, stop, t), m in zip(TARGETS, ms):
        if m is None or not math.isfinite(m["r63"]) or not math.isfinite(m["r90"]):
            return 1e9, parts
        ls = ((m["r63"] - t["r63"]) / t["r63"]) ** 2 * 100 + ((m["r90"] - t["r90"]) / t["r90"]) ** 2 * 100
        # the static moves a little with the release knob (program dependence); light weight
        ls += ((m["gr"][-24] - t["gr24"]) / 0.6) ** 2 * 0.5
        if m["onset"] is not None:
            ls += ((m["onset"] - t["onset"]) / 1.0) ** 2 * 0.3
        tot += ls
        parts.append((stop, round(m["r63"], 0), round(m["r90"], 0)))
    return tot, parts


def evaluate(args):
    vals, tag = args
    try:
        ms = [measure_one((0, ridx, vals, f"{tag}_{ridx}")) for ridx, _, _ in TARGETS]
        l, parts = loss(ms, vals)
        if not math.isfinite(l):
            return 1e9, ms, parts
        return l, ms, parts
    except Exception as e:
        return 1e9, [], [(str(e),)]


def main():
    rounds = int(sys.argv[1]) if len(sys.argv) > 1 else 8
    fs.make_probe()
    vals = [p[2] for p in PARAMS]
    steps = [p[3] for p in PARAMS]
    lo = [p[4] for p in PARAMS]; hi = [p[5] for p in PARAMS]
    base, bm, bparts = evaluate((vals, "base"))
    print(f"start loss {base:.2f} {bparts}", flush=True)
    ex = ProcessPoolExecutor(max_workers=8)
    for rnd in range(rounds):
        moved = False
        for pi, p in enumerate(PARAMS):
            cand = []
            for sgn in (1, -1):
                v = list(vals); v[pi] = min(max(v[pi] + sgn * steps[pi], lo[pi]), hi[pi])
                cand.append(v)
            res = list(ex.map(evaluate, [(c, f"r{rnd}_{pi}_{k}") for k, c in enumerate(cand)]))
            best = min(res, key=lambda r: r[0])
            if best[0] < base - 1e-6:
                vals = cand[res.index(best)]
                base, bm, bparts = best
                moved = True
        if not moved:
            steps = [s * 0.5 for s in steps]
            if max(steps) < 1e-3:
                break
        print(f"  round {rnd}: loss {base:.2f} {bparts}  " +
              " ".join(f"{n}={v:.3f}" for (n, *_), v in zip(PARAMS, vals)), flush=True)
    ex.shutdown()
    l, ms, parts = evaluate((vals, "final"))
    print("best:", {n: round(v, 3) for (n, *_), v in zip(PARAMS, vals)})
    print("release table:", [round(x, 1) for x in release_table(vals[0], vals[1], vals[2])])
    for (ridx, stop, t), m in zip(TARGETS, ms):
        print(f"  stop {stop}: r63 {m['r63']:.0f}/{t['r63']}  r90 {m['r90']:.0f}/{t['r90']}  GR@-24 {m['gr'][-24]:.2f}/{t['gr24']}  onset {m['onset']:.1f}/{t['onset']}")
    print("final loss", round(l, 2))


if __name__ == "__main__":
    main()
