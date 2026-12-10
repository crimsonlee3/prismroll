#!/usr/bin/env python3
"""Onset survey of a Pro Wave playback capture against the project grid.

usage: onsets.py <capture.f32> <notes.tsv> <samples_dir> <sample_rate> <bpm> "<Track>=<sample.wav>" ...

capture.f32  stereo f32 frames from `PROWAVE_BENCH_CAPTURE` (the engine's master output)
notes.tsv    from `cargo run -p prowave-logicx-import --example note_times -- <project.logicx>`
For each track: the sample's attack is matched along the capture, one global shift is fitted
(the capture starts before the song), and each hit's offset from the grid is reported.
Fixed offset (sd < ~1 ms, same across tracks): alignment. Scattered: scheduling.
"""
import sys, numpy as np, soundfile as sf
from scipy.signal import resample_poly, fftconvolve
cap_path, notes_path, sdir, SR, BPM = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), float(sys.argv[5])
pairs = [a.split('=', 1) for a in sys.argv[6:]]
cap = np.fromfile(cap_path, dtype=np.float32).reshape(-1, 2).mean(axis=1).astype(np.float64)[: SR * 240]
rows = [l.rstrip('\n').split('\t') for l in open(notes_path)]
per_tick = SR * 60.0 / BPM / 960.0
def tpl(name):
    x, sr = sf.read(f'{sdir}/{name}', always_2d=True); x = x.mean(axis=1)
    g = np.gcd(SR, sr); x = resample_poly(x, SR // g, sr // g)[: int(0.04 * SR)]
    return x / np.linalg.norm(x)
for track, sample in pairs:
    t = tpl(sample)
    m = fftconvolve(cap, t[::-1], 'valid')
    en = np.sqrt(np.clip(fftconvolve(cap ** 2, np.ones(len(t)), 'valid'), 0, None)); en[en < 1e-4] = np.inf; m /= en
    exp = (np.array(sorted({int(r[1]) for r in rows if r[0] == track and r[3] == '0'})) * per_tick).astype(int)
    exp = exp[exp < len(m) - SR * 61]
    C = max(((m[exp + C].sum(), C) for C in range(0, SR * 60, SR // 1000)))[1]
    offs, sc = [], []
    for e in exp:
        a = e + C - SR // 20; w = m[a: a + SR // 10]; k = int(np.argmax(w)); offs.append(a + k - (e + C)); sc.append(w[k])
    offs, sc = np.array(offs), np.array(sc); g = sc > 0.5
    print(f'== {track}: {g.sum()}/{len(offs)} hits matched, song starts {C / SR:.3f}s into the capture (abs {C})')
    if g.sum():
        o = offs[g]; ms = 1000.0 / SR
        print(f'   offset vs grid: mean {o.mean() * ms:+.2f} ms  sd {o.std() * ms:.2f} ms  min {o.min() * ms:+.2f}  max {o.max() * ms:+.2f}  (abs mean {C + o.mean():.0f})')
        for e, d, s in list(zip(exp, offs, sc))[:10]:
            print(f'   grid {e:9d}  offset {d:+6d} samples ({d * ms:+7.2f} ms)  score {s:.2f}')
