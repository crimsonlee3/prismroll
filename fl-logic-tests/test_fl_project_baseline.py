#!/usr/bin/env python3
"""Stage a private copy of an FLP, project folder, or ZIP and try FLP -> LogicX.
Run with /home/ubuntu/fl-logic-tests/.venv/bin/python test_fl_project.py INPUT.
Never modifies the supplied source. Outputs stay under runs/<unique-id>/.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import stat
import subprocess
import sys
import uuid
import zipfile
from datetime import datetime, timezone
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parent
PYTHON = ROOT / '.venv/bin/python'
MAX_EXPANDED = 8 * 1024 ** 3


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def stage(source: Path, destination: Path) -> None:
    if source.is_symlink():
        raise ValueError('Source symlinks are not allowed; supply a real copy.')
    if source.is_dir():
        if any(p.is_symlink() for p in source.rglob('*')):
            raise ValueError('Project folders containing symlinks are not supported.')
        shutil.copytree(source, destination, dirs_exist_ok=True)
    elif source.suffix.lower() == '.zip':
        with zipfile.ZipFile(source) as archive:
            entries = archive.infolist()
            if len(entries) > 50000 or sum(i.file_size for i in entries) > MAX_EXPANDED:
                raise ValueError('ZIP exceeds the test workspace extraction limit.')
            for item in entries:
                normalized = item.filename.replace('\\', '/')
                path = PurePosixPath(normalized)
                mode = item.external_attr >> 16
                if path.is_absolute() or '..' in path.parts or ':' in normalized or stat.S_ISLNK(mode):
                    raise ValueError(f'Unsafe ZIP member: {item.filename!r}')
            for item in entries:
                target = destination.joinpath(*PurePosixPath(item.filename.replace('\\', '/')).parts)
                if item.is_dir():
                    target.mkdir(parents=True, exist_ok=True)
                else:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    with archive.open(item) as src, target.open('wb') as dst:
                        shutil.copyfileobj(src, dst)
    elif source.suffix.lower() == '.flp':
        shutil.copy2(source, destination / source.name)
    else:
        raise ValueError('Supply an FLP, a project folder, or a ZIP.')


def run_logged(command: list[str], cwd: Path, logfile: Path) -> None:
    with logfile.open('w') as log:
        result = subprocess.run(command, cwd=cwd, stdout=log, stderr=subprocess.STDOUT, timeout=600)
    if result.returncode:
        raise RuntimeError(f'Conversion failed; inspect {logfile}')


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('--project', help='Relative FLP path within a folder/ZIP if multiple exist')
    args = parser.parse_args()
    source = args.source.expanduser().absolute()
    if not source.exists():
        parser.error('Source does not exist.')
    run_id = datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ') + '-' + uuid.uuid4().hex[:8]
    work = ROOT / 'runs' / run_id
    staged = work / 'source-copy'
    staged.mkdir(parents=True)
    try:
        stage(source, staged)
        candidates = sorted(p for p in staged.rglob('*') if p.is_file() and p.suffix.lower() == '.flp')
        if args.project:
            flp = (staged / args.project).resolve()
            if not flp.is_relative_to(staged.resolve()) or flp not in candidates:
                raise ValueError('--project must identify an FLP inside the staged copy.')
        elif len(candidates) == 1:
            flp = candidates[0]
        else:
            raise ValueError(f'Found {len(candidates)} FLPs. Use --project to select one: '
                             + ', '.join(str(p.relative_to(staged)) for p in candidates))
        inventory = [{'path': str(p.relative_to(staged)), 'bytes': p.stat().st_size,
                      'sha256': sha256(p)} for p in sorted(staged.rglob('*')) if p.is_file()]
        (work / 'source-inventory.json').write_text(json.dumps(inventory, indent=2) + '\n')
        intermediate = work / 'converted.dawproject'
        output = work / (flp.stem + '.logicx')
        print(f'Staged {len(inventory)} files. Converting copied FLP: {flp.name}', flush=True)
        run_logged([str(PYTHON), 'dawvert_cmd.py', '-it', 'flp', '-i', str(flp), '-ot',
                    'dawproject', '-o', str(intermediate), '-y'], ROOT / 'DawVert', work / 'fl-import.log')
        if not intermediate.is_file():
            raise RuntimeError('FL importer exited without producing an intermediate project; inspect fl-import.log.')
        run_logged([str(PYTHON), '-m', 'daw2logic.cli', str(intermediate), '-o', str(output),
                    '--report', str(work / 'logic-report.json')], ROOT / 'daw2logic', work / 'logic-export.log')
        if not (output / 'Alternatives/000/ProjectData').is_file():
            raise RuntimeError('Native Logic project data was not created.')
        (work / 'READ-ME.txt').write_text(
            'EXPERIMENTAL FL STUDIO TO LOGIC TEST\n\n'
            'A native package was generated; opening/playback in Logic Pro on macOS is NOT verified.\n'
            'Current engine does NOT automatically instantiate imported third-party plugins.\n'
            'VST/CLAP states are skipped by the Logic writer; AU presets are manual sidecars only.\n'
            'FL Sampler drum notes may be present without a loaded sample instrument.\n'
            'Read fl-import.log, logic-report.json, and the Logic conversion notes for losses.\n'
            'Confirm tempo, region positions, source offsets, MIDI events and audible samples in Logic.\n'
            'No source files were overwritten. Source-copy and source-inventory.json preserve this trial.\n')
        package = Path(shutil.make_archive(str(work / 'logic-test'), 'zip', root_dir=work,
                                          base_dir=output.name))
        # Include reports next to the .logicx bundle in the download.
        with zipfile.ZipFile(package, 'a', compression=zipfile.ZIP_DEFLATED) as archive:
            for name in ['READ-ME.txt', 'fl-import.log', 'logic-report.json', output.with_suffix('.txt').name]:
                archive.write(work / name, name)
        print(f'Generated package: {package}\nNot yet Logic playback-verified.', flush=True)
        return 0
    except Exception as exc:
        (work / 'failure.txt').write_text(str(exc) + '\n')
        print(f'{exc}\nTrial files: {work}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    raise SystemExit(main())
