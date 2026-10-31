"""Quick Sampler contract fixtures, NOT native Logic instrument serialization.

The mock packages exact assets and desired settings. It deliberately cannot
mark a sampler as instantiated, optimize audio, or act as a native donor.
"""
from __future__ import annotations

import copy
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import tempfile
from typing import Any


class NativeSamplerUnavailable(RuntimeError):
    pass


class NativeQuickSamplerBackend:
    """Fail-closed seam for the future donor-backed native implementation."""
    name = 'native-unimplemented'

    def apply(self, *args, **kwargs):
        raise NativeSamplerUnavailable(
            'No validated Quick Sampler native-state writer is installed. '
            'A mock manifest or copied WAV is not a native instrument assignment.')


def digest(path: Path) -> str:
    sha = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            sha.update(block)
    return sha.hexdigest()


def _resolve_asset(root: Path, relative: str) -> Path:
    if not isinstance(relative, str) or not relative or '\\' in relative:
        raise ValueError('Sample path must be a nonempty portable relative path')
    rel = PurePosixPath(relative)
    if rel.is_absolute() or any(p in ('..', '') or ':' in p for p in rel.parts):
        raise ValueError('Sample path cannot leave the source tree')
    candidate = root.joinpath(*rel.parts)
    current = root
    for part in rel.parts:
        current = current / part
        if current.is_symlink():
            raise ValueError('Sample path contains a symlink')
    if not candidate.resolve().is_relative_to(root.resolve()) or not candidate.is_file():
        raise ValueError('Sample is missing or outside the source tree')
    return candidate


def _json(path: Path, value: Any):
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False, allow_nan=False) + '\n')


def _sane_filename(name: str) -> str:
    name = re.sub(r'[^\w.()\[\] -]', '_', name, flags=re.UNICODE)
    return name[:120] or 'sample.wav'


def _copy_shell(source: Path, destination: Path):
    if not source.is_dir() or source.is_symlink():
        raise ValueError('Native shell must be an existing nonsymlink directory')
    if not (source / 'Alternatives/000/ProjectData').is_file():
        raise ValueError('Native shell has no ProjectData')
    for path in source.rglob('*'):
        if path.is_symlink():
            raise ValueError('Native shell contains symlinks')
    shutil.copytree(source, destination)


