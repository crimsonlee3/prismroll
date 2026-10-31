#!/usr/bin/env python3
"""Build a MIDI-only native shell + mock assignments, not a playable conversion."""
from __future__ import annotations
import argparse
from collections import Counter
from dataclasses import replace
import json
from pathlib import Path
import re
import shutil
import struct
import tempfile

from quick_sampler_mock import create_mock_reference


def validate_midi_shell(bundle, project):
    from logicx.projectdata import (ProjectData, MIDI_REGION_INDEX_BASE,
        SYNTH_IDX_STRIDE, REC_HEADER_SIZE, REC_SIZE_OFF, _u32)
    from daw2logic.time import beats_to_note_tick, velocity_to_midi
    pd_path = bundle / 'Alternatives/000/ProjectData'
    original = pd_path.read_bytes(); pd = ProjectData.parse(original)
    if pd.serialize() != original:
        raise ValueError('Shell ProjectData failed structural round-trip')
    clips = [c for t in project.tracks for c in t.midi_clips]
    metadata = {_u32(r.raw, 8): r for r in pd.records if r.tag == b'qeSM'}
    for i, clip in enumerate(clips):
        record = metadata.get(MIDI_REGION_INDEX_BASE + i * SYNTH_IDX_STRIDE)
        if record is None:
            raise ValueError('Missing native MIDI region')
        raw = bytearray(record.raw)
        struct.pack_into('<I', raw, 0x78, max(1, round(clip.duration * 960)))
        record.raw = bytes(raw)
    expected = Counter(tuple(sorted((beats_to_note_tick(n.time - c.play_start), n.pitch,
        velocity_to_midi(n.velocity), max(1, beats_to_note_tick(n.duration)))
        for n in c.notes)) for c in clips)
    actual = Counter()
    for record in pd.records:
        if record.tag == b'qSvE':
            notes = ProjectData.decode_note_events(record.raw)
            if notes:
                actual[tuple(sorted(tuple(n[:4]) for n in notes))] += 1
    if expected != actual:
        raise ValueError('Native shell note vectors do not match source MIDI')
    index = ProjectData._arrange_audio_evsq(pd.records)
    if index is None:
        raise ValueError('Shell arrange events missing')
    raw = pd.records[index].raw
    body = raw[REC_HEADER_SIZE:REC_HEADER_SIZE + _u32(raw, REC_SIZE_OFF)]
    placements = []; audio_placements = []
    for offset in range(0, len(body) - ProjectData.PLACEMENT_EVENT_SIZE + 1,
                        ProjectData.PLACEMENT_EVENT_SIZE):
        kind = _u32(body, offset)
        if kind not in (0x20, 0x24):
            break
        vector = (body[offset + ProjectData.PLACEMENT_TRACK_OFF],
                  _u32(body, offset + ProjectData.PLACEMENT_POS_OFF) - ProjectData.AUDIO_REGION_ORIGIN)
        (placements if kind == 0x20 else audio_placements).append(vector)
    desired = Counter((i, round(c.start * 960)) for i, t in enumerate(project.tracks, 1)
                      for c in t.midi_clips)
    if Counter(placements) != desired or audio_placements:
        raise ValueError('Native shell MIDI placements differ or unexpected audio regions exist')
    tempo = pd.get_tempo_map()
    if len(tempo) != 1 or abs(tempo[0][1] - project.transport.tempo) > 1e-6:
        raise ValueError('Native shell tempo mismatch')
    patched = pd.serialize()
    if ProjectData.parse(patched).serialize() != patched:
        raise ValueError('Shell region-length repair failed round-trip')
    pd_path.write_bytes(patched)
    return {'native_shell_roundtrip': True, 'tempo_bpm': project.transport.tempo,
            'midi_tracks': len(project.tracks), 'midi_regions': len(clips),
            'midi_notes': sum(len(c.notes) for c in clips),
            'midi_note_vectors_verified': True, 'midi_placements_verified': True,
            'audio_regions': 0, 'native_sampler_loading_verified': False}


def build_mock(flp_path: Path, source_root: Path, intermediate: Path, output: Path):
    from sampler_plan import build_sampler_plan
    from daw2logic.parser import load, cleanup
    from daw2logic.convert import convert
    from daw2logic.logicx_channels import instrument_channels
    from logicx.projectdata import ProjectData
    plan = build_sampler_plan(flp_path, source_root, import_mode='optimized')
    source = load(intermediate)
    output = output.absolute()
    if output.exists():
        raise FileExistsError(f'Refusing to overwrite {output}')
    if output.resolve().is_relative_to(source_root.resolve()):
        raise ValueError('Output cannot be inside source tree')
    output.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix='quicksampler-shell-', dir=output.parent))
    try:
        active = {s['channel_id'] for s in plan['samplers'] if s['active']}
        by_hint = {s['intermediate_instrument_id_hint']: s['channel_id']
                   for s in plan['samplers'] if s['active']}
        if len(by_hint) != len(active):
            raise ValueError('Ambiguous source-to-intermediate FLInst hints')
        planned_counts = {s['channel_id']: s['normal_midi_trigger_count']
                          for s in plan['samplers'] if s['active']}
        bindings = {}; selected = []
        for track in source.tracks:
            if not track.midi_clips:
                continue
            match = re.search(r'(?:^|__)FLInst(\d+)(?:_|$)', track.id)
            channel = by_hint.get('FLInst' + match.group(1)) if match else None
            if channel not in active:
                continue
            if channel in bindings:
                raise ValueError('Multiple exported MIDI tracks for one sampler need explicit binding support')
            if sum(len(c.notes) for c in track.midi_clips) != planned_counts[channel]:
                raise ValueError('Source sampler trigger count differs from the repaired MIDI track binding')
            selected.append(replace(track, audio_clips=(), plugins=(), equalizers=(), automation=()))
            bindings[channel] = {'track_id': track.id, 'instrument_ordinal': len(selected)}
        if set(bindings) != active:
            raise ValueError('Source sampler plan does not cover the repaired MIDI track identities')
        midi_project = replace(source, tracks=selected,
            metadata=replace(source.metadata, title='Quick Sampler MOCK — MIDI only'))
        shell = staging / 'Arrangement-shell.logicx'
        convert(midi_project, shell)
        shell_checks = validate_midi_shell(shell, midi_project)
        channels = instrument_channels(ProjectData.parse((shell / 'Alternatives/000/ProjectData').read_bytes()))
        for binding in bindings.values():
            ordinal = binding['instrument_ordinal']
            if ordinal not in channels:
                raise ValueError('Missing native instrument channel for binding')
            binding['environment_channel'] = channels[ordinal]
        report = create_mock_reference(plan, source_root, output, shell=shell, bindings=bindings)
        # Additional shell validation evidence is distinct from sampler-loading evidence.
        (output / 'native-shell-checks.json').write_text(json.dumps(shell_checks, indent=2) + '\n')
        return {'mock': report, 'shell': shell_checks}
    except BaseException:
        # create_mock_reference owns atomic publication. Only remove our output if
        # this call created it and its post-publication evidence write failed.
        if output.exists() and (output / 'mock-checks.json').is_file():
            shutil.rmtree(output)
        raise
    finally:
        cleanup(source)
        shutil.rmtree(staging, ignore_errors=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--flp', required=True, type=Path)
    p.add_argument('--source-root', required=True, type=Path)
    p.add_argument('--intermediate', required=True, type=Path,
                   help='Existing source-repaired DAWproject, not an unverified baseline import')
    p.add_argument('--output', required=True, type=Path)
    args = p.parse_args()
    report = build_mock(args.flp, args.source_root, args.intermediate, args.output)
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
