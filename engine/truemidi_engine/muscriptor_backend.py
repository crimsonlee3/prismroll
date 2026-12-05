"""Multi-instrument transcription with MuScriptor (Kyutai x Mirelo).

MuScriptor reads a full mix and writes one MIDI track per instrument it hears (34 instrument
classes + drums), with beat/tempo/meter detection. This module wraps it for the plugin:
progress reporting, DAW tempo alignment, key detection, velocity estimation and splitting the
result into one file per instrument.

Code: MIT. Model weights: CC BY-NC 4.0 (non-commercial), downloaded from Hugging Face after
you accept the license and log in (`hf auth login`).
"""
from __future__ import annotations

import io
import logging
import os

import mido
import numpy as np

from . import analysis

log = logging.getLogger("truemidi")

SR = 16000  # MuScriptor works at 16 kHz mono
_MODELS: dict = {}


class NotAuthenticated(RuntimeError):
    pass


def available() -> bool:
    try:
        import muscriptor  # noqa: F401
        return True
    except Exception:
        return False


def instrument_names() -> list[str]:
    from muscriptor.tokenizer.mt3 import MT3_FULL_PLUS_GROUP_NAMES
    return list(MT3_FULL_PLUS_GROUP_NAMES)


def bundled_weights(size: str):
    """Weights shipped inside the installer: <engine>/models/muscriptor-<size>/model.safetensors"""
    from pathlib import Path
    p = Path(__file__).resolve().parent.parent / "models" / f"muscriptor-{size}" / "model.safetensors"
    return p if p.exists() else None


def _pick_device() -> str:
    """Apple GPU (MPS) when it really works, else CPU. TRUEMIDI_DEVICE=cpu|mps overrides."""
    import torch
    forced = os.environ.get("TRUEMIDI_DEVICE")
    if forced:
        dev = forced
    elif torch.backends.mps.is_available():
        dev = "mps"
    elif torch.cuda.is_available():
        dev = "cuda"
    else:
        dev = "cpu"
    if dev == "cpu":
        # torch can still report a (non-working) GPU, e.g. in VMs; syncing it crashes. Nothing to sync on CPU.
        import muscriptor.accelerator as acc
        acc.synchronize = lambda: None
    return dev


def _any_bundled():
    for s in ("medium", "large", "small"):
        if bundled_weights(s):
            return s
    return None


def load_model(size: str = "medium"):
    # A size that isn't built in falls back to the built-in model instead of downloading.
    if not bundled_weights(size) and _any_bundled():
        log.warning("MuScriptor %s is not built in; using the built-in %s model", size, _any_bundled())
        size = _any_bundled()
    if size not in _MODELS:
        from muscriptor import TranscriptionModel
        from muscriptor.utils.download import ModelDownloadError
        local = bundled_weights(size)
        try:
            _MODELS[size] = TranscriptionModel.load_model(weights_path=str(local) if local else size,
                                                          device=_pick_device())
        except ModelDownloadError as exc:
            raise NotAuthenticated(str(exc)) from exc
        except Exception as exc:  # no network, blocked download, bad token...
            raise NotAuthenticated(f"could not download weights: {exc}") from exc
    return _MODELS[size]


def pretty_name(instrument: str) -> str:
    special = {"drums": "Drums", "voice": "Vocals", "flutes": "Flute",
               "soprano_and_alto_sax": "Alto Sax", "string_ensemble": "Strings"}
    return special.get(instrument, instrument.replace("_", " ").title())


def transcribe(audio_path: str, *, size="medium", bpm_hint=None, align_to_daw=True, quantize=0.0,
               instruments=None, estimate_velocity=True, progress=lambda f, m: None) -> dict:
    """Returns {"midi": MidiFile, "parts": [...], "bpm", "beats_per_bar", "detected_bpm", ...}."""
    import librosa
    import torch
    from muscriptor.events import NoteStartEvent, ProgressEvent
    from muscriptor.tokenizer.mt3 import resolve_instrument_names
    from muscriptor.utils.midi import ExportOptions, resolve_grid

    progress(0.03, f"Loading MuScriptor ({size})")
    model = load_model(size)

    progress(0.08, "Loading audio")
    y, _ = librosa.load(audio_path, sr=SR, mono=True)
    if y.size < SR // 2:
        raise ValueError("Audio is shorter than half a second")
    audio = (torch.from_numpy(y.astype(np.float32))[None], SR)

    progress(0.1, "Finding the beat")
    grid = model.detect_beat_grid_for(audio, "best-effort")
    detected_bpm = round(float(grid.bpm), 2) if grid else None

    names = resolve_instrument_names(instruments) if instruments else None
    events = []
    for ev in model.transcribe(audio, instruments=names):
        if isinstance(ev, ProgressEvent):
            if ev.total:
                progress(0.12 + 0.78 * ev.completed / ev.total,
                         f"Transcribing {ev.completed}/{ev.total} (5 s chunks)")
            continue
        events.append(ev)

    onsets = [e.start_time for e in events if isinstance(e, NoteStartEvent)]
    if grid is not None:
        grid = grid.with_onset_delay(onsets)

    bpm_for_export = None
    if bpm_hint and align_to_daw:
        bpm_for_export = float(bpm_hint)
    elif bpm_hint and detected_bpm:
        bpm_for_export = analysis.reconcile_with_hint(detected_bpm, bpm_hint)
        if bpm_for_export == detected_bpm:
            bpm_for_export = None
    export = ExportOptions(
        bpm=bpm_for_export,
        first_downbeat=0.0 if align_to_daw else None,
        tempo_map=False if align_to_daw else None,
        quantize=quantize > 0,
        strength=float(quantize) if quantize > 0 else 1.0,
    )
    progress(0.92, "Writing MIDI")
    midi_bytes = model.events_to_midi_bytes(iter(events), beat_grid=grid, export=export)
    final = resolve_grid(grid, export, onsets) if (grid is not None or export.bpm) else None
    midi = mido.MidiFile(file=io.BytesIO(midi_bytes))

    if estimate_velocity:
        _apply_velocity(midi, y, SR)

    notes = _notes_by_track(midi)
    key = analysis.key_from_notes([(s, e, p, 0.8, drum) for tr in notes.values() for s, e, p, drum in tr["notes"]])
    _add_key_signature(midi, key)

    bpm = float(final.bpm) if final else 120.0
    return {
        "midi": midi,
        "bpm": round(bpm, 2),
        "detected_bpm": detected_bpm,
        "beats_per_bar": final.beats_per_bar if final else None,
        "steady_tempo": bool(final.steady) if final else None,
        "used_daw_tempo": bool(bpm_for_export and bpm_hint and bpm_for_export == float(bpm_hint)),
        "key": key,
        "tracks": notes,
    }


