"""End-to-end: audio or MIDI in -> key, BPM, detected instruments, one MIDI file per instrument."""
from __future__ import annotations

import json
import logging
import os
import re
import tempfile
import time
from dataclasses import dataclass

import numpy as np
import librosa
import soundfile as sf

from . import analysis, drums, muscriptor_backend, separation
from .midi_io import Part, quantize, read_midi, write_all, write_part

log = logging.getLogger("truemidi")

SR = 44100
MIDI_EXT = {".mid", ".midi"}


@dataclass
class Options:
    engine: str = "auto"          # "auto" (MuScriptor, else classic), "muscriptor", "classic"
    model_size: str = "medium"    # MuScriptor: small | medium | large
    align_to_daw: bool = True     # constant tempo, bar 1 at the start of the audio -> lines up in the DAW
    instruments: list | None = None  # optional: restrict MuScriptor to these instruments
    estimate_velocity: bool = True
    mode: str = "auto"            # classic engine: "auto" = separate + detect, "single" = one instrument
    bpm_hint: float | None = None  # tempo from the DAW
    quantize: float = 0.0         # 0 = off, 1 = full snap to 16ths
    sensitivity: float = 0.5      # 0..1, higher = more notes
    save_stems: bool = True
    output_root: str | None = None


# per-stem transcription settings
STEM_SETTINGS = {
    #          display name     program drum  min_hz max_hz  mono
    "vocals": ("Vocal Melody", 53, False, 70, 1400, True),
    "bass":   ("Bass", 33, False, 28, 450, True),
    "guitar": ("Guitar", 25, False, 70, 1800, False),
    "piano":  ("Piano", 0, False, 27, 4200, False),
    "other":  ("Synth / Other", 81, False, 40, 4200, False),
    "drums":  ("Drums", 0, True, None, None, False),
}

_BP_MODEL = None


def _basic_pitch_model():
    global _BP_MODEL
    if _BP_MODEL is None:
        from basic_pitch import ICASSP_2022_MODEL_PATH
        from basic_pitch.inference import Model
        p = str(ICASSP_2022_MODEL_PATH)
        onnx = p if p.endswith(".onnx") else os.path.join(os.path.dirname(p), "nmp.onnx")
        _BP_MODEL = Model(onnx if os.path.exists(onnx) else p)
    return _BP_MODEL


def _transcribe_pitched(mono: np.ndarray, sr: int, min_hz, max_hz, sensitivity: float) -> list:
    from basic_pitch.inference import predict
    if mono.size == 0 or np.max(np.abs(mono)) < 1e-4:
        return []
    peak = np.max(np.abs(mono))
    mono = mono / peak * 0.9
    onset_t = 0.65 - 0.3 * sensitivity   # 0.5 at default
    frame_t = 0.42 - 0.24 * sensitivity  # 0.3 at default
    with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tmp:
        path = tmp.name
    try:
        sf.write(path, mono.astype(np.float32), sr)
        _, _, events = predict(path, _basic_pitch_model(), onset_threshold=onset_t, frame_threshold=frame_t,
                               minimum_note_length=80, minimum_frequency=min_hz, maximum_frequency=max_hz,
                               melodia_trick=True)
    finally:
        os.unlink(path)
    return [(float(s), float(e), int(p), float(np.clip(a, 0.05, 1.0))) for s, e, p, a, *_ in events]


def _monophonic(notes: list) -> list:
    """Keep one note at a time (for vocals / bass): louder note wins an overlap."""
    out = []
    for n in sorted(notes, key=lambda x: (x[0], -x[3])):
        if out and n[0] < out[-1][1] - 0.02:
            last = out[-1]
            if n[3] > last[3] * 1.1 or (n[1] - n[0]) > (last[1] - last[0]) * 2:
                if n[0] - last[0] > 0.06:
                    out[-1] = (last[0], n[0], last[2], last[3])
                else:
                    out.pop()
                out.append(n)
            continue
        out.append(n)
    return out


def _describe_other(notes: list) -> tuple[str, int]:
    """Give the 'other' stem a more useful label from how it is played."""
    if not notes:
        return "Synth / Other", 81
    durs = np.array([e - s for s, e, *_ in notes])
    pitches = np.array([p for _, _, p, _ in notes])
    span = max(e for _, e, *_ in notes) - min(s for s, *_ in notes)
    polyphony = durs.sum() / max(span, 1e-3)
    if np.median(durs) > 0.6 and polyphony > 1.8:
        return "Pad / Strings", 89
    if polyphony > 1.8:
        return "Keys / Chords", 4
    if np.median(pitches) >= 60:
        return "Synth Lead", 81
    return "Synth / Other", 81


