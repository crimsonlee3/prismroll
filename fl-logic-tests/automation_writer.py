"""Track / aux volume and pan automation into a Logic project (KNOWN-BUGS 30).

Layout learned from CAP-L4 -> CAP-L5 (Logic 11, one volume point drawn on track "Vox A"):
  * Every mixer object (ivnE, id at +0x0a) owns an "Automation" sequence trio: qeSM (345 bytes, own id at +0x0a,
    environment object id at +0x10e) + karT (36) + qSvE (event list, same id at +0x0a).
  * qSvE: 0x24-byte header, u16 at +0x1c = number of event bytes, then 16-byte events and a 16-byte end marker
    (f1 00 00 00 ff ff ff 3f 0...). Automation event: 50 00 00 00 | u32 position | 00 00 00 value | ctl 00 00 flag
    position = 38400 + ticks (960 per quarter note, bar 1 = 38400); ctl 7 = volume (value = Logic fader byte,
    0x5a = 0 dB), ctl 10 = pan (0..127, 64 = centre).
  * Logic also: sets qeSM +0xbd u16 = 0x0454, +0xc1 = 1, +0xee = the sequence id, +0x102 = 1 (automation shown);
    adds an 88-byte vEuA (lane) right after the object's ivnE; adds a gnoS class-0x17 table entry (next id, uuid).
check_against_capture() rebuilds CAP-L5 from CAP-L4 with this writer and compares.
"""
from __future__ import annotations

import os
import struct
import uuid
from pathlib import Path

from graft_quick_sampler import records

BAR1 = 38400
TICKS_PER_BEAT = 960
CTL_VOLUME, CTL_PAN = 7, 10
END = bytes.fromhex("f1000000ffffff3f0000000000000000")
_PLUGIN_LANE = bytes.fromhex(  # vEuA from CAP-L10 (Channel EQ "Master Gain" lane of Vox A, KNOWN-BUGS 36)
    "76457541010000000000ffffffff51000000200000000200000002003400000000000000ffffff7f000000000000007f50ff7f3f0000"
    "00000000000000000000ffffff3f0000000000000000ffffff7f03000000b987e04a")
PLUGIN_FLAG = 0x80
U31 = 1 << 31


def plugin_value(norm: float) -> int:
    """Logic's stored plug-in automation value: the AU parameter normalized 0..1 x 2^31 (KNOWN-BUGS 36; hypothesis
    fits CAP-L10 and CAP-L12 within ~1 %, to be confirmed with a two-value capture)."""
    return max(0, min(U31 - 1, int(round(float(norm) * U31))))


def plugin_type(slot: int) -> int:
    """Event / lane type byte for the plug-in in strip slot `slot` (au_loader numbering: audio-track FX 1 = 2,
    instrument = 2, instrument-track FX 1 = 3): CAP-L10 Channel EQ slot 2 -> 0x51, CAP-L12 Pro-Q 3 slot 3 -> 0x52."""
    return 0x4F + int(slot)


_LANE = bytes.fromhex(  # vEuA from CAP-L5 (volume lane of Vox A)
    "76457541010000000000ffffffff500000000700000002000000020034000000000000000000005a000000000000007f0000005a00"
    "0000000000000000000000ffffff3f0000000000000000ffffff7f030000000000005a")


def _tag(r) -> bytes:
    return bytes(r[:4])


def _u32(r, o) -> int:
    return struct.unpack_from("<I", r, o)[0]


def automation_lists(recs) -> dict[int, int]:
    """{environment object id: index of its qeSM 'Automation' record}"""
    out = {}
    for i in range(len(recs) - 2):
        r = recs[i]
        if _tag(r) == b"qeSM" and len(r) == 345 and _tag(recs[i + 1]) == b"karT" and _tag(recs[i + 2]) == b"qSvE" \
                and b"Automation" in bytes(r[0x24:0x60]):
            out.setdefault(_u32(r, 0x10E), i)
    return out


