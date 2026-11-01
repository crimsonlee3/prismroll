"""Shared fixture: one S1 -> Logic conversion of Pocket Rocket for all tests (it takes about a minute)."""
import os
import sys
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parents[1]
FL = HERE.parent / "fl-logic-tests"
for p in (HERE, FL, FL / "daw2logic", FL / "daw2logic/third_party/LogicProFormatWriter", Path(__file__).parent):
    sys.path.insert(0, str(p))
from test_s1_songs import POCKET, AU_INV  # noqa: E402


@pytest.fixture(scope="session")
def pocket_logic(tmp_path_factory):
    if not POCKET.exists():
        pytest.skip("private song not present")
    if AU_INV.exists():
        os.environ.setdefault("FL2LOGIC_AU_INVENTORY", str(AU_INV))
    from s1_to_logic import convert
    return convert(POCKET, allow_partial=True, allow_audio_approximation=True, placeholder_missing=True,
                   work_root=tmp_path_factory.mktemp("s1"))