def create_mock_reference(plan: dict, source_root: Path, output: Path, *,
                          shell: Path | None = None,
                          bindings: dict[int, dict] | None = None) -> dict:
    """Create empty/loaded JSON fixtures and exact WAVs, never fake plugin bytes.

    bindings maps source FL channel IDs to already-created Logic track identities.
    If a shell is supplied its ProjectData must remain byte-identical. Publication
    is atomic; errors remove only the newly-created temporary directory.
    """
    root = Path(source_root).resolve()
    out = Path(output).absolute()
    if not root.is_dir():
        raise ValueError('Source root does not exist')
    if out.exists():
        raise FileExistsError(f'Refusing to overwrite {out}')
    if out.resolve().is_relative_to(root):
        raise ValueError('Mock output must not be inside the source tree')
    samplers = [s for s in plan.get('samplers', []) if s.get('active')]
    if not samplers:
        raise ValueError('No active source sampler channels')
    ids = [s['channel_id'] for s in samplers]
    if len(ids) != len(set(ids)):
        raise ValueError('Duplicate source channel IDs')
    mappings = bindings or {}
    if shell is not None and set(mappings) != set(ids):
        raise ValueError('Every active sampler needs exactly one native-shell binding')
    ordinals = [v.get('instrument_ordinal') for v in mappings.values()]
    if len(ordinals) != len(set(ordinals)):
        raise ValueError('Ambiguous native-shell instrument bindings')
    out.parent.mkdir(parents=True, exist_ok=True)
    pending = Path(tempfile.mkdtemp(prefix=out.name + '.pending-', dir=out.parent))
    try:
        shell_pd = None
        if shell is not None:
            target_shell = pending / 'Arrangement-shell.logicx'
            _copy_shell(Path(shell), target_shell)
            shell_pd = target_shell / 'Alternatives/000/ProjectData'
            original_pd_hash = digest(shell_pd)
            asset_relative = PurePosixPath('Arrangement-shell.logicx/Media/Quick Sampler Samples')
        else:
            asset_relative = PurePosixPath('Assets')
        empty = []
        loaded = []
        assets = {}
        for sampler in samplers:
            channel_id = sampler['channel_id']
            sample = sampler['sample']
            source = _resolve_asset(root, sample['source_relative_path'])
            sha = digest(source)
            if sha != sample['sha256']:
                raise ValueError(f'Source sample hash mismatch on channel {channel_id}')
            settings = copy.deepcopy(sampler['target'])
            if settings.get('instrument') != 'Quick Sampler':
                raise ValueError('Mock supports only Quick Sampler requests')
            if settings.get('import_mode') not in ('original', 'optimized'):
                raise ValueError('Unsupported import mode')
            if settings.get('playback_mode') not in ('one_shot', 'classic'):
                raise ValueError('Unsupported playback-mode request')
            note = settings.get('root_midi_note')
            if type(note) is not int or not 0 <= note <= 127:
                raise ValueError('Invalid numeric MIDI root note')
            file_name = sha[:16] + '_' + _sane_filename(source.name)
            packaged_relative = asset_relative / file_name
            destination = pending.joinpath(*packaged_relative.parts)
            destination.parent.mkdir(parents=True, exist_ok=True)
            if not destination.exists():
                shutil.copy2(source, destination)
            if digest(destination) != sha:
                raise ValueError('Packaged sample hash mismatch')
            assets[packaged_relative.as_posix()] = {'sha256': sha, 'bytes': destination.stat().st_size}
            common = {
                'source_channel_id': channel_id,
                'name': sampler['name'],
                'logic_binding': copy.deepcopy(mappings.get(channel_id)),
                'native_instrument_instantiated': False,
                'sample_loaded_in_logic': False,
                'optimization_executed': False,
            }
            empty.append({**common, 'simulated_slot': 'empty', 'requested_settings': None,
                          'sample_reference': None})
            loaded.append({**common, 'simulated_slot': 'assigned',
                           'requested_settings': settings,
                           'sample_reference': packaged_relative.as_posix(),
                           'sample_sha256': sha,
                           'source_controls': {key: copy.deepcopy(sampler[key]) for key in
                               ('volume_envelope', 'loop', 'polyphony_raw', 'cut_group_raw',
                                'source_channel_enabled', 'unmapped_effects') if key in sampler}})
        common_fixture = {
            'schema_version': 1,
            'backend': 'mock',
            'fixture_kind': 'application_contract_only',
            'approved_as_native_donor': False,
            'native_instrument_instantiated': False,
            'sample_loaded_in_logic': False,
            'logic_runtime_verified': False,
            'optimization_executed': False,
        }
        _json(pending / 'empty.mock.json', {**common_fixture, 'samplers': empty})
        _json(pending / 'loaded.mock.json', {**common_fixture, 'samplers': loaded})
        _json(pending / 'sampler-plan.json', plan)
        pd_unchanged = shell_pd is None or digest(shell_pd) == original_pd_hash
        if not pd_unchanged:
            raise ValueError('Mock backend changed native ProjectData')
        checks = {
            'status': 'mock_contract_verified_native_loading_unimplemented',
            'backend': 'mock',
            'active_sampler_requests': len(loaded),
            'unique_packaged_assets': len(assets),
            'sample_hashes_verified': True,
            'track_bindings_verified': shell is not None,
            'project_data_unchanged_by_mock': pd_unchanged,
            'native_project_data_sha256': original_pd_hash if shell_pd else None,
            'optimization_executed': False,
            'native_instrument_instantiated': False,
            'sample_loaded_in_logic': False,
            'logic_runtime_verified': False,
            'complete_migration': False,
            'assets': assets,
        }
        _json(pending / 'mock-checks.json', checks)
        (pending / 'READ-ME-FIRST.txt').write_text(
            'QUICK SAMPLER MOCK / CONTRACT FIXTURE — NOT A WORKING SAMPLER CONVERSION\n\n'
            'empty.mock.json and loaded.mock.json test requested instrument/sample mappings.\n'
            'They are NOT Logic plugin state, .aupreset files, or validated native donors.\n'
            'Arrangement-shell.logicx, when present, contains real serialized MIDI but NO\n'
            'Quick Sampler insertion. Copying samples into it does not load an instrument.\n'
            'Optimized is requested, not executed: Apple tuning/trim/loop analysis is not emulated.\n'
            'The existing strict conversion gates remain active.\n')
        pending.rename(out)
        return checks
    except BaseException:
        shutil.rmtree(pending, ignore_errors=True)
        raise
