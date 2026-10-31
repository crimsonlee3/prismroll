#!/usr/bin/env python3
"""Source-verified, explicitly partial Bigglockz migration.

Uses raw FL Playlist geometry, not the importer's merged loops. FL slide controls
are retained as original project data, not converted to spurious note triggers.
Source WAVs are never altered. Only reusable working clips are trimmed, tempo-fit
and statically pitch-shifted with Rubber Band; no instruments/effects are rendered.
"""
from collections import defaultdict, Counter
from pathlib import Path
import hashlib
import json
import re
import shutil
import struct
import subprocess
import sys
import wave
import zipfile
import xml.etree.ElementTree as ET
import av

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / 'DawVert'))
from objects.file_proj import proj_flp
from build_uploaded_tests import build_case

RUN_NAME = '20261018T135925Z-Bigglockz'
run = ROOT / 'runs' / RUN_NAME
source_dir = run / 'source-copy/Big glockz'
flp = source_dir / 'Big Glockz.flp'
fl = proj_flp.flp_project()
fl.read(str(flp))
assert len(fl.arrangements) == 1 and fl.tempo == 143 and fl.ppq == 96
base = run / 'imported-intermediate.dawproject'
if not base.exists():
    shutil.copy2(run / 'converted.dawproject', base)
with zipfile.ZipFile(base) as z:
    root = ET.fromstring(z.read('project.xml'))
    embedded = {name: z.read(name) for name in z.namelist() if name != 'project.xml'}
tracks = {t.get('id'): t for t in root.findall('./Structure//Track')}
lanes = {l.get('track'): l for l in root.findall('./Arrangement//Lanes') if l.get('track')}
track_by_channel = {}
for tid in tracks:
    match = re.search(r'FLInst(\d+)', tid or '')
    if match:
        cid = int(match.group(1))
        if cid in track_by_channel:
            raise RuntimeError(f'Ambiguous source MIDI channel {cid}')
        track_by_channel[cid] = tid
for lane in lanes.values():
    clips = lane.find('Clips')
    if clips is not None:
        clips.clear()

midi_proof = []
audio_proof = []
slide_count = 0
cropped_note_count = 0
source_note_count = 0
working = run / 'source-verified-working-audio'
working.mkdir(exist_ok=True)
variant_cache = {}
track_gains = {}

