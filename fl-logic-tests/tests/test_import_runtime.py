import os
from pathlib import Path

from import_fl_for_test import enter_writable_runtime


def test_dawvert_runtime_is_writable_and_outside_the_app_bundle(tmp_path):
    original = Path.cwd()
    try:
        app_resources = tmp_path / 'ReadOnly.app' / 'Contents' / 'Resources'
        output = tmp_path / 'runs' / 'one' / 'imported.dawproject'
        app_resources.mkdir(parents=True)
        app_resources.chmod(0o555)

        runtime = enter_writable_runtime(output)

        assert runtime == output.parent / 'dawvert-runtime'
        assert Path.cwd() == runtime
        assert (runtime / '__config').is_dir()
        assert not runtime.is_relative_to(app_resources)
        probe = runtime / '__config' / 'plugins_external.db'
        probe.write_bytes(b'')
        assert probe.is_file()
    finally:
        os.chdir(original)
