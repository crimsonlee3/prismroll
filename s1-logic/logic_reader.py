#!/usr/bin/env python3
"""First .logicx READER (the inverse of LogicProFormatWriter), for Logic -> Studio One via DAWproject.

Reads only record types already decoded in PROJECTDATA_FORMAT.md:
  tempo/meter qSvE (get_tempo_map / get_meter_map), arrange rows karT -> channel -> ivnE name,
  arrange placement events (0x24 audio / 0x20 MIDI: track = 1-based arrange row, position),
  audio regions gRuA (frame count @payload+0x16, name) + lFuA (file name, EVAW rate/channels),
  MIDI region qeSM (length @+0x78) + its paired note qSvE (decode_note_events).

SCOPE (honest): proven on projects written by OUR writer (daw2logic + FL2Logic/S1 graft). There, MIDI placements
carry no link and their regions are the qeSM/qSvE pairs at MIDI_REGION_INDEX_BASE + i*STRIDE in placement order
(the same assumption migration_guardrails makes). Projects saved by Logic itself link regions differently
(placement id @+0x10 / region qeSM +0x108, not yet verified) and may trim regions inside their file (offset field
not decoded): both raise LogicReadError instead of guessing. Not read yet: fades, region gain, sends/buses,
automation, plug-ins, track stacks, flex.

Usage: logic_reader.py PROJECT.logicx [OUT.dawproject]
"""
from __future__ import annotations

import json
import struct
import sys
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
LPW = HERE.parent / "fl-logic-tests/daw2logic/third_party/LogicProFormatWriter"
for p in (HERE.parent / "fl-logic-tests/daw2logic", LPW):
    sys.path.insert(0, str(p))

from logicx.projectdata import (ProjectData, REC_HEADER_SIZE, REC_SIZE_OFF, KART_CHAN, KART_MASTER_CHAN,  # noqa: E402
                                IVNE_IDX, MIDI_REGION_INDEX_BASE, SYNTH_IDX_STRIDE, _u32)

PPQ = 960
SYSTEM_TRACKS = {"Preview", "Click"}


class LogicReadError(ValueError):
    pass


def _ivne_name(raw: bytes) -> str | None:
    n = struct.unpack_from("<H", raw, 0xC2)[0]
    return bytes(raw[0xC4:0xC4 + n]).decode("utf-8", "replace").strip() if 0 < n < 512 else None


def _arrange_rows(pd: ProjectData) -> list[int]:
    """Environment channel of each non-master arrange row, top to bottom (= placement track 1, 2, ...)."""
    rows = []
    for rec in pd.records:
        if rec.tag == b"karT" and len(rec.raw) == 93 and _u32(rec.raw, 0x08) == 0x040000:
            ch = _u32(rec.raw, KART_CHAN)
            if ch != KART_MASTER_CHAN:
                rows.append(ch)
    return rows


def _placements(pd: ProjectData) -> list[dict]:
    idx = ProjectData._arrange_audio_evsq(pd.records)
    if idx is None:
        return []
    raw = pd.records[idx].raw
    body = raw[REC_HEADER_SIZE:REC_HEADER_SIZE + _u32(raw, REC_SIZE_OFF)]
    out = []
    for o in range(0, len(body) - ProjectData.PLACEMENT_EVENT_SIZE + 1, ProjectData.PLACEMENT_EVENT_SIZE):
        kind = _u32(body, o)
        if kind not in (0x20, 0x24):
            break
        out.append({"kind": "midi" if kind == 0x20 else "audio", "track": body[o + ProjectData.PLACEMENT_TRACK_OFF],
                    "tick": _u32(body, o + ProjectData.PLACEMENT_POS_OFF) - ProjectData.AUDIO_REGION_ORIGIN,
                    "id": _u32(body, o + ProjectData.PLACEMENT_ID_OFF),
                    "link": _u32(body, o + ProjectData.PLACEMENT_LINK_OFF)})
    return out


