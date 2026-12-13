#!/usr/bin/env python3
"""THD, aliasing dBc and frequency response from capture_v2 sections (extends analyze.py).

python3 metrics.py <capture.json> <dry.wav> [wet...]
For each wet file: H2..H5 and THD at the 100 Hz and 5 kHz tones (-24/-12/-6), the strongest
aliased spur (dBc at fs-2f) on the 8/12/15/18 kHz alias tones, and the sweep's FR (coarse:
gain in dB vs frequency, 1/3 oct bands). Our f32 renders are read mono-interleaved like
analyze.py.
"""
import json, sys, wave
import numpy as np

def read_wav(path):
    with wave.open(path, "rb") as w:
        n, ch, sw, raw = w.getnframes(), w.getnchannels(), w.getsampwidth(), w.readframes(w.getnframes())
    if sw == 2: x = np.frombuffer(raw, "<i2").astype(np.float64) / 32768.0
    elif sw == 3:
        b = np.frombuffer(raw, "<u1").astype(np.int32).reshape(-1, 3)
        x = ((b[:,0] | (b[:,1]<<8) | (b[:,2].astype(np.int32)<<24) >> 8)).astype(np.float64) / 8388608.0
    else: x = np.frombuffer(raw, "<i4").astype(np.float64) / 2147483648.0
    if ch == 2: x = (x[0::2] + x[1::2]) * 0.5
    return x

def read_f32(path, mono=False):
    x = np.frombuffer(open(path,'rb').read(), "<f4").astype(np.float64)
    return x if mono else (x[0::2] + x[1::2]) * 0.5

def tone_hd(x, s, fs=48000.0):
    a, b = s["start"], s["start"] + s["length"]
    seg = x[a+6000:b-6000]
    w = np.hanning(len(seg))
    sp = np.abs(np.fft.rfft(seg * w))
    f = np.fft.rfftfreq(len(seg), 1/fs)
    i0 = int(np.argmax(sp))
    fund = sp[i0]
    hs = []
    for k in range(2, 6):
        if f[i0]*k >= fs/2 - 20:
            continue
        lo = int((f[i0]*k - 8) * len(seg) / fs); hi = int((f[i0]*k + 8) * len(seg) / fs) + 1
        hs.append(float(sp[lo:hi].max() / fund))
    thd = float(np.sqrt(sum(h*h for h in hs)) )
    return [20*np.log10(h+1e-12) for h in hs] + [20*np.log10(thd+1e-12)]

def alias_dbc(x, s, fs=48000.0):
    a, b = s["start"], s["start"] + s["length"]
    seg = x[a+4000:b-4000]
    w = np.hanning(len(seg))
    sp = np.abs(np.fft.rfft(seg * w))
    f = np.fft.rfftfreq(len(seg), 1/fs)
    i0 = int(np.argmax(sp)); f0 = f[i0]; fund = sp[i0]
    # the aliased second harmonic lands at |fs - 2*f0| (below Nyquist) when 2*f0 > fs/2
    f_alias = abs(fs - 2*f0)
    if f_alias < fs/2 and f_alias > 20:
        k = int(f_alias * len(seg) / fs)
        spur = float(sp[max(0,k-6):k+7].max() / fund)
        return 20*np.log10(spur + 1e-12)
    return float('nan')

def fr_gain(x, s, fs=48000.0):
    a, b = s["start"], s["start"] + s["length"]
    seg = x[a:b]
    n = len(seg)
    sp = np.abs(np.fft.rfft(seg * np.hanning(n)))
    f = np.fft.rfftfreq(n, 1/fs)
    # log sweep: instantaneous frequency f(t) = f1 * (f2/f1)^(t/T)
    f1, f2, T = s["f1"], s["f2"], s["T"]
    t = np.arange(n) / fs
    finst = f1 * (f2/f1) ** (t / T)
    # STFT frames of 4096, track the peak bin per frame
    hop = 2048
    gains = []
    for start in range(0, n-4096, hop):
        fr = x[a+start:a+start+4096] * np.hanning(4096)
        spf = np.abs(np.fft.rfft(fr))
        ff = np.fft.rfftfreq(4096, 1/fs)
        pk = int(np.argmax(spf))
        fc = finst[start+2048]
        # unnormalised rfft: a sine of amplitude A peaks at A*N/4 with a hanning window
        g = 20*np.log10(spf[pk] * 4.0 / len(fr) + 1e-12)
        # reference: dry has the same sweep; we report the wet level per freq bin (relative
        # is computed by the caller against the dry file)
        gains.append((fc, float(g)))
    return gains

def main():
    js = json.load(open(sys.argv[1]))
    dry = read_wav(sys.argv[2])
    dry_gains = dict()
    segs = {s["name"]: s for s in js["segments"]}
    # dry FR per 1/3-oct band
    band = {}
    for fc, g in fr_gain(dry, segs["sweep"]):
        band[round(fc, 0)] = band.get(round(fc,0), 0.0)
    tones100 = [s for s in js["segments"] if s["name"]=="tone" and s["freq"]==100]
    tones5k  = [s for s in js["segments"] if s["name"]=="tone" and s["freq"]==5000]
    aliases  = [s for s in js["segments"] if s["name"]=="alias"]
    for path in sys.argv[3:]:
        wet = read_wav(path) if path.endswith(".wav") else read_f32(path)
        print(f"== {path.split('/')[-1]}")
        for s in tones100 + tones5k:
            h = tone_hd(wet, s)
            names = ["H2","H3","H4","H5"]
            hs = " ".join(f"{n} {v:6.1f}" for n, v in zip(names, h[:-1]))
            print(f"   tone {s['freq']}Hz @{s['level_db']}dB: {hs}  THD {h[-1]:6.1f} dBc")
        for s in aliases:
            print(f"   alias {s['freq']}Hz @-6: 2nd-harm spur {alias_dbc(wet, s):6.1f} dBc")
        # coarse FR: 3 points
        fr = fr_gain(wet, segs["sweep"])
        pts = [g for fc, g in fr if fc < 300]
        low = np.mean(pts) if pts else float('nan')
        mid = np.mean([g for fc, g in fr if 400 < fc < 4000] or [float('nan')])
        high = np.mean([g for fc, g in fr if fc > 5000] or [float('nan')])
        print(f"   sweep FR: <300Hz {low:6.1f} dB, 400-4k {mid:6.1f} dB, >5k {high:6.1f} dB (wet level)")

if __name__ == "__main__":
    main()
