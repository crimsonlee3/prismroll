#!/usr/bin/env python3
"""Structural verification only; does not claim macOS/Logic runtime validation."""
from collections import Counter
from pathlib import Path
import hashlib
import json
import zipfile
import sys

from daw2logic.parser import load, cleanup
from daw2logic.time import beats_to_note_tick, velocity_to_midi
from daw2logic.track_order import exported_tracks
from logicx.projectdata import ProjectData, REC_HEADER_SIZE, REC_SIZE_OFF, _u32

ROOT = Path(__file__).resolve().parent
for label in sys.argv[1:] or ['Behold', 'Buggie85']:
    folder = ROOT / 'results' / f'{label}-Logic-Test'
    bundle = folder / f'{label} - Logic Test.logicx'
    native_bytes = (bundle / 'Alternatives/000/ProjectData').read_bytes()
    native = ProjectData.parse(native_bytes)
    assert native.serialize() == native_bytes
    project = load(folder / 'corrected-intermediate.dawproject')
    try:
        expected_notes = []
        expected_midi_positions = []
        expected_audio_positions = []
        for position, track in enumerate(exported_tracks(project), 1):
            for clip in track.midi_clips:
                notes = tuple(sorted((beats_to_note_tick(note.time - clip.play_start), note.pitch,
                                      velocity_to_midi(note.velocity), max(1, beats_to_note_tick(note.duration)))
                                     for note in clip.notes))
                expected_notes.append(notes)
                expected_midi_positions.append((position, round(clip.start * 960)))
            for clip in track.audio_clips:
                if (project.extract_dir / clip.path).is_file():
                    expected_audio_positions.append((position, round(clip.start * 960)))
        decoded_regions = []
        for record in native.records:
            if record.tag == b'qSvE':
                decoded = ProjectData.decode_note_events(record.raw)
                if decoded:
                    decoded_regions.append(tuple(sorted(tuple(note[:4]) for note in decoded)))
        assert Counter(decoded_regions) == Counter(expected_notes)
        index = ProjectData._arrange_audio_evsq(native.records)
        raw = native.records[index].raw
        body = raw[REC_HEADER_SIZE:REC_HEADER_SIZE + _u32(raw, REC_SIZE_OFF)]
        midi_positions = []
        audio_positions = []
        for offset in range(0, len(body) - ProjectData.PLACEMENT_EVENT_SIZE + 1, ProjectData.PLACEMENT_EVENT_SIZE):
            tag = _u32(body, offset)
            if tag not in (0x20, 0x24):
                break
            event = (body[offset + ProjectData.PLACEMENT_TRACK_OFF],
                     _u32(body, offset + ProjectData.PLACEMENT_POS_OFF) - ProjectData.AUDIO_REGION_ORIGIN)
            (midi_positions if tag == 0x20 else audio_positions).append(event)
        assert Counter(midi_positions) == Counter(expected_midi_positions), (midi_positions, expected_midi_positions)
        assert Counter(audio_positions) == Counter(expected_audio_positions), (audio_positions, expected_audio_positions)
    finally:
        cleanup(project)
    audit = json.loads((folder / 'source-audit.json').read_text())
    assert sum(len(notes) for notes in decoded_regions) == audit['expected_placed_midi_notes']
    package = ROOT / 'results' / f'{label}-Logic-Test.zip'
    with zipfile.ZipFile(package) as archive:
        assert archive.testzip() is None
        assert archive.read('READ-ME-FIRST.txt') == (folder / 'READ-ME-FIRST.txt').read_bytes()
        assert archive.read(f'{bundle.name}/Alternatives/000/ProjectData') == native_bytes
    print(label, 'PASS:', len(decoded_regions), 'native MIDI regions;',
          sum(len(notes) for notes in decoded_regions), 'note events;', len(audio_positions),
          'audio placements; track/start positions match; ZIP valid;', package.stat().st_size, 'bytes')
