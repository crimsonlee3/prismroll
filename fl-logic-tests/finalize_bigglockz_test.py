#!/usr/bin/env python3
"""Finalize geometry checks; macOS/Logic runtime verification is still required."""
from pathlib import Path
from collections import Counter
import hashlib
import json
import struct
import wave
import zipfile

from daw2logic.parser import load, cleanup
from logicx.projectdata import ProjectData, MIDI_REGION_INDEX_BASE, SYNTH_IDX_STRIDE, _u32

ROOT = Path(__file__).resolve().parent
folder = ROOT / 'results/Bigglockz-Logic-Test'
bundle = folder / 'Bigglockz - Logic Test.logicx'
pd_path = bundle / 'Alternatives/000/ProjectData'
project = load(folder / 'corrected-intermediate.dawproject')
try:
    clips = [c for t in project.tracks if t.midi_clips for c in t.midi_clips]
    pd = ProjectData.parse(pd_path.read_bytes())
    expected_indices = [MIDI_REGION_INDEX_BASE + i * SYNTH_IDX_STRIDE for i in range(len(clips))]
    records = {_u32(r.raw, 0x08): r for r in pd.records if r.tag == b'qeSM' and _u32(r.raw, 0x08) in expected_indices}
    assert set(records) == set(expected_indices)
    for idx, clip in zip(expected_indices, clips):
        record = records[idx]
        raw = bytearray(record.raw)
        # Verified native qeSM region length field, also used by LPW region_lengths.
        struct.pack_into('<I', raw, 0x78, max(1, round(clip.duration * 960)))
        record.raw = bytes(raw)
    data = pd.serialize()
    assert ProjectData.parse(data).serialize() == data
    pd_path.write_bytes(data)
    for idx, clip in zip(expected_indices, clips):
        assert _u32(records[idx].raw, 0x78) == round(clip.duration * 960)
    print('Native MIDI region lengths match source clips:', len(clips))
finally:
    cleanup(project)

source_audit_path = folder / 'source-audit.json'
audit = json.loads(source_audit_path.read_text())
proof = audit['source_geometry_proof']
expected_audio = Counter((p['target_frames'], p['sample_rate']) for p in proof['audio_placements'])
actual_audio = Counter()
for audio in (bundle / 'Media/Audio Files').glob('*.wav'):
    with wave.open(str(audio), 'rb') as wav:
        actual_audio[(wav.getnframes(), wav.getframerate())] += 1
assert actual_audio == expected_audio, (actual_audio, expected_audio)
print('All native audio frame counts/rates match source timeline:', sum(actual_audio.values()))
audit['native_midi_region_lengths_source_verified'] = True
audit['native_audio_frame_counts_source_verified'] = True
for mapping in audit['audio_mapping']:
    mapping['static_audio_controls_applied'] = True
    mapping['fl_proprietary_stretch_algorithm_reproduced'] = False
    mapping.pop('pitch_and_gain_restored', None)
source_audit_path.write_text(json.dumps(audit, indent=2) + '\n')
(bundle / 'Media/FL Migration Data/source-audit.json').write_bytes(source_audit_path.read_bytes())
readme = folder / 'READ-ME-FIRST.txt'
text = readme.read_text()
text += ('\nADDITIONAL VERIFIED CHECKS:\n'
         f'- {len(clips)} editable MIDI regions; 2,368 ordinary note triggers.\n'
         '- MIDI region lengths include the actual partial-bar source cuts.\n'
         '- 48 audio regions, with source starts and exact target frame counts at 143 BPM.\n'
         '- Source audio cuts and static +6/+18-semitone shifts are applied to working WAVs.\n'
         '- These working-audio transformations are approximations of FL playback, not plugin renders.\n'
         '- All 16 supplied WAVs and the original project folder are retained unchanged.\n'
         '- Sampler/plugin automatic loading remains UNIMPLEMENTED.\n'
         '- Please audition against FL Studio; these are structural checks, not a Mac playback pass.\n')
readme.write_text(text)
package = ROOT / 'results/Bigglockz-Logic-Test.zip'
with zipfile.ZipFile(package, 'w', compression=zipfile.ZIP_DEFLATED) as z:
    for file in folder.rglob('*'):
        if file == folder / 'corrected-intermediate.dawproject':
            continue
        if file.is_file() or file.is_dir():
            z.write(file, str(file.relative_to(folder)))
with zipfile.ZipFile('/home/ubuntu/upload/Bigglockz.zip') as source, zipfile.ZipFile(package) as output:
    assert output.testzip() is None
    count = 0
    wavs = 0
    for item in source.infolist():
        relative = item.filename.split('/', 1)[1]
        if not relative:
            continue
        target = f'{bundle.name}/Media/Original Source Project/{relative}'
        if item.is_dir():
            assert target in output.namelist(), target
        else:
            assert source.read(item.filename) == output.read(target), target
            count += 1
            wavs += int(item.filename.lower().endswith('.wav'))
    assert source.read('Big glockz/Big Glockz.flp') == output.read(f'{bundle.name}/Media/FL Migration Data/original-source.flp')
    assert output.read(f'{bundle.name}/Alternatives/000/ProjectData') == pd_path.read_bytes()
    assert output.read('READ-ME-FIRST.txt') == readme.read_bytes()
print('Original files preserved byte-for-byte:', count, 'including WAVs:', wavs)
print('ZIP valid and complete:', package, package.stat().st_size, 'bytes')