def _guess_single_instrument(y: np.ndarray, sr: int, notes: list) -> tuple[str, int, bool]:
    harm, perc = librosa.effects.hpss(y)
    if np.mean(perc ** 2) > 2.5 * np.mean(harm ** 2) or len(notes) < 3:
        return "Drums", 0, True
    pitches = np.array([n[2] for n in notes])
    if np.median(pitches) < 45:
        return "Bass", 33, False
    durs = np.array([e - s for s, e, *_ in notes])
    span = max(e for _, e, *_ in notes) - min(s for s, *_ in notes)
    if durs.sum() / max(span, 1e-3) < 1.2:
        return "Lead / Melody", 81, False
    return "Keys / Chords", 0, False


def _safe(name: str) -> str:
    return re.sub(r"[^A-Za-z0-9 _.-]+", "-", name).strip() or "part"


def _out_dir(input_path: str, root: str | None) -> str:
    root = root or os.path.join(os.path.expanduser("~"), "Music", "TrueMIDI")
    base = _safe(os.path.splitext(os.path.basename(input_path))[0])[:60]
    d = os.path.join(root, f"{base} {time.strftime('%Y-%m-%d %H.%M.%S')}")
    os.makedirs(d, exist_ok=True)
    return d


def _write_outputs(out_dir: str, parts: list[Part], bpm: float, key: dict, extra: dict) -> dict:
    files = []
    for p in parts:
        path = os.path.join(out_dir, f"{_safe(p.name)}.mid")
        write_part(path, p, bpm, key)
        pitches = [n[2] for n in p.notes]
        files.append({
            "name": p.name, "program": p.program, "is_drum": p.is_drum, "source": p.source,
            "notes": len(p.notes), "midi": path,
            "range": [int(min(pitches)), int(max(pitches))] if pitches else None,
            "stem": extra.get("stem_files", {}).get(p.source),
        })
    all_path = os.path.join(out_dir, "All Parts.mid")
    write_all(all_path, parts, bpm, key)
    result = {
        "output_dir": out_dir, "bpm": bpm, "key": key, "parts": files, "all_parts_midi": all_path,
        **{k: v for k, v in extra.items() if k != "stem_files"},
    }
    with open(os.path.join(out_dir, "analysis.json"), "w") as f:
        json.dump(result, f, indent=2, default=lambda o: o.item() if hasattr(o, "item") else str(o))
    return result


def run(input_path: str, opts: Options, progress=lambda frac, msg: None) -> dict:
    ext = os.path.splitext(input_path)[1].lower()
    if ext in MIDI_EXT:
        return _run_midi(input_path, opts, progress)
    return _run_audio(input_path, opts, progress)


def _run_midi(path: str, opts: Options, progress) -> dict:
    progress(0.2, "Reading MIDI")
    pm, parts, file_bpm = read_midi(path)
    notes = [(s, e, p, v, part.is_drum) for part in parts for s, e, p, v in part.notes]
    key = analysis.key_from_notes(notes)
    bpm = file_bpm
    if not bpm or abs(bpm - 120.0) < 1e-6:  # 120 is often just the default; check the notes
        est = pm.estimate_tempo() if len(pm.get_onsets()) > 8 else (bpm or 120.0)
        bpm = analysis.reconcile_with_hint(analysis._fold_tempo(est), opts.bpm_hint) if not file_bpm else file_bpm
    bpm = round(analysis.reconcile_with_hint(float(bpm), opts.bpm_hint), 1)
    if opts.quantize > 0:
        for p in parts:
            p.notes = quantize(p.notes, bpm, strength=opts.quantize)
    progress(0.8, "Writing MIDI")
    out = _out_dir(path, opts.output_root)
    res = _write_outputs(out, parts, bpm, key, {"input": path, "input_type": "midi",
                                                  "separation": "midi tracks"})
    progress(1.0, "Done")
    return res


