"""Real Logic buses: Aux channel strips fed by "Bus N", track/aux output assignment, sends (KNOWN-BUGS 18).

Layout learned from Logic 11 saves (fixtures/logic-11-routing-captures-2026-11-02, CAP-L0..L5, one change each):
  * OCuA strips form ONE dense array: record k of the array has +12 = k << 16 (UCuA plug-in records carry their
    strip's value). Aux strips have config 0x70 = ab f5 and sit right after "Aux 1"/"Aux 2" (pre-allocated,
    inactive: +0x3c/+0x3d = 0, input 0xffff). Logic makes Aux 3+ by INSERTING a strip after the last aux and adding
    1 to +12 of every later OCuA/UCuA of the array (instrument strips move: Inst 1 0x65 -> 0x66).
  * OCuA +0x80 u16 = output: 0 = Stereo Out, 0x10 + N = Bus N.   Aux +0x82 u16 = input: 0x0F + N = Bus N.
    +0x28 u16 = strip type (0x42 aux), +0x2a = aux number - 1, +0x60 12-byte name (" Aux 3").
  * Array header nCuA (+0x3e u16 = number of strips): Logic adds 1 per new strip, +0x44 u16 (aux count) + 1,
    and appends u32 1 to the record.
  * Each aux has an environment object (ivnE) carrying its name (shown in the mixer) and the strip ordinal
    (u16 right after the even-padded name = strip index + 1). ivnE ordinals of strips that moved are moved too.
    ivnE ids step by 4; gnoS keeps a table (u32 0x14, u32 id, 16-byte uuid) for them.
  * A send is a UCuA (class +0x28 = 0) of 80 bytes at slot 0 of the strip: +0x34 = 1, +0x35 = level
    (Logic fader byte: 0x5a = 0 dB; a fresh send is 0 = -inf), +0x38 = destination 0x21 + N (Bus N), +0x3f = level.
    Logic also adds an empty-dictionary UCuA (class 7 / sub 2, 323 bytes) at slot 8, and the strip slot table
    (+0x3e count, u32 flags at +0xa8) marks slots 0 and 8. Only ONE send per strip is captured: further sends are
    listed for the user instead of guessed.
"""
from __future__ import annotations

import math
import os
import re
import shutil
import struct
import uuid
from pathlib import Path

from graft_quick_sampler import records

DONORS = (Path(__file__).resolve().parent.parent / "fixtures" / "logic-11-routing-captures-2026-11-02"
          / "routing-donors.bin")
# karT of an aux track from CAP-L8 (selection bits cleared)
_AUX_TRACK = bytes.fromhex("6b61725405001700000004000000ffffffff0100000002000000020039000000000000000100010000000000"
                           "640000000000000000000000000000006a0b1ffad6ba11f1b76f6fd069684de90000100000005007000050070000000000")
AUX_CFG, INSTRUMENT_CFG, AUDIO_CFG = b"\xab\xf5", b"\x29\xf5", b"\xab\xf7"
OUT_OFF, IN_OFF = 0x80, 0x82
CAP_AT, TABLE_AT = 62, 168
# Logic fader byte calibration (daw2logic mixer_logic OCUA_GATE_CALIBRATION, measured on Logic saves)
_FADER = ((-20.5, 0x1B), (-14.7, 0x26), (-13.4, 0x29), (-6.0, 0x3F), (-3.0, 0x4B), (0.0, 0x5A), (3.0, 0x6A),
          (6.0, 0x7F))


class BusGuardError(RuntimeError):
    def __init__(self, code: str, message: str, details=None):
        super().__init__(f"{code}: {message} {details or ''}")
        self.code, self.details = code, details


def out_code(bus: int | None) -> int:
    return 0 if not bus else 0x10 + bus


def in_code(bus: int) -> int:
    return 0x0F + bus


def send_code(bus: int) -> int:
    return 0x21 + bus


def fader_byte(db: float) -> int:
    """dB -> Logic 0..127 fader byte (0x5a = 0 dB)."""
    if db is None or db <= -96:
        return 0
    pts = _FADER
    if db <= pts[0][0]:
        (d0, g0), (d1, g1) = pts[0], pts[1]
    elif db >= pts[-1][0]:
        (d0, g0), (d1, g1) = pts[-2], pts[-1]
    else:
        (d0, g0), (d1, g1) = next((a, b) for a, b in zip(pts, pts[1:]) if a[0] <= db <= b[0])
    return max(1, min(127, round(g0 + (db - d0) / (d1 - d0) * (g1 - g0))))


