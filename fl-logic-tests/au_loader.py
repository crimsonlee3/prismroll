"""Insert Audio Unit instruments/effects into a Logic 11 project (default state).

Layout learned from a Logic 11.0.1 save ("PR-Test AU inserts", 2026-10-31):
  * Each plugin is a UCuA record placed right after its channel strip (OCuA).
      +12 strip index (OCuA +12)       +16 slot << 16 (instrument = 2; audio-track FX 1 = 2, FX 2 = 3 ...)
      +28 size (record - 36)           +40 hi u16 = effect position (0, 1, ...)
      +118 byte = effect position + 1 (0 for an instrument)
      +156 12-byte display name        +168 AU codes manufacturer/type/subtype (each 4CC reversed)
      +188 payload length = record length - 208
      +192 payload: 14-byte prefix [is_fx, fx_pos, 0*8, 'ai64' reversed, u16 instance] + aupreset XML plist
  * The strip gets a slot table (u32 flags) at +168, capacity byte at +62, like the Quick Sampler graft.
A plugin with no saved state gets a minimal aupreset (codes + name, no data): it opens at its defaults.
"""
from __future__ import annotations

import plistlib
import shutil
import struct
from pathlib import Path

from graft_quick_sampler import records


def track_name(rec) -> str | None:
    n = struct.unpack_from("<H", rec, 0xC2)[0]
    return bytes(rec[0xC4:0xC4 + n]).decode("utf-8", "replace") if 0 < n < 512 else None

DONOR = (Path(__file__).resolve().parent.parent / "fixtures" / "logic-11.0.1-donors-2026-10-30" / "projects"
         / "PR-Test AU inserts.logicx" / "Alternatives" / "000" / "ProjectData")
CAP_AT, TABLE_AT = 62, 168
INSTRUMENT_CFG, AUDIO_CFG = b"\x29\xf5", b"\xab\xf7"


def _fourcc_int(code: str) -> int:
    return struct.unpack(">I", code.encode("latin1")[:4].ljust(4, b" "))[0]


def _templates() -> tuple[bytes, bytes]:
    recs = records(DONOR.read_bytes())
    fx = inst = None
    for r in recs:
        if bytes(r[:4]) != b"UCuA" or len(r) < 220:
            continue
        name = bytes(r[156:168]).split(b"\0")[0]
        if name == b"CLA-76 (m)":
            fx = bytes(r)
        elif name == b"ZENOLOGY":
            inst = bytes(r)
    if not fx or not inst:
        raise RuntimeError("AU donor records missing")
    return fx, inst


def default_state_xml(au: dict) -> bytes:
    preset = {"manufacturer": _fourcc_int(au["manufacturer"]), "name": "Untitled",
              "subtype": _fourcc_int(au["subtype"]), "type": _fourcc_int(au["type"]), "version": 0}
    return plistlib.dumps(preset, fmt=plistlib.FMT_XML)


def juce_state_xml(au: dict, state: bytes) -> bytes:
    """aupreset carrying a JUCE plugin's saved state; JUCE's AU wrapper restores it from "jucePluginState"."""
    preset = {"manufacturer": _fourcc_int(au["manufacturer"]), "name": "From FL Studio",
              "subtype": _fourcc_int(au["subtype"]), "type": _fourcc_int(au["type"]), "version": 0,
              "jucePluginState": state}
    return plistlib.dumps(preset, fmt=plistlib.FMT_XML)


def symbiosis_state_xml(au: dict, chunk: bytes, program_name: str = "From FL Studio") -> bytes:
    """aupreset for a Symbiosis-wrapped AU: "vstdata" = .fxp program block (CcnK/FPCh) around the VST2 chunk."""
    name = (program_name or "From FL Studio").encode("latin1", "replace")[:27].ljust(28, b"\0")
    body = (b"FPCh" + (1).to_bytes(4, "big") + au.get("vst_fxid", "????").encode("latin1")[:4]
            + int(au.get("vst_fx_version", 1)).to_bytes(4, "big") + int(au.get("vst_num_programs", 1)).to_bytes(4, "big")
            + name + len(chunk).to_bytes(4, "big") + chunk)
    vstdata = b"CcnK" + len(body).to_bytes(4, "big") + body
    preset = {"manufacturer": _fourcc_int(au["manufacturer"]), "name": program_name or "From FL Studio",
              "subtype": _fourcc_int(au["subtype"]), "type": _fourcc_int(au["type"]), "version": 1,
              "vstdata": vstdata}
    return plistlib.dumps(preset, fmt=plistlib.FMT_XML)