def env_ids_by_name(recs) -> dict[str, list[int]]:
    """Mixer object names (as shown in Logic's mixer) -> ivnE ids (name: u16 length at +0xc2, text at +0xc4)."""
    out: dict[str, list[int]] = {}
    for r in recs:
        if _tag(r) == b"ivnE" and len(r) > 0xC4:
            n = struct.unpack_from("<H", r, 0xC2)[0]
            if 0 < n <= 200 and 0xC4 + n <= len(r):
                name = bytes(r[0xC4:0xC4 + n]).decode("utf-8", "replace").strip()
                out.setdefault(name, []).append(struct.unpack_from("<H", r, 0x0A)[0])
    return out


def _project_xml(path):
    import zipfile
    import xml.etree.ElementTree as ET
    return ET.fromstring(zipfile.ZipFile(path).read("project.xml"))


def _static_volumes(root) -> dict[str, float]:
    """{parameter id 'track__X__param__vol' / 'group__fxrack_N__param__vol': linear value} of a DAWproject."""
    return {v.get("id"): float(v.get("value")) for v in root.iter("Volume")
            if v.get("id") and v.get("value") is not None}


def _interp(points, t):
    """Value of a linear lane at time t (held before the first and after the last point)."""
    if t <= points[0][0]:
        return points[0][1]
    for (t0, v0), (t1, v1) in zip(points, points[1:]):
        if t0 <= t <= t1:
            return v0 if t1 == t0 else v0 + (v1 - v0) * (t - t0) / (t1 - t0)
    return points[-1][1]


def plugin_knob_lanes(root) -> list[dict]:
    """FL plugin-knob automation in a DAWproject (DawVert: 'plugin__<id>__param__ext_param_<n>') ->
    [{'param_id', 'plugin', 'index', 'param_name', 'strip', 'format', 'points': [(beats, 0..1)]}].
    `index` is the plugin's own parameter number as FL saved it (VST2 index / VST3 parameter id); the Logic side
    (AU parameter id, KNOWN-BUGS 36) is mapped by name once a Logic capture shows the event layout."""
    import re
    owners: dict[str, tuple[str, str, str]] = {}  # device id -> (plugin name, strip name, format)
    params: dict[str, str] = {}
    for tr in root.iter("Track"):
        for dev in tr.iter():
            if dev.get("id", "").startswith("plugin__") and "__param__" not in dev.get("id", "") \
                    and dev.tag not in ("RealParameter", "BoolParameter", "Enabled"):
                fmt = {"Vst2Plugin": "VST2", "Vst3Plugin": "VST3", "ClapPlugin": "CLAP", "AuPlugin": "AU"}.get(dev.tag, dev.tag)
                owners[dev.get("id")] = (dev.get("deviceName") or dev.get("name") or "?", (tr.get("name") or "").strip(), fmt)
    for rp in root.iter("RealParameter"):
        if rp.get("id"):
            params[rp.get("id")] = rp.get("name") or ""
    out = []
    for pts in root.iter("Points"):
        tgt = pts.find("Target")
        par = tgt.get("parameter", "") if tgt is not None else ""
        m = re.match(r"(plugin__.+)__param__ext_param_(\d+)$", par)
        if not m:
            continue
        name, strip, fmt = owners.get(m.group(1), ("?", "?", "?"))
        out.append({"param_id": par, "plugin": name, "index": int(m.group(2)), "param_name": params.get(par, ""),
                    "strip": strip, "format": fmt,
                    "points": sorted((float(p.get("time")), float(p.get("value"))) for p in pts.findall("RealPoint")
                                     if p.get("time") is not None and p.get("value") is not None)})
    return out


