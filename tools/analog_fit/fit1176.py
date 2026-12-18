#!/usr/bin/env python3
"""Fit Fet76 to the 1176 pass-1 table (DEEPSEEK-1176-MODEL-HANDOFF.md).

Uses the FETFIT_* overrides compiled into Fet76 for the fitting run and the short synthetic
probe (17 one-second 1 kHz steps -48..0 dBFS, then a 6 s -30/-10/-30 burst). Runs a parallel
pattern search over the fit constants and prints the best set and the residual table.

python3 fit1176.py <RESULT_1176LN_pass1.json> [rounds]
"""
import json, math, os, subprocess, sys, tempfile, time
import numpy as np
from concurrent.futures import ProcessPoolExecutor

SR = 48000
STEP = SR
LEVELS = list(range(-48, 1, 3))
BIN = "/Users/travenlee/Documents/deepseek-harness/default-workspace/.target-slint/release/examples/analog_render"
PROBE = "/tmp/fet_probe.f32"
TARGET_JSON = sys.argv[1]
ROUNDS = int(sys.argv[2]) if len(sys.argv) > 2 else 12

# parameters: name -> (env, start, step, lo, hi, kind)  kind "lin" or "exp"
PARAMS = [
    ("inputdb", "FETFIT_INPUTDB", 7.0, 0.5, -6.0, 14.0, "lin"),
    ("threshold", "FETFIT_THRESHOLD", -17.5, 0.25, -28.0, -12.0, "lin"),
    ("slope", "FETFIT_SLOPE", 1.1625, 0.1, 0.5, 3.0, "lin"),
    ("curv", "FETFIT_CURVATURE", 0.05, 0.02, 0.0, 0.8, "lin"),
    ("knee", "FETFIT_KNEE", 4.0, 1.0, 0.0, 16.0, "lin"),
    ("drive", "FETFIT_DRIVE", 4.0, 0.3, 0.15, 8.0, "lin"),
    ("bias", "FETFIT_BIAS", 0.1, 0.05, 0.0, 0.5, "lin"),
    ("rs", "FETFIT_RS", 2.0, 0.5, 0.2, 8.0, "lin"),
    ("fast", "FETFIT_FAST", 0.7, 0.2, 0.3, 6.0, "lin"),
    ("slow", "FETFIT_SLOW", 4.5, 1.0, 1.2, 30.0, "lin"),
    ("sb", "FETFIT_SB", 0.05, 0.03, 0.0, 0.8, "lin"),
    ("sd", "FETFIT_SD", 0.05, 0.03, 0.0, 0.5, "lin"),
    ("sdur", "FETFIT_SDUR", 0.45, 0.1, 0.0, 0.9, "lin"),
    ("hold", "FETFIT_HOLD", 0.2, 0.05, 0.05, 2.0, "lin"),
]
# FETFIT_DRIVE is not wired in analog.rs; map it onto FETFIT_DRIVE -> stage drive below
ENV_DRIVE = "FETFIT_DRIVE"

def make_probe():
    def tone(lv, secs):
        t = np.arange(int(secs * SR))
        return 10 ** (lv / 20) * np.sin(2 * np.pi * 1000.0 * t / SR)
    x = np.concatenate([tone(l, 1.0) for l in LEVELS] + [tone(-30, 1.0), tone(-10, 2.0), tone(-30, 3.0)])
    x = x.astype(np.float32)
    st = np.empty(x.size * 2, dtype=np.float32); st[0::2] = x; st[1::2] = x
    st.tofile(PROBE)

