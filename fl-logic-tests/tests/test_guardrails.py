from pathlib import Path
import zipfile
import pytest

from migration_guardrails import (CheckReport, GuardrailError, safe_stage, file_inventory,
    resolve_supplied_file, verify_preserved_tree, validate_intermediate)
from test_fl_project import select_project


def test_zip_path_traversal_is_rejected_before_extracting(tmp_path):
    archive = tmp_path / 'bad.zip'
    with zipfile.ZipFile(archive, 'w') as z:
        z.writestr('safe.flp', b'not parsed')
        z.writestr('../escape.wav', b'bad')
    destination = tmp_path / 'staged'
    with pytest.raises(GuardrailError) as e:
        safe_stage(archive, destination)
    assert e.value.code == 'UNSAFE_ARCHIVE_PATH'
    assert not list(destination.rglob('*'))
    assert not (tmp_path / 'escape.wav').exists()


def test_case_colliding_members_are_blocked(tmp_path):
    archive = tmp_path / 'collision.zip'
    with zipfile.ZipFile(archive, 'w') as z:
        z.writestr('Samples/Kick.wav', b'a')
        z.writestr('samples/kick.wav', b'b')
    with pytest.raises(GuardrailError) as e:
        safe_stage(archive, tmp_path / 'out')
    assert e.value.code == 'ARCHIVE_PATH_COLLISION'


def test_safe_zip_preserves_empty_directories_and_files(tmp_path):
    archive = tmp_path / 'source.zip'
    with zipfile.ZipFile(archive, 'w') as z:
        z.writestr('Project/Backup/', b'')
        z.writestr('Project/Audio/voice.wav', b'exact source bytes')
    out = tmp_path / 'out'
    safe_stage(archive, out)
    assert (out / 'Project/Backup').is_dir()
    assert (out / 'Project/Audio/voice.wav').read_bytes() == b'exact source bytes'


def test_duplicate_basenames_require_reference_suffix_or_explicit_failure(tmp_path):
    for folder, content in [('kit1', b'a'), ('kit2', b'b')]:
        p = tmp_path / folder / 'Kick.wav'
        p.parent.mkdir()
        p.write_bytes(content)
    assert resolve_supplied_file('/old/kit1/Kick.wav', tmp_path) == tmp_path / 'kit1/Kick.wav'
    with pytest.raises(GuardrailError) as e:
        resolve_supplied_file('/old/Kick.wav', tmp_path)
    assert e.value.code == 'AMBIGUOUS_MEDIA'


def test_missing_reference_is_not_invented(tmp_path):
    assert resolve_supplied_file('missing.wav', tmp_path) is None


def test_preserved_source_tree_detects_changes(tmp_path):
    import shutil
    source = tmp_path / 'source'; source.mkdir()
    (source / 'Backup').mkdir()
    (source / 'project.flp').write_bytes(b'original')
    inventory = file_inventory(source)
    retained = tmp_path / 'retained'
    shutil.copytree(source, retained)
    verify_preserved_tree(source, retained, inventory)
    (retained / 'project.flp').write_bytes(b'changed')
    with pytest.raises(GuardrailError) as e:
        verify_preserved_tree(source, retained, inventory)
    assert e.value.code == 'SOURCE_PRESERVATION_MISMATCH'


def test_unique_main_flp_is_selected_without_discarding_backups(tmp_path):
    source = tmp_path / 'Project'; source.mkdir()
    main = source / 'Main.flp'; main.write_bytes(b'main')
    backup = source / 'Backup'; backup.mkdir()
    (backup / 'Main-backup.flp').write_bytes(b'backup')
    report = CheckReport(tmp_path / 'checks.json')
    assert select_project(tmp_path, None, report) == main
    assert report.data['checks'][0]['code'] == 'MAIN_PROJECT_SELECTION'
    assert (backup / 'Main-backup.flp').exists()


def test_multiple_main_projects_are_not_guessed(tmp_path):
    (tmp_path / 'One.flp').write_bytes(b'1')
    (tmp_path / 'Two.flp').write_bytes(b'2')
    with pytest.raises(GuardrailError) as e:
        select_project(tmp_path, None, CheckReport(tmp_path / 'checks.json'))
    assert e.value.code == 'PROJECT_SELECTION_REQUIRED'


def test_intermediate_cannot_escape_its_archive(tmp_path):
    p = tmp_path / 'bad.dawproject'
    with zipfile.ZipFile(p, 'w') as z:
        z.writestr('project.xml', '<Project/>')
        z.writestr('../audio.wav', b'bad')
    with pytest.raises(GuardrailError) as e:
        validate_intermediate(p)
    assert e.value.code == 'UNSAFE_INTERMEDIATE_PATH'


def test_report_never_implies_runtime_or_complete_migration(tmp_path):
    report = CheckReport(tmp_path / 'checks.json')
    report.record('PLUGIN_LOADER_UNIMPLEMENTED', 'block', 'No loader', partial=True)
    report.finish('blocked')
    assert report.data['complete_migration'] is False
    assert report.data['logic_runtime_verified'] is False
    assert report.data['partial_reasons'] == ['PLUGIN_LOADER_UNIMPLEMENTED']


def test_waves_child_identity_is_not_the_waveshell_name_or_plugin_loading():
    import struct
    from plugin_identity import wrapper_identity
    state = b'<PluginName>OneKnobFilter Stereo</PluginName><Plugin GenericType="stereo"/>'
    payload = b'\x01\x00\x00\x00'
    for tag, content in [(50, struct.pack('<I', 7)), (54, b'WaveShell-VST3 9.2'), (56, b'Waves'), (53, state)]:
        payload += struct.pack('<III', tag, len(content), 0) + content
    info = wrapper_identity(payload)
    assert info['product'] == 'OneKnobFilter Stereo'
    assert info['source_wrapper_name'] == 'WaveShell-VST3 9.2'
    assert info['source_format'] == 'vst3'
    assert info['waves_child_generic_type'] == 'stereo'
    assert not info['native_au_instantiated'] and not info['settings_restored']


def test_missing_wrapper_format_is_explicitly_unknown_not_vst2():
    from plugin_identity import wrapper_identity
    info = wrapper_identity(b'\x01\x00\x00\x00')
    assert info['source_format'] == 'unknown'
    assert info['source_wrapper_format_id'] is None
