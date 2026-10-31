"""Private-input regressions; skipped when these user-supplied fixtures are absent.

Fixture counts are assertions for named test inputs, NEVER production heuristics.
"""
import json
from pathlib import Path
import sys
import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'DawVert'))
from objects.file_proj import proj_flp
from test_fl_project import convert_project

FLP = ROOT / 'runs/20261018T135925Z-Bigglockz/source-copy/Big glockz/Big Glockz.flp'
UPLOAD = Path('/home/ubuntu/upload')


@pytest.mark.skipif(not FLP.exists(), reason='Private Bigglockz fixture is not distributed.')
def test_fl25_header_and_80_byte_playlist_stride():
    project = proj_flp.flp_project()
    project.read(str(FLP))
    assert project.version == '25.2.3.4889'
    assert project.ppq == 96 and project.tempo == 143
    assert len(project.channels) == 21
    items = project.arrangements[0].items
    assert len(items) == 216
    assert all(len(i.fl25_extension) == 20 for i in items)
    assert all(0 <= i.position <= 384 * 96 for i in items)
    assert sum(i.itemindex > i.patternbase for i in items) == 166
    assert sum(i.itemindex <= i.patternbase and project.channels[i.itemindex].type == 4 for i in items) == 48


@pytest.mark.skipif(not FLP.exists(), reason='Private Bigglockz fixture is not distributed.')
def test_normal_notes_slide_controls_and_actual_cuts_are_separate():
    project = proj_flp.flp_project(); project.read(str(FLP))
    normal = slides = outside = 0
    for item in project.arrangements[0].items:
        if item.itemindex <= item.patternbase:
            continue
        offset = 0 if item.startoffset in (4294967295, 3212836864) else item.startoffset
        for note in project.patterns[item.itemindex - item.patternbase].notes:
            if not offset <= int(note.pos) < offset + item.length:
                outside += 1
            elif int(note.flags) & 8:
                slides += 1
            else:
                normal += 1
    assert (normal, slides, outside) == (2368, 72, 8)


@pytest.mark.skipif(not (UPLOAD / 'Bigglockz.zip').exists(), reason='Private upload is not distributed.')
def test_complete_media_does_not_fake_success_when_plugin_loader_is_unimplemented():
    result = convert_project(UPLOAD / 'Bigglockz.zip', check_only=True)
    assert result['status'] == 'blocked' and 'package' not in result
    report = json.loads(Path(result['report']).read_text())
    codes = {c['code'] for c in report['checks']}
    assert 'PLUGIN_LOADER_UNIMPLEMENTED' in codes
    assert 'SAMPLER_MAPPING_UNIMPLEMENTED' in codes
    assert not report['complete_migration'] and not report['logic_runtime_verified']
    assert report['source_profile']['missing_active_references'] == []


@pytest.mark.skipif(not (UPLOAD / 'Buggie85.zip').exists(), reason='Private upload is not distributed.')
def test_partial_mode_still_blocks_missing_active_drum_assets():
    result = convert_project(UPLOAD / 'Buggie85.zip', allow_partial=True, check_only=True)
    assert result['status'] == 'blocked' and 'package' not in result
    report = json.loads(Path(result['report']).read_text())
    assert len(report['source_profile']['missing_active_references']) >= 8
    assert any(c['code'] == 'MISSING_ACTIVE_MEDIA' for c in report['checks'])


@pytest.mark.skipif(not (UPLOAD / 'Bigglockz.zip').exists(), reason='Private upload is not distributed.')
def test_explicit_partial_preflight_is_not_a_conversion_or_runtime_pass():
    result = convert_project(UPLOAD / 'Bigglockz.zip', allow_partial=True, check_only=True)
    assert result['status'] == 'preflight_checked_only' and 'package' not in result
    report = json.loads(Path(result['report']).read_text())
    assert report['partial_reasons']
    assert not report['complete_migration'] and not report['logic_runtime_verified']
