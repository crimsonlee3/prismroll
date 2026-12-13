#!/usr/bin/env python3
"""Measure a compressor against capture_v2's sections (local fit loop, no cloud needed).

python3 analyze.py <capture.json> <dry.wav> [wet files...]
For each wet file:
  - aligns it to the dry via the sync click,
  - prints the static curve (1 kHz steps) and the attack/release of the three bursts,
  - for our own renders (wet file has a `.gr.f32` sidecar next to it, one f32 per sample),
    reads the unit's true gain reduction instead of estimating wet/dry.

Metrics: attack to 63 % / 90 % of the burst's peak GR; release to 37 % / 10 % of it left
(63 % / 90 % recovered). "release(hold)" across burst_short/burst/burst_long shows the
program dependence.
"""
import json, struct, sys, wave
import numpy as np

def read_wav(path):
    with wave.open(path, "rb") as w:
        n = w.getnframes()
        ch = w.getnchannels()
        sw = w.getsampwidth()
        raw = w.readframes(n)
    if sw == 2:
        x = np.frombuffer(raw, dtype="<i2").astype(np.float64) / 32768.0
    elif sw == 3:  # 24-bit little-endian
        b = np.frombuffer(raw, dtype="<u1").astype(np.int32).reshape(-1, 3)
        x = (b[:, 0] | (b[:, 1] << 8) | (b[:, 2].astype(np.int32) << 24) >> 8).astype(np.float64) / 8388608.0
    elif sw == 4:
        x = np.frombuffer(raw, dtype="<i4").astype(np.float64) / 2147483648.0
    else:
        raise SystemExit(f"{path}: sample width {sw}")
    if ch == 2:
        x = (x[0::2] + x[1::2]) * 0.5
    return x

def read_f32(path, mono=False):
    raw = open(path, "rb").read()
    x = np.frombuffer(raw, dtype="<f4").astype(np.float64)
    if mono:
        return x  # the .gr sidecar is one value per sample already
    # Our renders are stereo interleaved f32 (like a WAV); return mono so every index below
    # is a sample position, as the capture JSON counts them.
    return (x[0::2] + x[1::2]) * 0.5

def align(dry, wet, js):
    # Correlate over the four seconds of pink preroll (the click passes a limiter, which
    # scrambles its shape; pink keeps enough of itself), and only look near zero: Logic's
    # offline export compensates the plug-in's latency, so the truth is within a few ms.
    s = js["segments"][0]  # preroll
    a = dry[s["start"]:s["start"] + s["length"]]
    span = 4000
    b = wet[:s["start"] + s["length"] + span]
    n = min(len(a), len(b))
    a, b = a[:n], b[:n]
    if n == 0:
        return 0
    cc = np.correlate(b - b.mean(), a - a.mean(), mode="valid")
    off = int(np.argmax(cc))
    # Logic's export is latency-compensated; accept only a small lag.
    return off if off <= span else 0

def rms(x, a, b, n=12000):
    return 20.0 * np.log10(np.sqrt(np.mean(x[a + n:b - n] ** 2)) + 1e-12)

def envelope(x, k):
    n = len(x)
    out = np.empty(n)
    acc = 0.0
    ax = np.abs(x)
    for i in range(n):
        acc += (ax[i] - acc) * k
        out[i] = acc
    return out

def gr_envelope(wet, dry, off):
    # A compressor's gain is the envelope ratio, not the waveform ratio (the waveform ratio
    # blows up at zero crossings). Rectify and smooth both sides first (~2 ms).
    w = np.roll(wet, -off) if off else wet
    n = min(len(w), len(dry))
    k = 2.0 / 96.0  # ~2 ms at 48 kHz
    ed, ew = envelope(dry[:n], k), envelope(w[:n], k)
    return 20.0 * np.log10((ew + 1e-7) / (ed + 1e-7))

def burst_stats(gr, seg):
    up, down = seg["up_at"], seg["down_at"]
    if up - 24000 < 0 or down + 1 > len(gr):
        return None
    base = np.median(gr[up - 24000:up])
    # Our .gr sidecar is positive dB of reduction; the refs' envelope ratio is negative dB of
    # gain. Normalise both to positive reduction.
    sgn = 1.0 if np.median(gr[up:down]) - base > 0 else -1.0
    red = sgn * (gr - base)
    peak = float(np.max(red[up:down]))
    if peak < 0.3:
        return None
    def t_at(fraction, start, end):
        target = peak * fraction
        return int(np.argmax(red[start:end] >= target))
    a63 = t_at(0.63, up, down)
    a90 = t_at(0.90, up, down)
    # release: from down_at, time until 37 % / 10 % of the peak reduction remains
    def r_at(res):
        target = peak * res
        x = red[down:down + 300000]
        return int(np.argmax(x <= target))
    r37 = r_at(0.37)
    r10 = r_at(0.10)
    return {"peak_db": round(peak, 2), "att63_ms": round(a63 / 48.0, 1),
            "att90_ms": round(a90 / 48.0, 1), "rel63_ms": round(r37 / 48.0, 1),
            "rel90_ms": round(r10 / 48.0, 1)}

def main():
    js = json.load(open(sys.argv[1]))
    dry = read_wav(sys.argv[2])
    segs = {s["name"]: s for s in js["segments"]}
    click = segs["sync_click"]
    steps = [s for s in js["segments"] if s["name"] == "step"]
    bursts = [s for s in js["segments"] if s["name"].startswith("burst")]
    for path in sys.argv[3:]:
        print(f"== {path}")
        wet = read_wav(path) if path.endswith(".wav") else read_f32(path)
        off = align(dry, wet, js)
        print(f"   offset {off} samples")
        gr = None
        try:
            gr = read_f32(path + ".gr.f32", mono=True)
            if off:
                gr = np.roll(gr, -off)
        except OSError:
            gr = gr_envelope(wet, dry, off)
        print("   static curve (in dBFS -> gain dB):")
        row = []
        for s in steps:
            a = s["start"] + off
            g = rms(wet, a, a + s["length"]) - rms(dry, s["start"], s["start"] + s["length"])
            row.append(f"{s['level_db']}:{g:+.1f}")
        print("   " + "  ".join(row))
        for b in bursts:
            up, down = b["start"] + b["up_at"] + off, b["start"] + b["down_at"] + off
            st = burst_stats(gr, {"up_at": up, "down_at": down, "start": b["start"] + off})
            if st is None:
                print(f"   {b['name']}: no reduction (below threshold?)")
            else:
                print(f"   {b['name']}: peak {st['peak_db']} dB  att {st['att63_ms']}/{st['att90_ms']} ms  rel {st['rel63_ms']}/{st['rel90_ms']} ms")

if __name__ == "__main__":
    main()
