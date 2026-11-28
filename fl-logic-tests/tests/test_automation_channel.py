"""Guards for KNOWN-BUGS 34 (channel-rack volume/pan automation, automation without buses) and 35 (FL 26 clips)."""
from __future__ import annotations

import math
import struct
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
for extra in (ROOT / "DawVert",):
    if str(extra) not in sys.path:
        sys.path.insert(0, str(extra))

import automation_writer as aw  # noqa: E402
from bus_writer import fader_byte  # noqa: E402
from graft_quick_sampler import records  # noqa: E402
from guarded_source_adapter import fl_volume_curve as curve, fl_audio_channel_gain, mvmeter_pregain_db  # noqa: E402

CAPS = ROOT.parent / "fixtures" / "logic-11-routing-captures-2026-11-02"


def _dawproject(path: Path, track_vol: float, points: list[tuple[float, float]], what: str = "vol") -> Path:
    """A minimal DAWproject: one notes track "Vox A" (a strip name in CAP-L4) with one FL channel lane."""
    pts = "".join(f'<RealPoint time="{t}" value="{v}" interpolation="linear"/>' for t, v in points)
    xml = (
        '<Project version="1.0"><Structure>'
        '<Track contentType="notes" id="track__FLInst0" name="Vox A">'
        f'<Channel><Volume id="track__FLInst0__param__vol" value="{track_vol}" unit="linear"/>'
        '<Pan id="track__FLInst0__param__pan" value="0.5" unit="normalized"/></Channel></Track>'
        '</Structure><Arrangement><Lanes>'
        f'<Points><Target parameter="track__FLInst0__param__{what}"/>{pts}</Points>'
        '</Lanes></Arrangement></Project>'
    )
    with zipfile.ZipFile(path, "w") as z:
        z.writestr("project.xml", xml)
    return path


def _recs():
    return records((CAPS / "CAP-L4.ProjectData").read_bytes())


def test_channel_volume_lane_is_relative_to_the_fader(tmp_path):
    static = 0.78125 ** 1.5  # FL knob at 100 % (DawVert stores knob ** 1.5)
    imported = _dawproject(tmp_path / "imported.dawproject", static, [(0, 0.78125), (8, 0.25), (16, 0.78125)])
    # the repaired file put the same level on the Logic fader (instrument track)
    repaired = _dawproject(tmp_path / "repaired.dawproject", static, [(0, 0.78125), (8, 0.25), (16, 0.78125)])
    lanes, skipped = aw.fl_lanes(repaired, _recs(), aux_env={}, insert_tracks={}, imported=imported)
    vol = [l for l in lanes if l["ctl"] == aw.CTL_VOLUME]
    assert len(vol) == 1 and not skipped
    base = 20 * math.log10(static)
    assert [v for _, v in vol[0]["points"]] == [fader_byte(base), fader_byte(base + 20 * math.log10(curve(0.25) / curve(0.78125))),
                                                fader_byte(base)]


def test_channel_volume_baked_into_audio_still_moves_from_its_own_level(tmp_path):
    """KNOWN-BUGS 19: audio tracks have FL's channel volume baked in and a 0 dB fader; the lane moves from 0 dB."""
    imported = _dawproject(tmp_path / "imported.dawproject", 0.5 ** 1.5, [(0, 0.5), (4, 1.0)])
    repaired = _dawproject(tmp_path / "repaired.dawproject", 1.0, [(0, 0.5), (4, 1.0)])
    lanes, _ = aw.fl_lanes(repaired, _recs(), aux_env={}, insert_tracks={}, imported=imported)
    pts = [v for _, v in lanes[0]["points"]]
    assert pts == [fader_byte(0.0), fader_byte(20 * math.log10(curve(1.0) / curve(0.5)))]


def test_channel_pan_lane(tmp_path):
    p = _dawproject(tmp_path / "r.dawproject", 0.69, [(0, 0.5), (8, 0.0), (12, 1.0)], what="pan")
    lanes, _ = aw.fl_lanes(p, _recs(), aux_env={}, insert_tracks={}, imported=p)
    assert [(l["ctl"], [v for _, v in l["points"]]) for l in lanes] == [(aw.CTL_PAN, [64, 0, 127])]


def test_lane_written_into_logic_project(tmp_path):
    imported = _dawproject(tmp_path / "imported.dawproject", 0.69, [(0, 0.78125), (8, 0.25)])
    lanes, _ = aw.fl_lanes(imported, _recs(), aux_env={}, insert_tracks={}, imported=imported)
    src = tmp_path / "a.logicx"
    (src / "Alternatives/000").mkdir(parents=True)
    (src / "Alternatives/000/ProjectData").write_bytes((CAPS / "CAP-L4.ProjectData").read_bytes())
    lines = aw.write_automation(src, tmp_path / "b.logicx", lanes)
    assert any("automation points" in l for l in lines)
    recs = records((tmp_path / "b.logicx/Alternatives/000/ProjectData").read_bytes())
    env = aw.env_ids_by_name(recs)["Vox A"][0]
    s = recs[aw.automation_lists(recs)[env] + 2]
    n = struct.unpack_from("<H", s, 0x1C)[0]
    vals = [s[0x24 + k + 11] for k in range(0, n - 16, 16)]
    assert vals == [p for _, p in lanes[0]["points"]]