def keyed_state_xml(au: dict, key: str, value: bytes, extra: dict | None = None) -> bytes:
    """aupreset whose plugin-specific state lives under one key (Waves "Waves_XPst", FabFilter
    "FabFilterPluginState") - key names and payloads taken from Logic's own saves of those AUs."""
    preset = {"manufacturer": _fourcc_int(au["manufacturer"]), "name": "From FL Studio",
              "subtype": _fourcc_int(au["subtype"]), "type": _fourcc_int(au["type"]), "version": 0, key: value}
    preset.update(extra or {})
    return plistlib.dumps(preset, fmt=plistlib.FMT_XML)


def build_record(au: dict, *, strip_idx: int, slot: int, fx_pos: int | None, instance: int,
                 header_version: int | None = None, state_xml: bytes | None = None, channels: int = 2) -> bytes:
    """fx_pos: position in the strip's plug-in chain (slot - 2; an instrument is position 0), None = instrument.
    channels: 1 mono / 2 stereo effect I/O (Logic refuses e.g. a stereo-only AU written as mono->mono)."""
    fx_t, inst_t = _templates()
    t = bytearray((inst_t if fx_pos is None else fx_t)[:192])
    struct.pack_into("<I", t, 12, strip_idx)
    struct.pack_into("<I", t, 16, slot << 16)
    if fx_pos is not None:
        struct.pack_into("<H", t, 42, fx_pos)
        t[118] = fx_pos + 1
        t[117] = channels
        t[154] = t[155] = channels
    short = au["name"].split(": ", 1)[-1].encode("utf-8")[:11]
    t[156:168] = short.ljust(12, b"\0")
    for i, k in enumerate(("manufacturer", "type", "subtype")):
        t[168 + 4 * i:172 + 4 * i] = au[k].encode("latin1")[:4][::-1]
    t[180:184] = b"\0" * 4  # state-dependent bytes in Logic saves; zero for a fresh instance (+184: keep: instruments = 8)
    prefix = bytes([0 if fx_pos is None else channels, 0]) + b"\0" * 8 + b"46ia" \
        + struct.pack("<H", instance & 0xFFFF)
    body = prefix + (state_xml or default_state_xml(au)) + b"\0"
    rec = bytes(t) + body
    rec += b"\0" * (-len(rec) % 4)
    rec = bytearray(rec)
    struct.pack_into("<I", rec, 0x1C, len(rec) - 36)
    struct.pack_into("<I", rec, 188, len(rec) - 208)
    if header_version is not None:
        rec[4] = header_version
    return bytes(rec)


def _grow(strip: bytearray, used_slots: list[int]) -> bytearray:
    cap = strip[CAP_AT]
    table = [struct.unpack_from("<I", strip, TABLE_AT + 4 * i)[0] for i in range(cap)]
    need = max([4, cap, *(s + 1 for s in used_slots)])
    table += [0] * (need - len(table))
    for s in used_slots:
        table[s] = 1
    new = strip[:TABLE_AT] + struct.pack(f"<{need}I", *table) + strip[TABLE_AT + 4 * cap:]
    new = bytearray(new)
    new[CAP_AT] = need
    new[0x4E] = 3
    struct.pack_into("<I", new, 0x1C, len(new) - 36)
    return new


def _is_stereo_out(r) -> bool:
    # Logic "Output 1-2" (Stereo Out): OCuA strip type 0x4c with config 49 f7 (CAP-L5)
    # (Logic-saved projects: config 49 f7 on Output 1-2 only; writer projects: on all outputs -> go by the name)
    return bytes(r[:4]) == b"OCuA" and len(r) > 0x72 and struct.unpack_from("<H", r, 0x28)[0] == 0x4C \
        and bytes(r[0x70:0x72]) == b"\x49\xf7" and bytes(r[0x60:0x6C]).lstrip(b" \xa5").startswith(b"Output 1-2")


def stereo_out_uuid(bundle: Path) -> bytes | None:
    from graft_quick_sampler import records
    recs = records((Path(bundle) / "Alternatives/000/ProjectData").read_bytes())
    hit = [bytes(r[-16:]) for r in recs if _is_stereo_out(r)]
    return hit[0] if len(hit) == 1 and hit[0].strip(b"\0") else None