def fl_level_db(raw, full: float = 12800.0) -> float:
    """FL route / fader value (12800 = 100% = 0 dB) -> dB, same squared taper as the FL mixer faders."""
    if raw is None:
        return 0.0
    lin = max(0.0, float(raw) / full) ** 2
    return -144.0 if lin <= 0 else 20.0 * math.log10(lin)


def _u16(b, o):
    return struct.unpack_from("<H", b, o)[0]


def _u32(b, o):
    return struct.unpack_from("<I", b, o)[0]


def _tag(r) -> bytes:
    return bytes(r[:4])


def _name_end(r) -> int:
    n = _u16(r, 0xC2)
    return 0xC4 + n + (n & 1)


def _ivne_name(r) -> str | None:
    n = _u16(r, 0xC2)
    return bytes(r[0xC4:0xC4 + n]).decode("utf-8", "replace") if 0 < n < 512 else None


def _strip_layout(r) -> bool:
    """ivnE of a mixer object (track / aux / output): ordinal right after the name, fixed tail."""
    e = _name_end(r)
    return len(r) in (e + 0x11F, e + 0x11F + 16)


def _donors():
    aux_strip, aux_ivne, send, state = (bytes(r) for r in records(DONORS.read_bytes()))
    return aux_strip, aux_ivne, send, state


def _is_strip(r, *cfgs) -> bool:
    return _tag(r) == b"OCuA" and len(r) > 0x72 and bytes(r[0x70:0x72]) in cfgs


def track_strips(recs) -> list[tuple[str, int]]:
    """[(Logic track name, record index of its channel strip)] - same rule as au_loader."""
    strips = {bytes(r[-16:]): i for i, r in enumerate(recs) if _is_strip(r, INSTRUMENT_CFG, AUDIO_CFG)}
    out = []
    for r in recs:
        if _tag(r) != b"ivnE":
            continue
        name = _ivne_name(r)
        for u, idx in strips.items():
            if name and u.strip(b"\0") and u in r:
                out.append((name.strip(), idx))
    return out


def match_tracks(tracks: list[tuple[str, int]], wants: list[str], reserved=()) -> dict[str, list[int]]:
    """FL channel name -> strip record indices: exact names first (every track of that name), then the writer's
    extra lanes "x #2" (unless another FL channel is really called "x #2": reserved), then the longest unused prefix."""
    used, out = set(), {}
    taken = set(reserved) | set(wants)
    for w in wants:
        hits = [i for n, i in tracks if n == w and i not in used]
        if hits:
            out[w] = hits
            used.update(hits)
    for w in wants:
        hits = [i for n, i in tracks if i not in used and n not in taken and n.startswith(w + " #")
                and n[len(w) + 2:].isdigit()]
        if hits:
            out.setdefault(w, []).extend(hits)
            used.update(hits)
    for w in sorted((w for w in wants if w not in out), key=len, reverse=True):
        i = next((i for n, i in tracks if n.startswith(w) and i not in used), None)
        if i is not None:
            out[w] = [i]
            used.add(i)
    return out