def fl_lanes(dawproject: Path, recs, *, aux_env: dict[int, int], insert_tracks: dict[int, list[str]],
             imported: Path | None = None, extra: list[tuple[str, list]] | None = None):
    """FL volume/pan automation -> (lanes, skipped labels).

    * Mixer insert N ('group__fxrack_N__param__vol|pan', volume value = FL fader position, gain = v**2 ->
      40 log10 dB; pan -1..1): to its Logic aux (aux_env[N]) as an absolute curve, or - for an instrument's own
      insert - to the tracks fed by it, RELATIVE to the track's fader (KNOWN-BUGS 34: the track fader can also
      carry the channel volume).
    * Channel rack ('track__<id>__param__vol|pan', volume value = FL knob 0..1, gain = v**1.5 -> 30 log10 dB, pan 0..1
      with 0.5 = centre): to the Logic strip named like the DAWproject track, volume RELATIVE to the strip's fader:
      Logic dB(t) = fader dB + 20 log10(curve(v(t)) / curve(v_static)), curve = FL's (11^x - 1)/10 (KNOWN-BUGS 38). Works whether FL's channel volume sits on the Logic fader
      (instrument tracks) or is baked into the audio (KNOWN-BUGS 19): both hold v_static, and the curve moves from it.
    Several volume lanes on one strip (channel + insert) are added in dB at every point of either lane.
    `imported` (DawVert's own DAWproject before repairs) gives FL's static knob/fader values; without it the
    statics fall back to the repaired file."""
    import math
    import re
    from bus_writer import fader_byte
    root = _project_xml(dawproject)
    fader_now = _static_volumes(root)
    fl_static = _static_volumes(_project_xml(imported)) if imported and Path(imported).exists() else fader_now
    track_name = {t.get("id"): (t.get("name") or "").strip() for t in root.iter("Track")}
    names = env_ids_by_name(recs)
    def base(n):
        return re.sub(r"\s*#\d+$", "", n).strip()
    def envs_named(nm):
        return [e for n, ids in names.items() for e in ids if base(n) == base(nm)]
    lanes, skipped = [], []
    knobs = plugin_knob_lanes(root)
    knob_ids = {k["param_id"] for k in knobs}
    for k in knobs:
        pname = f' "{k['param_name']}"' if k["param_name"] else ""
        skipped.append(f'Plugin knob: {k["plugin"]} ({k["format"]}) parameter {k["index"]}{pname} on "{k["strip"]}", '
                       f'{len(k["points"])} points (plugin automation comes in a later version)')
    vol_parts: dict[int, dict] = {}  # env -> {"base_db": float, "parts": [(label, [(t, delta_db)])]}
    found = []
    for pts in root.iter("Points"):
        tgt = pts.find("Target")
        par = tgt.get("parameter", "") if tgt is not None else ""
        found.append((par, [(float(p.get("time")), float(p.get("value"))) for p in pts.findall("RealPoint")
                            if p.get("time") is not None and p.get("value") is not None]))
    have = {par for par, raw in found if raw}
    # lanes read straight from the FLP (fl_automation, KNOWN-BUGS 39) that DawVert dropped
    found += [(par, raw) for par, raw in (extra or []) if par not in have]
    for par, raw in found:
        m = re.match(r"(.+)__param__(vol|pan)$", par)
        if not m or not raw:
            if par and raw and par not in knob_ids:
                skipped.append(par)
            continue
        raw.sort()
        owner, what = m.groups()
        g = re.match(r"group__fxrack_(\d+)$", owner)
        if g:
            ins = int(g.group(1))
            if ins in aux_env:  # the insert is its own Logic aux: its fader is the FL insert fader
                envs, label = [aux_env[ins]], f"FL Insert {ins} {'volume' if what == 'vol' else 'pan'}"
                if what == "vol":
                    vals = [(t, fader_byte(40 * math.log10(v)) if v > 0 else 0) for t, v in raw]
                    lanes += [{"env": e, "ctl": CTL_VOLUME, "points": vals, "label": label} for e in envs]
                else:
                    bip = min(v for _, v in raw) < 0
                    vals = [(t, max(0, min(127, round(64 + v * 63.5) if bip else round(v * 127)))) for t, v in raw]
                    lanes += [{"env": e, "ctl": CTL_PAN, "points": vals, "label": label} for e in envs]
                continue
            envs = [e for nm in insert_tracks.get(ins, []) for e in envs_named(nm)]
            label = f"FL Insert {ins} {'volume' if what == 'vol' else 'pan'}"
            if not envs:
                skipped.append(label + " (no Logic strip for this insert)")
                continue
            if what == "pan":
                bip = min(v for _, v in raw) < 0
                vals = [(t, max(0, min(127, round(64 + v * 63.5) if bip else round(v * 127)))) for t, v in raw]
                lanes += [{"env": e, "ctl": CTL_PAN, "points": vals, "label": label} for e in envs]
                continue
            st = fl_static.get(f"{owner}__param__vol")
            v_static = math.sqrt(st) if st else None
            if not v_static:
                skipped.append(label + " (FL insert fader at -inf or unknown: no level to move from)")
                continue
            deltas = [(t, 40 * math.log10(v / v_static) if v > 0 else -200.0) for t, v in raw]
            for e, nm in ((e, nm) for nm in insert_tracks.get(ins, []) for e in envs_named(nm)):
                tid = next((k for k, n in track_name.items() if base(n) == base(nm)), None)
                fv = fader_now.get(f"{tid}__param__vol") if tid else None
                vp = vol_parts.setdefault(e, {"base_db": 20 * math.log10(fv) if fv else 0.0, "parts": []})
                vp["parts"].append((label + f" (on track {nm})", deltas))
            continue
        if not owner.startswith("track__"):
            skipped.append(f"{owner} {what}")
            continue
        nm = track_name.get(owner, "")
        envs = envs_named(nm) if nm else []
        label = f"FL channel \"{nm or owner}\" {'volume' if what == 'vol' else 'pan'}"
        if not envs:
            skipped.append(label + " (no Logic strip with this name)")
            continue
        if what == "pan":  # FL channel pan 0..1 (0.5 centre) -> Logic pan byte
            vals = [(t, max(0, min(127, round(v * 127)))) for t, v in raw]
            lanes += [{"env": e, "ctl": CTL_PAN, "points": vals, "label": label} for e in envs]
            continue
        st = fl_static.get(f"{owner}__param__vol")
        v_static = st ** (2 / 3) if st else None
        if not v_static:
            skipped.append(label + " (FL channel volume at 0 or unknown: no level to move from)")
            continue
        fv = fader_now.get(f"{owner}__param__vol")
        from guarded_source_adapter import fl_volume_curve as _curve
        deltas = [(t, 20 * math.log10(_curve(v) / _curve(v_static)) if v > 0 else -200.0) for t, v in raw]
        for e in envs:
            vp = vol_parts.setdefault(e, {"base_db": 20 * math.log10(fv) if fv else 0.0, "parts": []})
            vp["parts"].append((label, deltas))
    for e, vp in vol_parts.items():
        times = sorted({t for _, d in vp["parts"] for t, _ in d})
        pts = []
        for t in times:
            db = vp["base_db"] + sum(_interp(d, t) for _, d in vp["parts"])
            pts.append((t, fader_byte(db) if db > -96 else 0))
        lanes.append({"env": e, "ctl": CTL_VOLUME, "points": pts,
                      "label": " + ".join(l for l, _ in vp["parts"]) + f" (relative to the {vp['base_db']:+.1f} dB fader)"})
    # one pan lane per strip: FL's channel pan and insert pan do not add up like volume, so keep the first and say so
    out, pan_seen = [], {}
    for lane in lanes:
        if lane["ctl"] == CTL_PAN:
            if lane["env"] in pan_seen:
                skipped.append(f"{lane['label']} (strip already has {pan_seen[lane['env']]} - only one pan curve per strip)")
                continue
            pan_seen[lane["env"]] = lane["label"]
        out.append(lane)
    return out, skipped