# ---------------------------------------------------------------- MIDI helpers

def _tempo_events(midi: mido.MidiFile) -> list[tuple[int, int]]:
    out = []
    for msg_track in midi.tracks[:1]:
        t = 0
        for m in msg_track:
            t += m.time
            if m.type == "set_tempo":
                out.append((t, m.tempo))
    return out or [(0, 500000)]


def _tick_to_seconds_fn(midi: mido.MidiFile):
    tempos = sorted(_tempo_events(midi))
    tpb = midi.ticks_per_beat
    starts = []  # (tick, seconds_at_tick, tempo)
    sec = 0.0
    prev_tick, prev_tempo = 0, tempos[0][1] if tempos[0][0] == 0 else 500000
    for tick, tempo in tempos:
        sec += mido.tick2second(tick - prev_tick, tpb, prev_tempo)
        starts.append((tick, sec, tempo))
        prev_tick, prev_tempo = tick, tempo
    if not starts or starts[0][0] != 0:
        starts.insert(0, (0, 0.0, 500000))
    offset = 0.0
    for m in midi.tracks[0]:
        if m.type == "marker" and m.text.startswith("muscriptor"):
            try:
                offset = float(m.text.split(":")[-1].split("=")[-1])
            except ValueError:
                pass

    def f(tick: int) -> float:
        i = max(j for j, s in enumerate(starts) if s[0] <= tick)
        t0, s0, tempo = starts[i]
        return s0 + mido.tick2second(tick - t0, tpb, tempo) - offset
    return f


def _iter_notes(track):
    """Yield (start_tick, end_tick, pitch, channel, on_msg) for a track."""
    t = 0
    open_ = {}
    for m in track:
        t += m.time
        if m.type == "note_on" and m.velocity > 0:
            open_[(m.channel, m.note)] = (t, m)
        elif m.type in ("note_off", "note_on"):
            k = (m.channel, m.note)
            if k in open_:
                st, on = open_.pop(k)
                yield st, t, m.note, m.channel, on


def _notes_by_track(midi: mido.MidiFile) -> dict:
    to_s = _tick_to_seconds_fn(midi)
    out = {}
    for i, tr in enumerate(midi.tracks[1:], start=1):
        name = next((m.name for m in tr if m.type == "track_name"), f"Track {i}")
        program = next((m.program for m in tr if m.type == "program_change"), 0)
        notes = [(to_s(s), to_s(e), p, ch == 9) for s, e, p, ch, _ in _iter_notes(tr)]
        if notes:
            out[i] = {"name": name, "program": program, "is_drum": notes[0][3], "notes": notes}
    return out


def _apply_velocity(midi: mido.MidiFile, y: np.ndarray, sr: int):
    """MuScriptor writes a fixed velocity; estimate dynamics from the audio loudness at each onset."""
    import librosa
    hop = 160
    rms = librosa.feature.rms(y=y, frame_length=1024, hop_length=hop)[0]
    db = librosa.amplitude_to_db(rms + 1e-9, ref=np.max(rms) + 1e-9)
    to_s = _tick_to_seconds_fn(midi)
    lo, hi = np.percentile(db, 10), np.percentile(db, 99)
    span = max(hi - lo, 6.0)
    for tr in midi.tracks[1:]:
        for s, _, _, _, on in _iter_notes(tr):
            f = int(max(0.0, to_s(s)) * sr / hop)
            win = db[f : f + 4]
            level = float(win.max()) if win.size else lo
            # quiet parts of the song -> ~50, loudest -> ~120
            on.velocity = int(np.clip(50 + 70 * (level - lo) / span, 30, 127))


def _add_key_signature(midi: mido.MidiFile, key: dict):
    if not key.get("tonic"):
        return
    name = key["tonic"] + ("m" if key["mode"] == "minor" else "")
    alias = {"G#": "Ab", "D#": "Eb", "A#": "Bb", "Db": "C#", "Gb": "F#"}
    for cand in (name, alias.get(key["tonic"], key["tonic"]) + ("m" if key["mode"] == "minor" else "")):
        try:
            midi.tracks[0].insert(0, mido.MetaMessage("key_signature", key=cand, time=0))
            return
        except Exception:
            continue


def split_tracks(midi: mido.MidiFile, track_index: int, name: str | None = None) -> mido.MidiFile:
    out = mido.MidiFile(type=1, ticks_per_beat=midi.ticks_per_beat)
    out.tracks.append(midi.tracks[0].copy())
    track = midi.tracks[track_index].copy()
    if name:
        for i, m in enumerate(track):
            if m.type == "track_name":
                track[i] = m.copy(name=name)
    out.tracks.append(track)
    return out
