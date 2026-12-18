#!/usr/bin/env python3
"""ka_analyze_v3.py - Kardeaa analog-reference capture analyzer v3.

python3 ka_analyze_v3.py CAPTURE_DIR WET.wav [WET2.wav ...] [--json OUT.json] [--text OUT.txt]

CAPTURE_DIR holds capture_v2.{wav,json} or capture_v3.{wav,json} (v3 preferred).
WET files are hardware prints (mono or stereo, 24/16/32-bit).  A v3 probe adds: Dirac sync
markers, two log chirps (FR + per-frequency THD), two attack tests (1 ms resolution) and a
transient segment; a v2 probe is analysed with the v2 segment map (its own sync click, 6 s
sweep -> FR, burst attack/release).

Alignment is sample-exact from the Dirac marker (single-sample spike; the v2 sync_click is
the same marker).  A dropout is a run of digital silence >= 50 ms inside a sounding segment
(Access Analog drops 0.2-0.8 s at random); anything whose segment overlaps a dropout is
nulled and listed, never printed as -240 dB.  Silence inside gap/silence segments (the
known 5.5-5.8 s gap in the v2 body) is not a dropout.

Output JSON per file keeps the old top-level keys (file, latency_samples, latency_s, channels,
static, attack_release, harmonics_1k, pink_gain_db, lr_diff_db) and adds dropouts_s/dropouts,
fr, thd_vs_freq, attack_tests, invalid, flags.  With several WET files the JSON is keyed by
the file stem.  --json/--text write those to files; otherwise JSON goes to stdout (--text only
prints the text summary).
"""
import json, os, sys
import numpy as np

SR = 48000
SOUNDING = {"preroll", "body_preroll", "sweep", "step", "tone", "burst", "burst_short",
            "burst_long", "imd", "alias", "ccif", "pink", "chirp", "attack_test",
            "transient", "sync_click", "body_sync_click"}


# ---------------------------------------------------------------------------------------------
# io
# ---------------------------------------------------------------------------------------------

def read_wav(path):
    """-> (x: float64 [n, ch], sr). 24-bit, 16-bit and 32-bit PCM little endian."""
    import wave
    w = wave.open(path, "rb")
    ch, sw, n = w.getnchannels(), w.getsampwidth(), w.getnframes()
    sr = w.getframerate()
    raw = w.readframes(n)
    if sw == 3:
        b = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
        x = (b[:, 0] | (b[:, 1] << 8) | ((b[:, 2] << 24) >> 8)).astype(np.float64) / 8388608.0
    elif sw == 2:
        x = np.frombuffer(raw, dtype="<i2").astype(np.float64) / 32768.0
    elif sw == 4:
        x = np.frombuffer(raw, dtype="<i4").astype(np.float64) / 2147483648.0
    else:
        raise SystemExit(f"{path}: sample width {sw}")
    return x.reshape(-1, ch), sr


def find_probe(capture_dir, wet_mono=None, want=None):
    """Pick the probe: explicit want (2/3), else v3 when the print carries the v3 Dirac at
    ~1 s (a single-sample spike), else v2.  Both may sit in the same capture folder."""
    cands = {}
    for v in (3, 2):
        jp = os.path.join(capture_dir, f"capture_v{v}.json")
        wp = os.path.join(capture_dir, f"capture_v{v}.wav")
        if os.path.exists(jp) and os.path.exists(wp):
            cands[v] = (wp, jp)
    if not cands:
        raise SystemExit(f"no capture_v3/v2 wav+json in {capture_dir}")
    if want in cands:
        return want, cands[want][0], cands[want][1]
    if 3 in cands and wet_mono is not None:
        try:
            js3 = json.load(open(cands[3][1]))
            diracs = [x for x in js3["segments"] if x["name"] == "dirac"]
            D = int(diracs[0]["start"]); D2 = int(diracs[-1]["start"])
            # a v3 print reaches the second Dirac and carries the first one as a lone
            # single-sample spike in silence (the v2 probe's pink preroll sits at 1 s too,
            # so loudness alone proves nothing; it is a busy passage, not a spike)
            lo = max(0, D - 24000); hi = min(len(wet_mono), D + 24000)
            if len(wet_mono) > D2 - 4800 and hi > lo:
                w = np.abs(wet_mono[lo:hi])
                if float(w.max()) > 0.05 and int(np.sum(w > 0.02)) <= 10:
                    return 3, cands[3][0], cands[3][1]
        except Exception:
            pass
    if 2 in cands:
        return 2, cands[2][0], cands[2][1]
    return 3, cands[3][0], cands[3][1]