def _audio_region(pd: ProjectData, by_idx: dict, region_index: int) -> dict:
    slots = by_idx.get(region_index) or {}
    if "gRuA" not in slots or "lFuA" not in slots:
        raise LogicReadError(f"audio region {region_index} has no gRuA/lFuA pair")
    g = pd.records[slots["gRuA"]].raw
    frames = _u32(g, REC_HEADER_SIZE + ProjectData.GRUA_SAMPLELEN_OFF)
    no = REC_HEADER_SIZE + ProjectData.GRUA_NAME_OFF
    nlen = struct.unpack_from("<H", g, no)[0]
    name = g[no + 2:no + 2 + nlen].decode("latin-1", "replace")
    f = pd.records[slots["lFuA"]].raw
    p = f[REC_HEADER_SIZE:]
    flen = struct.unpack_from("<H", p, 0x08)[0]
    fname = p[0x0a:0x0a + flen * 2].decode("utf-16-le", "replace")
    e = f.find(b"EVAW")
    rate = _u32(f, e + 0x14) if e >= 0 else None
    chans = struct.unpack_from("<H", f, e + 0x18)[0] if e >= 0 else None
    file_frames = _u32(f, e + 0x0c) if e >= 0 else None
    return {"frames": frames, "name": name, "file": fname, "sample_rate": rate, "channels": chans,
            "file_frames": file_frames}


