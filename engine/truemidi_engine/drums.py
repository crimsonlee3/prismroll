"""Drum transcription: onset detection + band-energy classification into kick / snare / hi-hat.

This is a lightweight DSP approach (no extra model download). It works best on an isolated
drum stem, which the separation step provides.
"""
from __future__ import annotations

import numpy as np
import librosa

KICK, SNARE, CLOSED_HAT, OPEN_HAT = 36, 38, 42, 46


def transcribe_drums(y: np.ndarray, sr: int, sensitivity: float = 0.5) -> list[tuple]:
    """Return a list of (start, end, pitch, velocity_0_1) drum hits."""
    if y.size == 0 or np.max(np.abs(y)) < 1e-4:
        return []
    y = librosa.effects.percussive(y, margin=2.0)
    hop = 256
    onset_env = librosa.onset.onset_strength(y=y, sr=sr, hop_length=hop)
    delta = 0.02 + 0.12 * (1 - sensitivity)
    onsets = librosa.onset.onset_detect(
        onset_envelope=onset_env, sr=sr, hop_length=hop, units="frames", delta=delta, wait=2
    )
    if len(onsets) == 0:
        return []

    n_fft = 2048
    S = np.abs(librosa.stft(y, n_fft=n_fft, hop_length=hop)) ** 2
    freqs = librosa.fft_frequencies(sr=sr, n_fft=n_fft)
    bands = {
        "low": (freqs >= 30) & (freqs < 150),
        "mid": (freqs >= 150) & (freqs < 2500),
        "noise": (freqs >= 2500) & (freqs < 6000),
        "high": (freqs >= 6000),
    }
    win = 4  # ~23 ms after the onset
    feats = []
    for f in onsets:
        seg = S[:, f : f + win]
        pre = S[:, max(0, f - 3) : f]
        e = {}
        for name, m in bands.items():
            cur = seg[m].mean() if seg.size else 0.0
            before = pre[m].mean() if pre.size else 0.0
            e[name] = max(0.0, cur - 0.5 * before)
        # high-band decay length (open vs closed hat)
        tail = S[bands["high"], f : f + 40].mean(axis=0) if f + 1 < S.shape[1] else np.zeros(1)
        peak = tail.max() if tail.size else 0
        decay = int(np.argmax(tail < peak * 0.25)) if peak > 0 and np.any(tail < peak * 0.25) else len(tail)
        feats.append((e, decay))

    # normalise each band by a robust maximum over all onsets
    norm = {}
    for name in bands:
        vals = np.array([x[0][name] for x in feats])
        norm[name] = np.percentile(vals, 95) + 1e-12

    strength = onset_env[onsets]
    strength = strength / (strength.max() + 1e-9)
    times = librosa.frames_to_time(onsets, sr=sr, hop_length=hop)

    hits = []
    for t, s, (e, decay) in zip(times, strength, feats):
        low = e["low"] / norm["low"]
        mid = e["mid"] / norm["mid"]
        noise = e["noise"] / norm["noise"]
        high = e["high"] / norm["high"]
        vel = float(np.clip(0.35 + 0.65 * s, 0.1, 1.0))
        found = False
        if low > 0.35 and low >= 0.6 * max(mid, noise):
            hits.append((t, t + 0.1, KICK, vel))
            found = True
        if mid > 0.35 and noise > 0.25:
            hits.append((t, t + 0.1, SNARE, vel))
            found = True
        if high > 0.3 and not (mid > 0.6 and noise > 0.6):
            pitch = OPEN_HAT if decay > 25 else CLOSED_HAT
            hits.append((t, t + 0.08, pitch, vel * 0.85))
            found = True
        if not found and s > 0.3:
            # unclassified but clear hit: choose the dominant band
            dom = max((low, KICK), (mid, SNARE), (high, CLOSED_HAT))[1]
            hits.append((t, t + 0.1, dom, vel))
    return hits