def _event(pos_ticks: int, value: int, ctl: int, flag: int = 0) -> bytes:
    return struct.pack("<II", 0x50, BAR1 + max(0, int(round(pos_ticks)))) + bytes([0, 0, 0, value & 0xFF, ctl, 0, 0, flag])


def _plugin_event(pos_ticks: int, value: int, slot: int, param: int, absolute: bool = False) -> bytes:
    pos = int(pos_ticks) if absolute else BAR1 + max(0, int(round(pos_ticks)))
    return struct.pack("<BBBBIII", plugin_type(slot), 0, 0, PLUGIN_FLAG, pos, value & 0xFFFFFFFF, int(param))


def _plugin_lane(slot: int, param: int, first_value: int) -> bytearray:
    lane = bytearray(_PLUGIN_LANE)
    lane[0x0E] = plugin_type(slot)
    struct.pack_into("<I", lane, 0x12, int(param))
    struct.pack_into("<I", lane, 0x54, first_value & 0xFFFFFFFF)
    return lane


def write_automation(src: Path, dst: Path, lanes: list[dict]) -> list[str]:
    """lanes: [{'env': ivnE id, 'ctl': 7|10, 'points': [(beats, value byte), ...], 'label': str}] -> report lines.
    Plug-in lanes (KNOWN-BUGS 36/39): {'env', 'kind': 'plugin', 'slot': au_loader slot, 'param': AU parameter id,
    'strip_uuid': the strip's 16-byte uuid, 'points': [(beats, Logic value u32)], 'label'}.
    Lanes whose object has no automation list are reported, not written."""
    if dst.exists():
        raise FileExistsError(dst)
    data = (src / "Alternatives/000/ProjectData").read_bytes()
    recs, header = records(data), data[:24]
    lists = automation_lists(recs)
    report, by_env = [], {}
    for lane in lanes:
        if lane["env"] not in lists:
            report.append(f"NOT WRITTEN (no automation list in the Logic template): {lane['label']}")
            continue
        by_env.setdefault(lane["env"], []).append(lane)
    lane_after = {}
    plugin_marks: list[dict] = []
    for env, ls in by_env.items():
        qi = lists[env]
        q, s = bytearray(recs[qi]), bytearray(recs[qi + 2])
        n = struct.unpack_from("<H", s, 0x1C)[0]
        old = bytes(s[0x24:0x24 + n])
        if old[-16:] != END or len(old) % 16:
            report.append(f"NOT WRITTEN (unexpected event list): {', '.join(l['label'] for l in ls)}")
            continue
        events = [old[k:k + 16] for k in range(0, len(old) - 16, 16)]
        for lane in ls:
            if lane.get("kind") == "plugin":
                pts = sorted(lane["points"])
                seen = {}
                for beats, val in pts:
                    seen[max(0, int(round(beats * TICKS_PER_BEAT)))] = val
                if 0 not in seen:  # the value before the first FL point is the first point's value
                    seen[0] = seen[min(seen)]
                first = seen[0]
                # Logic writes the lane's start value one tick before bar 1 as well (CAP-L10 / CAP-L12)
                events.append(_plugin_event(BAR1 - 1, first, lane["slot"], lane["param"], absolute=True))
                events += [_plugin_event(t, v, lane["slot"], lane["param"]) for t, v in sorted(seen.items())]
                report.append(f"{lane['label']}: {len(seen)} automation points")
                plugin_marks.append(lane)
                continue
            pts = sorted(lane["points"])
            ticks0 = [p for p in pts if p[0] > 0]
            if not pts or pts[0][0] > 0:  # Logic starts every lane with a point at bar 1
                pts = [(0.0, (pts[0][1] if pts else 0x5A))] + pts
            seen = {}
            for beats, val in pts:
                seen[int(round(beats * TICKS_PER_BEAT))] = val
            events += [_event(t, v, lane["ctl"]) for t, v in sorted(seen.items())]
            report.append(f"{lane['label']}: {len(seen)} automation points")
            del ticks0
        events.sort(key=lambda e: (_u32(e, 4), e[12]))
        body = b"".join(events) + END
        s = s[:0x24] + body + s[0x24 + n:]
        struct.pack_into("<H", s, 0x1C, len(body))
        struct.pack_into("<H", q, 0xBD, 0x0454)
        q[0xC1] = 1
        struct.pack_into("<I", q, 0xEE, _u32(q, 0x0A))
        q[0x102] = 1
        recs[qi], recs[qi + 2] = q, s
        first = ls[0]
        lane_after[env] = (_plugin_lane(first["slot"], first["param"], plugin_value(0) if not first["points"] else
                                        sorted(first["points"])[0][1]) if first.get("kind") == "plugin" else bytearray(_LANE))
    # the plug-in record itself is flagged "has automation" (UCuA +0xbb bit 0x10, CAP-L10 / CAP-L12)
    for lane in plugin_marks:
        su = lane.get("strip_uuid")
        strip_k = next((_u32(r, 12) for r in recs if _tag(r) == b"OCuA" and su and bytes(r[-16:]) == su), None)
        if strip_k is None:
            continue
        for i, r in enumerate(recs):
            if _tag(r) == b"UCuA" and len(r) > 0xBB and _u32(r, 12) == strip_k and _u32(r, 16) == int(lane["slot"]) << 16:
                rr = bytearray(r)
                rr[0xBB] |= 0x10
                recs[i] = rr
    # lane records after each object's ivnE (only one per object; Logic shows the first written lane)
    out_recs = []
    for r in recs:
        out_recs.append(r)
        if _tag(r) == b"ivnE" and len(r) > 0x0C:
            lane = lane_after.pop(struct.unpack_from("<H", r, 0x0A)[0], None)
            if lane is not None:
                out_recs.append(lane)
    recs = out_recs
    if any(l.get("kind") != "plugin" for ls in by_env.values() for l in ls):  # CAP-L10: none for plug-in lanes
        g = bytearray(recs[0])
        ids = [(_u32(g, o + 4), o) for o in range(0x24, len(g) - 24, 4) if _u32(g, o) == 0x17 and (o - 0x24) % 4 == 0
               and _u32(g, o + 4) % 4 == 0 and _u32(g, o + 4) < 0x100000]
        run = []
        for idv, o in ids:  # the class-0x17 table: entries every 24 bytes with ids 0, 4, 8, ...
            if not run or (o == run[-1][1] + 24 and idv == run[-1][0] + 4):
                run.append((idv, o))
            elif len(run) < 8:
                run = [(idv, o)]
        if len(run) >= 8:
            at = run[-1][1] + 24
            g[at:at] = struct.pack("<II", 0x17, run[-1][0] + 4) + uuid.uuid1().bytes
            struct.pack_into("<I", g, 0x1C, len(g) - 36)
            recs[0] = g
    out = bytearray(header) + b"".join(bytes(r) for r in recs)
    struct.pack_into("<I", out, 0x10, len(out) - 24)
    import shutil
    shutil.copytree(src, dst)
    (dst / "Alternatives/000/ProjectData").write_bytes(bytes(out))
    return report


