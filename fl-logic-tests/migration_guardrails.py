#!/usr/bin/env python3
"""Fail-closed guardrails for the experimental FL-to-Logic pipeline."""
from __future__ import annotations

from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
import os
import re
import math
from pathlib import Path, PurePosixPath
import shutil
import stat
import struct
import sys
import unicodedata
import zipfile

ROOT = Path(__file__).resolve().parent
VALIDATED_MAJORS = frozenset(range(10, 26))  # 24-25 validated first; 11-23 enabled 2026-10-31 (tested per version, see KNOWN-BUGS)
FULLY_VALIDATED_MAJORS = frozenset({24, 25})
NATIVE_PLUGIN_LOADING_IMPLEMENTED = False
NATIVE_SAMPLER_MAPPING_IMPLEMENTED = False


class GuardrailError(RuntimeError):
    def __init__(self, code: str, message: str, details=None):
        super().__init__(message)
        self.code = code
        self.details = details or {}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def load_policy(path: Path | None = None) -> dict:
    return json.loads((path or ROOT / 'conversion-policy.json').read_text())


class CheckReport:
    def __init__(self, path: Path):
        self.path = path
        self.data = {'policy_version': load_policy()['policy_version'],
                     'started_utc': datetime.now(timezone.utc).isoformat(),
                     'status': 'running', 'complete_migration': False,
                     'logic_runtime_verified': False, 'checks': [], 'partial_reasons': []}

    def record(self, code, outcome, message, *, phase='preflight', details=None, partial=False):
        event = {'code': code, 'outcome': outcome, 'phase': phase, 'message': message,
                 'details': details or {}}
        self.data['checks'].append(event)
        if partial and code not in self.data['partial_reasons']:
            self.data['partial_reasons'].append(code)
        self.save()
        return event

    def save(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temporary = self.path.with_suffix('.json.tmp')
        temporary.write_text(json.dumps(self.data, indent=2) + '\n')
        temporary.replace(self.path)

    def finish(self, status):
        self.data['status'] = status
        self.data['finished_utc'] = datetime.now(timezone.utc).isoformat()
        self.save()


def lookup_key(value: str) -> str:
    return unicodedata.normalize('NFC', value).casefold()


def safe_stage(source: Path, destination: Path, policy=None) -> None:
    policy = policy or load_policy()
    if source.is_symlink():
        raise GuardrailError('SOURCE_SYMLINK', 'Supply a real source copy, not a symlink.')
    destination.mkdir(parents=True, exist_ok=True)
    if source.is_dir():
        members = list(source.rglob('*'))
        if any(p.is_symlink() for p in members):
            raise GuardrailError('SOURCE_SYMLINK', 'Source folders containing symlinks are not supported.')
        files = [p for p in members if p.is_file()]
        if len(members) > policy['max_archive_entries'] or sum(p.stat().st_size for p in files) > policy['max_expanded_bytes']:
            raise GuardrailError('SOURCE_LIMIT', 'Source folder exceeds configured entry/size limits.')
        keys = [lookup_key(str(p.relative_to(source))) for p in members]
        if len(keys) != len(set(keys)):
            raise GuardrailError('SOURCE_PATH_COLLISION', 'Source names collide after macOS-style case/Unicode normalization.')
        shutil.copytree(source, destination, dirs_exist_ok=True)
    elif source.suffix.casefold() == '.zip':
        with zipfile.ZipFile(source) as archive:
            items = archive.infolist()
            if len(items) > policy['max_archive_entries'] or sum(i.file_size for i in items) > policy['max_expanded_bytes']:
                raise GuardrailError('ARCHIVE_LIMIT', 'ZIP exceeds configured entry/expanded-size limits.')
            names = set()
            for item in items:
                normalized = item.filename.replace('\\', '/')
                path = PurePosixPath(normalized)
                mode = item.external_attr >> 16
                if not path.parts or path.is_absolute() or '..' in path.parts or ':' in normalized or stat.S_ISLNK(mode):
                    raise GuardrailError('UNSAFE_ARCHIVE_PATH', f'Unsafe ZIP member: {item.filename!r}')
                key = lookup_key('/'.join(path.parts))
                if key in names:
                    raise GuardrailError('ARCHIVE_PATH_COLLISION', f'Duplicate/colliding ZIP member: {item.filename!r}')
                names.add(key)
            # Validation above happens before extracting any archive member.
            for item in items:
                path = PurePosixPath(item.filename.replace('\\', '/'))
                target = destination.joinpath(*path.parts)
                if item.is_dir():
                    target.mkdir(parents=True, exist_ok=True)
                else:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    with archive.open(item) as inp, target.open('wb') as out:
                        shutil.copyfileobj(inp, out)
    elif source.suffix.casefold() == '.flp':
        shutil.copy2(source, destination / source.name)
    else:
        raise GuardrailError('UNSUPPORTED_INPUT', 'Supply a source FLP, project folder, or ZIP.')


def file_inventory(root: Path) -> list[dict]:
    return [{'path': str(p.relative_to(root)), 'bytes': p.stat().st_size, 'sha256': sha256(p)}
            for p in sorted(root.rglob('*')) if p.is_file()]


def resolve_supplied_file(reference: str, root: Path) -> Path | None:
    parts = PurePosixPath(reference.replace('\\', '/')).parts
    if not parts:
        return None
    candidates = [p for p in root.rglob('*') if p.is_file() and lookup_key(p.name) == lookup_key(parts[-1])]
    suffix = [p for p in candidates if tuple(map(lookup_key, p.relative_to(root).parts)) ==
              tuple(map(lookup_key, parts[-len(p.relative_to(root).parts):]))]
    if len(suffix) == 1:
        return suffix[0]
    candidates = suffix or candidates
    if len(candidates) > 1 and os.environ.get('FL2LOGIC_APP') == '1':
        # App mode: same name in Audio/ and Samples/ - prefer the folder matching FL's reference.
        want = 'audio' if re.search(r'[\\/](Recorded|Rendered|Audio)[\\/]', reference, re.I) else 'samples'
        return sorted(candidates, key=lambda p: (0 if p.relative_to(root).parts[0].casefold() == want else 1, str(p)))[0]
    if len(candidates) > 1:
        raise GuardrailError('AMBIGUOUS_MEDIA', f'Multiple supplied files match {reference!r}',
                             {'candidates': [str(p.relative_to(root)) for p in candidates]})
    return candidates[0] if candidates else None


def _routing_details(parsed) -> dict:
    """FL mixer routing levels for real Logic buses. Fruity Send params = 4 x u32 LE:
    [pan, volume (256 = 100% = 0 dB), dry, send-to = index into the insert's routes other than its main one]."""
    iv = getattr(getattr(parsed, 'initfxvals', None), 'initvals', {}) or {}
    levels, vols, fsends = {}, {}, {}
    for mid, fx in parsed.mixer.items():
        mid = int(mid)
        lv = {int(d): iv.get(f'fx/{mid}/route/{int(d)}') for d in (getattr(fx, 'routing', None) or [])}
        if lv:
            levels[mid] = lv
        if iv.get(f'fx/{mid}/param/vol') is not None:
            vols[mid] = iv[f'fx/{mid}/param/vol']
        for slot_id, slot in enumerate(getattr(fx, 'slots', []) or []):
            if slot and (slot.plugin.name or '').casefold() == 'fruity send':
                p = slot.plugin.params
                if isinstance(p, (bytes, bytearray)) and len(p) >= 16:
                    pan, vol, dry, tgt = struct.unpack_from('<iiii', p, 0)
                    fsends.setdefault(mid, []).append({'slot': slot_id, 'pan': pan, 'volume': vol, 'dry': dry,
                                                       'target': tgt})
    return {'mixer_route_levels': levels, 'mixer_volumes': vols, 'fruity_sends': fsends}


def inspect_source(flp: Path, source_root: Path, report: CheckReport, *, allow_partial=False):
    sys.path.insert(0, str(ROOT / 'DawVert'))
    from objects.file_proj import proj_flp
    from plugin_identity import wrapper_identity
    policy = load_policy()
    try:
        parsed = proj_flp.flp_project()
        parsed.read(str(flp))
    except Exception as exc:
        raise GuardrailError('SOURCE_PARSE_FAILED', 'FL project framing/version could not be read safely.', {'error': str(exc)}) from exc
    major = int(parsed.version.split('.')[0])
    if major not in VALIDATED_MAJORS or major not in policy['validated_fl_major_versions']:
        raise GuardrailError('SOURCE_VERSION_UNVALIDATED', f'FL {parsed.version} is outside the source-repair versions currently validated.')
    with flp.open('rb') as stream:
        header = stream.read(14)
    if header[:4] != b'FLhd' or len(header) < 14:
        raise GuardrailError('INVALID_FLP_HEADER', 'FLhd header is absent or truncated.')
    _, declared_channels, declared_ppq = struct.unpack_from('<HHH', header, 8)
    if declared_channels != len(parsed.channels) or declared_ppq != parsed.ppq:
        raise GuardrailError('SOURCE_HEADER_MISMATCH', 'Decoded channel/PPQ counts disagree with the source header.')
    if not math.isfinite(float(parsed.tempo)) or parsed.tempo <= 0 or parsed.ppq <= 0:
        raise GuardrailError('INVALID_TRANSPORT', 'Source tempo or PPQ is invalid.')
    if len(parsed.arrangements) != 1:
        raise GuardrailError('MULTIPLE_ARRANGEMENTS', 'Arrangement selection requires explicit support; no automatic guess is made.')
    if major not in FULLY_VALIDATED_MAJORS:
        report.record('OLDER_FL_VERSION', 'warn', f'FL {parsed.version}: older FL version, converted with less testing than FL 24/25.',
                      phase='intake', details={'version': parsed.version}, partial=True)
    report.record('SOURCE_FRAMING', 'pass', 'Version-specific header and Playlist framing passed.',
                  details={'version': parsed.version, 'channels': declared_channels, 'ppq': parsed.ppq,
                           'playlist_record_bytes': 80 if major >= 25 else 60})
    for item in getattr(parsed, 'parked_items', []):
        report.record('PARKED_CLIP_SKIPPED', 'warn', 'A Playlist clip parked at the far end of the FL timeline was not imported.',
                      details={'position_ticks': int(item.position), 'playlist_track': 500 - int(item.trackindex)}, partial=True)
    active_channels = set()
    normal = slides = cropped = raw_notes = audio_count = 0
    max_end = 0
    for item in parsed.arrangements[0].items:
        if item.position < 0 or item.length <= 0:
            raise GuardrailError('INVALID_CLIP_GEOMETRY', 'Source contains negative positions or nonpositive clip lengths.')
        max_end = max(max_end, item.position + item.length)
        if item.flags & 4096:
            raise GuardrailError('MUTED_CLIP_UNSUPPORTED', 'Per-region mute cannot currently be reconstructed safely.')
        if item.itemindex > item.patternbase:
            pattern = parsed.patterns.get(item.itemindex - item.patternbase)
            if pattern is None:
                raise GuardrailError('MISSING_PATTERN', 'A Playlist item references an absent pattern.')
            offset = 0 if item.startoffset in (4294967295, 3212836864) else item.startoffset
            raw_notes += len(pattern.notes)
            for note in pattern.notes:
                if not offset <= int(note.pos) < offset + item.length:
                    cropped += 1
                    continue
                if int(note.flags) & 8:
                    slides += 1
                    continue
                if not 0 <= int(note.key) <= 127:
                    raise GuardrailError('MIDI_PITCH_RANGE', 'A source note lies outside standard MIDI pitch range.')
                cid = int(note.rack)
                if cid not in parsed.channels:
                    raise GuardrailError('MISSING_NOTE_CHANNEL', 'A note references an absent source channel.')
                active_channels.add(cid)
                normal += 1
        else:
            cid = item.itemindex
            if cid not in parsed.channels:
                raise GuardrailError('MISSING_CLIP_CHANNEL', 'A Playlist item references an absent channel.')
            if parsed.channels[cid].type == 4 and getattr(parsed.channels[cid], 'samplefilename', None):
                active_channels.add(cid)
                audio_count += 1
    if max_end / parsed.ppq * 60 / parsed.tempo > policy['max_song_hours'] * 3600:
        raise GuardrailError('TIMELINE_RESOURCE_LIMIT', 'Source timeline exceeds the configured duration budget; possible record desynchronization.')
    plugins = []
    for cid, channel in parsed.channels.items():
        if (channel.plugin.name or '').casefold() == 'fruity wrapper':
            plugins.append(dict(wrapper_identity(channel.plugin.params), location='instrument', source_channel=cid,
                                channel_name=channel.name, source_mixer=int(getattr(channel, 'fxchannel', 0) or 0)))
    for mid, mixer in parsed.mixer.items():
        for slot_id, slot in enumerate(mixer.slots):
            if slot and (slot.plugin.name or '').casefold() == 'fruity wrapper':
                # FL slot mix knob (wet, 12800 = 100 %) and on/off switch (KNOWN-BUGS 31)
                _iv = getattr(getattr(parsed, 'initfxvals', None), 'initvals', {}) or {}
                _wet, _on = _iv.get(f'fx/{mid}/slot/{slot_id}/wet'), _iv.get(f'fx/{mid}/slot/{slot_id}/on')
                plugins.append(dict(wrapper_identity(slot.plugin.params), location='effect', source_mixer=mid, source_slot=slot_id,
                                    slot_wet=None if _wet is None else round(float(_wet) / 12800 * 100),
                                    slot_on=None if _on is None else bool(_on)))
    missing = []
    missing_active = []
    for cid, channel in parsed.channels.items():
        if channel.type not in (0, 4) or not channel.samplefilename:
            continue
        match = resolve_supplied_file(channel.samplefilename, source_root)
        if match is None:
            entry = {'channel': cid, 'reference': channel.samplefilename, 'active': cid in active_channels}
            missing.append(entry)
            if cid in active_channels:
                missing_active.append(entry)
            else:
                report.record('MISSING_UNUSED_MEDIA', 'warn', 'An unused source-media reference is not supplied.', details=entry)
    allow_missing = os.environ.get('FL2LOGIC_APP') == '1'
    if missing_active and allow_missing:
        # App mode: convert anyway; the missing samples/clips are left out and listed in the report.
        missing_audio = {e['channel'] for e in missing_active if parsed.channels[e['channel']].type == 4}
        audio_count -= sum(1 for it in parsed.arrangements[0].items
                           if it.itemindex <= it.patternbase and it.itemindex in missing_audio)
    report.record('MEDIA_DEPENDENCIES', ('warn' if allow_missing else 'block') if missing_active else 'pass',
                  'Active media are missing.' if missing_active else 'All active FL audio/sample references resolve uniquely inside the supplied bundle.',
                  details={'missing_references': missing, 'missing_active_references': missing_active})
    report.record('MIDI_SOURCE_ACCOUNTING', 'pass', 'Normal note triggers, slide controls, and source-cut exclusions are counted separately.',
                  details={'normal_triggers': normal, 'slide_controls': slides, 'outside_cuts': cropped, 'stored_note_records': raw_notes})
    if slides:
        report.record('FL_SLIDES_UNTRANSLATED', 'warn', 'FL slide controls are retained in source data, not ordinary MIDI note triggers.',
                      details={'count': slides}, partial=True)
    capability_blocks = []
    if plugins and not NATIVE_PLUGIN_LOADING_IMPLEMENTED:
        capability_blocks.append(('PLUGIN_LOADER_UNIMPLEMENTED', 'Compatible installed third-party plugins will NOT instantiate automatically yet.', {'plugins': plugins}))
    sampler_channels = [cid for cid in active_channels if parsed.channels[cid].type == 0 and parsed.channels[cid].samplefilename]
    if sampler_channels and not NATIVE_SAMPLER_MAPPING_IMPLEMENTED:
        capability_blocks.append(('SAMPLER_MAPPING_UNIMPLEMENTED', 'MIDI sampler assets can be preserved, but Logic instruments are not assigned yet.', {'channels': sampler_channels}))
    for code, message, details in capability_blocks:
        report.record(code, 'warn' if allow_partial else 'block', message, details=details, partial=True)
    profile = {'version': parsed.version, 'tempo_bpm': parsed.tempo, 'ppq': parsed.ppq,
               'normal_midi_triggers': normal, 'slide_controls': slides, 'outside_source_cuts': cropped,
               'stored_note_records': raw_notes, 'source_audio_placements': audio_count,
               'plugins': plugins,
               'mixer_routes': {int(mid): [int(d) for d in (getattr(fx, 'routing', None) or [])] for mid, fx in parsed.mixer.items()},
               'mixer_names': {int(mid): (fx.name or '') for mid, fx in parsed.mixer.items() if getattr(fx, 'name', None)},
               # real Logic buses (KNOWN-BUGS 18): route levels (12800 = 0 dB; 0 = FL "sidechain only"),
               # insert fader levels, Fruity Send settings
               **_routing_details(parsed),
               'channel_routing': {int(c): {'name': ch.name, 'mixer': int(getattr(ch, 'fxchannel', 0) or 0), 'type': int(ch.type),
                                             # unnamed audio channels: Logic names the track after the file
                                             'sample': PurePosixPath(str(getattr(ch, 'samplefilename', '') or '').replace('\\', '/')).stem}
                                   for c, ch in parsed.channels.items()}, 'missing_references': missing, 'missing_active_references': missing_active}
    report.data['source_profile'] = profile
    report.save()
    if missing_active and not allow_missing:
        raise GuardrailError('MISSING_ACTIVE_MEDIA', 'Active source media are absent; export is blocked even in partial mode.', {'references': missing_active})
    if capability_blocks and not allow_partial:
        raise GuardrailError('REQUIRED_CAPABILITY_UNAVAILABLE', 'Mandatory plugin/sampler loading is not implemented. Only explicitly labeled partial tests may export.')
    return parsed, profile


def validate_intermediate(path: Path):
    with zipfile.ZipFile(path) as z:
        names = z.namelist()
        if 'project.xml' not in names or len(names) != len(set(names)):
            raise GuardrailError('INVALID_INTERMEDIATE_ARCHIVE', 'Intermediate has missing XML or duplicate members.')
        for name in names:
            p = PurePosixPath(name.replace('\\', '/'))
            if p.is_absolute() or '..' in p.parts or ':' in name:
                raise GuardrailError('UNSAFE_INTERMEDIATE_PATH', f'Unsafe intermediate member {name!r}')
        if z.testzip() is not None:
            raise GuardrailError('INTERMEDIATE_CRC', 'Intermediate ZIP failed its CRC check.')


def validate_and_patch_native(bundle: Path, intermediate: Path, proof: dict, report: CheckReport):
    from daw2logic.parser import load, cleanup
    from daw2logic.time import beats_to_note_tick, velocity_to_midi
    from daw2logic.track_order import exported_tracks
    from logicx.projectdata import ProjectData, MIDI_REGION_INDEX_BASE, SYNTH_IDX_STRIDE, REC_HEADER_SIZE, REC_SIZE_OFF, _u32
    import wave
    pd_path = bundle / 'Alternatives/000/ProjectData'
    pd_bytes = pd_path.read_bytes()
    pd = ProjectData.parse(pd_bytes)
    if pd.serialize() != pd_bytes:
        raise GuardrailError('NATIVE_ROUNDTRIP', 'Native ProjectData cannot round-trip without structural changes.')
    project = load(intermediate)
    try:
        active = exported_tracks(project)
        if len(active) > load_policy()['max_native_arrange_tracks']:
            raise GuardrailError('NATIVE_TRACK_LIMIT', 'Export exceeds configured native arrange-track budget.')
        clips = [c for t in project.tracks if t.midi_clips for c in t.midi_clips]
        expected_indices = [MIDI_REGION_INDEX_BASE + i * SYNTH_IDX_STRIDE for i in range(len(clips))]
        metadata = {_u32(r.raw, 8): r for r in pd.records if r.tag == b'qeSM' and _u32(r.raw, 8) in expected_indices}
        if set(metadata) != set(expected_indices):
            raise GuardrailError('NATIVE_MIDI_CLUSTER_COVERAGE', 'Native MIDI metadata does not cover all source regions.')
        for idx, clip in zip(expected_indices, clips):
            raw = bytearray(metadata[idx].raw)
            struct.pack_into('<I', raw, 0x78, max(1, round(clip.duration * 960)))
            metadata[idx].raw = bytes(raw)
        report.record('MIDI_REGION_LENGTHS', 'repaired', 'Native MIDI rectangles retain source lengths, including silent tails and partial-bar cuts.', phase='native_validation', details={'regions': len(clips)})
        expected_notes = []
        expected_midi_pos = []
        expected_audio_pos = []
        source_note_vectors = Counter((p['track'], round(p['start_beats'] * 960), round(p['note_time_beats'] * 960),
            p['pitch'], velocity_to_midi(p['velocity_normalized']), max(1, round(p['note_duration_beats'] * 960))) for p in proof['midi_triggers'])
        intermediate_note_vectors = Counter((t.id, round(c.start * 960), beats_to_note_tick(n.time - c.play_start),
            n.pitch, velocity_to_midi(n.velocity), max(1, beats_to_note_tick(n.duration)))
            for t in project.tracks for c in t.midi_clips for n in c.notes)
        if source_note_vectors != intermediate_note_vectors:
            raise GuardrailError('SOURCE_INTERMEDIATE_MIDI_MISMATCH', 'Repaired intermediate note vectors differ from raw-source proof.')
        for position, track in enumerate(active, 1):
            for clip in track.midi_clips:
                expected_notes.append(tuple(sorted((beats_to_note_tick(n.time - clip.play_start), n.pitch,
                                      velocity_to_midi(n.velocity), max(1, beats_to_note_tick(n.duration))) for n in clip.notes)))
                expected_midi_pos.append((position, round(clip.start * 960)))
            for clip in track.audio_clips:
                expected_audio_pos.append((position, round(clip.start * 960)))
        actual_notes = []
        for record in pd.records:
            if record.tag == b'qSvE':
                decoded = ProjectData.decode_note_events(record.raw)
                if decoded:
                    actual_notes.append(tuple(sorted(tuple(n[:4]) for n in decoded)))
        if Counter(expected_notes) != Counter(actual_notes) or sum(map(len, actual_notes)) != proof['normal_midi_triggers']:
            raise GuardrailError('NATIVE_MIDI_MISMATCH', 'Native note time/pitch/velocity/duration/count differs from repaired source data.')
        index = ProjectData._arrange_audio_evsq(pd.records)
        if index is None:
            raise GuardrailError('NATIVE_ARRANGE_LIST_MISSING', 'Native arrange events are absent.')
        raw = pd.records[index].raw
        body = raw[REC_HEADER_SIZE:REC_HEADER_SIZE + _u32(raw, REC_SIZE_OFF)]
        midi = []; audio = []
        for offset in range(0, len(body) - ProjectData.PLACEMENT_EVENT_SIZE + 1, ProjectData.PLACEMENT_EVENT_SIZE):
            kind = _u32(body, offset)
            if kind not in (0x20, 0x24):
                break
            event = (body[offset + ProjectData.PLACEMENT_TRACK_OFF], _u32(body, offset + ProjectData.PLACEMENT_POS_OFF) - ProjectData.AUDIO_REGION_ORIGIN)
            (midi if kind == 0x20 else audio).append(event)
        if Counter(midi) != Counter(expected_midi_pos) or Counter(audio) != Counter(expected_audio_pos):
            raise GuardrailError('NATIVE_PLACEMENT_MISMATCH', 'Native audio/MIDI track or start positions differ from source layout.',
                                 {'midi_missing': list((Counter(expected_midi_pos) - Counter(midi)).elements())[:20],
                                  'midi_extra': list((Counter(midi) - Counter(expected_midi_pos)).elements())[:20],
                                  'audio_missing': list((Counter(expected_audio_pos) - Counter(audio)).elements())[:20],
                                  'audio_extra': list((Counter(audio) - Counter(expected_audio_pos)).elements())[:20],
                                  'midi_counts': [len(midi), len(expected_midi_pos)], 'audio_counts': [len(audio), len(expected_audio_pos)]})
        actual_frames = Counter()
        for file in (bundle / 'Media/Audio Files').glob('*.wav'):
            with wave.open(str(file), 'rb') as wav:
                actual_frames[(wav.getnframes(), wav.getframerate())] += 1
        expected_frames = Counter((p['target_frames'], p['sample_rate']) for p in proof['audio_placements'])
        if actual_frames != expected_frames:
            raise GuardrailError('NATIVE_AUDIO_FRAME_MISMATCH', 'Native WAV frame counts/rates differ from source timeline.')
        tempo = pd.get_tempo_map()
        if len(tempo) != 1 or abs(tempo[0][1] - project.transport.tempo) > 1e-6:
            raise GuardrailError('NATIVE_TEMPO_MISMATCH', 'Native tempo differs from the fixed-tempo source recipe.')
        patched = pd.serialize()
        if ProjectData.parse(patched).serialize() != patched:
            raise GuardrailError('NATIVE_PATCH_ROUNDTRIP', 'Native data failed structural verification after region-length repair.')
        pd_path.write_bytes(patched)
        report.record('NATIVE_SOURCE_COMPARISON', 'pass', 'Native tempo, notes, region lengths, track/start positions and audio frame counts agree with the source recipe.', phase='native_validation', details={'midi_regions': len(clips), 'normal_notes': sum(map(len, actual_notes)), 'audio_regions': len(audio), 'tempo_bpm': project.transport.tempo})
    finally:
        cleanup(project)


def verify_preserved_tree(source_root: Path, retained_root: Path, inventory: list[dict]):
    for entry in inventory:
        original = source_root / entry['path']
        retained = retained_root / entry['path']
        if not retained.is_file() or sha256(original) != entry['sha256'] or sha256(retained) != entry['sha256']:
            raise GuardrailError('SOURCE_PRESERVATION_MISMATCH', 'Source or retained backup differs from its intake hash.', {'path': entry['path']})
    for directory in source_root.rglob('*'):
        if directory.is_dir() and not (retained_root / directory.relative_to(source_root)).is_dir():
            raise GuardrailError('SOURCE_DIRECTORY_MISSING', 'A supplied source folder was not preserved.')