# ----------------------------------------------------------------------------------------------- planning
def plan_buses(profile: dict) -> dict:
    """FL mixer routing -> {'auxes': [...], 'track_out': {channel name: bus}, 'track_sends': {...},
    'insert_on_track': {insert: True}, 'lines': [...]} (pure; no Logic file needed)."""
    chans = {int(k): v for k, v in (profile.get("channel_routing") or {}).items()}
    routes = {int(k): [int(d) for d in v] for k, v in (profile.get("mixer_routes") or {}).items()}
    levels = {int(k): {int(d): v for d, v in lv.items()} for k, lv in (profile.get("mixer_route_levels") or {}).items()}
    names = {int(k): (v or "").strip() for k, v in (profile.get("mixer_names") or {}).items()}
    vols = {int(k): v for k, v in (profile.get("mixer_volumes") or {}).items()}
    fsends = {int(k): v for k, v in (profile.get("fruity_sends") or {}).items()}

    feeders: dict[int, list[str]] = {}
    for c, r in sorted(chans.items()):
        nm = (r.get("name") or r.get("sample") or "").strip()
        # One FL source split into several Logic tracks (DawVert names them "Keyscape", "Keyscape #2", ... and the
        # audio-clip tracks of the same channel likewise) counts once: an insert fed by ONE source is that source's
        # own channel strip, not a bus (user rule, KNOWN-BUGS 24).
        nm = re.sub(r"\s*#\d+$", "", nm).strip()
        if nm and int(r.get("type", 0)) != 5 and int(r.get("mixer") or 0) > 0:
            feeders.setdefault(int(r["mixer"]), [])
            if nm not in feeders[int(r["mixer"])]:
                feeders[int(r["mixer"])].append(nm)

    def audible(m, d):  # level-0 routes are FL "sidechain only" links: no audio
        lv = levels.get(m, {}).get(d)
        return lv is None or float(lv) > 0

    def main(m):
        ds = [d for d in routes.get(m, []) if audible(m, d)]
        return min(ds) if ds else 0

    def sends_of(m):
        out: dict[int, float] = {}
        mn = main(m)
        for d in routes.get(m, []):
            if d != mn and d != 0 and audible(m, d):
                out[d] = max(out.get(d, -999.0), fl_level_db(levels.get(m, {}).get(d)))
        side = [d for d in routes.get(m, []) if d != mn]  # Fruity Send "Send to" = index into these
        for s in fsends.get(m, []):
            t = int(s.get("target", -1))
            if 0 <= t < len(side) and side[t] != 0 and float(s.get("volume", 0)) > 0:
                d = side[t]
                out[d] = max(out.get(d, -999.0), fl_level_db(s["volume"], 256.0))
        return out

    live, todo = set(), [m for m in feeders]
    while todo:
        m = todo.pop()
        if m == 0 or m in live:
            continue
        live.add(m)
        todo += [main(m)] + list(sends_of(m))
    fed_by_insert = {d for m in live for d in [main(m), *sends_of(m)] if d}
    aux_ids = sorted(m for m in live if len(feeders.get(m, [])) >= 2 or m in fed_by_insert
                     or ("bus" in names.get(m, "").casefold() and feeders.get(m)))
    bus_of = {m: k + 1 for k, m in enumerate(aux_ids)}

    # loops (FL forbids them; never write one)
    def visit(m, path):
        if m in path:
            raise BusGuardError("ROUTING_LOOP", "FL mixer routing loops back on itself.", {"inserts": path + [m]})
        for d in [main(m), *sends_of(m)]:
            if d:
                visit(d, path + [m])
    for m in live:
        visit(m, [])

    def label(m):
        return names.get(m) or f"Insert {m}"

    auxes = []
    for m in aux_ids:
        mn = main(m)
        if mn and mn not in bus_of:
            raise BusGuardError("OUTPUT_TO_MISSING_AUX", f"Insert {m} feeds Insert {mn}, which got no aux.")
        fader = None
        if not feeders.get(m) and vols.get(m) is not None and int(vols[m]) != 12800:
            fader = max(0.0, float(vols[m]) / 12800.0) ** 2
        auxes.append({"insert": m, "name": label(m), "bus": bus_of[m], "out_bus": bus_of.get(mn),
                      "out_label": label(mn) if mn else "Stereo Out", "fader_linear": fader,
                      "sends": [{"bus": bus_of[d], "insert": d, "label": label(d), "db": db}
                                for d, db in sorted(sends_of(m).items(), key=lambda kv: (-kv[1], kv[0])) if d in bus_of],
                      "feeders": [f"Insert {s} ({label(s)})" for s in sorted(live) if main(s) == m]
                                 + list(feeders.get(m, []))})
    track_out, track_sends, on_track = {}, {}, {}
    for m, chs in feeders.items():
        if m in bus_of:
            for nm in chs:
                track_out[nm] = bus_of[m]
            continue
        on_track[m] = True
        mn = main(m)
        for nm in chs:
            if mn in bus_of:
                track_out[nm] = bus_of[mn]
            ss = [{"bus": bus_of[d], "insert": d, "label": label(d), "db": db}
                  for d, db in sorted(sends_of(m).items(), key=lambda kv: (-kv[1], kv[0])) if d in bus_of]
            if ss:
                track_sends[nm] = ss
    # Exact map from the DAWproject: every Logic track sits in the group of its FL insert ("group__fxrack_<m>")
    for nm, ins in (profile.get("logic_track_inserts") or {}).items():
        ins = {int(m) for m in ins}
        if len(ins) != 1:
            continue
        m = next(iter(ins))
        track_out.pop(nm, None)
        track_sends.pop(nm, None)
        if m in bus_of:
            track_out[nm] = bus_of[m]
        elif m:
            if main(m) in bus_of:
                track_out[nm] = bus_of[main(m)]
            ss = [{"bus": bus_of[d], "insert": d, "label": label(d), "db": db}
                  for d, db in sorted(sends_of(m).items(), key=lambda kv: (-kv[1], kv[0])) if d in bus_of]
            if ss:
                track_sends[nm] = ss
    all_names = {(r.get("name") or r.get("sample") or "").strip() for r in chans.values()} - {""}
    all_names |= set(profile.get("logic_track_inserts") or ())
    return {"auxes": auxes, "track_out": track_out, "track_sends": track_sends, "insert_on_track": on_track,
            "bus_of": bus_of, "fl_names": sorted(all_names),
            "automation": sorted((r.get("name") or "").strip() for r in chans.values() if int(r.get("type", 0)) == 5)}