def test_automation_runs_without_buses():
    """KNOWN-BUGS 34: the automation step must not sit inside the 'if bus_plan and bus_info' block again."""
    src = (ROOT / "test_fl_project.py").read_text()
    line = next(l for l in src.splitlines() if "auto_lines, auto_skipped" in l and "= [], []" in l)
    assert line.startswith("        auto_lines") and not line.startswith("         "), line
    assert "aux_env=(bus_info or {})" in src


def test_fl26_playlist_records_are_88_bytes():
    """KNOWN-BUGS 35: FL Studio 2026 (version 26) writes 88-byte playlist clip records."""
    from objects.file_proj._flp.arrangement import flp_arrangement_clip as clip
    assert clip.record_size([26, 1, 7]) == 88
    assert clip.record_size([25, 2, 3]) == 80
    assert clip.record_size([21, 0, 0]) == 60


def test_plugin_knob_lanes_are_named_in_the_report(tmp_path):
    """KNOWN-BUGS 36 (stage 1): FL plugin-knob automation is identified (plugin, parameter number and name, strip)."""
    xml = (
        '<Project version="1.0"><Structure>'
        '<Track contentType="notes" id="track__FLInst0" name="Vox A"><Channel>'
        '<Volume id="track__FLInst0__param__vol" value="0.69"/>'
        '<Devices><Vst3Plugin id="plugin__FLPlug_F_1_0" deviceName="Pro-Q 3" name="Pro-Q 3">'
        '<RealParameter id="plugin__FLPlug_F_1_0__param__ext_param_17" parameterID="17" name="Band 1 Frequency"/>'
        '</Vst3Plugin></Devices></Channel></Track></Structure><Arrangement><Lanes>'
        '<Points><Target parameter="plugin__FLPlug_F_1_0__param__ext_param_17"/>'
        '<RealPoint time="0" value="0.2"/><RealPoint time="4" value="0.8"/></Points>'
        '</Lanes></Arrangement></Project>'
    )
    p = tmp_path / "k.dawproject"
    with zipfile.ZipFile(p, "w") as z:
        z.writestr("project.xml", xml)
    import xml.etree.ElementTree as ET
    knobs = aw.plugin_knob_lanes(ET.fromstring(xml))
    assert knobs == [{"param_id": "plugin__FLPlug_F_1_0__param__ext_param_17", "plugin": "Pro-Q 3", "index": 17,
                      "param_name": "Band 1 Frequency", "strip": "Vox A", "format": "VST3",
                      "points": [(0.0, 0.2), (4.0, 0.8)]}]
    lanes, skipped = aw.fl_lanes(p, _recs(), aux_env={}, insert_tracks={}, imported=p)
    assert lanes == []
    assert skipped == ['Plugin knob: Pro-Q 3 (VST3) parameter 17 "Band 1 Frequency" on "Vox A", 2 points '
                       '(plugin automation comes in a later version)']


def test_fl_audio_channel_volume_law():
    """KNOWN-BUGS 38: FL plays an audio clip at the default channel volume (78.125 %) at unity (ML Studio measured
    curve (11^x - 1)/10, relative to the default)."""
    assert abs(fl_audio_channel_gain(0.78125) - 1.0) < 1e-12
    assert abs(20 * math.log10(fl_audio_channel_gain(1.0)) - 5.18) < 0.01
    assert abs(20 * math.log10(fl_audio_channel_gain(0.1367)) + 23.05) < 0.02


def test_mvmeter2_pregain_is_read_from_the_fl_state():
    """KNOWN-BUGS 37: mvMeter2's PreGain is a gain stage, not just a meter."""
    st = (b"RIFF....TPCMTPCS<?xml version=\"1.0\" ?><PresetXMLTree><PluginName>mvMeter2</PluginName>"
          b'<Param name="PreGain Left" val="24.889830" /><Param name="PreGain Right" val="24.889830" />')
    assert abs(mvmeter_pregain_db(st) - 24.88983) < 1e-6
    unlinked = st.replace(b'Right" val="24.889830"', b'Right" val="0.000000"')
    assert abs(mvmeter_pregain_db(unlinked) - 20 * math.log10((10 ** (24.88983 / 20) + 1) / 2)) < 1e-6
    assert mvmeter_pregain_db(b"FabFilter Pro-Q state") is None
