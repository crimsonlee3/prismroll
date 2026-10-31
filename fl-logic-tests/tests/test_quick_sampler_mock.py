from __future__ import annotations
import hashlib
import json
from pathlib import Path
import pytest
from quick_sampler_mock import create_mock_reference, NativeQuickSamplerBackend, NativeSamplerUnavailable


def plan_for(root):
    sample = root / 'Samples' / 'clap.wav'
    sample.parent.mkdir(parents=True, exist_ok=True)
    sample.write_bytes(b'fixture-only-not-a-real-wave')
    return {'schema_version': 1, 'samplers': [{
        'channel_id': 3, 'active': True, 'name': 'Clap',
        'sample': {'source_relative_path': 'Samples/clap.wav',
                   'sha256': hashlib.sha256(sample.read_bytes()).hexdigest()},
        'target': {'instrument': 'Quick Sampler', 'import_mode': 'optimized',
                   'playback_mode': 'one_shot', 'root_midi_note': 60, 'pitch_cents': 0},
    }]}


def test_mock_assets_requests_and_false_native_claims(tmp_path):
    root = tmp_path / 'source'; root.mkdir()
    plan = plan_for(root); out = tmp_path / 'mock'
    checks = create_mock_reference(plan, root, out)
    loaded = json.loads((out / 'loaded.mock.json').read_text())
    empty = json.loads((out / 'empty.mock.json').read_text())
    assert loaded['samplers'][0]['simulated_slot'] == 'assigned'
    assert empty['samplers'][0]['simulated_slot'] == 'empty'
    sample_ref = loaded['samplers'][0]['sample_reference']
    assert (out / sample_ref).read_bytes() == (root / 'Samples/clap.wav').read_bytes()
    assert not loaded['approved_as_native_donor']
    assert not checks['native_instrument_instantiated']
    assert not checks['sample_loaded_in_logic']
    assert not checks['optimization_executed']
    assert not checks['complete_migration']
    assert not checks['track_bindings_verified']


def test_hash_mismatch_blocks_and_cleans_pending(tmp_path):
    root = tmp_path / 'source'; root.mkdir(); plan = plan_for(root)
    plan['samplers'][0]['sample']['sha256'] = 'incorrect'
    with pytest.raises(ValueError, match='hash mismatch'):
        create_mock_reference(plan, root, tmp_path / 'mock')
    assert not (tmp_path / 'mock').exists()
    assert not list(tmp_path.glob('mock.pending-*'))


def test_path_traversal_blocks(tmp_path):
    root = tmp_path / 'source'; root.mkdir(); plan = plan_for(root)
    plan['samplers'][0]['sample']['source_relative_path'] = '../external.wav'
    with pytest.raises(ValueError, match='leave the source tree'):
        create_mock_reference(plan, root, tmp_path / 'mock')


def test_symlink_sample_blocks(tmp_path):
    root = tmp_path / 'source'; root.mkdir(); plan = plan_for(root)
    original = root / 'Samples/clap.wav'; original.rename(root / 'actual.wav')
    original.symlink_to(root / 'actual.wav')
    with pytest.raises(ValueError, match='symlink'):
        create_mock_reference(plan, root, tmp_path / 'mock')


def test_output_cannot_write_inside_source(tmp_path):
    root = tmp_path / 'source'; root.mkdir(); plan = plan_for(root)
    with pytest.raises(ValueError, match='inside the source'):
        create_mock_reference(plan, root, root / 'mock')


def test_existing_output_not_overwritten(tmp_path):
    root = tmp_path / 'source'; root.mkdir(); plan = plan_for(root)
    output = tmp_path / 'mock'; output.mkdir(); (output / 'sentinel').write_text('untouched')
    with pytest.raises(FileExistsError):
        create_mock_reference(plan, root, output)
    assert (output / 'sentinel').read_text() == 'untouched'


def test_shell_projectdata_is_never_patched_by_mock(tmp_path):
    root = tmp_path / 'source'; root.mkdir(); plan = plan_for(root)
    shell = tmp_path / 'source-shell.logicx'; pd = shell / 'Alternatives/000/ProjectData'
    pd.parent.mkdir(parents=True); pd.write_bytes(b'fake-shell-for-filesystem-unit-test')
    checks = create_mock_reference(plan, root, tmp_path / 'mock', shell=shell,
        bindings={3: {'instrument_ordinal': 1, 'track_id': 'FLInst3'}})
    assert checks['track_bindings_verified']
    assert checks['project_data_unchanged_by_mock']
    assert (tmp_path / 'mock/Arrangement-shell.logicx/Alternatives/000/ProjectData').read_bytes() == pd.read_bytes()


def test_missing_shell_binding_blocks(tmp_path):
    root = tmp_path / 'source'; root.mkdir(); plan = plan_for(root)
    with pytest.raises(ValueError, match='exactly one'):
        create_mock_reference(plan, root, tmp_path / 'mock', shell=tmp_path / 'unused.logicx')


def test_native_backend_fails_closed_even_if_mock_present(tmp_path):
    with pytest.raises(NativeSamplerUnavailable, match='No validated'):
        NativeQuickSamplerBackend().apply(tmp_path / 'loaded.mock.json')