# ----------------------------------------------------------------------------------------------- writing
def _grow_slots(strip: bytearray, slots: list[int]) -> bytearray:
    cap = strip[CAP_AT]
    table = [_u32(strip, TABLE_AT + 4 * i) for i in range(cap)]
    need = max([cap, *(s + 1 for s in slots)])
    table += [0] * (need - len(table))
    for s in slots:
        table[s] = 1
    new = bytearray(strip[:TABLE_AT] + struct.pack(f"<{need}I", *table) + strip[TABLE_AT + 4 * cap:])
    new[CAP_AT] = need
    struct.pack_into("<I", new, 0x1C, len(new) - 36)
    return new


def _aux_ivne(donor: bytes, *, name: str, obj_id: int, ordinal: int, strip_uuid: bytes) -> bytes:
    """Logic 11 saves ivnE v0x0b; the daw2logic writer (and its strips) use v0x0c = +strip uuid at the end,
    and 0x24/0x96 = 0xe0, name_end+0x0a = 2, name_end+0x0c = 0xfa (diff of CAP-B0 vs CAP-L0, same tracks)."""
    e0 = _name_end(donor)
    nb = name.encode("utf-8")[:120]
    r = bytearray(donor[:0xC2] + struct.pack("<H", len(nb)) + nb + b"\0" * (len(nb) & 1) + donor[e0:])
    e = _name_end(r)
    r[4] = 0x0C
    r[0x24] = r[0x96] = 0xE0
    r[e + 0x0A], r[e + 0x0C] = 2, 0xFA
    struct.pack_into("<H", r, 0x0A, obj_id)
    struct.pack_into("<H", r, 0x34, obj_id)
    struct.pack_into("<H", r, e, ordinal)
    struct.pack_into("<H", r, e + 0xD4, 0)  # environment chain pointer: the writer leaves 0, Logic fills it
    r += strip_uuid
    struct.pack_into("<I", r, 0x1C, len(r) - 36)
    return bytes(r)


def _set_fader(strip: bytearray, linear: float) -> None:
    try:
        from daw2logic.mixer_logic import encode_ocua_volume, OCUA_VOLUME_DB_OFF, OCUA_VOL_GATE_OFF
    except Exception:
        return
    gate, vol = encode_ocua_volume(linear)
    strip[0x4E] = 3
    strip[OCUA_VOL_GATE_OFF] = gate
    strip[OCUA_VOLUME_DB_OFF:OCUA_VOLUME_DB_OFF + 4] = vol


