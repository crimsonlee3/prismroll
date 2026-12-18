#!/usr/bin/env python3
"""make_capture_v3.py — Kardeaa analog-reference capture probe v3.

Writes capture_v3.wav (48 kHz, 24-bit, mono, no dither, no fades) and capture_v3.json
(every segment in samples AND in seconds).  Structure:

  1 s digital silence
  1-sample Dirac at -6 dBFS (sync marker), 0.5 s silence
  the full capture_v2 body, unchanged (same levels, same internal timings)
  0.5 s silence
  log chirp 20 Hz -> 20 kHz, 20 s at -24 dBFS peak
  0.5 s silence
  log chirp 20 Hz -> 20 kHz, 10 s at -12 dBFS peak
  0.5 s silence
  attack test A: 4 kHz sine -30 dBFS 1.0 s, jump to -6 dBFS 0.3 s, back -30 dBFS 1.5 s
  attack test B: 4 kHz sine -18 dBFS 1.0 s, jump to  0 dBFS 0.3 s, back -18 dBFS 1.5 s
  15 s transients: original synthesized drum loop, bass line, spoken TTS vocal, peak -12 dBFS
  1-sample Dirac at -6 dBFS, 1 s silence

Level convention (same as capture_v2): every level_db is the SINE'S PEAK in dBFS
(a sine at level_db has amplitude 10**(level_db/20)).  Reference: house level -18 dBFS
RMS = 0 VU.

python3 make_capture_v3.py [--out DIR] [--body-wav WAV] [--body-json JSON]
"""
import json, os, sys, wave
import numpy as np

SR = 48000
HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_BODY_WAV = os.path.expanduser("~/Downloads/handoffs/capture/capture_v2.wav")
DEFAULT_BODY_JSON = os.path.expanduser("~/Downloads/handoffs/capture/capture_v2.json")


def sine(level_db, freq, secs, n=None):
    n = int(round(secs * SR)) if n is None else n
    t = np.arange(n) / SR
    return 10 ** (level_db / 20) * np.sin(2 * np.pi * freq * t)


def exp_sweep(level_db, f1, f2, secs):
    n = int(round(secs * SR))
    t = np.arange(n) / SR
    k = np.log(f2 / f1)
    phase = 2 * np.pi * f1 * secs / k * (np.exp(t / secs * k) - 1.0)
    return 10 ** (level_db / 20) * np.sin(phase)


def read_wav24(path):
    w = wave.open(path, "rb")
    ch, sw, n = w.getnchannels(), w.getsampwidth(), w.getnframes()
    raw = w.readframes(n)
    if sw == 3:
        b = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
        x = (b[:, 0] | (b[:, 1] << 8) | ((b[:, 2] << 24) >> 8)).astype(np.float64) / 8388608.0
    elif sw == 2:
        x = np.frombuffer(raw, dtype="<i2").astype(np.float64) / 32768.0
    else:
        x = np.frombuffer(raw, dtype="<i4").astype(np.float64) / 2147483648.0
    if ch == 2:
        x = (x[0::2] + x[1::2]) * 0.5
    return x


def write_wav24(path, x):
    q = np.clip(np.round(x * 8388607.0), -8388607, 8388607).astype(np.int32)
    b = np.empty((q.size, 3), dtype=np.uint8)
    b[:, 0] = q & 0xFF
    b[:, 1] = (q >> 8) & 0xFF
    b[:, 2] = (q >> 16) & 0xFF
    w = wave.open(path, "wb")
    w.setnchannels(1)
    w.setsampwidth(3)
    w.setframerate(SR)
    w.writeframes(b.tobytes())
    w.close()


def drum_loop(secs=5.0):
    """Original synthesized 120 BPM two-bar loop: kick, snare, closed hats."""
    rng = np.random.default_rng(20261217)
    n = int(secs * SR)
    y = np.zeros(n)

    def place(at, sig):
        i = int(round(at * SR))
        if i >= n:
            return
        m = min(len(sig), n - i)
        y[i:i + m] += sig[:m]

    def kick():
        m = int(0.35 * SR)
        t = np.arange(m) / SR
        f = 45.0 + 95.0 * np.exp(-t * 35.0)
        env = np.exp(-t * 9.0)
        return 0.9 * np.sin(2 * np.pi * np.cumsum(f) / SR) * env

    def snare():
        m = int(0.25 * SR)
        t = np.arange(m) / SR
        noise = rng.standard_normal(m)
        noise = np.diff(noise, prepend=0.0) * 0.5  # brighten
        tone = np.sin(2 * np.pi * 190.0 * t) * np.exp(-t * 28.0)
        return (0.55 * noise * np.exp(-t * 22.0) + 0.5 * tone)

    def hat():
        m = int(0.06 * SR)
        t = np.arange(m) / SR
        noise = rng.standard_normal(m)
        noise = noise - np.convolve(noise, np.ones(8) / 8, mode="same")
        return 0.22 * noise * np.exp(-t * 70.0)

    beat = 0.5  # 120 BPM
    for bar in range(2):
        t0 = bar * 4 * beat
        for b in range(4):
            place(t0 + b * beat, kick())          # 1, 2, 3, 4
            if b in (1, 3):
                place(t0 + b * beat, snare())
            for s in range(2):
                place(t0 + b * beat + s * beat / 2, hat())
    return y