for item in fl.arrangements[0].items:
    start = item.position / fl.ppq
    duration = item.length / fl.ppq
    if item.flags & 4096:
        raise RuntimeError('Source has muted Playlist clips; region mute support needs separate verification.')
    if item.itemindex > item.patternbase:
        pattern = fl.patterns[item.itemindex - item.patternbase]
        source_note_count += len(pattern.notes)
        offset = 0 if item.startoffset in (4294967295, 3212836864) else item.startoffset
        groups = defaultdict(list)
        for note in pattern.notes:
            if not offset <= int(note.pos) < offset + item.length:
                cropped_note_count += 1
                continue
            if int(note.flags) & 8:
                slide_count += 1
                continue
            groups[int(note.rack)].append(note)
        for cid, notes in groups.items():
            tid = track_by_channel[cid]
            lane = lanes[tid]
            clips = lane.find('Clips')
            if clips is None:
                clips = ET.SubElement(lane, 'Clips')
            clip = ET.SubElement(clips, 'Clip', {'time': str(start), 'duration': str(duration),
                                'playStart': '0', 'name': pattern.name or fl.channels[cid].name})
            note_list = ET.SubElement(clip, 'Notes')
            for note in notes:
                ntime = (int(note.pos) - offset) / fl.ppq
                nduration = min(int(note.dur) / fl.ppq, duration - ntime)
                velocity = int(note.velocity) / 100
                ET.SubElement(note_list, 'Note', {'time': str(ntime), 'duration': str(nduration),
                              'key': str(int(note.key)), 'vel': str(velocity), 'channel': '0',
                              'rel': str(int(note.rel) / 128)})
                midi_proof.append({'channel': cid, 'track': tid, 'start_beats': start,
                                  'region_duration_beats': duration, 'note_time_beats': ntime,
                                  'pitch': int(note.key), 'velocity_normalized': velocity,
                                  'note_duration_beats': nduration})
        continue
    cid = item.itemindex
    channel = fl.channels[cid]
    if channel.type != 4:
        continue  # Source automation is retained in the original FLP, not audio.
    filename = Path(channel.samplefilename.replace('\\', '/')).name
    matches = [p for p in source_dir.rglob('*') if p.is_file() and p.name == filename]
    if len(matches) != 1:
        raise RuntimeError(f'Cannot uniquely resolve source WAV {filename}')
    source = matches[0]
    with av.open(str(source)) as container:
        stream = container.streams.audio[0]
        rate = stream.rate
        channels = stream.codec_context.channels
        source_seconds = float(stream.duration * stream.time_base)
    source_frames = round(source_seconds * rate)
    # The parser exposes audio offset floats divided by 125. The raw floats are
    # millisecond cuts: dividing this exposed value by 8 gives source seconds.
    # In this input, the texture cuts agree with its stretch span/clip durations.
    cut_start = max(0.0, item.startoffset / 8)
    cut_end = source_seconds if item.endoffset < 0 else item.endoffset / 8
    first = max(0, min(source_frames, round(cut_start * rate)))
    last = max(first, min(source_frames, round(cut_end * rate)))
    if last <= first:
        raise RuntimeError(f'Empty source audio cut for {channel.name}')
    target_frames = round(duration * 60 / fl.tempo * rate)
    tempo_ratio = (last - first) / target_frames
    cents = channel.basicparams.pitch + channel.params.stretchingpitch
    pitch_ratio = 2 ** (cents / 1200)
    clip_gain = float(item.vol)
    key = (str(source), first, last, target_frames, cents, clip_gain)
    if key not in variant_cache:
        digest = hashlib.sha256(repr(key).encode()).hexdigest()[:12]
        prepared = working / f'{source.stem}_timed_{digest}.wav'
        if not prepared.exists():
            filters = (f'atrim=start_sample={first}:end_sample={last},asetpts=PTS-STARTPTS,'
                       f'rubberband=tempo={tempo_ratio:.16g}:pitch={pitch_ratio:.16g},'
                       f'volume={clip_gain:.16g},apad=whole_len={target_frames},'
                       f'atrim=end_sample={target_frames}')
            subprocess.run(['ffmpeg', '-nostdin', '-hide_banner', '-loglevel', 'error', '-y',
                            '-i', str(source), '-af', filters, '-ar', str(rate), '-ac', str(channels),
                            '-c:a', 'pcm_s24le', '-map_metadata', '-1', str(prepared)], check=True)
        with wave.open(str(prepared), 'rb') as w:
            assert (w.getnframes(), w.getframerate(), w.getnchannels(), w.getsampwidth()) == (target_frames, rate, channels, 3)
        variant_cache[key] = prepared
        print(f'Working clip ready: {prepared.name}, {target_frames} frames, pitch {cents / 100:g} semitones', flush=True)
    prepared = variant_cache[key]
    path = 'audio/' + prepared.name
    embedded[path] = prepared.read_bytes()
    tid = f'track__{499 - item.trackindex}_audio_0'
    track = tracks[tid]
    track.set('name', fl.arrangements[0].tracks[item.trackindex].name or channel.name)
    lane = lanes[tid]
    clips = lane.find('Clips')
    if clips is None:
        clips = ET.SubElement(lane, 'Clips')
    outer = ET.SubElement(clips, 'Clip', {'time': str(start), 'duration': str(duration), 'playStart': '0', 'name': channel.name})
    nested = ET.SubElement(outer, 'Clips')
    leaf = ET.SubElement(nested, 'Clip', {'time': '0', 'duration': str(duration), 'name': channel.name})
    warps = ET.SubElement(ET.SubElement(leaf, 'Lanes'), 'Warps', {'timeUnit': 'beats', 'contentTimeUnit': 'seconds'})
    ET.SubElement(warps, 'Warp', {'time': '0', 'contentTime': '0'})
    ET.SubElement(warps, 'Warp', {'time': str(duration), 'contentTime': str(target_frames / rate)})
    audio = ET.SubElement(warps, 'Audio', {'duration': str(target_frames / rate), 'algorithm': 'none'})
    ET.SubElement(audio, 'File', {'path': path})
    gain = float(channel.basicparams.volume)
    if tid in track_gains and track_gains[tid] != gain:
        raise RuntimeError('Different source gains on one audio track require per-clip handling.')
    track_gains[tid] = gain
    audio_proof.append({'source_channel': cid, 'track': tid, 'source_file': str(source.relative_to(source_dir)),
                        'source_cut_first_frame': first, 'source_cut_last_frame': last,
                        'start_beats': start, 'duration_beats': duration,
                        'target_frames': target_frames, 'sample_rate': rate,
                        'pitch_semitones_applied': cents / 100, 'track_gain_multiplier': gain,
                        'clip_gain_applied': clip_gain, 'working_file': path,
                        'processing': 'Rubber Band tempo/pitch approximation; original source preserved'})
for tid, multiplier in track_gains.items():
    channel = tracks[tid].find('Channel')
    volume = channel.find('Volume')
    if volume is None:
        volume = ET.SubElement(channel, 'Volume', {'value': '1'})
    volume.set('value', str(float(volume.get('value', '1')) * multiplier))
assert len(midi_proof) == 2368 and slide_count == 72 and cropped_note_count == 8
assert len(audio_proof) == 48
with zipfile.ZipFile(run / 'converted.dawproject', 'w', compression=zipfile.ZIP_DEFLATED) as z:
    z.writestr('project.xml', ET.tostring(root, encoding='utf-8', xml_declaration=True))
    for name, data in embedded.items():
        z.writestr(name, data)
proof = {'normal_midi_triggers': len(midi_proof), 'fl_slide_controls_not_converted': slide_count,
         'notes_outside_source_clip_cuts': cropped_note_count, 'stored_placed_note_records': source_note_count,
         'audio_placements': audio_proof, 'midi_triggers': midi_proof}
(run / 'source-geometry-proof.json').write_text(json.dumps(proof, indent=2) + '\n')
extra = {'source_geometry_proof': proof, 'working_audio_variants': len(variant_cache),
         'limitations': [
             'Matching third-party plugins do NOT automatically load yet. Original FL plugin identities/state are retained.',
             'FL Sampler WAVs are included, but Logic sample instruments are NOT configured; MIDI drums need sampler assignment.',
             '72 FL slide-control events are retained in the original FLP, not converted to pitch bends or portamento.',
             'Audio repeats/cuts/static pitch are reconstructed using derived working WAVs; Rubber Band is NOT FL Auto/elastique.',
             'Basic source audio gain is carried to track volume; complex mixer/FX routing, automation and master effects are not reconstructed.',
             'Per-note FL articulations, envelope curves and sampler tuning are not recreated by plain MIDI.',
             'No macOS Logic opening, plugin loading, or playback has been verified.',
         ]}
output = build_case('Bigglockz', RUN_NAME, 'Big glockz/Big Glockz.flp', expected_placed_notes=len(midi_proof), extra_inventory=extra)
print(f'Finished source-verified partial test: {output}', flush=True)