def write_buses(src: Path, dst: Path, plan: dict) -> dict:
    """Phase A (before plug-ins): aux strips + their ivnE, track outputs. Returns {'aux_uuid': {bus: uuid},
    'track_uuid': {fl name: [uuid]}, 'unmatched': [names]}."""
    if dst.exists():
        raise FileExistsError(dst)
    pd = src / "Alternatives/000/ProjectData"
    data = pd.read_bytes()
    recs, header = records(data), data[:24]
    d_strip, d_ivne, _, _ = _donors()
    auxes = plan["auxes"]
    aux_pos = [i for i, r in enumerate(recs) if _is_strip(r, AUX_CFG)]
    if not aux_pos:
        raise BusGuardError("NO_AUX_TEMPLATE", "The Logic template has no Aux strips.")
    last = aux_pos[-1]
    base = (_u32(recs[last], 12) >> 16) + 1
    if _tag(recs[last + 1]) != b"OCuA" or (_u32(recs[last + 1], 12) >> 16) != base:
        raise BusGuardError("STRIP_ARRAY_LAYOUT", "Unexpected records after the last Aux strip.")
    hdr = max(i for i in range(aux_pos[0]) if _tag(recs[i]) == b"nCuA")
    total = _u16(recs[hdr], 0x3E)
    need = max(0, len(auxes) - len(aux_pos))
    if need:
        j = last + 1
        while j < len(recs) and _tag(recs[j]) in (b"OCuA", b"UCuA"):
            struct.pack_into("<I", recs[j], 12, _u32(recs[j], 12) + (need << 16))
            j += 1
        if j >= len(recs) or _tag(recs[j]) != b"nCuA":
            raise BusGuardError("STRIP_ARRAY_LAYOUT", "Strip array does not end in nCuA.")
        h = recs[hdr]
        if bytes(h[-4:]) != b"\x01\0\0\0":
            raise BusGuardError("STRIP_ARRAY_LAYOUT", "Strip array header has an unknown tail.")
        struct.pack_into("<H", h, 0x3E, total + need)
        struct.pack_into("<H", h, 0x44, _u16(h, 0x44) + need)
        h += b"\x01\0\0\0" * need
        struct.pack_into("<I", h, 0x1C, len(h) - 36)
        for r in recs:  # moved strips: their ivnE ordinals move too (Logic: Click, Stereo Out, Master, Inst N)
            if _tag(r) == b"ivnE" and _strip_layout(r):
                e = _name_end(r)
                o = _u16(r, e)
                if base <= o - 1 < total:
                    struct.pack_into("<H", r, e, o + need)
        new = []
        for k in range(need):
            s = bytearray(d_strip)
            struct.pack_into("<I", s, 12, (base + k) << 16)
            struct.pack_into("<H", s, 0x2A, len(aux_pos) + k)
            s[-16:] = uuid.uuid1().bytes
            new.append(s)
        recs[last + 1:last + 1] = new
        aux_pos += list(range(last + 1, last + 1 + need))
    aux_uuid = {}
    for k, aux in enumerate(auxes):
        i = aux_pos[k]
        old = recs[i]
        s = bytearray(d_strip)
        s[12:16] = old[12:16]
        s[0x2A:0x2C] = old[0x2A:0x2C]
        s[-16:] = old[-16:] if bytes(old[-16:]).strip(b"\0") else uuid.uuid1().bytes
        s[0x60:0x6C] = f" Aux {k + 1}".encode()[:12].ljust(12, b"\0")
        struct.pack_into("<H", s, OUT_OFF, out_code(aux.get("out_bus")))
        struct.pack_into("<H", s, IN_OFF, in_code(aux["bus"]))
        if aux.get("fader_linear") is not None:
            _set_fader(s, aux["fader_linear"])
        recs[i] = s
        aux_uuid[aux["bus"]] = bytes(s[-16:])
    # environment objects for the auxes
    ivs = [i for i, r in enumerate(recs) if _tag(r) == b"ivnE"]
    next_id = max(_u16(recs[i], 0x0A) for i in ivs) + 4
    g = bytearray(recs[0])
    new_iv, aux_oids = [], []
    for k, aux in enumerate(auxes):
        oid = next_id + 4 * k
        aux_oids.append(oid)
        strip = recs[aux_pos[k]]
        new_iv.append(_aux_ivne(d_ivne, name=aux["name"], obj_id=oid, ordinal=(_u32(strip, 12) >> 16) + 1,
                                strip_uuid=bytes(strip[-16:])))
        if g.find(struct.pack("<II", 0x14, oid)) < 0:
            at, o = None, g.find(struct.pack("<I", 0x14) + struct.pack("<I", 0x40))
            while o >= 0 and _u32(g, o) == 0x14:
                at, o = o + 24, o + 24
            if at is None:
                raise BusGuardError("GNOS_TABLE", "gnoS object table not found.")
            g[at:at] = struct.pack("<II", 0x14, oid) + uuid.uuid1().bytes
    struct.pack_into("<I", g, 0x1C, len(g) - 36)
    recs[0] = g
    recs[ivs[-1] + 1:ivs[-1] + 1] = new_iv
    # track outputs
    tracks = track_strips(recs)
    hits = match_tracks(tracks, sorted(plan["track_out"]) + sorted(n for n in plan["track_sends"] if n not in plan["track_out"]),
                        reserved=plan.get("fl_names", ()))
    track_uuid, unmatched = {}, []
    for nm, bus in plan["track_out"].items():
        if nm not in hits:
            unmatched.append(nm)
            continue
        for i in hits[nm]:
            struct.pack_into("<H", recs[i], OUT_OFF, out_code(bus))
    for nm, idxs in hits.items():
        track_uuid[nm] = [bytes(recs[i][-16:]) for i in idxs]
    # arrange-window tracks for the auxes (CAP-L8: Mixer > aux > Create Track adds ONE 93-byte karT right after the
    # track list's karT run: +0x2c u32 = the aux's ivnE object id, +0x3c 16-byte track uuid; nothing else is needed)
    if os.environ.get("FL2LOGIC_NO_BUS_TRACKS") != "1":
        # the ARRANGE list is the FIRST unbroken run of such karTs; later runs belong to other sequences (v1.26 put
        # the bus tracks there and Logic did not show them - KNOWN-BUGS 25)
        is_t = lambda r: _tag(r) == b"karT" and len(r) == 93 and _u32(r, 0x2C)
        first = next((i for i, r in enumerate(recs) if is_t(r)), None)
        trk = []
        if first is not None:
            j = first
            while j < len(recs) and is_t(recs[j]):
                trk.append(j)
                j += 1
        if trk:
            new_t = []
            for oid in aux_oids:
                t = bytearray(_AUX_TRACK)
                struct.pack_into("<I", t, 0x2C, oid)
                t[0x3C:0x4C] = uuid.uuid1().bytes
                new_t.append(t)
            recs[trk[-1] + 1:trk[-1] + 1] = new_t
    out = bytearray(header) + b"".join(bytes(r) for r in recs)
    struct.pack_into("<I", out, 0x10, len(out) - 24)
    shutil.copytree(src, dst)
    (dst / "Alternatives/000/ProjectData").write_bytes(bytes(out))
    return {"aux_uuid": aux_uuid, "track_uuid": track_uuid, "unmatched": unmatched,
            "aux_env": {a["insert"]: oid for a, oid in zip(auxes, aux_oids)}}


