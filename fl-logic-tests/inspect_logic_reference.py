#!/usr/bin/env python3
"""Read-only Logic ProjectData comparison; never applies guessed native patches."""
from __future__ import annotations
import argparse
from collections import Counter
from difflib import SequenceMatcher
import hashlib
import json
from pathlib import Path
import struct


def _hash(data):
    return hashlib.sha256(data).hexdigest()


def _snapshot(bundle: Path):
    from logicx.projectdata import ProjectData
    path = bundle / 'Alternatives/000/ProjectData'
    if not path.is_file() or path.is_symlink():
        raise ValueError('Reference must have a nonsymlink native ProjectData file')
    raw = path.read_bytes(); pd = ProjectData.parse(raw)
    if pd.serialize() != raw:
        raise ValueError('Reference ProjectData does not round-trip')
    counts = Counter(); records = []
    for ordinal, record in enumerate(pd.records):
        tag = record.tag.decode('ascii', errors='replace')
        idx = struct.unpack_from('<I', record.raw, 8)[0] if len(record.raw) >= 12 else None
        counts[(tag, idx)] += 1
        records.append({'key': (tag, idx, counts[(tag, idx)]), 'ordinal': ordinal,
                        'tag': tag, 'index': idx, 'bytes': len(record.raw),
                        'sha256': _hash(record.raw)})
    assets = {}
    for file in bundle.rglob('*'):
        if file.is_symlink():
            raise ValueError('Reference contains a symlink')
        if file.is_file() and file.suffix.casefold() in ('.wav', '.aif', '.aiff', '.caf', '.pst', '.aupreset', '.exs'):
            assets[file.relative_to(bundle).as_posix()] = {
                'bytes': file.stat().st_size, 'sha256': _hash(file.read_bytes())}
    return {'project_data_sha256': _hash(raw), 'records': records, 'assets': assets}


def compare_references(empty: Path, loaded: Path) -> dict:
    left = _snapshot(empty); right = _snapshot(loaded)
    a = {tuple(r['key']): r for r in left['records']}
    b = {tuple(r['key']): r for r in right['records']}
    added = [b[key] for key in b.keys() - a.keys()]
    removed = [a[key] for key in a.keys() - b.keys()]
    changed = [{'key': key, 'before': a[key], 'after': b[key]}
               for key in a.keys() & b.keys() if a[key]['sha256'] != b[key]['sha256']]
    # Occurrence-based alignment is evidence, not a semantic plugin-slot parser.
    order_blocks = [{'operation': op, 'empty_range': [a0, a1], 'loaded_range': [b0, b1]}
                    for op, a0, a1, b0, b1 in SequenceMatcher(
                        a=[tuple(r['key']) for r in left['records']],
                        b=[tuple(r['key']) for r in right['records']], autojunk=False).get_opcodes()
                    if op != 'equal']
    return {'schema_version': 1, 'status': 'inspection_only',
            'automatic_graft_allowed': False, 'quick_sampler_identity_confirmed': False,
            'logic_runtime_verified': False,
            'notes': ['Record occurrence alignment can shift when a sibling record is inserted.',
                      'Changed records may contain UI, routing or save-state differences, not only plugin state.',
                      'No offsets, component identifiers or slot patches are inferred by this tool.'],
            'empty_project_data_sha256': left['project_data_sha256'],
            'loaded_project_data_sha256': right['project_data_sha256'],
            'added_records': sorted(added, key=lambda r: r['ordinal']),
            'removed_records': sorted(removed, key=lambda r: r['ordinal']),
            'changed_records': sorted(changed, key=lambda r: r['after']['ordinal']),
            'record_order_changes': order_blocks,
            'empty_assets': left['assets'], 'loaded_assets': right['assets']}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('empty', type=Path); p.add_argument('loaded', type=Path)
    p.add_argument('--output', required=True, type=Path)
    args = p.parse_args()
    if args.output.exists():
        raise FileExistsError(f'Refusing to overwrite {args.output}')
    for reference in (args.empty, args.loaded):
        if args.output.resolve().is_relative_to(reference.resolve()):
            raise ValueError('Inspection output cannot be inside a reference project')
    report = compare_references(args.empty, args.loaded)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + '\n')
    print(f'Read-only comparison saved: {args.output}')


if __name__ == '__main__':
    main()