def _load_audio(path: str) -> np.ndarray:
    y, _ = librosa.load(path, sr=SR, mono=False)
    if y.ndim == 1:
        y = np.stack([y, y])
    return y[:2].astype(np.float32)


def _run_audio(path: str, opts: Options, progress) -> dict:
    warnings = []
    if opts.engine in ("auto", "muscriptor"):
        if muscriptor_backend.available():
            try:
                return _run_muscriptor(path, opts, progress)
            except muscriptor_backend.NotAuthenticated as exc:
                if opts.engine == "muscriptor":
                    raise
                warnings.append("MuScriptor model not available (Hugging Face login needed): "
                                f"{exc}. Used the classic engine instead.")
        elif opts.engine == "muscriptor":
            raise RuntimeError("MuScriptor is not installed in the engine environment")
        else:
            warnings.append("MuScriptor not installed; used the classic engine.")
    res = _run_classic(path, opts, progress)
    if warnings:
        res["warnings"] = warnings + res.get("warnings", [])
    return res


def _run_muscriptor(path: str, opts: Options, progress) -> dict:
    r = muscriptor_backend.transcribe(
        path, size=opts.model_size, bpm_hint=opts.bpm_hint, align_to_daw=opts.align_to_daw,
        quantize=opts.quantize, instruments=opts.instruments,
        estimate_velocity=opts.estimate_velocity, progress=progress)
    out = _out_dir(path, opts.output_root)
    midi = r["midi"]
    files = []
    used = {}
    for idx, tr in r["tracks"].items():
        name = muscriptor_backend.pretty_name(tr["name"].replace(" ", "_"))
        used[name] = used.get(name, 0) + 1
        if used[name] > 1:
            name = f"{name} {used[name]}"
        fpath = os.path.join(out, f"{_safe(name)}.mid")
        muscriptor_backend.split_tracks(midi, idx, name).save(fpath)
        pitches = [n[2] for n in tr["notes"]]
        files.append({"name": name, "instrument": tr["name"], "program": tr["program"],
                      "is_drum": tr["is_drum"], "source": "muscriptor", "notes": len(tr["notes"]),
                      "midi": fpath, "range": [int(min(pitches)), int(max(pitches))], "stem": None})
    # melodic parts high to low, drums last
    files.sort(key=lambda f: (f["is_drum"], -sum(f["range"]) / 2))
    all_path = os.path.join(out, "All Parts.mid")
    midi.save(all_path)
    result = {
        "output_dir": out, "bpm": r["bpm"], "key": r["key"], "parts": files, "all_parts_midi": all_path,
        "input": path, "input_type": "audio", "separation": f"muscriptor-{opts.model_size}",
        "tempo": {"bpm": r["bpm"], "detected_bpm": r["detected_bpm"], "used_daw_tempo": r["used_daw_tempo"],
                  "beats_per_bar": r["beats_per_bar"], "steady": r["steady_tempo"]},
        "detection": {f["instrument"]: {"present": True, "notes": f["notes"]} for f in files},
    }
    with open(os.path.join(out, "analysis.json"), "w") as fh:
        json.dump(result, fh, indent=2, default=lambda o: o.item() if hasattr(o, "item") else str(o))
    progress(1.0, "Done")
    return result