def check_against_capture(fixtures: Path) -> list[str]:
    """Rebuild CAP-L5 from CAP-L4 (Vox A volume, points at bar 1 and position 58160) and list differing records."""
    import tempfile
    a = (fixtures / "CAP-L4.ProjectData").read_bytes()
    want = records((fixtures / "CAP-L5.ProjectData").read_bytes())
    with tempfile.TemporaryDirectory() as t:
        src = Path(t) / "a.logicx"
        (src / "Alternatives/000").mkdir(parents=True)
        (src / "Alternatives/000/ProjectData").write_bytes(a)
        recs = records(a)
        lists = automation_lists(recs)
        env = next(e for e, i in lists.items() if _u32(recs[i], 0x0A) == 0x18)
        write_automation(src, Path(t) / "b.logicx", [{"env": env, "ctl": CTL_VOLUME, "label": "Vox A volume",
                                                      "points": [(0.0, 0x5A), ((58160 - BAR1) / TICKS_PER_BEAT, 0x5A)]}])
        got = records((Path(t) / "b.logicx/Alternatives/000/ProjectData").read_bytes())
    diffs = []
    for i, (x, y) in enumerate(zip(got, want)):
        if bytes(x) != bytes(y):
            diffs.append(f"{i} {bytes(x[:4])} {len(x)}/{len(y)} " +
                         str([hex(k) for k in range(min(len(x), len(y))) if x[k] != y[k]][:8]))
    if len(got) != len(want):
        diffs.append(f"record count {len(got)} vs {len(want)}")
    return diffs


