#!/usr/bin/env python3
"""Create explicitly partial migration tests for the two uploaded FL projects.

Canonical audio timing is anchored to raw FL Playlist placements and source file
lengths, not DawVert's erroneous fixed-120-BPM leaf warp spans. Original FLPs,
wrapper state and float audio remain preserved. No plugin is instantiated here.
"""
from __future__ import annotations

import hashlib
import json
import re
import shutil
import struct
import subprocess
import sys
import wave
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / 'DawVert'))
from objects.file_proj import proj_flp
from daw2logic.parser import load, cleanup

CASES = [
    ('Behold', '20261018T104156Z-35d87caa', 'Behold-Dont deserve it beat/Behold-Dont deserve it beat.flp'),
    ('Buggie85', '20261018T104159Z-6da4805d', 'Buggie 85/Buggie 85.flp'),
]


def wrapper_identity(data: bytes) -> dict:
    chunks = {}
    offset = 4
    while offset + 12 <= len(data):
        tag, size, _ = struct.unpack_from('<III', data, offset)
        offset += 12
        if offset + size > len(data):
            break
        chunks[tag] = data[offset:offset + size]
        offset += size
    text = lambda tag: chunks.get(tag, b'').decode('utf-8', errors='replace').rstrip('\0')
    kind = int.from_bytes(chunks.get(50, b'\0\0\0\0')[:4], 'little')
    result = {
        'source_wrapper_name': text(54), 'product': text(54), 'vendor': text(56),
        'source_format': 'vst2' if kind in (0, 4) else 'vst3' if kind in (7, 8) else 'unknown',
        'source_vst2_id': int.from_bytes(chunks[51], 'little') if 51 in chunks else None,
        'source_vst3_id_hex': chunks[52].hex() if 52 in chunks else None,
        'raw_wrapper_bytes': len(data), 'raw_wrapper_sha256': hashlib.sha256(data).hexdigest(),
        'source_state_bytes': len(chunks.get(53, b'')),
        'native_au_instantiated': False, 'settings_restored': False,
    }
    child = re.search(rb'<PluginName>(.*?)</PluginName>', data)
    if result['vendor'] == 'Waves' and child:
        result['product'] = child.group(1).decode('utf-8', errors='replace')
        generic = re.search(rb'GenericType="([^"]+)"', data)
        result['waves_child_generic_type'] = generic.group(1).decode() if generic else None
    return result


def append_device(channel: ET.Element, info: dict) -> None:
    devices = channel.find('Devices')
    if devices is None:
        devices = ET.SubElement(channel, 'Devices')
    tag = {'vst2': 'Vst2Plugin', 'vst3': 'Vst3Plugin'}.get(info['source_format'])
    if not tag:
        return
    identifier = info['source_vst3_id_hex'] or str(info['source_vst2_id'] or info['product'])
    plugin = ET.SubElement(devices, tag, {
        'deviceName': info['product'], 'deviceVendor': info['vendor'],
        'deviceID': identifier, 'deviceRole': info['role'],
    })
    ET.SubElement(plugin, 'Enabled', {'value': str(info['enabled']).lower()})
    # Original wrapper state is retained as explicitly raw FL data, not mislabeled as an AU preset.


def set_mute(channel: ET.Element, muted: bool) -> None:
    param = channel.find('Mute')
    if param is None:
        param = ET.SubElement(channel, 'Mute')
    existing = param.get('value', 'false').lower() == 'true'
    param.set('value', str(existing or muted).lower())


