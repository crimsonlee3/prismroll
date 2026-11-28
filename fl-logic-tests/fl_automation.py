"""FL automation clips read straight from the FLP (KNOWN-BUGS 39).

DawVert keeps only some FL automation (mixer volume/pan); clips on a slot's mix knob, a slot on/off switch or a plug-in
knob were lost (its slot/plugin mapping fails), so Sad Boi's Halftime section, the ad-lib doubler and the instrumental
low-pass never reached Logic. This module reads every automation clip itself:

  * target = event 227 (remote control) of the clip channel, decoded by DawVert's flp_autoloc:
      ['fx', N, 'param', 'vol'|'pan']      mixer insert N fader / pan
      ['fx', N, 'slot', S, 'wet'|'on']     insert N slot S mix knob / on-off switch
      ['fx', N, 'plugin', S, P]            parameter P of the plug-in in insert N slot S (VST index / VST3 id)
      ['chan', C, 'plugin', P]             parameter P of channel C's instrument
      ['chan', C, 'param', ...]            channel-rack knobs (vol, pan, ...)
  * shape = the clip channel's points (event 234): deltas in beats (quarter notes), values 0..1, type 2 = hold;
  * placement = playlist items of that channel (position/length in PPQ ticks, start offset in FL's 0.008-per-beat
    units, flag 0x1000 = muted). Between and after clips FL holds the last value; so do we.
Values stay FL's 0..1; each target is converted where it is written (automation_writer).
"""
from __future__ import annotations

import math
import re
from pathlib import Path

MUTED = 0x1000


def _clip_curve(autopoints) -> list[tuple[float, float, int]]:
    t, out = 0.0, []
    for p in getattr(autopoints, "points", None) or []:
        t += float(p.pos)
        out.append((t, float(p.val), int(getattr(p, "type", 0) or 0)))
    return out


def _value_at(curve, t: float) -> float:
    if not curve:
        return 0.0
    if t <= curve[0][0]:
        return curve[0][1]
    for (t0, v0, k0), (t1, v1, _) in zip(curve, curve[1:]):
        if t0 <= t <= t1:
            if k0 == 2 or t1 == t0:  # hold
                return v0 if t < t1 else v1
            return v0 + (v1 - v0) * (t - t0) / (t1 - t0)
    return curve[-1][1]


def _segment_points(curve, start: float, length: float, offset: float) -> list[tuple[float, float]]:
    """Absolute (beats, value) for one playlist item of a clip: start/end values plus the clip's own points
    inside the item. A 'hold' point keeps its value until just before the next point."""
    end_c = offset + length
    pts = [(start, _value_at(curve, offset))]
    for i, (ct, v, kind) in enumerate(curve):
        if offset < ct < end_c:
            if i and curve[i - 1][2] == 2 and ct - 1e-3 > offset:
                pts.append((start + ct - offset - 1e-3, curve[i - 1][1]))
            pts.append((start + ct - offset, v))
    pts.append((start + length - 1e-3, _value_at(curve, end_c - 1e-3)))
    return pts


def param_name_from_clip(clip_name: str) -> str:
    """FL names a new clip '<plug-in> - [<insert> - ]<parameter>' (+ ' #2' for copies)."""
    base = re.sub(r"\s*#\d+$", "", clip_name or "").strip()
    return base.rsplit(" - ", 1)[-1].strip() if " - " in base else ""


def read_clips(project) -> list[dict]:
    """-> [{'channel', 'name', 'loc', 'points': [(beats, 0..1)], 'placements'}] for every automation clip that is
    used in the playlist (unused clips are left out: FL does not play them either)."""
    ppq = float(getattr(project, "ppq", 96) or 96)
    arrs = project.arrangements
    arr = arrs[0] if isinstance(arrs, list) else (list(arrs.values())[0] if arrs else None)
    items = list(getattr(arr, "items", []) or [])
    out = []
    for ch, ctrls in sorted((project.remote_assoc or {}).items()):
        chan = project.channels.get(ch)
        curve = _clip_curve(getattr(chan, "autopoints", None))
        if not curve:
            continue
        segs = []
        for it in items:
            if it.itemindex > it.patternbase or it.itemindex != ch or (it.flags & MUTED):
                continue
            so = it.startoffset
            off = 0.0 if so is None or (isinstance(so, float) and (math.isnan(so) or so < 0)) else float(so) / 0.008
            segs.append((it.position / ppq, it.length / ppq, off))
        if not segs:
            continue
        segs.sort()
        pts: list[tuple[float, float]] = []
        for start, length, off in segs:
            for t, v in _segment_points(curve, start, length, off):
                if pts and t < pts[-1][0]:  # overlapping clips: the later one wins from its start
                    pts = [p for p in pts if p[0] < t]
                pts.append((t, max(0.0, min(1.0, v))))
        # drop repeated values in a row (keeps the shape, fewer points)
        slim = []
        for k, p in enumerate(pts):
            if 0 < k < len(pts) - 1 and slim and abs(p[1] - slim[-1][1]) < 1e-6 and abs(pts[k + 1][1] - p[1]) < 1e-6:
                continue
            slim.append(p)
        name = (getattr(chan, "name", None) or "").strip()
        for ctrl in ctrls:
            loc = list(getattr(ctrl.autoloc, "loc", []) or [])
            out.append({"channel": ch, "name": name, "loc": loc, "points": slim, "placements": len(segs)})
    return out


def load(flp_path: Path) -> list[dict]:
    from guarded_source_adapter import _read_flp
    return read_clips(_read_flp(Path(flp_path)))


def slot_key(loc: list) -> tuple | None:
    """Profile key of the plug-in a clip targets: ('e', insert, slot) or ('i', channel)."""
    if len(loc) >= 5 and loc[0] == "fx" and loc[2] in ("slot", "plugin"):
        return ("e", int(loc[1]), int(loc[3]))
    if len(loc) >= 4 and loc[0] == "chan" and loc[2] == "plugin":
        return ("i", int(loc[1]))
    return None


def describe(loc: list) -> str:
    if not loc:
        return "unknown target"
    if loc[0] == "fx" and len(loc) >= 4:
        if loc[2] == "param":
            return f"FL Insert {loc[1]} {loc[3]}"
        if loc[2] == "slot":
            return f"FL Insert {loc[1]} slot {loc[3]} {'mix knob' if loc[4] == 'wet' else 'on/off'}"
        if loc[2] == "plugin":
            return f"FL Insert {loc[1]} slot {loc[3]} plug-in parameter {loc[4]}"
        if loc[2] == "route":
            return f"FL Insert {loc[1]} send level"
    if loc[0] == "chan":
        return f"FL channel {loc[1]} " + " ".join(str(x) for x in loc[2:])
    if loc[0] == "main":
        return "FL master " + " ".join(str(x) for x in loc[1:])
    return "/".join(str(x) for x in loc)
