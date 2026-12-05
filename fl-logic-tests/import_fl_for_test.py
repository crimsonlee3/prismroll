#!/usr/bin/env python3
"""FL -> DAWproject geometry import without automatic plugin substitutions.

Source plugin identities and raw state are preserved independently by the test
package builder. This does not instantiate, translate, or render source plugins.
"""
import argparse
import os
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent
REPO = ROOT / 'DawVert'


def enter_writable_runtime(output: Path) -> Path:
    """Keep DawVert's legacy relative databases out of the read-only app bundle."""
    runtime = output.parent / 'dawvert-runtime'
    (runtime / '__config').mkdir(parents=True, exist_ok=True)
    os.chdir(runtime)
    return runtime


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument('source', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    source = args.source.resolve()
    output = args.output.resolve()
    if not source.is_file():
        parser.error('Source FLP does not exist.')
    if output.exists():
        parser.error('Refusing to overwrite an existing intermediate.')
    output.parent.mkdir(parents=True, exist_ok=True)

    # DawVert creates ./__config/plugins_external.db while its modules import. The app bundle
    # can be read-only (always under App Translocation), so enter a per-run writable folder first.
    enter_writable_runtime(output)
    sys.path.insert(0, str(REPO))
    from objects import core
    from objects.convproj.fileref import filesearcher

    app = core.core()
    app.config.load(str(REPO / '__config/config.ini'))
    app.config.extplug_cat = []
    app.config.allow_download = False
    app.config.songnum = 1
    work = output.parent / 'import-working-files'
    for name in ['extracted', 'downloaded', 'generated', 'converted']:
        folder = work / name
        folder.mkdir(parents=True, exist_ok=True)
        setattr(app.config, f'path_samples_{name}', str(folder) + '/')
    app.input_load_plugins('main')
    app.output_load_plugins('main')
    app.input_set('flp')
    app.output_set('dawproject')
    filesearcher.add_basepath('projectfile', str(source.parent))
    filesearcher.add_basepath('dawvert', str(REPO))
    filesearcher.add_searchpath_partial('projectfile', '.', 'projectfile')
    filesearcher.add_searchpath_full_append('projectfile', str(source.parent), None)
    for folder in [source.parent, source.parent / 'Audio', source.parent / 'Samples']:
        if folder.is_dir():
            filesearcher.add_searchpath_full_filereplace('projectfile', str(folder), None)
    for name in ['extracted', 'downloaded', 'generated', 'converted']:
        filesearcher.add_searchpath_full_filereplace(name, str(work / name), None)
    filesearcher.add_searchpath_full_filereplace('external_data', str(REPO / '__external_data'), None)
    app.parse_input(str(source), app.config)
    app.convert_type_output(app.config)
    # Deliberately do NOT call convert_plugins(): no different-product substitutions.
    print('Source plugin substitution disabled; source identities/state remain in recovery data.', flush=True)
    app.parse_output(str(output))
    if not output.is_file():
        raise RuntimeError('Importer did not create an intermediate project.')
    print(f'Intermediate created: {output}', flush=True)


if __name__ == '__main__':
    main()
