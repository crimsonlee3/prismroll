"""Writing and reading MIDI files."""
from __future__ import annotations

from dataclasses import dataclass, field

import numpy as np
import pretty_midi


@dataclass
class Part:
    name: str                 # display name, e.g. "Bass"
    program: int              # General MIDI program (0-127)
    is_drum: bool
    notes: list = field(default_factory=list)  # (start, end, pitch, velocity_0_1)
    source: str = ""          # stem or track it came from

    def to_instrument(self) -> pretty_midi.Instrument:
        inst = pretty_midi.Instrument(program=self.program, is_drum=self.is_drum, name=self.name)
        for start, end, pitch, vel in self.notes:
            if end <= start:
                end = start + 0.05
            v = int(np.clip(round(float(vel) * 127), 1, 127))
            inst.notes.append(pretty_midi.Note(velocity=v, pitch=int(pitch), start=float(start), end=float(end)))
        return inst


def _base_midi(bpm: float, key: dict | None) -> pretty_midi.PrettyMIDI:
    pm = pretty_midi.PrettyMIDI(initial_tempo=float(bpm))
    pm.time_signature_changes.append(pretty_midi.TimeSignature(4, 4, 0.0))
    if key and key.get("tonic"):
        try:
            name = f"{key['tonic']} {key['mode'].capitalize()}"
            pm.key_signature_changes.append(
                pretty_midi.KeySignature(pretty_midi.key_name_to_key_number(name), 0.0))
        except Exception:
            pass
    return pm


def write_part(path: str, part: Part, bpm: float, key: dict | None):
    pm = _base_midi(bpm, key)
    pm.instruments.append(part.to_instrument())
    pm.write(path)


def write_all(path: str, parts: list[Part], bpm: float, key: dict | None):
    pm = _base_midi(bpm, key)
    for p in parts:
        pm.instruments.append(p.to_instrument())
    pm.write(path)


def quantize(notes: list, bpm: float, division: int = 4, strength: float = 1.0, offset: float = 0.0) -> list:
    """Snap note starts/ends to a 1/(4*division/4) grid. division=4 -> 16th notes."""
    if strength <= 0:
        return notes
    grid = 60.0 / bpm / division
    out = []
    for start, end, pitch, vel in notes:
        qs = offset + round((start - offset) / grid) * grid
        qe = offset + round((end - offset) / grid) * grid
        s = start + (qs - start) * strength
        e = end + (qe - end) * strength
        if e - s < grid * 0.5:
            e = s + grid * (0.5 if strength < 1 else 1.0)
        out.append((max(0.0, s), e, pitch, vel))
    return out


def read_midi(path: str) -> tuple[pretty_midi.PrettyMIDI, list[Part], float | None]:
    pm = pretty_midi.PrettyMIDI(path)
    _, tempi = pm.get_tempo_changes()
    file_bpm = float(tempi[0]) if len(tempi) else None
    parts = []
    used = {}
    for inst in pm.instruments:
        if not inst.notes:
            continue
        if inst.is_drum:
            name = "Drums"
        elif inst.name.strip():
            name = inst.name.strip()
            name = name.title() if name.islower() else name
        else:
            name = pretty_midi.program_to_instrument_name(inst.program)
        used[name] = used.get(name, 0) + 1
        if used[name] > 1:
            name = f"{name} {used[name]}"
        notes = [(n.start, n.end, n.pitch, n.velocity / 127.0) for n in inst.notes]
        parts.append(Part(name=name, program=inst.program, is_drum=inst.is_drum, notes=notes,
                          source=f"track:{inst.name or inst.program}"))
    return pm, parts, file_bpm