# ---------------------------------------------------------------------------------------------
# dsp helpers
# ---------------------------------------------------------------------------------------------

def db(x):
    return 20.0 * np.log10(np.maximum(x, 1e-30))


def rms(x):
    return float(np.sqrt(np.mean(np.square(x)) + 1e-30))


def rms_seg(x, a, b, n=12000):
    """RMS in dB over [a+n, b-n] - the v2 analyzer's window."""
    a = int(a); b = int(b)
    if b - a <= 2 * n:
        n = 0
    return float(db(rms(x[a + n:b - n])))


def hilbert_env(x):
    """|analytic signal| of a real segment (Hilbert via FFT), same length."""
    n = len(x)
    X = np.fft.fft(x)
    h = np.zeros(n)
    if n % 2 == 0:
        h[0] = 1.0
        h[1:n // 2] = 2.0
        h[n // 2] = 1.0
    else:
        h[0] = 1.0
        h[1:(n + 1) // 2] = 2.0
    return np.abs(np.fft.ifft(X * h))


def one_pole_env(x, k):
    """Same 1-pole detector the v2 analyzer used for the burst GR envelope."""
    out = np.empty(len(x))
    acc = 0.0
    ax = np.abs(x)
    for i in range(len(x)):
        acc += (ax[i] - acc) * k
        out[i] = acc
    return out


def dropout_runs(x, min_len=2400, thr=1e-3):
    """Runs of digital silence of at least min_len samples -> [(start, end)].
    thr = 1e-3 (-60 dBFS): the Access Analog drops are exact zeros, but the stream also
    passes through near-silent (-82..-114 dBFS) stretches while it recovers (a full 1 s
    step at -48 dBFS, our quietest sounding level, sits above -51 dBFS RMS, so it never
    reaches this threshold).  Only runs where the probe itself is sounding (dry > 1e-4)
    count."""
    z = (np.abs(x) <= thr).astype(np.int8)
    d = np.diff(np.concatenate(([0], z, [0])))
    st = np.where(d == 1)[0]
    en = np.where(d == -1)[0]
    return [(int(a), int(b)) for a, b in zip(st, en) if b - a >= min_len]


def overlap(a0, a1, b0, b1):
    return max(a0, b0) < min(a1, b1)


def overlap_len(a0, a1, b0, b1):
    return max(0, min(a1, b1) - max(a0, b0))


# ---------------------------------------------------------------------------------------------
# analysis
# ---------------------------------------------------------------------------------------------

def analyse(capture_dir, wet_path, probe=None):
    wet_all, sr_w = read_wav(wet_path)
    if sr_w != SR:
        raise SystemExit(f"{wet_path}: sample rate {sr_w} != {SR}")
    ch = wet_all.shape[1]
    wet_mono = wet_all.mean(axis=1)
    ver, probe_wav, probe_json = find_probe(capture_dir, wet_mono, probe)
    js = json.load(open(probe_json))
    dry_w, sr_d = read_wav(probe_wav)
    dry = dry_w[:, 0]
    if sr_d != SR:
        raise SystemExit(f"probe sample rate {sr_d} != {SR}")
    segs = js["segments"]
    by_name = {}
    for s in segs:
        by_name.setdefault(s["name"], []).append(s)

    # --- alignment from the single-sample Dirac marker --------------------------------
    diracs = [s for s in segs if s["name"] == "dirac"]
    if not diracs:
        sc = by_name.get("sync_click") or by_name.get("body_sync_click") or []
        diracs = [{"start": s["start"] + s.get("click_at", 0)} for s in sc]
    if not diracs:
        raise SystemExit("no Dirac/sync marker in the probe json")
    lat = []
    for dmark in diracs:
        D = int(dmark["start"])
        lo = max(0, D - 24000)
        hi = min(len(wet_mono), D + 24000)
        if hi <= lo:
            continue
        win = np.abs(wet_mono[lo:hi])
        p = lo + int(np.argmax(win))
        if win.max() > 0.05:
            lat.append(p - D)
    latency = int(round(float(np.median(lat)))) if lat else 0
    # aligned wet: wa[i] = wet_mono[i + latency]
    n = len(dry)
    wa = np.zeros(n)
    if latency >= 0:
        m = min(n, len(wet_mono) - latency)
        if m > 0:
            wa[:m] = wet_mono[latency:latency + m]
    else:
        m = min(n + latency, len(wet_mono))
        if m > 0:
            wa[-latency:-latency + m] = wet_mono[:m]

    # --- dropouts ---------------------------------------------------------------------
    sounding = [(int(s["start"]), int(s["start"]) + int(s["length"])) for s in segs
                if s["name"] in SOUNDING]
    dropouts = []
    for a, b in dropout_runs(wa):
        # Only a silence where the probe itself is sounding is a dropout: the v2 body has
        # its own gaps, the sync-click segment is silence but the click, and the transient
        # material has pauses.  The known 5.5-5.8 s silence in the v2 body is such a gap.
        if float(np.abs(dry[a:b]).max()) <= 1e-3:
            continue
        inside = 0
        for sa, sb in sounding:
            inside += max(0, min(b, sb) - max(a, sa))
        if inside >= 2400:
            dropouts.append((a, b))

    def seg_invalid(s):
        """A segment is invalid when a dropout overlaps its measurement window, or covers
        at least 5 % of the segment (a 10 ms touch at a segment edge does not corrupt the
        RMS window).  This reproduces the known-bad rows: 1176LN2 run5 -12/-9, Manley
        -21/-18, the 1176 pass-1 -12 odd point."""
        a = int(s["start"]); b = a + int(s["length"])
        w0 = a + min(12000, (b - a) // 4)
        w1 = b - min(12000, (b - a) // 4)
        for da, db in dropouts:
            if overlap(w0, w1, da, db):
                return True
            if overlap_len(a, b, da, db) >= 0.05 * (b - a):
                return True
        return False

    def win_invalid(a, b):
        return any(overlap(int(a), int(b), da, db) for da, db in dropouts)

    invalid = {"static_rows": [], "harmonics": [], "attack_release": False,
               "chirp": False, "attack_tests": [], "pink": False, "transient": False}

    # --- static curve (1 kHz steps) ---------------------------------------------------
    steps = by_name.get("step", [])
    # measure every step; the low-level reference is the lowest-level VALID step (the -48
    # row is hit by a dropout on some prints, e.g. 1176LN1 run1 - fall back to the next
    # valid low step rather than letting a silent row set the whole GR column)
    measured = []
    for s in steps:
        a = int(s["start"]); b = a + int(s["length"])
        measured.append((s, rms_seg(wa, a, b) - rms_seg(dry, a, b), seg_invalid(s)))
    valid_low = sorted([x for x in measured if not x[2]], key=lambda x: x[0]["level_db"])
    low_gain = valid_low[0][1] if valid_low else None
    rows = []
    for s, g, inv in measured:
        if low_gain is None or inv:
            invalid["static_rows"].append(s["level_db"])
            rows.append({"in_db": s["level_db"], "out_db": None, "gain_db": None,
                         "gr_db": None, "invalid": "dropout"})
        else:
            rows.append({"in_db": s["level_db"], "gain_db": g, "gr_db": low_gain - g,
                         "out_db": s["level_db"] + g})
    onset = None
    valid_rows = sorted([r for r in rows if r["gr_db"] is not None], key=lambda r: r["in_db"])
    for r0, r1 in zip(valid_rows, valid_rows[1:]):
        if r0["gr_db"] < 1.0 <= r1["gr_db"]:
            onset = r0["in_db"] + (1.0 - r0["gr_db"]) / (r1["gr_db"] - r0["gr_db"]) * (r1["in_db"] - r0["in_db"])
            break
    static = {"low_level_gain_db": low_gain, "onset_db": onset, "rows": rows}

    # --- harmonics at 1 kHz from the step segments (whole segment, Hann) --------------
    harm = []
    for s in steps:
        if s["level_db"] not in (-30, -24, -18, -12, -6):
            continue
        a = int(s["start"]); nseg = int(s["length"])
        seg = wa[a:a + nseg]
        if seg_invalid(s) or len(seg) < nseg:
            invalid["harmonics"].append(s["level_db"])
            harm.append({"level_db": s["level_db"], "fund_db": None,
                         "h_dbc": [None, None, None, None], "thd_pct": None,
                         "invalid": "dropout"})
            continue
        sp = np.abs(np.fft.rfft(seg * np.hanning(nseg)))
        f0 = 1000.0 * nseg / SR
        if abs(f0 - round(f0)) < 1e-9:
            fund = sp[int(round(f0))]
            hs = [sp[int(round(k * f0))] for k in (2, 3, 4, 5)]
        else:
            def mag(f):
                return float(np.interp(f, np.arange(len(sp)) * SR / nseg, sp))
            fund = mag(1000.0)
            hs = [mag(1000.0 * k) for k in (2, 3, 4, 5)]
        hdbc = [float(20.0 * np.log10(h / fund + 1e-30)) for h in hs]
        thd = float(100.0 * np.sqrt(sum(10 ** (v / 10.0) for v in hdbc)))
        harm.append({"level_db": s["level_db"],
                     "fund_db": float(s["level_db"] + rms_seg(wa, a, a + nseg) - rms_seg(dry, a, a + nseg)),
                     "h_dbc": hdbc, "thd_pct": thd})

    # --- bursts: attack/release from the envelope ratio (v2-compatible) ---------------
    k_env = 2.0 / 96.0
    ed = one_pole_env(dry, k_env)
    ew = one_pole_env(wa, k_env)
    gr_all = db(ew + 1e-7) - db(ed + 1e-7)  # negative dB when reducing
    attack_release = None
    burst = next((s for s in segs if s["name"] == "burst"), None)
    if burst is not None:
        up = int(burst["start"] + burst["up_at"])
        down = int(burst["start"] + burst["down_at"])
        if seg_invalid(burst):
            invalid["attack_release"] = True
            attack_release = {"gain_before_db": None, "gain_comp_db": None, "gain_after_db": None,
                              "gr_db": None, "attack_63_ms": None, "attack_90_ms": None,
                              "release_63_ms": None, "release_90_ms": None, "invalid": "dropout"}
        else:
            base = float(np.median(gr_all[max(0, up - 24000):up]))
            comp = float(np.median(gr_all[up:down]))
            after = float(np.median(gr_all[min(len(gr_all) - 1, down + 24000):min(len(gr_all), down + 48000)])) if down + 48000 <= len(gr_all) else comp
            red = -(gr_all - base)
            pk = float(np.max(red[up:down]))
            if pk < 0.1:
                attack_release = {"gain_before_db": base, "gain_comp_db": comp,
                                  "gain_after_db": after, "gr_db": pk,
                                  "attack_63_ms": None, "attack_90_ms": None,
                                  "release_63_ms": None, "release_90_ms": None,
                                  "note": "no reduction"}
                pk = None
            at63 = int(np.argmax(red[up:down] >= pk * 0.63)) / 48.0 if pk is not None else 0.0
            at90 = int(np.argmax(red[up:down] >= pk * 0.90)) / 48.0 if pk is not None else 0.0
            tail = red[down:min(down + 300000, len(red))]
            r63 = int(np.argmax(tail <= pk * 0.37)) / 48.0 if pk is not None else 0.0
            r90 = int(np.argmax(tail <= pk * 0.10)) / 48.0 if pk is not None else 0.0
            if pk is not None:
                attack_release = {"gain_before_db": base, "gain_comp_db": comp,
                                  "gain_after_db": after, "gr_db": pk,
                                  "attack_63_ms": at63, "attack_90_ms": at90,
                                  "release_63_ms": r63, "release_90_ms": r90}
    # v3 attack tests (Hilbert envelope, 4 kHz -> ~0.1 ms)
    attack_tests = []
    for s in [x for x in segs if x["name"] == "attack_test"]:
        a = int(s["start"]); nseg = int(s["length"])
        if seg_invalid(s):
            invalid["attack_tests"].append({"lo_db": s["lo_db"], "hi_db": s["hi_db"]})
            attack_tests.append({"freq": s["freq"], "lo_db": s["lo_db"], "hi_db": s["hi_db"],
                                 "gr_db": None, "attack_63_ms": None, "attack_90_ms": None,
                                 "release_63_ms": None, "release_90_ms": None, "invalid": "dropout"})
            continue
        env_d = hilbert_env(dry[a:a + nseg])
        env_w = hilbert_env(wa[a:a + nseg])
        gr = db(env_d + 1e-9) - db(env_w + 1e-9)   # dB reduction (positive when compressed)
        hi_at = int(s.get("hi_at", int(1.0 * SR)))
        end_hi = int(s.get("end_hi_at", hi_at + int(0.3 * SR)))
        base = float(np.median(gr[max(0, hi_at - 24000):hi_at]))
        red = gr - base
        pk = float(np.max(red[hi_at:end_hi]))
        if pk < 0.1:
            attack_tests.append({"freq": s["freq"], "lo_db": s["lo_db"], "hi_db": s["hi_db"],
                                 "gr_db": pk, "attack_63_ms": None, "attack_90_ms": None,
                                 "release_63_ms": None, "release_90_ms": None,
                                 "note": "no reduction"})
            continue
        at63 = int(np.argmax(red[hi_at:end_hi] >= pk * 0.63)) / 48.0
        at90 = int(np.argmax(red[hi_at:end_hi] >= pk * 0.90)) / 48.0
        tail = red[end_hi:min(nseg, end_hi + int(1.5 * SR))]
        r63 = int(np.argmax(tail <= pk * 0.37)) / 48.0 if tail.size else float("nan")
        r90 = int(np.argmax(tail <= pk * 0.10)) / 48.0 if tail.size else float("nan")
        attack_tests.append({"freq": s["freq"], "lo_db": s["lo_db"], "hi_db": s["hi_db"],
                             "gr_db": pk, "attack_63_ms": at63, "attack_90_ms": at90,
                             "release_63_ms": r63, "release_90_ms": r90})

    # --- pink gain, L/R difference ----------------------------------------------------
    pink = next((s for s in segs if s["name"] == "pink"), None)
    pink_gain = None
    if pink is not None:
        a = int(pink["start"]); b = a + int(pink["length"])
        if seg_invalid(pink):
            invalid["pink"] = True
        else:
            pink_gain = float(db(rms(wa[a:b])) - db(rms(dry[a:b])))
    lr_diff = None
    lr_residual = None
    if ch >= 2:
        L = wet_all[latency:, 0] if latency >= 0 else wet_all[:len(wet_all) + latency, 0]
        R = wet_all[latency:, 1] if latency >= 0 else wet_all[:len(wet_all) + latency, 1]
        m = min(len(L), len(R))
        if m > 0:
            # channel balance: L vs R RMS.  Identical channels report -120 dB (the v2
            # analyzer's floor), the residual (L-R)/L is kept separately for stereo depth.
            lr_diff = float(20.0 * np.log10(rms(L[:m]) / max(1e-30, rms(R[:m]))))
            if abs(lr_diff) < 0.01:
                lr_diff = -120.0
            lr_residual = float(20.0 * np.log10((rms(L[:m] - R[:m]) / max(1e-30, rms(L[:m]))) + 1e-30))

    # --- FR and per-frequency THD from every chirp (v3: -24 and -12) or the v2 sweep ---
    chirps = []
    fr = None
    thd_vs_freq = None

    def sweep_metrics(sw):
        a = int(sw["start"]); nseg = int(sw["length"])
        seg_d = dry[a:a + nseg]
        seg_w = wa[a:a + nseg]
        win = np.hanning(nseg)
        X = np.fft.rfft(seg_d * win)
        Y = np.fft.rfft(seg_w * win)
        lam = 1e-6 * float(np.max(np.abs(X) ** 2))
        H = Y * np.conj(X) / (np.abs(X) ** 2 + lam)
        freqs_full = np.fft.rfftfreq(nseg, 1.0 / SR)
        mag = np.abs(H)
        phase = np.angle(H, deg=True)
        f1 = float(sw.get("f1", 20.0)); f2 = float(sw.get("f2", 20000.0))
        lo = max(f1, 20.0); hi = min(f2, 20000.0)
        grid = np.geomspace(lo, hi, 24)
        idx = [int(np.argmin(np.abs(freqs_full - g))) for g in grid]
        out = {"source": sw["name"], "level_db": sw.get("level_db", None),
               "freqs_hz": [float(g) for g in grid],
               "magnitude_db": [float(db(mag[i])) for i in idx],
               "phase_deg": [float(phase[i]) for i in idx]}
        T = float(sw.get("T", 0.0) or 0.0)
        if T > 0:
            kk = np.log(f2 / f1)
            flist = [30.0, 60.0, 120.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0]
            tf = {"freqs_hz": [], "h2_dbc": [], "h3_dbc": [], "h4_dbc": [], "h5_dbc": [], "thd_pct": []}
            wn = 16384
            for f in flist:
                t_c = T * np.log(f / f1) / kk
                c = int(round(a + t_c * SR))
                lo_i = c - wn // 2
                hi_i = c + wn // 2
                if lo_i < a or hi_i > a + nseg:
                    continue
                segm = wa[lo_i:hi_i]
                sp = np.abs(np.fft.rfft(segm * np.hanning(wn)))
                freqs_w = np.fft.rfftfreq(wn, 1.0 / SR)

                def m_at(fx):
                    return float(np.interp(fx, freqs_w, sp))

                fund = m_at(f)
                hdbc = []
                for k in (2, 3, 4, 5):
                    if k * f < 0.49 * SR:
                        hdbc.append(float(20.0 * np.log10(m_at(k * f) / fund + 1e-30)))
                    else:
                        hdbc.append(None)
                thd = None
                if all(v is not None for v in hdbc):
                    thd = float(100.0 * np.sqrt(sum(10 ** (v / 10.0) for v in hdbc)))
                tf["freqs_hz"].append(f)
                for key, v in zip(("h2_dbc", "h3_dbc", "h4_dbc", "h5_dbc"), hdbc):
                    tf[key].append(v)
                tf["thd_pct"].append(thd)
            out["thd_vs_freq"] = tf
        return out

    for sw in [x for x in segs if x["name"] in ("chirp", "sweep")]:
        if seg_invalid(sw):
            invalid["chirp"] = True
            chirps.append({"source": sw["name"], "level_db": sw.get("level_db"), "invalid": "dropout"})
            continue
        chirps.append(sweep_metrics(sw))
    if chirps:
        fr = {"source": chirps[0].get("source"), "level_db": chirps[0].get("level_db"),
              "freqs_hz": chirps[0].get("freqs_hz"), "magnitude_db": chirps[0].get("magnitude_db"),
              "phase_deg": chirps[0].get("phase_deg")}
        if "thd_vs_freq" in chirps[0]:
            thd_vs_freq = chirps[0]["thd_vs_freq"]

    # transient validity (v3): mark if a dropout hits it (no scalar metric yet)
    tr = next((s for s in segs if s["name"] == "transient"), None)
    if tr is not None and seg_invalid(tr):
        invalid["transient"] = True

    drop_list = [{"start_s": round(a / SR, 4), "end_s": round(b / SR, 4),
                  "duration_s": round((b - a) / SR, 4)} for a, b in dropouts]
    drop_s = [f"{a / SR:.2f}-{b / SR:.2f}s" for a, b in dropouts]
    res = {
        "file": os.path.basename(wet_path),
        "latency_samples": latency,
        "latency_s": round(latency / SR, 6),
        "channels": int(ch),
        "static": static,
        "attack_release": attack_release,
        "harmonics_1k": harm,
        "pink_gain_db": pink_gain,
        "lr_diff_db": lr_diff,
        "dropouts_s": drop_s,
        "dropouts": drop_list,
        "fr": fr,
        "thd_vs_freq": thd_vs_freq,
        "chirps": chirps,
        "lr_residual_db": lr_residual,
        "attack_tests": attack_tests,
        "invalid": invalid,
        "flags": {
            "has_dropouts": bool(dropouts),
            "invalid_tables": [k for k, v in invalid.items() if (v is True or (isinstance(v, list) and v))],
            "probe": f"capture_v{ver}",
        },
    }
    return res


def text_summary(r):
    lines = []
    lines.append(f"{r['file']}  (latency {r['latency_samples']} samples = {r['latency_s']} s, {r['channels']} ch)")
    if r["dropouts"]:
        lines.append("dropouts: " + ", ".join(f"{d['start_s']:.2f}-{d['end_s']:.2f}s" for d in r["dropouts"]))
    st = r["static"]
    low = st["low_level_gain_db"]
    lines.append(f"low-level gain {low:+.2f} dB | onset {st['onset_db'] if st['onset_db'] is None else round(st['onset_db'], 2)} dBFS")
    for row in st["rows"]:
        if row.get("invalid"):
            lines.append(f"  {row['in_db']:4d} dBFS: INVALID ({row['invalid']})")
        else:
            lines.append(f"  {row['in_db']:4d} dBFS: gain {row['gain_db']:+6.2f} dB  GR {row['gr_db']:5.2f} dB")
    def ms(v, nd=2):
        return "-" if v is None else f"{v:.{nd}f}"

    ar = r["attack_release"]
    if ar:
        if ar.get("invalid"):
            lines.append(f"burst: INVALID ({ar['invalid']})")
        elif ar.get("note") == "no reduction":
            lines.append("burst: no reduction")
        else:
            lines.append(f"burst: GR {ms(ar['gr_db'])} dB, attack 63/90 {ms(ar['attack_63_ms'])}/{ms(ar['attack_90_ms'])} ms, "
                         f"release 63/90 {ms(ar['release_63_ms'], 1)}/{ms(ar['release_90_ms'], 1)} ms")
    for at in r["attack_tests"]:
        if at.get("invalid"):
            lines.append(f"attack test {at['lo_db']}->{at['hi_db']}: INVALID ({at['invalid']})")
        elif at.get("note") == "no reduction":
            lines.append(f"attack test {at['lo_db']}->{at['hi_db']}: no reduction")
        else:
            lines.append(f"attack test {at['lo_db']}->{at['hi_db']}: GR {ms(at['gr_db'])} dB, attack 63/90 "
                         f"{ms(at['attack_63_ms'])}/{ms(at['attack_90_ms'])} ms, release 63/90 {ms(at['release_63_ms'], 1)}/{ms(at['release_90_ms'], 1)} ms")
    for h in r["harmonics_1k"]:
        if h.get("invalid"):
            lines.append(f"H at {h['level_db']} dBFS: INVALID ({h['invalid']})")
        else:
            lines.append(f"H at {h['level_db']} dBFS: H2 {h['h_dbc'][0]:.1f} H3 {h['h_dbc'][1]:.1f} H4 {h['h_dbc'][2]:.1f} H5 {h['h_dbc'][3]:.1f} dBc, THD {h['thd_pct']:.3f}%")
    if r["pink_gain_db"] is not None:
        lines.append(f"pink gain {r['pink_gain_db']:+.2f} dB")
    if r["lr_diff_db"] is not None:
        lines.append(f"L/R difference {r['lr_diff_db']:.1f} dB")
    if r["fr"]:
        lines.append("FR (dB at " + ", ".join(f"{f:.0f}" for f in r["fr"]["freqs_hz"]) + " Hz):")
        lines.append("  " + " ".join(f"{v:.1f}" for v in r["fr"]["magnitude_db"]))
    if r["thd_vs_freq"]:
        t = r["thd_vs_freq"]
        lines.append("THD% vs frequency: " + " ".join(f"{f:.0f}Hz:{v:.3f}" for f, v in zip(t["freqs_hz"], t["thd_pct"]) if v is not None))
    if r["invalid"]["static_rows"]:
        lines.append(f"invalid static rows (dropout): {r['invalid']['static_rows']}")
    if r["invalid"]["harmonics"]:
        lines.append(f"invalid harmonics rows: {r['invalid']['harmonics']}")
    lines.append("invalid flags: " + json.dumps(r["invalid"]))
    return "\n".join(lines)


def main():
    args = sys.argv[1:]
    json_out = None; text_out = None; probe_want = None
    pos = []
    i = 0
    while i < len(args):
        if args[i] == "--json":
            json_out = args[i + 1]; i += 2
        elif args[i] == "--text":
            text_out = args[i + 1]; i += 2
        elif args[i] == "--probe":
            probe_want = int(args[i + 1]); i += 2
        else:
            pos.append(args[i]); i += 1
    if len(pos) < 2:
        raise SystemExit(__doc__)
    capture_dir, wets = pos[0], pos[1:]
    results = {}
    texts = []
    for wpath in wets:
        r = analyse(capture_dir, wpath, probe_want)
        stem = os.path.splitext(os.path.basename(wpath))[0]
        results[stem] = r
        texts.append(text_summary(r))
    out_obj = results[wets[0]] if False else (results if len(wets) > 1 else list(results.values())[0])
    txt = "\n\n".join(texts)
    print(txt)
    if text_out:
        open(text_out, "w").write(txt + "\n")
    if json_out:
        json.dump(out_obj, open(json_out, "w"), indent=1)
    else:
        print("\nJSON:")
        print(json.dumps(out_obj, indent=1))


if __name__ == "__main__":
    main()
