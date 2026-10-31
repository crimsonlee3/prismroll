#!/usr/bin/env python3
"""Package the prototype and private development fixture with exact manifest checks."""
from pathlib import Path
import hashlib
import json
import zipfile

ROOT = Path(__file__).resolve().parent
output = ROOT / 'QuickSampler-Prototype-Kit.zip'
base = ROOT / 'FL-to-Logic-Guardrails-Kit.zip'
entries = {}
with zipfile.ZipFile(base) as old:
    for name in old.namelist():
        if not name.endswith('/') and name != 'guardrails-kit-manifest.json':
            entries[name] = old.read(name)
for name in ('README-QUICKSAMPLER-PROTOTYPE.md', 'requirements.md', 'test_fl_project.py',
             'sampler_plan.py', 'quick_sampler_mock.py', 'build_quick_sampler_mock.py',
             'inspect_logic_reference.py', 'plugin_identity.py', 'migration_guardrails.py',
             'guarded_source_adapter.py', 'conversion-policy.json', 'package_quicksampler_prototype.py'):
    entries[name] = (ROOT / name).read_bytes()
for folder in ('docs', 'tests', 'quicksampler-research'):
    for file in (ROOT / folder).rglob('*'):
        if file.is_file() and '__pycache__' not in file.parts:
            # Research directory may contain cloned corpus material; ship only
            # the authored findings note, not unrelated binaries/repositories.
            if folder == 'quicksampler-research' and file.name != 'findings.md':
                continue
            entries[file.relative_to(ROOT).as_posix()] = file.read_bytes()
example = ROOT / 'results/Bigglockz-QuickSampler-Mock-final'
for file in example.rglob('*'):
    if file.is_file():
        entries['DevelopmentExample/' + file.relative_to(example).as_posix()] = file.read_bytes()
for name in ('quicksampler-regression-tests.log', 'quicksampler-plan-preflight.log',
             'quicksampler-strict-preflight.log', 'quicksampler-pipeline-e2e.log'):
    entries['evidence/' + name] = (ROOT / name).read_bytes()
run = ROOT / 'runs/20261026T151305Z-guarded-72fe4b23'
entries['evidence/pipeline-conversion-checks.json'] = (run / 'conversion-checks.json').read_bytes()

loaded = json.loads(entries['DevelopmentExample/loaded.mock.json'])
checks = json.loads(entries['DevelopmentExample/mock-checks.json'])
assert checks['active_sampler_requests'] == len(loaded['samplers'])
assert not loaded['approved_as_native_donor'] and not checks['native_instrument_instantiated']
assert not checks['sample_loaded_in_logic'] and not checks['logic_runtime_verified']
assert not checks['optimization_executed'] and not checks['complete_migration']
for sampler in loaded['samplers']:
    asset = entries['DevelopmentExample/' + sampler['sample_reference']]
    assert hashlib.sha256(asset).hexdigest() == sampler['sample_sha256']
pd = entries['DevelopmentExample/Arrangement-shell.logicx/Alternatives/000/ProjectData']
assert hashlib.sha256(pd).hexdigest() == checks['native_project_data_sha256']
assert not any(name.lower().endswith('.flp') for name in entries)
for name, content in entries.items():
    assert content, f'Empty file in prototype kit: {name}'
manifest = {name: {'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()}
            for name, data in sorted(entries.items())}
entries['prototype-manifest.json'] = (json.dumps(manifest, indent=2) + '\n').encode()
with zipfile.ZipFile(output, 'w', compression=zipfile.ZIP_DEFLATED) as archive:
    for name, content in sorted(entries.items()):
        archive.writestr(name, content)
with zipfile.ZipFile(output) as archive:
    assert archive.testzip() is None
    assert len(archive.namelist()) == len(set(archive.namelist()))
    for name, info in manifest.items():
        assert hashlib.sha256(archive.read(name)).hexdigest() == info['sha256']
assert (ROOT / 'docs/quick-sampler-without-mac.md').read_text().endswith('\n')
print(f'Verified complete prototype kit: {output} ({output.stat().st_size} bytes; {len(entries)} files)')
print(f'Verified guide: {ROOT / "docs/quick-sampler-without-mac.md"}')
print('Native loading/optimization/runtime flags remain false; exact assets and shell hash match manifest.')