def check_plugin_against_capture(fixtures: Path, base: str = "CAP-L9", want_name: str = "CAP-L10",
                                 slot: int = 2, param: int = 32, value: int = 0x4AE087B9) -> list[str]:
    """Rebuild CAP-L10 (Channel EQ Master Gain on Vox A, slot 2, id 32) from CAP-L9 - or CAP-L12 (Pro-Q 3 Output
    Level, slot 3, id 315, value 0x41612088) from CAP-L11 - with write_automation and list differing records.
    Expected left-overs: selection / edit counters and the plug-in's own saved state (Logic also stores the
    automated value as the knob's current value)."""
    import tempfile
    a = (fixtures / f"{base}.ProjectData").read_bytes()
    want = records((fixtures / f"{want_name}.ProjectData").read_bytes())
    recs = records(a)
    lists = automation_lists(recs)
    env = next(e for e, i in lists.items() if _u32(recs[i], 0x0A) == 0x18)  # Vox A's automation sequence
    # Logic's own saves link strips by position, not uuid: take the strip of the (only) plug-in in that slot
    plug_k = next(_u32(r, 12) for r in recs if _tag(r) == b"UCuA" and len(r) > 0xBB and _u32(r, 16) == slot << 16
                  and _u32(r, 0x28) != 0)
    strip_uuid = next(bytes(r[-16:]) for r in recs if _tag(r) == b"OCuA" and _u32(r, 12) == plug_k)
    with tempfile.TemporaryDirectory() as t:
        src = Path(t) / "a.logicx"
        (src / "Alternatives/000").mkdir(parents=True)
        (src / "Alternatives/000/ProjectData").write_bytes(a)
        write_automation(src, Path(t) / "b.logicx", [{"env": env, "kind": "plugin", "slot": slot, "param": param,
                                                      "strip_uuid": strip_uuid, "points": [(0.0, value)],
                                                      "label": f"{want_name} check"}])
        got = records((Path(t) / "b.logicx/Alternatives/000/ProjectData").read_bytes())
    diffs = []
    for i, (x, y) in enumerate(zip(got, want)):
        if bytes(x) != bytes(y):
            diffs.append(f"{i} {bytes(x[:4])} {len(x)}/{len(y)} " +
                         str([hex(k) for k in range(min(len(x), len(y))) if x[k] != y[k]][:8]))
    if len(got) != len(want):
        diffs.append(f"record count {len(got)} vs {len(want)}")
    return diffs


