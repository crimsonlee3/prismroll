"""KNOWN-BUGS 39: FL automation clips read from the FLP; slot mix knobs and plug-in knobs -> Logic plug-in lanes."""
import struct
import sys
from pathlib import Path
from types import SimpleNamespace as NS

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / "DawVert")]
FIX = ROOT.parent / "fixtures" / "logic-11-routing-captures-2026-11-02"

import automation_writer as aw  # noqa: E402
import fl_automation as fa  # noqa: E402
from au_params import find_mix, find_named  # noqa: E402

# records that may differ from Logic's own save: counters / selection (gnoS, karT, qSvE 212/5412), the plug-in's
# saved state (Logic stores the automated value as the knob's current value) and one display float of the lane
ALLOWED = {b"gnoS", b"karT", b"qSvE", b"UCuA", b"vEuA"}


def _only_allowed(diffs):
    bad = [d for d in diffs if eval(d.split(" ", 2)[1]) not in ALLOWED or d.startswith("record count")]
    assert not bad, bad
    for d in diffs:  # the lane record may differ only in its +0x30 display value
        if "b'vEuA'" in d:
            assert d.endswith("['0x30', '0x31']"), d


def test_plugin_lane_rebuilds_logic_channel_eq_capture():
    _only_allowed(aw.check_plugin_against_capture(FIX))


def test_plugin_lane_rebuilds_logic_pro_q3_capture():
    _only_allowed(aw.check_plugin_against_capture(FIX, "CAP-L11", "CAP-L12", 3, 315, 0x41612088))


def test_plugin_event_layout():
    e = aw._plugin_event(0, 0x4AE087B9, 2, 32)
    assert e == bytes.fromhex("5100008000960000b987e04a20000000")  # CAP-L10, second event
    assert aw.plugin_type(3) == 0x52 and aw.plugin_value(1.0) == (1 << 31) - 1 and aw.plugin_value(0) == 0


def _project(points, items, remote):
    chan = NS(name="HalfTime-64bit - Mix level", autopoints=NS(points=[NS(pos=p, val=v, type=k) for p, v, k in points]))
    return NS(ppq=96, channels={37: chan}, remote_assoc={37: [NS(autoloc=NS(loc=remote))]},
              arrangements=[NS(items=[NS(itemindex=37, patternbase=20480, position=p * 96, length=l * 96,
                                         startoffset=o * 0.008, flags=f) for p, l, o, f in items])])


def test_clip_pieces_follow_fl_playlist():
    # Sad Boi's Halftime clip: 0 until beat 256, ramp to 1 at 272, chopped into three playlist pieces
    p = _project([(0, 0, 0), (256, 0, 0), (16, 1, 0), (132, 1, 0)],
                 [(0, 256, 0, 0x40), (256, 32, 256, 0x40), (288, 112, 288, 0x40)], ["fx", 2, "slot", 3, "wet"])
    [c] = fa.read_clips(p)
    assert c["loc"] == ["fx", 2, "slot", 3, "wet"] and c["placements"] == 3
    v = dict((round(t, 2), round(x, 3)) for t, x in c["points"])
    assert v[0.0] == 0 and v[256.0] == 0 and v[272.0] == 1.0


def test_muted_and_unused_clips_are_ignored():
    p = _project([(0, 1, 0)], [(0, 16, 0, 0x1040)], ["fx", 2, "slot", 3, "wet"])
    assert fa.read_clips(p) == []


def test_param_name_from_clip_name():
    assert fa.param_name_from_clip("OneKnob Filter Stereo - Pre Master - Filter #2") == "Filter"
    assert fa.param_name_from_clip("Mix level") == ""


def test_au_parameter_matching():
    ps = [{"id": 0, "name": "Speed"}, {"id": 7, "name": "Dry/Wet"}, {"id": 9, "name": "Filter Freq"}]
    assert find_mix(ps)["id"] == 7
    assert find_named(ps, "Filter")[0]["id"] == 9
    assert find_named(ps, "Resonance")[0] is None


def test_plugin_lanes_follow_mix_knob_and_static_mix():
    uuid = b"S" * 16
    recs = [bytearray(b"ivnE" + b"\0" * 6 + struct.pack("<H", 188) + b"\0" * 20 + uuid)]
    placements = {("e", 2, 3): {"strip_uuid": uuid, "slot": 3, "au": {"name": "Cableguys: HalfTime"}, "track": "Aux 2"},
                  ("e", 68, 2): {"strip_uuid": uuid, "slot": 2, "au": {"name": "Eventide: Instant Flanger"}, "track": "Aux 2"}}
    clips = [{"loc": ["fx", 2, "slot", 3, "wet"], "name": "HalfTime - Mix level", "points": [(0.0, 0.0), (272.0, 1.0)]}]
    plugs = [{"location": "effect", "source_mixer": 68, "source_slot": 2, "slot_wet": 37}]
    fake = {"Cableguys: HalfTime": [{"id": 7, "name": "Mix"}], "Eventide: Instant Flanger": [{"id": 4, "name": "Mix"}]}
    lanes, done, todo = aw.plugin_lanes(clips, placements, recs, plugs, params_for=lambda au: (fake[au["name"]], "test"))
    assert not todo and len(lanes) == 2
    ht = next(l for l in lanes if l["param"] == 7)
    assert ht["env"] == 188 and ht["slot"] == 3 and ht["points"][-1] == (272.0, (1 << 31) - 1)
    fl = next(l for l in lanes if l["param"] == 4)
    assert fl["static"] and fl["points"] == [(0.0, aw.plugin_value(0.37))]


def test_flp_volume_lanes_use_dawvert_scale():
    [(par, pts)] = aw.flp_volume_pan([{"loc": ["fx", 63, "param", "vol"], "points": [(0.0, 0.0), (288.0, 0.8)]}])
    assert par == "group__fxrack_63__param__vol" and pts[-1] == (288.0, 1.0)


def test_mixer_order_follows_fl_inserts():
    """KNOWN-BUGS 40: tracks at their FL insert, the bus right after its feeders, FL-master tracks first."""
    from mixer_order import fl_sort_key
    rows = [("808", fl_sort_key(0, aux_insert=None, track_insert=36)),
            ("Lead", fl_sort_key(1, aux_insert=None, track_insert=49)),
            ("Riser", fl_sort_key(2, aux_insert=None, track_insert=0)),
            ("Bus 808", fl_sort_key(3, aux_insert=36, track_insert=None)),
            ("PRINT", fl_sort_key(4, aux_insert=1, track_insert=None))]
    assert [n for n, k in sorted(rows, key=lambda r: r[1])] == ["Riser", "PRINT", "808", "Bus 808", "Lead"]