def bass_line(secs=5.0):
    """Original synthesized bass line (odd-harmonic saw-ish, per-note decay)."""
    n = int(secs * SR)
    y = np.zeros(n)
    notes = [55.0, 55.0, 82.41, 65.41, 55.0, 73.42, 82.41, 98.0]
    t0 = 0.0
    dur = 0.6
    for k in range(int(secs / dur)):
        f = notes[k % len(notes)]
        m = int(dur * SR)
        t = np.arange(m) / SR
        sig = np.zeros(m)
        for h in range(1, 9, 2):  # odd harmonics: hollow saw character
            sig += np.sin(2 * np.pi * f * h * t) / h
        env = 0.55 * np.exp(-t * 4.5) * (1 - np.exp(-t * 120.0))
        i = int(round(t0 * SR))
        mm = min(m, n - i)
        if mm > 0:
            y[i:i + mm] += sig[:mm] * env[:mm]
        t0 += dur
    return y


def spoken_vocal(secs=5.0):
    """Spoken vocal for the transient segment: macOS TTS (original output), 48 kHz mono.
    Falls back to a formant-like voiced tone if `say` is unavailable."""
    n = int(secs * SR)
    tmp = os.path.join(HERE, "_probe_voice.wav")
    text = "Testing one, two, three. Capture probe, level check."
    try:
        import subprocess
        r = subprocess.run(["say", "-o", tmp, "--data-format=LEI16@48000", text],
                           capture_output=True)
        if r.returncode == 0 and os.path.exists(tmp):
            v = read_wav24(tmp)
            try:
                os.remove(tmp)
            except OSError:
                pass
            if v.size > 0:
                y = np.zeros(n)
                m = min(n, v.size)
                y[:m] = v[:m]
                return y
    except Exception:
        pass
    # deterministic fallback: glottal-pulse train through formant resonances
    t = np.arange(n) / SR
    f0 = 110.0 + 25.0 * np.sin(2 * np.pi * 1.3 * t)
    phase = np.cumsum(f0) / SR
    saw = 2 * (phase % 1.0) - 1
    vowels = [(730, 1090, 2440), (530, 1840, 2480), (270, 2290, 3010),
              (570, 840, 2410), (300, 870, 2240)]
    out = np.zeros(n)
    seg = n // len(vowels)
    for vi, (a, b, c) in enumerate(vowels):
        lo, hi = vi * seg, (vi + 1) * seg if vi < len(vowels) - 1 else n
        st = t[lo:hi]
        s = saw[lo:hi]
        v = np.zeros(hi - lo)
        for ff, g in ((a, 1.0), (b, 0.6), (c, 0.3)):
            w = 1.0 / (1.0 + ((ff * (1.0 + 0.002 * np.sin(2 * np.pi * 3.1 * st))) / (2 * np.pi * 80.0)) ** 2)
            v += g * w
        out[lo:hi] = s * v
    return out