def env_for_strip(recs, strip_uuid: bytes) -> int | None:
    """The mixer object (ivnE id) of a strip: daw2logic / bus_writer objects carry the strip uuid."""
    if not strip_uuid or not strip_uuid.strip(b"\0"):
        return None
    for r in recs:
        if _tag(r) == b"ivnE" and len(r) > 0x0C and strip_uuid in bytes(r):
            return struct.unpack_from("<H", r, 0x0A)[0]
    return None


def flp_volume_pan(clips: list[dict]) -> list[tuple[str, list]]:
    """FL insert fader / pan clips as DawVert-style (target, [(beats, value)]) for fl_lanes (KNOWN-BUGS 39):
    fader value x 1.25 (DawVert: 0..1.25, 1.0 = 0 dB), pan 1 - 2v (DawVert's +1..-1)."""
    out: dict[str, list] = {}
    for c in clips:
        loc = c["loc"]
        if len(loc) >= 4 and loc[0] == "fx" and loc[2] == "param" and loc[3] in ("vol", "pan"):
            par = f"group__fxrack_{loc[1]}__param__{loc[3]}"
            pts = [(t, v * 1.25) if loc[3] == "vol" else (t, 1 - 2 * v) for t, v in c["points"]]
            out.setdefault(par, []).extend(pts)
    return [(par, sorted(p)) for par, p in out.items()]


