"""Source separation + instrument detection with Demucs (htdemucs_6s).

Stems: drums, bass, other, vocals, guitar, piano. A stem counts as a detected instrument when it
carries a meaningful share of the mix energy for a meaningful amount of time.
"""
from __future__ import annotations

import logging

import numpy as np

log = logging.getLogger("truemidi")

_MODEL = None
_MODEL_NAME = "htdemucs_6s"


def available() -> bool:
    try:
        import demucs  # noqa: F401
        import torch  # noqa: F401
        return True
    except Exception:
        return False


def _device():
    import torch
    if torch.backends.mps.is_available():
        return "mps"
    if torch.cuda.is_available():
        return "cuda"
    return "cpu"


def load_model():
    global _MODEL
    if _MODEL is None:
        from demucs.pretrained import get_model
        _MODEL = get_model(_MODEL_NAME)
        _MODEL.eval()
    return _MODEL


def separate(stereo: np.ndarray, sr: int, progress=None, model=None) -> dict[str, np.ndarray]:
    """stereo: (2, n) float32 at the model sample rate. Returns {stem_name: (2, n)}."""
    import torch
    from demucs.apply import apply_model

    model = model or load_model()
    if sr != model.samplerate:
        raise ValueError(f"expected {model.samplerate} Hz audio")
    wav = torch.from_numpy(np.ascontiguousarray(stereo, dtype=np.float32))
    ref = wav.mean(0)
    mean, std = ref.mean(), ref.std() + 1e-8
    wav = (wav - mean) / std

    device = _device()
    if progress:
        progress(f"Separating instruments ({device})")
    try:
        with torch.no_grad():
            out = apply_model(model, wav[None], device=device, split=True, overlap=0.25, progress=False)[0]
    except Exception as exc:  # MPS can fail on some ops: retry on CPU
        if device == "cpu":
            raise
        log.warning("separation on %s failed (%s); retrying on CPU", device, exc)
        with torch.no_grad():
            out = apply_model(model, wav[None], device="cpu", split=True, overlap=0.25, progress=False)[0]
    out = out * std + mean
    return {name: out[i].cpu().numpy() for i, name in enumerate(model.sources)}


def detect_present(stems: dict[str, np.ndarray], sr: int, min_share: float = 0.02,
                   min_active: float = 0.08) -> dict[str, dict]:
    """Decide which stems actually contain an instrument.

    min_share: fraction of total stem energy the stem must carry.
    min_active: fraction of 100 ms frames where the stem is clearly audible.
    """
    hop = int(sr * 0.1)
    energies, activity = {}, {}
    total = 0.0
    for name, s in stems.items():
        mono = s.mean(0) if s.ndim == 2 else s
        e = float(np.mean(mono ** 2))
        energies[name] = e
        total += e
        n = len(mono) // hop
        if n == 0:
            activity[name] = 0.0
            continue
        frames = mono[: n * hop].reshape(n, hop)
        activity[name] = np.sqrt((frames ** 2).mean(1))
    mix_peak = max((np.percentile(a, 95) for a in activity.values() if isinstance(a, np.ndarray) and a.size), default=1e-9)
    info = {}
    for name in stems:
        a = activity[name]
        active = float(np.mean(a > mix_peak * 0.03)) if isinstance(a, np.ndarray) and a.size else 0.0
        share = energies[name] / (total + 1e-12)
        info[name] = {
            "energy_share": round(share, 4),
            "active_fraction": round(active, 3),
            "present": share >= min_share and active >= min_active,
        }
    return info