def build_case(label: str, trial: str, flp_relative: str, *, expected_placed_notes: int | None = None,
               extra_inventory: dict | None = None) -> Path:
    run = ROOT / 'runs' / trial
    flp_path = run / 'source-copy' / flp_relative
    fl = proj_flp.flp_project()
    fl.read(str(flp_path))
    target = ROOT / 'results' / f'{label}-Logic-Test'
    if target.exists():
        raise RuntimeError(f'Refusing to overwrite {target}')
    target.mkdir(parents=True)
    inventory = {'project': label, 'fl_version': fl.version, 'tempo_bpm': fl.tempo,
                 'ppq': fl.ppq, 'logic_open_playback_verified': False, 'plugins': [],
                 'missing_media': [], 'audio_mapping': [], 'limitations': []}
    channel_plugins = {}
    mixer_plugins = {}
    raw_wrappers = {}
    for cid, channel in fl.channels.items():
        if (channel.plugin.name or '').lower() == 'fruity wrapper':
            info = wrapper_identity(channel.plugin.params)
            info.update(location='instrument', source_channel=cid, role='instrument', enabled=bool(channel.enabled))
            inventory['plugins'].append(info)
            channel_plugins[cid] = info
            raw_wrappers[f'channel-{cid}.bin'] = channel.plugin.params
    for mixer_id, mixer in fl.mixer.items():
        for ordinal, slot in enumerate(mixer.slots):
            if slot and (slot.plugin.name or '').lower() == 'fruity wrapper':
                info = wrapper_identity(slot.plugin.params)
                info.update(location='master_insert' if mixer_id == 0 else 'mixer_insert',
                            source_mixer=mixer_id, source_slot=ordinal, role='audioFX', enabled=True)
                inventory['plugins'].append(info)
                mixer_plugins.setdefault(mixer_id, []).append(info)
                raw_wrappers[f'mixer-{mixer_id}-slot-{ordinal}.bin'] = slot.plugin.params
    project_directory = flp_path.parent
    for cid, channel in fl.channels.items():
        if channel.type in (0, 4) and channel.samplefilename:
            filename = Path(channel.samplefilename.replace('\\', '/')).name
            matches = [p for p in project_directory.rglob('*') if p.is_file() and p.name.casefold() == filename.casefold()]
            if not matches:
                inventory['missing_media'].append({'source_channel': cid, 'filename': filename,
                    'source_path': channel.samplefilename, 'channel_enabled': bool(channel.enabled)})
    with zipfile.ZipFile(run / 'converted.dawproject') as source:
        root = ET.fromstring(source.read('project.xml'))
        embedded = {name: source.read(name) for name in source.namelist() if name != 'project.xml'}
    track_by_id = {t.get('id'): t for t in root.findall('./Structure//Track')}
    for tid, track in track_by_id.items():
        channel = track.find('Channel')
        if channel is None:
            continue
        match = re.search(r'FLInst(\d+)', tid or '')
        if match:
            cid = int(match.group(1))
            if cid in fl.channels:
                set_mute(channel, not bool(fl.channels[cid].enabled))
            if cid in channel_plugins:
                append_device(channel, channel_plugins[cid])
        if tid == 'mastertrack':
            for plugin in mixer_plugins.get(0, []):
                append_device(channel, plugin)
        group = re.fullmatch(r'group__fxrack_(\d+)', tid or '')
        if group:
            for plugin in mixer_plugins.get(int(group.group(1)), []):
                append_device(channel, plugin)
    source_audio_channels = [c for c in fl.channels.values() if c.type == 4]
    for lane in root.findall('./Arrangement//Lanes'):
        tid = lane.get('track')
        if not tid or tid not in track_by_id:
            continue
        track = track_by_id[tid]
        for outer in lane.findall('./Clips/Clip'):
            audio = outer.find('.//Audio')
            if audio is None:
                continue
            leaf = next(c for c in outer.iter('Clip') if c.find('./Lanes/Warps/Audio') is not None)
            path = audio.find('File').get('path')
            source_duration = float(audio.get('duration', '0'))
            duration_beats = source_duration * float(fl.tempo) / 60.0
            if duration_beats <= 0:
                duration_beats = float(outer.get('duration', '0'))
                source_duration = duration_beats * 60.0 / float(fl.tempo)
            old_span = float(leaf.get('duration', '0'))
            old_offset = float(outer.get('playStart', '0'))
            source_offset_seconds = max(0.0, old_offset)
            leaf.set('duration', str(duration_beats))
            warps = leaf.find('./Lanes/Warps')
            for point in list(warps.findall('Warp')):
                warps.remove(point)
            ET.SubElement(warps, 'Warp', {'time': '0', 'contentTime': '0'})
            ET.SubElement(warps, 'Warp', {'time': str(duration_beats), 'contentTime': str(source_duration)})
            audio.set('algorithm', 'none')
            audio.set('duration', str(source_duration))
            outer.set('playStart', str(source_offset_seconds * float(fl.tempo) / 60.0))
            matched_channels = [c for c in source_audio_channels if c.name == leaf.get('name')]
            if len(matched_channels) == 1 and track.find('Channel') is not None:
                set_mute(track.find('Channel'), not bool(matched_channels[0].enabled))
            if not track.get('name'):
                stem_kind = re.search(r'_(vocals|bass|instruments)(?:_\d+)?$', Path(path).stem.lower())
                short = {'vocals': 'Vocals', 'bass': 'Bass', 'instruments': 'Instruments'}[stem_kind.group(1)] if stem_kind else (leaf.get('name') or Path(path).stem)
                if path not in embedded:
                    short += ' (missing)'
                if '#2' in leaf.get('name', '') and not short.endswith('#2'):
                    short += ' #2'
                track.set('name', short)
            mapping = {'track': track.get('name'), 'source_file': path,
                       'start_beats': float(outer.get('time', '0')),
                       'duration_beats': float(outer.get('duration', '0')),
                       'original_importer_leaf_span_beats': old_span,
                       'corrected_leaf_span_beats': duration_beats,
                       'source_offset_seconds': source_offset_seconds,
                       'source_file_present': path in embedded,
                       'pitch_and_gain_restored': False}
            if source_offset_seconds > 0:
                mapping['cut_status'] = 'Provisional: source cut taken from imported offset; confirm by audition against FL'
            inventory['audio_mapping'].append(mapping)
    expected_notes = 0
    for arrangement in fl.arrangements.values():
        for item in arrangement.items:
            if item.itemindex > item.patternbase:
                pattern = fl.patterns.get(item.itemindex - item.patternbase)
                if pattern:
                    expected_notes += len(pattern.notes)
    if expected_placed_notes is not None:
        expected_notes = expected_placed_notes
    inventory['expected_placed_midi_notes'] = expected_notes
    inventory['limitations'] = [
        'Automatic third-party AU instantiation is NOT implemented; matching installed plugins will not load yet.',
        'Source plugin identities and raw FL wrapper states are preserved for implementing AU mapping.',
        'Audio pitch/transpose and per-clip gain are recorded but not restored natively.',
        'Audio timing is corrected to source project BPM and outer Playlist positions; FL stretch algorithms are not reproduced.',
        'Any source cuts taken from imported offsets remain provisional and require audition against FL.',
        'Included FL Sampler assets are preserved as source files, but Logic sampler instruments are not configured.',
        'Missing media cannot be reconstructed from FLP note data.',
        'Grouped effects routing and master effects are not reconstructed; sidecar metadata is not active processing.',
        'Unused generator channels can be absent as native tracks; their plugin identity/state remains in the recovery data.',
        'No Logic Pro opening, plugin loading, or playback has been verified on a Mac.',
    ]
    if extra_inventory:
        inventory.update(extra_inventory)
    corrected = target / 'corrected-intermediate.dawproject'
    with zipfile.ZipFile(corrected, 'w', compression=zipfile.ZIP_DEFLATED) as output:
        output.writestr('project.xml', ET.tostring(root, encoding='utf-8', xml_declaration=True))
        for name, data in embedded.items():
            output.writestr(name, data)
    project = load(corrected)
    try:
        inventory['materialized_midi_regions'] = sum(len(t.midi_clips) for t in project.tracks)
        inventory['materialized_midi_notes'] = sum(len(c.notes) for t in project.tracks for c in t.midi_clips)
        assert inventory['materialized_midi_notes'] == expected_notes
    finally:
        cleanup(project)
    print(f"{label}: {inventory['materialized_midi_regions']} MIDI regions / {expected_notes} placed notes; exporting audio", flush=True)
    logicx = target / f'{label} - Logic Test.logicx'
    subprocess.run([str(ROOT / '.venv/bin/python'), '-m', 'daw2logic.cli', str(corrected), '-o', str(logicx),
                    '--report', str(target / 'logic-report.json')], cwd=ROOT / 'daw2logic', check=True)
    recovery = logicx / 'Media' / 'FL Migration Data'
    recovery.mkdir(parents=True, exist_ok=True)
    shutil.copy2(flp_path, recovery / 'original-source.flp')
    source_backup = logicx / 'Media' / 'Original Source Project'
    shutil.copytree(project_directory, source_backup)
    for name, data in raw_wrappers.items():
        destination = recovery / 'raw-plugin-wrappers' / name
        destination.parent.mkdir(exist_ok=True)
        destination.write_bytes(data)
    inventory['preserved_source_files'] = []
    for source_file in sorted(project_directory.rglob('*')):
        if not source_file.is_file():
            continue
        relative = source_file.relative_to(project_directory)
        retained = source_backup / relative
        assert retained.is_file()
        assert hashlib.sha256(source_file.read_bytes()).digest() == hashlib.sha256(retained.read_bytes()).digest()
        inventory['preserved_source_files'].append({'path': str(relative), 'bytes': source_file.stat().st_size,
            'sha256': hashlib.sha256(source_file.read_bytes()).hexdigest()})
    inventory_file = target / 'source-audit.json'
    inventory_file.write_text(json.dumps(inventory, indent=2) + '\n')
    shutil.copy2(inventory_file, recovery / 'source-audit.json')
    title = f'{label}: PARTIAL AUDIO/MIDI MIGRATION TEST — NOT A COMPLETE CONVERSION'
    readme = '\n'.join([
        title, '=' * len(title), '',
        'Unzip and open the .logicx on your Mac. This test does NOT auto-load plugins.',
        f'Expected tempo: {fl.tempo:g} BPM; 4/4.',
        f'Materialized MIDI: {inventory["materialized_midi_regions"]} regions; {expected_notes} note events.',
        'The entire supplied source folder, including sample WAVs, is preserved inside Media/Original Source Project.',
        'Working audio is integer PCM where compatibility conversion is needed; no instrument/effect stems were rendered.',
        'Source channel mute states have been carried to active exported tracks where identifiable.',
        '', 'KNOWN BLOCKERS:',
        *['- ' + limitation for limitation in inventory['limitations']],
        '', 'MISSING SOURCE FILES:',
        *['- ' + media['filename'] for media in inventory['missing_media']],
        '', 'SOURCE PLUGINS (NOT INSTANTIATED):',
        *[f"- {p['product']} ({p['vendor']}; {p['location']})" for p in inventory['plugins']],
        '', 'CHECK IN LOGIC:',
        'Confirm tempo, audio starts/lengths, repeated MIDI positions, source mutes, and bass cut timing.',
        'MIDI tracks have no loaded source instruments. Included drum WAVs are not automatically assigned to Logic samplers.',
        'For plugin-loader development, supply your Logic/AU versions and paired empty/one-plugin reference projects.',
        '',
    ])
    (target / 'READ-ME-FIRST.txt').write_text(readme)
    archive_path = ROOT / 'results' / f'{label}-Logic-Test.zip'
    with zipfile.ZipFile(archive_path, 'w', compression=zipfile.ZIP_DEFLATED) as output:
        for file in target.rglob('*'):
            if (file.is_file() or file.is_dir()) and file != corrected:
                output.write(file, str(file.relative_to(target)))
    with zipfile.ZipFile(archive_path) as check:
        assert check.testzip() is None
        assert 'READ-ME-FIRST.txt' in check.namelist()
    print(f'Complete test archive: {archive_path}', flush=True)
    return archive_path


if __name__ == '__main__':
    for case in CASES:
        build_case(*case)