def main():
    out = os.path.expanduser("~/Downloads/handoffs/capture")
    body_wav = DEFAULT_BODY_WAV
    body_json = DEFAULT_BODY_JSON
    args = sys.argv[1:]
    for i, a in enumerate(args):
        if a == "--out":
            out = os.path.expanduser(args[i + 1])
        elif a == "--body-wav":
            body_wav = os.path.expanduser(args[i + 1])
        elif a == "--body-json":
            body_json = os.path.expanduser(args[i + 1])
    if not os.path.exists(body_wav):
        raise SystemExit(f"capture_v2 body not found: {body_wav} (pass --body-wav)")
    body = read_wav24(body_wav)
    v2 = json.load(open(body_json))
    v2_segs = v2["segments"]
    v2_len = int(v2["length"])
    assert body.size == v2_len, (body.size, v2_len)

    segs = []
    parts = []          # (start_sample, end_sample) is derived from segment lengths
    pos = 0

    def add(name, x, **kw):
        nonlocal pos
        n = len(x)
        seg = {"name": name, "start": pos, "length": n,
               "start_s": round(pos / SR, 6), "end_s": round((pos + n) / SR, 6)}
        seg.update(kw)
        segs.append(seg)
        parts.append(x)
        pos += n

    # 1 s digital silence
    add("preroll_silence", np.zeros(SR))
    # Dirac at -6 dBFS (amplitude 0.5, the same marker value capture_v2's sync_click uses)
    d = np.zeros(1); d[0] = 0.5
    add("dirac", d, note="1-sample Dirac, amplitude 0.5 = -6.02 dBFS")
    # 0.5 s of silence INCLUDING the Dirac sample, so the body starts at exactly 1.5 s
    add("gap", np.zeros(int(0.5 * SR) - 1))
    # the capture_v2 body, unchanged
    body_start = pos
    for s in v2_segs:
        seg = dict(s)
        seg["start"] = s["start"] + body_start
        seg["start_s"] = round(seg["start"] / SR, 6)
        seg["end_s"] = round((seg["start"] + s["length"]) / SR, 6)
        seg["body"] = True
        if s["name"] == "preroll":
            seg["name"] = "body_preroll"
        elif s["name"] == "sync_click":
            seg["name"] = "body_sync_click"
        segs.append(seg)  # metadata only; parts appended as one block below
        # (the body samples are appended as a single part so the audio is untouched)
    parts.append(body)
    pos += v2_len
    # the metadata entries above must not double-count in parts: re-sync is not needed because
    # add() was not used for them; segs/parts are tracked independently below.
    add("gap", np.zeros(int(0.5 * SR)))
    # chirps
    ch1 = exp_sweep(-24.0, 20.0, 20000.0, 20.0)
    add("chirp", ch1, f1=20.0, f2=20000.0, T=20.0, level_db=-24.0,
        note="log chirp for FR and Farina harmonic separation (linear region)")
    add("gap", np.zeros(int(0.5 * SR)))
    ch2 = exp_sweep(-12.0, 20.0, 20000.0, 10.0)
    add("chirp", ch2, f1=20.0, f2=20000.0, T=10.0, level_db=-12.0,
        note="log chirp at a hotter level for the compressors' level dependence")
    add("gap", np.zeros(int(0.5 * SR)))
    # attack tests: 4 kHz, jump on a zero crossing (all lengths are multiples of 12 samples)
    def attack_test(lo_db, hi_db):
        a = sine(lo_db, 4000.0, 1.0)
        b = sine(hi_db, 4000.0, 0.3)
        c = sine(lo_db, 4000.0, 1.5)
        return np.concatenate([a, b, c])
    atk_a = attack_test(-30.0, -6.0)
    add("attack_test", atk_a, freq=4000.0, lo_db=-30.0, hi_db=-6.0, low_s=1.0, high_s=0.3, tail_s=1.5,
        hi_at=int(1.0 * SR), end_hi_at=int(1.3 * SR))
    atk_b = attack_test(-18.0, 0.0)
    add("attack_test", atk_b, freq=4000.0, lo_db=-18.0, hi_db=0.0, low_s=1.0, high_s=0.3, tail_s=1.5,
        hi_at=int(1.0 * SR), end_hi_at=int(1.3 * SR))
    # transient segment: drums + bass + spoken vocal, 15 s, peak -12 dBFS
    tr = np.concatenate([drum_loop(5.0), bass_line(5.0), spoken_vocal(5.0)])
    tr = tr * (10 ** (-12.0 / 20) / max(1e-9, np.abs(tr).max()))
    add("transient", tr, note="drum loop (original synth), bass line (original synth), spoken TTS vocal; peak -12 dBFS")
    # second Dirac + 1 s postroll
    d2 = np.zeros(1); d2[0] = 0.5
    add("dirac", d2, note="1-sample Dirac marker, amplitude 0.5")
    add("postroll_silence", np.zeros(SR))

    x = np.concatenate(parts)
    assert len(x) == pos, (len(x), pos)
    assert len(x) / SR < 175.0, f"probe too long: {len(x)/SR:.2f} s"
    os.makedirs(out, exist_ok=True)
    wp = os.path.join(out, "capture_v3.wav")
    write_wav24(wp, x)
    meta = {
        "version": 3,
        "sr": SR,
        "length": int(len(x)),
        "length_s": round(len(x) / SR, 6),
        "level_convention": "sine peak dBFS (amplitude = 10**(level_db/20)); house level -18 dBFS RMS = 0 VU",
        "body": {"source": "capture_v2 body, unchanged", "start": body_start,
                 "length": v2_len, "start_s": round(body_start / SR, 6),
                 "end_s": round((body_start + v2_len) / SR, 6)},
        "notes": "preroll/postroll are digital silence; gaps are digital silence; the access-analog "
                 "stream drops 0.2-0.8 s of silence at random - the analyzer flags runs >= 50 ms of silence "
                 "inside sounding segments as dropouts; the body's own 5.5-5.8 s silence is inside its 'gap'.",
        "segments": segs,
    }
    jp = os.path.join(out, "capture_v3.json")
    json.dump(meta, open(jp, "w"), indent=1)
    print(f"wrote {wp} ({len(x)/SR:.2f} s, {len(x)} samples)")
    print(f"wrote {jp} ({len(segs)} segments)")


if __name__ == "__main__":
    main()