def write_sends(src: Path, dst: Path, sends: dict[bytes, list[dict]]) -> list[dict]:
    """Phase B (after plug-ins): sends = {strip uuid: [{'bus', 'db', ...}, ...] strongest first}.
    Writes the first send of each strip; returns the ones not written (more than one per strip)."""
    if dst.exists():
        raise FileExistsError(dst)
    pd = src / "Alternatives/000/ProjectData"
    data = pd.read_bytes()
    recs, header = records(data), data[:24]
    _, _, d_send, d_state = _donors()
    by_uuid = {bytes(r[-16:]): i for i, r in enumerate(recs) if _is_strip(r, INSTRUMENT_CFG, AUDIO_CFG, AUX_CFG)}
    extra, inserts, after = [], {}, {}
    for u, ss in sends.items():
        if not ss:
            continue
        if u not in by_uuid:
            extra += ss
            continue
        i = by_uuid[u]
        strip = recs[i]
        idx = _u32(strip, 12)
        j, slots, has_state = i + 1, [], False
        while j < len(recs) and _tag(recs[j]) == b"UCuA" and _u32(recs[j], 12) == idx:
            slots.append(_u16(recs[j], 0x12))
            has_state |= _u16(recs[j], 0x28) == 7 and _u16(recs[j], 0x2A) == 2
            j += 1
        if 0 in slots:
            extra += ss
            continue
        s = ss[0]
        rec = bytearray(d_send)
        struct.pack_into("<I", rec, 12, idx)
        rec[0x35] = rec[0x3F] = fader_byte(s["db"])
        rec[0x38] = send_code(s["bus"])  # header version byte: kept from the Logic 11 donor (record layout)
        inserts[i] = [bytes(rec)]
        new_slots = [0]
        if not has_state:
            st = bytearray(d_state)
            slot = max([8, *(x + 1 for x in slots)])
            struct.pack_into("<I", st, 12, idx)
            struct.pack_into("<H", st, 0x12, slot)
            after[j - 1] = [bytes(st)]
            new_slots.append(slot)
        recs[i] = _grow_slots(bytearray(strip), new_slots)
        extra += ss[1:]
    out = bytearray(header)
    for k, r in enumerate(recs):
        out += r
        for x in inserts.get(k, []):
            out += x
        for x in after.get(k, []):
            out += x
    struct.pack_into("<I", out, 0x10, len(out) - 24)
    shutil.copytree(src, dst)
    (dst / "Alternatives/000/ProjectData").write_bytes(bytes(out))
    return extra


