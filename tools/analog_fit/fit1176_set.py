#!/usr/bin/env python3
"""Fit Fet76 to the 1176 ratio set and release-knob set (Access Analog 2026-12-17, unit #2).

Targets (DEEPSEEK-1176-MODEL-HANDOFF.md section 6, 6b):
  ratio 4/8/12/20 at attack 3, release 5 (as loaded), input 24 / output 24:
    onset, GR at -24/-18/-12/-6/0, burst GR, release 63/90
  release knob 7 / 5 / 1 at ratio 4

The probe is synthetic (17 x 1 s 1 kHz steps -48..0 dBFS, then the capture's burst timing:
1 s -30, 1.5 s -10, 4 s -30). Renders use the FETFIT_* overrides in analog.rs.

python3 fit1176_set.py [--measure] [--fit N] [--json]
"""
import json, os, subprocess, sys
import numpy as np

SR = 48000
STEP = SR
LEVELS = list(range(-48, 1, 3))
BIN = "/Users/travenlee/Documents/deepseek-harness/default-workspace/.target-slint/release/examples/analog_render"
PROBE = "/tmp/fet_probe_set.f32"

TARGETS = {
    "ratio4": {"ratio": 0, "release": 4, "onset": -27.1,
               "gr": {-24: 3.2, -18: 8.3, -12: 13.5, -6: 18.8, 0: 24.1},
               "burst": 14.9, "r63": 337, "r90": 1269},
    "ratio8": {"ratio": 1, "release": 4, "onset": -25.1,
               "gr": {-24: 1.6, -18: 7.0, -6: 18.1, 0: 23.7},
               "burst": 14.1, "r63": 333, "r90": 1276},
    "ratio12": {"ratio": 2, "release": 4, "onset": -23.7,
                "gr": {-24: 0.8, -18: 6.3, -12: 12.0, -6: 17.7, 0: 23.4},
                "burst": 13.6, "r63": 330, "r90": 1273},
    "ratio20": {"ratio": 3, "release": 4, "onset": -22.5,
                "gr": {-24: 0.0, -18: 4.9, -12: 10.7, -6: 16.6, 0: 22.4},
                "burst": 12.4, "r63": 318, "r90": 1248},
    "release7": {"ratio": 0, "release": 6, "onset": -26.6, "gr": {-24: 2.8},
                 "r63": 158, "r90": 1061},
    "release1": {"ratio": 0, "release": 0, "onset": -28.2, "gr": {-24: 4.0},
                 "r63": 1207, "r90": 2229},
}


def make_probe():
    def tone(lv, secs):
        t = np.arange(int(secs * SR)) / SR
        return 10 ** (lv / 20) * np.sin(2 * np.pi * 1000.0 * t)
    x = np.concatenate([tone(l, 1.0) for l in LEVELS] +
                       [tone(-30, 1.0), tone(-10, 1.5), tone(-30, 4.0)]).astype(np.float32)
    st = np.empty(x.size * 2, dtype=np.float32); st[0::2] = x; st[1::2] = x
    st.tofile(PROBE)


def render(envs, tag):
    env = dict(os.environ)
    for k, v in envs.items():
        env[k] = str(v)
    out = f"/tmp/fit_set_{tag}.f32"
    cmd = [BIN, "fet", PROBE, out, "0=0", "1=15", "2=2", "4=0", "5=1"]
    subprocess.run(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    return out


def measure(envs, tag, ratio, release):
    env = dict(envs); env["TAG"] = tag
    env2 = dict(os.environ)
    for k, v in envs.items():
        env2[k] = str(v)
    out = f"/tmp/fit_set_{tag}.f32"
    subprocess.run([BIN, "fet", PROBE, out, "0=0", "1=15", "2=2", f"4={ratio}", "5=1",
                    f"3={release}"], env=env2, stdout=subprocess.DEVNULL,
                   stderr=subprocess.DEVNULL, check=True)
    dry = np.fromfile(PROBE, dtype="<f4").astype(np.float64)[0::2]
    wet = np.fromfile(out, dtype="<f4").astype(np.float64)
    wet = (wet[0::2] + wet[1::2]) * 0.5 if wet.size > dry.size else wet
    n = min(wet.size, dry.size); dry, wet = dry[:n], wet[:n]
    low = 20 * np.log10(np.sqrt(np.mean(wet[24000:STEP] ** 2)) / np.sqrt(np.mean(dry[24000:STEP] ** 2)) + 1e-30)
    gr = {}
    for i, lv in enumerate(LEVELS):
        a = i * STEP
        g = 20 * np.log10(np.sqrt(np.mean(wet[a + 24000:a + STEP] ** 2)) / np.sqrt(np.mean(dry[a + 24000:a + STEP] ** 2)) + 1e-30)
        gr[lv] = low - g
    onset = None
    for l0, l1 in zip(LEVELS, LEVELS[1:]):
        if gr[l0] < 1.0 <= gr[l1]:
            onset = l0 + (1.0 - gr[l0]) / (gr[l1] - gr[l0]) * (l1 - l0)
            break
    # burst from the sidecar
    g_side = np.fromfile(out + ".gr.f32", dtype="<f4").astype(np.float64)
    up = len(LEVELS) * STEP + STEP
    down = up + int(1.5 * SR)
    peak = float(g_side[up:down].max())
    tail = g_side[down:down + 4 * SR]
    r63 = np.where(tail <= 0.37 * peak)[0]; r63 = r63[0] / 48.0 if r63.size else float("nan")
    r90 = np.where(tail <= 0.10 * peak)[0]; r90 = r90[0] / 48.0 if r90.size else float("nan")
    # harmonics at -30,-24,-18,-12,-6
    harm = {}
    for lv in (-30, -24, -18, -12, -6):
        a = LEVELS.index(lv) * STEP + 24000
        seg = wet[a:a + 24000] * np.hanning(24000)
        sp = np.abs(np.fft.rfft(seg)); f0 = int(round(1000.0 * len(seg) / SR))
        fund = max(sp[f0], 1e-30)
        harm[lv] = [20 * np.log10(sp[k * f0] / fund + 1e-30) for k in (2, 3, 4, 5)]
    return {"gr": gr, "onset": onset, "burst": peak, "r63": r63, "r90": r90, "harm": harm}


def main():
    make_probe()
    mode = sys.argv[1] if len(sys.argv) > 1 else "--measure"
    envs = {}
    for a in sys.argv[2:]:
        if "=" in a:
            k, v = a.split("=", 1); envs["FETFIT_" + k.upper()] = v
    for name, t in TARGETS.items():
        m = measure(envs, name, t["ratio"], t["release"])
        print(f"\n== {name} (render ratio index {t['ratio']}, release index {t['release']})")
        print(f"  onset  ours {m['onset'] if m['onset'] is None else round(m['onset'],1)} / target {t.get('onset','-')}")
        for lv, tv in t.get("gr", {}).items():
            print(f"  GR@{lv}: ours {m['gr'][lv]:5.2f} / target {tv}")
        print(f"  burst  ours {m['burst']:.2f} / target {t.get('burst','-')}   rel63 {m['r63']:.0f} / {t.get('r63','-')}   rel90 {m['r90']:.0f} / {t.get('r90','-')}")
        if mode == "--measure":
            print("  H2/H3: " + " ".join(f"{lv}:{m['harm'][lv][0]:.1f}/{m['harm'][lv][1]:.1f}" for lv in (-18, -6)))


if __name__ == "__main__":
    main()
