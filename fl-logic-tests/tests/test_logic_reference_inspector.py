from pathlib import Path
import pytest
from inspect_logic_reference import compare_references

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / 'daw2logic/third_party/LogicProFormatWriter/fixtures'


def test_identical_native_reference_has_no_diff_and_no_loading_claim():
    fixture = FIXTURES / 'F0_baseline.logicx'
    if not fixture.exists():
        pytest.skip('Native upstream fixture unavailable')
    report = compare_references(fixture, fixture)
    assert not report['added_records']
    assert not report['removed_records']
    assert not report['changed_records']
    assert not report['record_order_changes']
    assert not report['automatic_graft_allowed']
    assert not report['quick_sampler_identity_confirmed']


def test_tempo_change_is_reported_not_called_sampler_state():
    a = FIXTURES / 'F0_baseline.logicx'
    b = FIXTURES / 'F1_tempo.logicx'
    if not a.exists() or not b.exists():
        pytest.skip('Native upstream fixtures unavailable')
    report = compare_references(a, b)
    assert report['changed_records'] or report['added_records'] or report['removed_records']
    assert not report['automatic_graft_allowed']
    assert not report['quick_sampler_identity_confirmed']


def test_mock_contract_cannot_be_read_as_native_reference(tmp_path):
    fake = tmp_path / 'loaded.mock.json'; fake.write_text('{}')
    with pytest.raises(ValueError, match='ProjectData'):
        compare_references(fake, fake)
