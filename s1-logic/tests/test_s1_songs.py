"""Studio One -> Logic on Traven's real songs. Skipped when the private songs are not present.

The songs are never copied into the repo; they are read from /mnt/user-data/uploads (override: S1_SONGS_DIR).
Expected numbers below are taken from the .song files themselves (counted by hand once and re-derived in the
test from a fresh parse), never production heuristics.
"""
import os
import struct
import sys
import wave
from collections import Counter
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parents[1]
FL = HERE.parent / "fl-logic-tests"
for p in (HERE, FL, FL / "daw2logic", FL / "daw2logic/third_party/LogicProFormatWriter"):
    sys.path.insert(0, str(p))

from s1song import read_song, vst2_id_from_class, juce_state, SongFormatError  # noqa: E402

SONGS = Path(os.environ.get("S1_SONGS_DIR", "/mnt/user-data/uploads/My Book/Studio One/Songs"))
POCKET = SONGS / "2022-09-08 Pocket Rocket/2022-09-08 Pocket Rocket.song"
DXNO = SONGS / "2022-09-20 Dxno Future/2022-09-20 Dxno Future.song"
FIRE = SONGS / "2023-01-08 fire kiss master/2023-01-08 fire kiss master.song"
AU_INV = Path("/mnt/user-data/uploads/Logs/au_inventory.json")
need = lambda p: pytest.mark.skipif(not p.exists(), reason=f"private song not present: {p.name}")


@need(POCKET)
def test_pocket_rocket_reader():
    s = read_song(POCKET)
    assert s["meta"]["Document:Generator"].startswith("Studio One/5.5.2")
    assert s["sample_rate"] == 48000 and s["tempos"] == [(0.0, 129.0)] and s["meters"] == [(0.0, 4, 4)]
    audio = [t for t in s["tracks"] if t["kind"] == "audio"]
    assert len(audio) == 26 == int(s["meta"]["Media:TrackCount"])
    assert [t["name"] for t in s["tracks"] if t["kind"] == "folder"] == ["Synths", "Basses", "All Snares", "All Percs"]
    assert sum(len(t["events"]) for t in audio) == 76
    assert not [t for t in s["tracks"] if t["kind"] == "music"]  # mixing session: no MIDI in this song
    # timeFormat 2 = beats: the TAG event is the whole file -> 207.0625 beats at 129 BPM == file seconds
    tag = audio[0]["events"][0]
    clip = s["clips"][tag["clip_id"]]
    assert abs(tag["length"] * 60 / 129 - clip["frames"] / clip["sample_rate"]) < 1e-3
    kinds = Counter(c["kind"] for c in s["channels"].values())
    assert kinds["AudioTrackChannel"] == 26 and kinds["AudioGroupChannel"] == 19 and kinds["AudioEffectChannel"] == 2
    ins = [i for c in s["channels"].values() for i in c["inserts"]]
    assert vst2_id_from_class(next(i for i in ins if i["name"] == "FabFilter Pro-Q 3")["class_id"]) == "FQ3p"
    knock = next(i for i in ins if i["name"] == "KNOCK")
    assert juce_state(knock["preset_bytes"])[:4] == b"VC2!"


@need(DXNO)
def test_dxno_future_seconds_events():
    s = read_song(DXNO)
    assert s["tempos"] == [(0.0, 136.0)]
    ev = [e for t in s["tracks"] for e in t.get("events", [])]
    assert len(ev) == 3 and {e["time_unit"] for e in ev} == {"seconds"}
    # 121.7647 s == exactly 276 beats at 136 BPM (how timeFormat=0 was identified)
    assert abs(ev[0]["length"] * 136 / 60 - 276) < 1e-9


@need(FIRE)
def test_fire_kiss_reader_and_missing_media_blocks(tmp_path):
    s = read_song(FIRE)
    assert s["tempos"] == [(0.0, 132.0)]
    assert [len(t["events"]) for t in s["tracks"] if t["kind"] == "audio"] == [1, 0]
    from s1_to_logic import convert
    res = convert(FIRE, allow_partial=True, work_root=tmp_path)
    assert res["status"] == "blocked" and res["code"] == "S1_NOTHING_TO_CONVERT"  # media not staged
    assert not list(tmp_path.rglob("*.logicx"))


@need(POCKET)
def test_pocket_rocket_strict_mode_refuses_transposed_audio(tmp_path):
    from s1_to_logic import convert
    res = convert(POCKET, allow_partial=True, placeholder_missing=True, work_root=tmp_path)
    assert res["status"] == "blocked" and res["code"] == "S1_NEEDS_STRETCH_OR_PITCH"


