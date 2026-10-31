#!/usr/bin/env python3
"""Inspect a staged source project; never alters the FLP or its assets."""
import argparse
from pathlib import Path
import json
import sys

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / 'DawVert'))
from objects.file_proj import proj_flp
from build_uploaded_tests import wrapper_identity

parser = argparse.ArgumentParser()
parser.add_argument('run', type=Path)
parser.add_argument('flp_relative')
args = parser.parse_args()
staged = args.run / 'source-copy'
flp = staged / args.flp_relative
project = proj_flp.flp_project()
project.read(str(flp))
references = []
for cid, channel in project.channels.items():
    if channel.samplefilename:
        filename = Path(channel.samplefilename.replace('\\', '/')).name
        matches = [str(p.relative_to(staged)) for p in staged.rglob('*')
                   if p.is_file() and p.name.casefold() == filename.casefold()]
        references.append({'channel': cid, 'name': channel.name, 'type': channel.type,
                           'enabled': bool(channel.enabled), 'filename': filename,
                           'source_path': channel.samplefilename, 'matches': matches})
patterns = []
audio = []
placed_notes = 0
for aid, arrangement in project.arrangements.items():
    for item in arrangement.items:
        data = {'arrangement': aid, 'start_beats': item.position / project.ppq,
                'duration_beats': item.length / project.ppq,
                'offset_raw': item.startoffset, 'end_offset_raw': item.endoffset,
                'muted': bool(item.flags & 4096)}
        if item.itemindex > item.patternbase:
            pattern_id = item.itemindex - item.patternbase
            pattern = project.patterns.get(pattern_id)
            notes = len(pattern.notes) if pattern else 0
            placed_notes += notes
            data.update(pattern=pattern_id, notes=notes)
            patterns.append(data)
        else:
            data['channel'] = item.itemindex
            audio.append(data)
plugins = []
for cid, channel in project.channels.items():
    if (channel.plugin.name or '').lower() == 'fruity wrapper':
        plugins.append(dict(wrapper_identity(channel.plugin.params), location='instrument',
                            source_channel=cid, enabled=bool(channel.enabled)))
for mid, mixer in project.mixer.items():
    for ordinal, slot in enumerate(mixer.slots):
        if slot and (slot.plugin.name or '').lower() == 'fruity wrapper':
            plugins.append(dict(wrapper_identity(slot.plugin.params), location='mixer',
                                source_mixer=mid, source_slot=ordinal))
summary = {'run': str(args.run.resolve()), 'flp_relative': args.flp_relative,
           'version': project.version, 'tempo': project.tempo, 'ppq': project.ppq,
           'meter': [project.numerator, project.denominator],
           'sample_references': references, 'missing': [r for r in references if not r['matches']],
           'placed_notes': placed_notes, 'pattern_placements': patterns,
           'audio_placements': audio, 'plugins': plugins}
(args.run / 'raw-source-summary.json').write_text(json.dumps(summary, indent=2) + '\n')
print(json.dumps(summary, indent=2))
