"""Logic -> DAWproject reader, round-tripped on projects written by our own Logic writer.

1. Bitwig fixture (MIDI + audio, in the repo): DAWproject -> Logic -> read -> DAWproject -> Logic -> read: same
   notes, regions, tempo. Always runs.
2. Pocket Rocket (private): the S1 -> Logic project read back equals the .song (names, order, positions, lengths).
"""
import os
import subprocess
import sys
import zipfile
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parents[1]
FL = HERE.parent / "fl-logic-tests"
D2L = FL / "daw2logic"
for p in (HERE, FL, D2L, D2L / "third_party/LogicProFormatWriter"):
    sys.path.insert(0, str(p))
from logic_reader import read_logicx, to_dawproject  # noqa: E402

FIXTURE = D2L / "tests/fixtures/bitwig_simple.dawproject"


def _daw2logic(src: Path, out: Path):
    env = dict(os.environ, PYTHONPATH=os.pathsep.join([str(D2L), str(D2L / "third_party/LogicProFormatWriter")]))
    py = os.environ.get("S1LOGIC_PYTHON", "/home/claude/audio-dev/fl-to-logic/fl-logic-tests/.venv/bin/python")
    subprocess.run([py if Path(py).exists() else sys.executable, "-m", "daw2logic.cli", str(src), "-o", str(out)],
                   cwd=D2L, check=True, env=env, capture_output=True)


def _summary(p):
    return [(t["name"], t["kind"],
             sorted((r["tick"], tuple((n["tick"], n["pitch"], n["velocity"], n["length"]) for n in r["notes"]))
                    for r in t["midi_regions"]),
             sorted((r["tick"], r["frames"], r["sample_rate"]) for r in t["audio_regions"]))
            for t in p["tracks"] if t["audio_regions"] or t["midi_regions"]]


def test_bitwig_midi_audio_round_trip(tmp_path):
    first = tmp_path / "a.logicx"
    _daw2logic(FIXTURE, first)
    p1 = read_logicx(first)
    assert p1["tempo"] == [(0, 149.0)] and p1["meters"] == [(0, 4, 4)]
    src = ET.fromstring(zipfile.ZipFile(FIXTURE).read("project.xml"))
    want = sorted((round(float(n.get("time")) * 960), int(n.get("key")), round(float(n.get("vel")) * 127),
                   round(float(n.get("duration")) * 960)) for n in src.iter("Note"))
    bass = next(t for t in p1["tracks"] if t["name"] == "Bass")
    got = sorted((n["tick"], n["pitch"], n["velocity"], n["length"]) for r in bass["midi_regions"] for n in r["notes"])
    assert got == want and len(got) == 3
    drum = next(t for t in p1["tracks"] if t["name"] == "Drumloop")
    assert len(drum["audio_regions"]) == 1 and drum["audio_regions"][0]["tick"] == 0
    # Logic -> DAWproject -> Logic again: identical content
    dp = tmp_path / "back.dawproject"
    to_dawproject(first, dp)
    second = tmp_path / "b.logicx"
    _daw2logic(dp, second)
    p2 = read_logicx(second)
    assert _summary(p2) == _summary(p1)
    assert p2["tempo"] == p1["tempo"]


def test_pocket_rocket_logic_reads_back_as_song(pocket_logic):
    from s1song import read_song
    from test_s1_songs import POCKET
    res = pocket_logic
    assert res["status"] == "partial_structurally_verified", res.get("error")
    p = read_logicx(Path(res["bundle"]))
    s = read_song(POCKET)
    audio = [t for t in s["tracks"] if t["kind"] == "audio"]
    used = [t for t in p["tracks"] if t["audio_regions"]]
    assert [t["name"] for t in used] == [t["name"].strip() for t in audio]
    for lt, st in zip(used, audio):
        assert Counter((r["tick"], r["frames"]) for r in lt["audio_regions"]) == Counter(
            (round(e["start"] * 960), round(e["length"] * 60 / 129 * 48000)) for e in st["events"]), st["name"]
    assert p["tempo"] == [(0, 129.0)] and p["sample_rate"] == 48000
    assert sum(len(t["midi_regions"]) for t in p["tracks"]) == 0