def _logic_audio_placements(bundle: Path):
    from logicx.projectdata import ProjectData, REC_HEADER_SIZE, REC_SIZE_OFF, _u32
    pd = ProjectData.parse((bundle / "Alternatives/000/ProjectData").read_bytes())
    raw = pd.records[ProjectData._arrange_audio_evsq(pd.records)].raw
    body = raw[REC_HEADER_SIZE:REC_HEADER_SIZE + _u32(raw, REC_SIZE_OFF)]
    out = []
    for o in range(0, len(body) - ProjectData.PLACEMENT_EVENT_SIZE + 1, ProjectData.PLACEMENT_EVENT_SIZE):
        kind = _u32(body, o)
        if kind not in (0x20, 0x24):
            break
        if kind == 0x24:
            out.append((body[o + ProjectData.PLACEMENT_TRACK_OFF],
                        _u32(body, o + ProjectData.PLACEMENT_POS_OFF) - ProjectData.AUDIO_REGION_ORIGIN))
    return out, pd


@pytest.fixture(scope="module")
def pocket_logic(tmp_path_factory):
    if not POCKET.exists():
        pytest.skip("private song not present")
    if AU_INV.exists():
        os.environ.setdefault("FL2LOGIC_AU_INVENTORY", str(AU_INV))
    from s1_to_logic import convert
    return convert(POCKET, allow_partial=True, allow_audio_approximation=True, placeholder_missing=True,
                   work_root=tmp_path_factory.mktemp("s1"))


def test_pocket_rocket_end_to_end(pocket_logic):
    res = pocket_logic
    assert res["status"] == "partial_structurally_verified", res.get("error")
    bundle = Path(res["bundle"])
    import json
    checks = {c["code"]: c for c in json.loads(Path(res["report"]).read_text())["checks"]}
    for code in ("NATIVE_SOURCE_COMPARISON", "CHANNEL_STRIPS_UNIQUE", "S1_TRACKS_MATCH", "ORIGINALS_PRESERVED",
                 "audio_sample_rate_unified"):
        assert checks[code]["outcome"] == "pass", code
    assert checks["NATIVE_SOURCE_COMPARISON"]["details"]["audio_regions"] == 76
    assert checks["NATIVE_SOURCE_COMPARISON"]["details"]["normal_notes"] == 0

    # independent re-derivation from a fresh parse of the .song (not from the converter's proof)
    s = read_song(POCKET)
    audio = [t for t in s["tracks"] if t["kind"] == "audio"]
    expected_pos = Counter((i, round(e["start"] * 960)) for i, t in enumerate(audio, 1) for e in t["events"])
    expected_frames = Counter(round(e["length"] * 60 / 129 * 48000) for t in audio for e in t["events"])
    placements, pd = _logic_audio_placements(bundle)
    assert Counter(placements) == expected_pos
    frames, rates = Counter(), set()
    for f in (bundle / "Media/Audio Files").glob("*.wav"):
        with wave.open(str(f)) as w:
            frames[w.getnframes()] += 1
            rates.add(w.getframerate())
    assert rates == {48000}  # one project sample rate
    assert frames == expected_frames
    assert len(pd.get_tempo_map()) == 1 and abs(pd.get_tempo_map()[0][1] - 129.0) < 1e-6

    from s1_to_logic import logic_track_names
    assert logic_track_names(bundle) == [t["name"].strip() for t in audio]
    from graft_quick_sampler import shared_channel_strips
    assert shared_channel_strips(bundle) == []

    text = (bundle / "Media/Conversion Report.txt").read_text()
    assert "76 of 76 audio events" in text and "BUSES AND FX CHANNELS" in text
    assert "Pocket Rocket 129 - Kardeaa TAG Mixed NOV 2020.wav" in text  # missing audio is named


@pytest.mark.skipif(not AU_INV.exists(), reason="Traven's AU inventory not present")
def test_pocket_rocket_plugins(pocket_logic):
    rows = pocket_logic["plugin_rows"]
    loaded = {(r["track"], r["s1"]): r for r in rows if r.get("loaded")}
    room = loaded[("pocket rocket - Ad lib 3 Far Reverb", "ValhallaRoom_x64")]
    assert room["au"] == "Valhalla DSP, LLC: ValhallaRoom" and room["settings"]  # JUCE state copied
    assert loaded[("Pocket Rocket 129 - KEAT 808", "FabFilter Pro-Q 3")]["note"].startswith("same plugin (VST2 ID FQ3p")
    assert all(not r.get("loaded") for r in rows if r["status"] == "native")
    assert not any(r["au"] and r["au"].endswith("(m)") for r in rows if r.get("loaded"))  # stereo tracks get (s)