def read_logicx(bundle: Path) -> dict:
    bundle = Path(bundle)
    pd = ProjectData.parse((bundle / "Alternatives/000/ProjectData").read_bytes())
    tempo = pd.get_tempo_map()
    meters = pd.get_meter_map()
    names = {_u32(r.raw, IVNE_IDX): _ivne_name(r.raw) for r in pd.records if r.tag == b"ivnE"}
    from daw2logic.logicx_channels import audio_channels, instrument_channels
    inst_ch, aud_ch = set(instrument_channels(pd).values()), set(audio_channels(pd).values())
    rows = _arrange_rows(pd)
    tracks = [{"position": i, "channel": ch, "name": names.get(ch) or f"Track {i}",
               "kind": "instrument" if ch in inst_ch else "audio" if ch in aud_ch else "other",
               "audio_regions": [], "midi_regions": []} for i, ch in enumerate(rows, 1)]
    by_idx = pd._region_records_by_index()
    place = _placements(pd)
    midi_qesm = sorted((_u32(r.raw, 8), r) for r in pd.records
                       if r.tag == b"qeSM" and _u32(r.raw, 8) >= MIDI_REGION_INDEX_BASE
                       and (_u32(r.raw, 8) - MIDI_REGION_INDEX_BASE) % SYNTH_IDX_STRIDE == 0)
    note_qsve = {_u32(r.raw, 8): r for r in pd.records if r.tag == b"qSvE" and _u32(r.raw, 8) >= MIDI_REGION_INDEX_BASE}
    midi_place = [p for p in place if p["kind"] == "midi"]
    if midi_place and (len(midi_qesm) != len(midi_place) or any(p["link"] for p in midi_place)):
        raise LogicReadError("MIDI regions are not in our writer's layout (a project saved by Logic itself?); "
                             "reading those needs a Logic capture first")
    for p, (cidx, q) in zip(midi_place, midi_qesm):
        notes = ProjectData.decode_note_events(note_qsve[cidx].raw) if cidx in note_qsve else []
        n = struct.unpack_from("<H", q.raw, 0x34)[0]
        length = _u32(q.raw, 0x78)
        tracks[p["track"] - 1]["midi_regions"].append({
            "tick": p["tick"], "name": q.raw[0x36:0x36 + n].decode("latin-1", "replace") if n < 64 else "",
            "length_ticks": length or max((nt[0] + nt[3] for nt in notes), default=0),
            "length_from": "region" if length else "notes",
            "notes": [{"tick": nt[0], "pitch": nt[1], "velocity": nt[2], "length": nt[3]} for nt in notes]})
    for p in place:
        if p["kind"] != "audio":
            continue
        reg = _audio_region(pd, by_idx, p["link"] // 4)
        if reg["file_frames"] and reg["file_frames"] != reg["frames"]:
            raise LogicReadError(f"region '{reg['name']}' uses part of its file; region offsets are not decoded yet")
        tracks[p["track"] - 1]["audio_regions"].append(dict(reg, tick=p["tick"]))
    return {"tempo": tempo, "meters": meters, "tracks": tracks,
            "sample_rate": next((r["sample_rate"] for t in tracks for r in t["audio_regions"]), None)}


def to_dawproject(bundle: Path, out: Path) -> dict:
    """Write what read_logicx understood as a DAWproject (constant tempo only)."""
    proj = read_logicx(bundle)
    if len(proj["tempo"]) != 1:
        raise LogicReadError("tempo changes are not written yet")
    bpm = proj["tempo"][0][1]
    root = ET.Element("Project", {"version": "1.0"})
    ET.SubElement(root, "Application", {"name": "S1toLogic logic_reader", "version": "0.1"})
    tr = ET.SubElement(root, "Transport")
    ET.SubElement(tr, "Tempo", {"unit": "bpm", "value": repr(bpm), "id": "tempo", "name": "Tempo"})
    num, den = (proj["meters"][0][1], proj["meters"][0][2]) if proj["meters"] else (4, 4)
    ET.SubElement(tr, "TimeSignature", {"numerator": str(num), "denominator": str(den), "id": "ts"})
    st = ET.SubElement(root, "Structure")
    lanes_root = ET.SubElement(ET.SubElement(root, "Arrangement", {"id": "arr"}), "Lanes",
                               {"timeUnit": "beats", "id": "lanes"})
    payload = {}
    audio_dir = Path(bundle) / "Media/Audio Files"
    for t in proj["tracks"]:
        if not (t["audio_regions"] or t["midi_regions"]):
            continue
        tid = f"t{t['position']}"
        ctype = "notes" if t["kind"] == "instrument" else "audio"
        tel = ET.SubElement(st, "Track", {"contentType": ctype, "loaded": "true", "id": tid, "name": t["name"]})
        ET.SubElement(tel, "Channel", {"audioChannels": "2", "destination": "master", "role": "regular", "id": tid + "c"})
        clips = ET.SubElement(ET.SubElement(lanes_root, "Lanes", {"track": tid, "id": tid + "l"}), "Clips")
        for r in t["midi_regions"]:
            c = ET.SubElement(clips, "Clip", {"time": repr(r["tick"] / PPQ), "duration": repr(r["length_ticks"] / PPQ),
                                              "playStart": "0", "name": r["name"]})
            notes = ET.SubElement(c, "Notes")
            for n in r["notes"]:
                ET.SubElement(notes, "Note", {"time": repr(n["tick"] / PPQ), "duration": repr(n["length"] / PPQ),
                                              "channel": "0", "key": str(n["pitch"]), "vel": repr(n["velocity"] / 127)})
        for r in t["audio_regions"]:
            secs = r["frames"] / r["sample_rate"]
            beats = secs * bpm / 60
            emb = f"audio/{r['file']}"
            src = audio_dir / r["file"]
            if not src.is_file():
                raise LogicReadError(f"audio file missing from the bundle: {r['file']}")
            payload[emb] = src
            outer = ET.SubElement(clips, "Clip", {"time": repr(r["tick"] / PPQ), "duration": repr(beats),
                                                  "playStart": "0", "name": r["name"]})
            warps = ET.SubElement(outer, "Warps", {"timeUnit": "beats", "contentTimeUnit": "seconds"})
            ET.SubElement(warps, "Warp", {"time": "0", "contentTime": "0"})
            ET.SubElement(warps, "Warp", {"time": repr(beats), "contentTime": repr(secs)})
            a = ET.SubElement(warps, "Audio", {"duration": repr(secs), "algorithm": "none",
                                               "sampleRate": str(r["sample_rate"]), "channels": str(r["channels"] or 2)})
            ET.SubElement(a, "File", {"path": emb})
    m = ET.SubElement(st, "Track", {"contentType": "audio notes", "loaded": "true", "id": "mt", "name": "Master"})
    ET.SubElement(m, "Channel", {"audioChannels": "2", "role": "master", "id": "master"})
    ET.SubElement(root, "Scenes")
    with zipfile.ZipFile(out, "w", zipfile.ZIP_STORED) as z:
        z.writestr("project.xml", ET.tostring(root, encoding="utf-8", xml_declaration=True))
        z.writestr("metadata.xml", '<?xml version="1.0" encoding="UTF-8"?><MetaData/>')
        for emb, src in payload.items():
            z.write(src, emb)
    return proj


if __name__ == "__main__":
    b = Path(sys.argv[1])
    if len(sys.argv) > 2:
        p = to_dawproject(b, Path(sys.argv[2]))
    else:
        p = read_logicx(b)
    for t in p["tracks"]:
        print(t["position"], t["kind"], t["name"], len(t["audio_regions"]), "audio,",
              sum(len(r["notes"]) for r in t["midi_regions"]), "notes")
    print(json.dumps({"tempo": p["tempo"], "meters": p["meters"], "sample_rate": p["sample_rate"]}))