def plugin_lanes(clips: list[dict], placements: dict, recs, profile_plugins: list[dict], params_for=None):
    """FL slot mix knob / plug-in knob clips + static partial mix knobs -> plug-in lanes for write_automation
    (KNOWN-BUGS 39). -> (lanes, report lines, not-converted lines).

      * slot mix knob (FL 'wet', automated or set below 100 %): the plug-in's own Mix / Dry-Wet parameter follows
        FL's knob (a plug-in without one is reported);
      * plug-in knob: the AU parameter with the same name as in the FL clip name ('<plug-in> - <parameter>');
      * slot on/off switches and instrument channel knobs are reported (not written yet).
    Values: FL 0..1 = the plug-in's own normalized value -> Logic value (plugin_value)."""
    from fl_automation import slot_key, param_name_from_clip, describe
    if params_for is None:
        from au_params import params_for
    from au_params import find_mix, find_named
    lanes, done, todo = [], [], []
    groups: dict[tuple, dict] = {}
    for c in clips:
        loc = c["loc"]
        if len(loc) >= 4 and loc[0] == "fx" and loc[2] == "param" and loc[3] in ("vol", "pan"):
            continue  # fl_lanes
        g = groups.setdefault(tuple(loc), {"loc": loc, "names": [], "points": []})
        g["names"].append(c["name"])
        g["points"].extend(c["points"])
    wet_auto = {slot_key(g["loc"]) for g in groups.values() if len(g["loc"]) >= 5 and g["loc"][2] == "slot"
                and g["loc"][4] == "wet"}
    for plug in profile_plugins:  # static FL mix knob below 100 % -> constant lane on the plug-in's own mix
        w = plug.get("slot_wet")
        key = ("e", plug.get("source_mixer"), plug.get("source_slot"))
        if plug.get("location") == "effect" and w is not None and 0 < w < 100 and key not in wet_auto and key in placements:
            loc = ["fx", plug.get("source_mixer"), "slot", plug.get("source_slot"), "wet"]
            groups[tuple(loc)] = {"loc": loc, "names": [f"FL mix knob {w}%"], "points": [(0.0, w / 100.0)], "static": True}
    param_cache: dict[str, tuple] = {}
    for g in groups.values():
        loc, label_fl = g["loc"], " + ".join(dict.fromkeys(n for n in g["names"] if n)) or describe(g["loc"])
        key = slot_key(loc)
        where = describe(loc)
        if key is None:
            todo.append(f"{label_fl} ({where}) - this kind of FL automation is not converted yet")
            continue
        if len(loc) >= 5 and loc[2] == "slot" and loc[4] == "on":
            todo.append(f"{label_fl} ({where}) - FL slot on/off automation is not converted yet")
            continue
        pl = placements.get(key)
        if not pl:
            if max((v for _, v in g["points"]), default=0) <= 0:
                continue  # the clip keeps the knob at 0 the whole song: nothing to hear
            todo.append(f"{label_fl} ({where}) - that plug-in is not loaded in Logic")
            continue
        au = pl["au"]
        an = au.get("name") or "?"
        if an not in param_cache:
            param_cache[an] = params_for(au)
        params, why = param_cache[an]
        if not params:
            todo.append(f"{label_fl} ({where}) on {an} - its parameter list could not be read: {why}")
            continue
        if len(loc) >= 5 and loc[2] == "slot":
            target = find_mix(params)
            how = "its own Mix control stands in for FL's slot mix knob"
            if target is None:
                todo.append(f"{label_fl} ({where}) on {an} - the plug-in has no Mix / Dry-Wet control to stand in "
                            f"for FL's mix knob")
                continue
        else:
            fl_param = param_name_from_clip(g["names"][0]) if g["names"] else ""
            target, how = find_named(params, fl_param, int(loc[-1]) if str(loc[-1]).lstrip("-").isdigit() else None)
            if target is None:
                todo.append(f"{label_fl} ({where}) on {an} - {how}")
                continue
            how = f"FL '{fl_param}' -> AU '{target.get('name')}' ({how})"
        env = env_for_strip(recs, pl["strip_uuid"])
        if env is None:
            todo.append(f"{label_fl} ({where}) - no Logic mixer object for track {pl['track']}")
            continue
        pts = sorted(g["points"])
        lanes.append({"env": env, "kind": "plugin", "slot": pl["slot"], "param": int(target["id"]), "key": key,
                      "static": bool(g.get("static")),
                      "strip_uuid": pl["strip_uuid"], "points": [(t, plugin_value(v)) for t, v in pts],
                      "label": f"{pl['track']}: {an} '{target.get('name')}' <- {label_fl}"
                               + (" (static FL mix knob)" if g.get("static") else "") + f" [{how}]"})
        done.append(lanes[-1]["label"])
    return lanes, done, todo