def render(envs, tag):
    env = dict(os.environ)
    for k, v in envs.items():
        env[k] = str(v)
    out = f"/tmp/fit1176_{tag}.f32"
    p = subprocess.run([BIN, "fet", PROBE, out, "0=0", "1=15", "2=2", "3=4", "4=0", "5=1"],
                       env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if p.returncode != 0:
        raise RuntimeError(f"render failed for {tag}")
    return out

def measure(envs, tag="x"):
    out = render(envs, tag)
    dry = np.fromfile(PROBE, dtype="<f4").astype(np.float64)[0::2]
    wet = np.fromfile(out, dtype="<f4").astype(np.float64)
    wet = (wet[0::2] + wet[1::2]) * 0.5 if wet.size > dry.size else wet
    n = min(wet.size, dry.size); dry, wet = dry[:n], wet[:n]
    t = TARGET
    tgt = {r["in_db"]: r["gr_db"] for r in t["static"]["rows"]}
    tharm = {h["level_db"]: h["h_dbc"] for h in t["harmonics_1k"]}
    bt = t["attack_release"]
    low = 20 * np.log10(np.sqrt(np.mean(wet[24000:STEP] ** 2)) / np.sqrt(np.mean(dry[24000:STEP] ** 2)) + 1e-30)
    grs, harm = {}, {}
    for i, lv in enumerate(LEVELS):
        a = i * STEP
        g = 20 * np.log10(np.sqrt(np.mean(wet[a + 24000:a + STEP] ** 2)) / np.sqrt(np.mean(dry[a + 24000:a + STEP] ** 2)) + 1e-30)
        grs[lv] = low - g
    for lv in (-30, -24, -18, -12, -6):
        a = LEVELS.index(lv) * STEP + 24000
        seg = wet[a:a + 24000] * np.hanning(24000)
        sp = np.abs(np.fft.rfft(seg)); f0 = int(round(1000.0 * len(seg) / SR))
        fund = max(sp[f0], 1e-30)
        harm[lv] = [20 * np.log10(sp[k * f0] / fund + 1e-30) for k in (2, 3)]
    gr = np.fromfile(out + ".gr.f32", dtype="<f4").astype(np.float64)
    up, down = len(LEVELS) * STEP + STEP, len(LEVELS) * STEP + 3 * STEP
    peak = float(gr[up:down].max())
    after = gr[down:min(down + 4 * STEP, gr.size)]
    r63 = np.where(after <= 0.37 * peak)[0]; r63 = r63[0] / 48.0 if r63.size else float("nan")
    r90 = np.where(after <= 0.10 * peak)[0]; r90 = r90[0] / 48.0 if r90.size else float("nan")
    return {"gr": grs, "harm": harm, "peak": peak, "r63": r63, "r90": r90, "low": low}

def loss(m):
    t = TARGET
    tgt = {r["in_db"]: r["gr_db"] for r in t["static"]["rows"]}
    tharm = {h["level_db"]: h["h_dbc"] for h in t["harmonics_1k"]}
    bt = t["attack_release"]
    ls = 0.0
    for lv, v in m["gr"].items():
        if lv in tgt and lv != -12:  # the -12 artifact point is not fitted
            ls += (v - tgt[lv]) ** 2
    lh = 0.0
    for lv, v in m["harm"].items():
        lh += (v[0] - tharm[lv][0]) ** 2 + (v[1] - tharm[lv][1]) ** 2
    lb = (m["peak"] - bt["gr_db"]) ** 2
    lb += ((m["r63"] - bt["release_63_ms"]) / 45.0) ** 2 * 4.0
    lb += ((m["r90"] - bt["release_90_ms"]) / 195.0) ** 2 * 4.0
    return ls + 0.25 * lh + lb, ls, lh, lb

TARGET = json.load(open(TARGET_JSON))

def envs_of(vals):
    e = {}
    for (name, env, *_rest), v in zip(PARAMS, vals):
        e[env] = v
    return e

def evaluate(args):
    vals, tag = args
    try:
        m = measure(envs_of(vals), tag)
        l = loss(m)[0]
        if not math.isfinite(l):
            return 1e9, m
        return l, m
    except Exception as ex:
        return 1e9, {"err": str(ex)}

def main():
    global TARGET
    make_probe()
    TARGET = json.load(open(TARGET_JSON))
    vals = [p[2] for p in PARAMS]
    steps = [p[3] for p in PARAMS]
    lo = [p[4] for p in PARAMS]; hi = [p[5] for p in PARAMS]
    base_loss, base_m = evaluate((vals, "base"))
    print("start loss", round(base_loss, 2), "static", base_m["gr"])
    ex = ProcessPoolExecutor(max_workers=8)
    tag_n = 0
    for rnd in range(ROUNDS):
        moved = False
        for pi, p in enumerate(PARAMS):
            cand = []
            for sgn in (1, -1):
                v = list(vals); v[pi] = min(max(v[pi] + sgn * steps[pi], lo[pi]), hi[pi])
                cand.append(v)
            res = list(ex.map(evaluate, [(c, f"{rnd}_{pi}_{k}") for k, c in enumerate(cand)]))
            best = min(res, key=lambda r: r[0])
            if best[0] < base_loss - 1e-6:
                vals = cand[res.index(best)]
                base_loss, base_m = best
                moved = True
        if not moved:
            steps = [s * 0.5 for s in steps]
            if max(steps) < 1e-3:
                break
        print(f"round {rnd}: loss {base_loss:.2f}  " + " ".join(f"{n}={v:.3f}" for (n, *_), v in zip(PARAMS, vals)))
    ex.shutdown()
    m = evaluate((vals, "final"))[1]
    print("best constants:")
    for (n, env, *_), v in zip(PARAMS, vals):
        print(f"  {n:10s} {v:.4f}")
    t = TARGET
    tgt = {r["in_db"]: r["gr_db"] for r in t["static"]["rows"]}
    print("static GR ours/target:")
    for lv in LEVELS:
        if lv in tgt:
            print(f"  {lv:4d}: {m['gr'][lv]:6.2f} / {tgt[lv]:6.2f}  err {m['gr'][lv]-tgt[lv]:+.2f}")
    th = {h["level_db"]: h["h_dbc"] for h in t["harmonics_1k"]}
    print("harmonics H2/H3 (ours / target):")
    for lv, v in m["harm"].items():
        print(f"  {lv:4d}: {v[0]:6.1f}/{th[lv][0]:6.1f}  {v[1]:6.1f}/{th[lv][1]:6.1f}")
    bt = t["attack_release"]
    print(f"burst: peak {m['peak']:.2f}/{bt['gr_db']:.2f}  r63 {m['r63']:.1f}/{bt['release_63_ms']:.1f}  r90 {m['r90']:.1f}/{bt['release_90_ms']:.1f}")
    print("final loss", round(loss(m)[0], 3))

if __name__ == "__main__":
    main()