def insert_plugins(src: Path, dst: Path, plan: dict[str, dict], placements: dict | None = None) -> list[str]:
    """plan: {logic track name: {"instrument": au|None, "effects": [au, ...]}} -> report lines.
    Track names are matched exactly first, then by prefix (same rule as the sampler graft).
    Optional "instrument_key" / "effect_keys" (FL profile keys, one per effect) fill `placements`:
    {key: {"strip_uuid", "slot", "au", "track"}} - where each FL plug-in ended up (plug-in automation, KNOWN-BUGS 39)."""
    if dst.exists():
        raise FileExistsError(dst)
    pd_path = src / "Alternatives/000/ProjectData"
    data = pd_path.read_bytes()
    recs = records(data)
    header = data[:24]
    hv = next((r[4] for r in recs if bytes(r[:4]) == b"UCuA"), None)
    strips = {bytes(r[-16:]): i for i, r in enumerate(recs)
              if bytes(r[:4]) == b"OCuA" and len(r) > 0x72 and bytes(r[0x70:0x72]) in (INSTRUMENT_CFG, AUDIO_CFG)}
    tracks: list[tuple[str, int]] = []
    for r in recs:
        if bytes(r[:4]) != b"ivnE":
            continue
        name = track_name(r)
        for uuid, idx in strips.items():
            if uuid.strip(b"\0") and uuid in r and name:
                tracks.append((name.strip(), idx))
    report, used, inserts = [], set(), {}
    instance = 0x4000
    aux_strips = {bytes(r[-16:]): i for i, r in enumerate(recs)
                  if bytes(r[:4]) == b"OCuA" and len(r) > 0x72 and (bytes(r[0x70:0x72]) == b"\xab\xf5" or _is_stereo_out(r))}
    for want, item in sorted(plan.items(), key=lambda kv: -len(kv[0])):
        if item.get("strip_uuid"):  # a Logic aux (real bus, KNOWN-BUGS 18): addressed by its strip, not by name
            idx = aux_strips.get(item["strip_uuid"])
        else:
            idx = next((i for n, i in tracks if n == want and i not in used), None) \
                or next((i for n, i in tracks if n.startswith(want) and i not in used), None)
        if idx is None:
            report.append(f"NOT LOADED (no Logic track named '{want}'): " + ", ".join(
                a["name"] for a in ([item.get("instrument")] if item.get("instrument") else []) + item.get("effects", [])))
            continue
        used.add(idx)
        strip = bytearray(recs[idx])
        strip_idx = struct.unpack_from("<I", strip, 12)[0]
        is_inst_strip = bytes(strip[0x70:0x72]) == INSTRUMENT_CFG
        new_recs, slots = [], []
        inst = item.get("instrument")
        if inst and is_inst_strip:
            if strip[CAP_AT] > 2 and struct.unpack_from("<I", strip, TABLE_AT + 8)[0]:
                report.append(f"{want}: instrument slot already used (sampler) - {inst['name']} not loaded")
            else:
                instance += 1
                new_recs.append(build_record(inst, strip_idx=strip_idx, slot=2, fx_pos=None,
                                             instance=instance, header_version=hv, state_xml=inst.get("_state")))
                slots.append(2)
                if placements is not None and item.get("instrument_key") is not None:
                    placements[item["instrument_key"]] = {"strip_uuid": bytes(strip[-16:]), "slot": 2, "au": inst,
                                                          "track": want}
                report.append(f"{want}: loaded instrument {inst['name']} " +
                              ("(your FL settings)" if inst.get("_state") else "(default sound)"))
        first_fx_slot = 3 if is_inst_strip else 2
        for k, fx in enumerate(item.get("effects", [])[:15]):
            instance += 1
            slot = first_fx_slot + k
            new_recs.append(build_record(fx, strip_idx=strip_idx, slot=slot, fx_pos=slot - 2,
                                         instance=instance, header_version=hv, state_xml=fx.get("_state")))
            slots.append(first_fx_slot + k)
            ekeys = item.get("effect_keys") or []
            if placements is not None and k < len(ekeys) and ekeys[k] is not None:
                placements[ekeys[k]] = {"strip_uuid": bytes(strip[-16:]), "slot": slot, "au": fx, "track": want}
            report.append(f"{want}: loaded effect {k + 1} {fx['name']} " +
                          ("(your FL settings)" if fx.get("_state") else "(default settings)"))
        if new_recs:
            recs[idx] = _grow(strip, slots)
            inserts[idx] = new_recs
    out = bytearray(header)
    for i, r in enumerate(recs):
        out += r
        for extra in inserts.get(i, []):
            out += extra
    struct.pack_into("<I", out, 0x10, len(out) - 24)
    shutil.copytree(src, dst)
    (dst / "Alternatives/000/ProjectData").write_bytes(bytes(out))
    return report
