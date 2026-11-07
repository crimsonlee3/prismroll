"""Key and tempo detection for audio and MIDI."""
from __future__ import annotations

import numpy as np
import librosa

NOTE_NAMES = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"]

# Krumhansl-Kessler key profiles
_MAJOR = np.array([6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88])
_MINOR = np.array([6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17])


def key_from_pitch_class_profile(pcp: np.ndarray) -> dict:
    """Return the best-matching key for a 12-bin pitch-class weight vector."""
    pcp = np.asarray(pcp, dtype=float)
    if pcp.sum() <= 0:
        return {"key": "Unknown", "tonic": None, "mode": None, "confidence": 0.0}
    scores = []
    for mode, profile in (("major", _MAJOR), ("minor", _MINOR)):
        for tonic in range(12):
            r = np.corrcoef(pcp, np.roll(profile, tonic))[0, 1]
            scores.append((r, tonic, mode))
    scores.sort(reverse=True)
    best, second = scores[0], scores[1]
    confidence = float(max(0.0, min(1.0, (best[0] - second[0]) * 5 + best[0] * 0.5)))
    tonic, mode = best[1], best[2]
    return {
        "key": f"{NOTE_NAMES[tonic]} {mode}",
        "tonic": NOTE_NAMES[tonic],
        "mode": mode,
        "confidence": round(confidence, 2),
        "relative": _relative(tonic, mode),
    }


def _relative(tonic: int, mode: str) -> str:
    if mode == "major":
        return f"{NOTE_NAMES[(tonic + 9) % 12]} minor"
    return f"{NOTE_NAMES[(tonic + 3) % 12]} major"


def key_from_audio(y: np.ndarray, sr: int) -> dict:
    harmonic = librosa.effects.harmonic(y)
    chroma = librosa.feature.chroma_cqt(y=harmonic, sr=sr)
    return key_from_pitch_class_profile(chroma.sum(axis=1))


def key_from_notes(notes) -> dict:
    """notes: iterable of (start, end, pitch, velocity_or_amp, is_drum)."""
    pcp = np.zeros(12)
    for start, end, pitch, amp, is_drum in notes:
        if is_drum:
            continue
        pcp[int(pitch) % 12] += max(0.05, end - start) * max(0.1, float(amp))
    return key_from_pitch_class_profile(pcp)


def _fold_tempo(bpm: float, lo: float = 70.0, hi: float = 180.0) -> float:
    if bpm <= 0:
        return 120.0
    while bpm < lo:
        bpm *= 2
    while bpm > hi:
        bpm /= 2
    return bpm


def reconcile_with_hint(bpm: float, hint: float | None) -> float:
    """If the DAW tempo is close to the detected tempo (or a 2x/0.5x multiple), trust the DAW."""
    if not hint or hint <= 0:
        return bpm
    for mult in (1.0, 2.0, 0.5, 1.5, 2 / 3):
        if abs(bpm * mult - hint) / hint < 0.04:
            return float(hint)
    return bpm


def tempo_from_audio(y: np.ndarray, sr: int, hint: float | None = None) -> dict:
    onset_env = librosa.onset.onset_strength(y=y, sr=sr)
    tempo, beats = librosa.beat.beat_track(onset_envelope=onset_env, sr=sr, units="time")
    bpm = float(np.atleast_1d(tempo)[0])
    bpm = _fold_tempo(bpm)
    # refine using median inter-beat interval when enough beats exist
    if len(beats) > 8:
        ibi = np.median(np.diff(beats))
        if ibi > 0:
            refined = _fold_tempo(60.0 / ibi)
            if abs(refined - bpm) / bpm < 0.06:
                bpm = refined
    detected = round(bpm, 1)
    final = reconcile_with_hint(detected, hint)
    return {
        "bpm": round(final, 1),
        "detected_bpm": detected,
        "used_daw_tempo": bool(hint and final == hint),
        "first_beat": float(beats[0]) if len(beats) else 0.0,
    }