# ----------------------------------------------------------------------------------------------- checking
def verify(data: bytes) -> dict:
    """Re-read a ProjectData: auxes (input bus, output), outputs, sends. Fails loudly on two auxes on one bus,
    an output/send to a bus without aux, a routing loop, or a broken strip array."""
    recs = records(data)
    hdr = next(i for i, r in enumerate(recs) if _tag(r) == b"nCuA" and _u16(r, 0x3E) > 2)
    k = 0
    for r in recs[hdr + 1:]:
        if _tag(r) == b"OCuA":
            if (_u32(r, 12) >> 16) != k:
                raise BusGuardError("STRIP_ARRAY_LAYOUT", "Channel strip numbering has a gap.", {"at": k})
            k += 1
        elif _tag(r) == b"UCuA":
            if (_u32(r, 12) >> 16) != k - 1:
                raise BusGuardError("STRIP_ARRAY_LAYOUT", "A plug-in record points at the wrong strip.", {"at": k})
        else:
            break
    if k != _u16(recs[hdr], 0x3E) + 1:
        raise BusGuardError("STRIP_ARRAY_LAYOUT", "Strip count in the array header is wrong.",
                            {"header": _u16(recs[hdr], 0x3E), "strips": k})
    auxes, outs, sends = {}, [], []
    cur = None
    names = {}
    for r in recs:
        if _tag(r) == b"ivnE" and _strip_layout(r):
            names[_u16(r, _name_end(r))] = _ivne_name(r)
    for r in recs:
        if _is_strip(r, AUX_CFG) and _u16(r, IN_OFF) != 0xFFFF:
            b = _u16(r, IN_OFF) - 0x0F
            if b in auxes:
                raise BusGuardError("TWO_AUXES_ONE_BUS", f"Two auxes listen to Bus {b}.")
            auxes[b] = {"name": names.get((_u32(r, 12) >> 16) + 1), "out": _u16(r, OUT_OFF)}
        if _is_strip(r, AUX_CFG, AUDIO_CFG, INSTRUMENT_CFG):
            cur = r
            if 0x11 <= _u16(r, OUT_OFF) <= 0x10 + 255:
                outs.append((names.get((_u32(r, 12) >> 16) + 1), _u16(r, OUT_OFF) - 0x10, bytes(r[0x70:0x72])))
        if _tag(r) == b"UCuA" and len(r) == 80 and _u16(r, 0x28) == 0 and cur is not None:
            sends.append((names.get((_u32(cur, 12) >> 16) + 1), r[0x38] - 0x21, r[0x35]))
    for n, b, _ in outs:
        if b not in auxes:
            raise BusGuardError("OUTPUT_TO_MISSING_AUX", f"'{n}' outputs to Bus {b}, which has no aux.")
    for n, b, _ in sends:
        if b not in auxes:
            raise BusGuardError("OUTPUT_TO_MISSING_AUX", f"'{n}' sends to Bus {b}, which has no aux.")
    graph = {b: {a["out"] - 0x10} if 0x11 <= a["out"] <= 0x10 + 255 else set() for b, a in auxes.items()}
    for n, b, _ in sends:
        for ab, a in auxes.items():
            if a["name"] == n:
                graph[ab].add(b)

    def walk(b, path):
        if b in path:
            raise BusGuardError("ROUTING_LOOP", "Logic buses loop.", {"buses": path + [b]})
        for d in graph.get(b, ()):
            walk(d, path + [b])
    for b in graph:
        walk(b, [])
    return {"auxes": auxes, "outputs": outs, "sends": sends, "strips": k}