def _run_classic(path: str, opts: Options, progress) -> dict:
    progress(0.02, "Loading audio")
    stereo = _load_audio(path)
    mono = stereo.mean(0)
    if mono.size < SR * 0.5:
        raise ValueError("Audio is shorter than half a second")
    out = _out_dir(path, opts.output_root)
    parts: list[Part] = []
    detection: dict = {}
    stem_files: dict = {}
    sep_mode = "none"
    tempo_source = mono

    use_sep = opts.mode == "auto" and separation.available()
    stems = None
    if use_sep:
        try:
            progress(0.08, "Loading separation model")
            separation.load_model()
            stems = separation.separate(stereo, SR, progress=lambda m: progress(0.12, m))
            sep_mode = "demucs-htdemucs_6s"
        except Exception as exc:
            log.warning("separation unavailable: %s", exc)
            stems = None
            sep_mode = f"fallback ({type(exc).__name__})"

    if stems is not None:
        detection = separation.detect_present(stems, SR)
        present = [n for n, d in detection.items() if d["present"]]
        progress(0.45, f"Detected: {', '.join(present) or 'nothing'}")
        if opts.save_stems:
            stem_dir = os.path.join(out, "stems")
            os.makedirs(stem_dir, exist_ok=True)
            for n in present:
                p = os.path.join(stem_dir, f"{STEM_SETTINGS[n][0].replace('/', '-')}.wav")
                sf.write(p, stems[n].T, SR, subtype="PCM_16")
                stem_files[n] = p
        # one instrument only: transcribe the original (cleaner than the stem)
        single = len(present) == 1
        for i, n in enumerate(present):
            progress(0.5 + 0.4 * i / max(1, len(present)), f"Transcribing {STEM_SETTINGS[n][0]}")
            audio = mono if single else stems[n].mean(0)
            parts.extend(_transcribe_stem(n, audio, opts))
        if "drums" in present:
            tempo_source = stems["drums"].mean(0) + 0.5 * mono
    else:
        if opts.mode == "single":
            progress(0.3, "Transcribing")
            notes = _transcribe_pitched(mono, SR, 27, 4200, opts.sensitivity)
            name, prog, is_drum = _guess_single_instrument(mono, SR, notes)
            if is_drum:
                notes = drums.transcribe_drums(mono, SR, opts.sensitivity)
            parts.append(Part(name, prog, is_drum, notes, source="input"))
            detection = {"input": {"present": True, "guess": name}}
            sep_mode = "single instrument"
        else:
            parts.extend(_fallback_split(mono, opts, progress))
            detection = {p.source: {"present": True} for p in parts}

    parts = [p for p in parts if len(p.notes) >= 2]

    progress(0.9, "Detecting key and tempo")
    tempo = analysis.tempo_from_audio(tempo_source, SR, opts.bpm_hint)
    bpm = tempo["bpm"]
    key_audio = analysis.key_from_audio(mono, SR)
    key_notes = analysis.key_from_notes(
        [(s, e, p, v, part.is_drum) for part in parts for s, e, p, v in part.notes])
    key = key_notes if key_notes["confidence"] > key_audio["confidence"] else key_audio

    if opts.quantize > 0:
        for p in parts:
            p.notes = quantize(p.notes, bpm, strength=opts.quantize)

    res = _write_outputs(out, parts, bpm, key, {
        "input": path, "input_type": "audio", "separation": sep_mode, "tempo": tempo,
        "detection": detection, "stem_files": stem_files, "duration": round(mono.size / SR, 2),
    })
    progress(1.0, "Done")
    return res


def _transcribe_stem(stem: str, audio: np.ndarray, opts: Options) -> list[Part]:
    name, prog, is_drum, lo, hi, mono_only = STEM_SETTINGS[stem]
    if is_drum:
        return [Part(name, 0, True, drums.transcribe_drums(audio, SR, opts.sensitivity), source=stem)]
    notes = _transcribe_pitched(audio, SR, lo, hi, opts.sensitivity)
    if mono_only:
        notes = _monophonic(notes)
    if stem == "other":
        name, prog = _describe_other(notes)
    return [Part(name, prog, False, notes, source=stem)]


def _fallback_split(mono: np.ndarray, opts: Options, progress) -> list[Part]:
    """No separation model: harmonic/percussive split + pitch-range split for bass."""
    progress(0.2, "Splitting harmonic / percussive")
    harm, perc = librosa.effects.hpss(mono)
    parts = []
    progress(0.4, "Transcribing melodic parts")
    notes = _transcribe_pitched(harm, SR, 27, 4200, opts.sensitivity)
    bass, rest = [], []
    for n in notes:
        # bass = low notes that are the lowest sounding note at their onset
        lowest = all(not (m[0] <= n[0] < m[1] and m[2] < n[2]) for m in notes)
        (bass if n[2] < 52 and lowest else rest).append(n)
    if len(bass) >= 4:
        parts.append(Part("Bass", 33, False, _monophonic(bass), source="bass"))
    else:
        rest += bass
    if rest:
        label, prog = _describe_other(rest)
        parts.append(Part(label if label != "Synth / Other" else "Melodic", prog, False, rest, source="melodic"))
    progress(0.7, "Transcribing drums")
    if np.mean(perc ** 2) > 0.05 * np.mean(mono ** 2):
        hits = drums.transcribe_drums(perc, SR, opts.sensitivity)
        if len(hits) >= 4:
            parts.append(Part("Drums", 0, True, hits, source="drums"))
    return parts
