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


def fl_lanes(dawproject: Path, recs, *, aux_env: dict[int, int], insert_tracks: dict[int, list[str]]):
    """FL mixer-insert volume/pan automation (DawVert targets 'group__fxrack_N__param__vol|pan', value = FL fader
    position / 12800 for volume -> dB = 40 log10(v); pan -1..1) -> (lanes, skipped labels).
    Insert N goes to its Logic aux (aux_env[N]) or, for an instrument's own insert, to the tracks fed by it."""
    import math
    import re
    import zipfile
    import xml.etree.ElementTree as ET
    from bus_writer import fader_byte
    root = ET.fromstring(zipfile.ZipFile(dawproject).read("project.xml"))
    names = env_ids_by_name(recs)
    def base(n):
        return re.sub(r"\s*#\d+$", "", n).strip()
    lanes, skipped = [], []
    for pts in root.iter("Points"):
        tgt = pts.find("Target")
        par = tgt.get("parameter", "") if tgt is not None else ""
        m = re.match(r"(.+)__param__(vol|pan)$", par)
        raw = [(float(p.get("time")), float(p.get("value"))) for p in pts.findall("RealPoint")
               if p.get("time") is not None and p.get("value") is not None]
        if not m or not raw:
            if par and raw:
                skipped.append(par)
            continue
        owner, what = m.groups()
        g = re.match(r"group__fxrack_(\d+)$", owner)
        if not g:
            skipped.append(f"{owner} {what} (channel-level automation)")
            continue
        ins = int(g.group(1))
        if what == "vol":
            vals = [(t, fader_byte(40 * math.log10(v)) if v > 0 else 0) for t, v in raw]
            ctl, label = CTL_VOLUME, f"FL Insert {ins} volume"
        else:
            bip = min(v for _, v in raw) < 0
            vals = [(t, max(0, min(127, round(64 + v * 63.5) if bip else round(v * 127)))) for t, v in raw]
            ctl, label = CTL_PAN, f"FL Insert {ins} pan"
        envs = [aux_env[ins]] if ins in aux_env else \
            [e for n, ids in names.items() for e in ids if base(n) in insert_tracks.get(ins, [])]
        if not envs:
            skipped.append(label + " (no Logic strip for this insert)")
            continue
        for e in envs:
            lanes.append({"env": e, "ctl": ctl, "points": vals, "label": label})
    return lanes, skipped


def _event(pos_ticks: int, value: int, ctl: int, flag: int = 0) -> bytes:
    return struct.pack("<II", 0x50, BAR1 + max(0, int(round(pos_ticks)))) + bytes([0, 0, 0, value & 0xFF, ctl, 0, 0, flag])


def write_automation(src: Path, dst: Path, lanes: list[dict]) -> list[str]:
    """lanes: [{'env': ivnE id, 'ctl': 7|10, 'points': [(beats, value byte), ...], 'label': str}] -> report lines.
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
        lane_after[env] = True
    # lane records after each object's ivnE (only one per object; Logic shows the first written lane)
    out_recs = []
    for r in recs:
        out_recs.append(r)
        if _tag(r) == b"ivnE" and len(r) > 0x0C and lane_after.pop(struct.unpack_from("<H", r, 0x0A)[0], None):
            out_recs.append(bytearray(_LANE))
    recs = out_recs
    if by_env:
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
