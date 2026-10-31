"""Load Quick Sampler with the right sample on existing instrument tracks of a .logicx (experimental).

Usage: python graft_quick_sampler.py IN.logicx OUT.logicx --map "Track name=path/to/sample.wav" ...
       [--root "Track name=36"]

For each named instrument track: find its channel strip (OCuA) via the track's ivnE UUID,
give the strip a 4-entry slot array with slot 2 (instrument) in use, and insert a Quick
Sampler UCuA record re-targeted from the genuine Logic 11.0.1 donor. Samples are copied
unchanged into Media/Samples and listed in MetaData.plist under QuicksamplerFiles.
The input bundle is never modified; the output must not exist.

Layout facts used (from Logic-saved donors, see fixtures/logic-11.0.1-donors-2026-10-30):
OCuA +0x1c payload size; +62 slot capacity; +0x4e instrument-strip flag (3 when a
slot-2 UCuA exists); slot array of capacity*4 bytes at +168 (entry=1 when used); last
16 bytes = channel UUID (matches the track's ivnE). UCuA +12 = channel index, +16 = slot.
"""
from __future__ import annotations

import argparse
import plistlib
import re
import shutil
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import quick_sampler_native as qs  # noqa: E402

SLOT_ARRAY_AT, CAP_AT, FLAG_AT = 168, 62, 0x4E
import os
SET_FLAG = os.environ.get("QS_SET_FLAG", "1") == "1"


def records(data: bytes):
    out, pos = [], 24
    while pos + 36 <= len(data):
        size = 36 + struct.unpack_from("<I", data, pos + 0x1C)[0]
        out.append(bytearray(data[pos:pos + size]))
        pos += size
    if pos != len(data):
        raise ValueError("ProjectData does not frame cleanly")
    return out


def track_name(ivne: bytes) -> str | None:
    m = re.findall(rb"[ -~]{3,}", bytes(ivne[4:]))
    return m[0].decode("latin1") if m else None


def grow_strip(ocua: bytearray) -> bytearray:
    if ocua[CAP_AT] != 0 or len(ocua) != 205:
        raise ValueError("only empty 205-byte instrument strips are supported in this alpha")
    out = ocua[:SLOT_ARRAY_AT] + struct.pack("<4I", 0, 0, 1, 0) + ocua[SLOT_ARRAY_AT:]
    out[CAP_AT] = 4
    out[FLAG_AT] = 3 if SET_FLAG else out[FLAG_AT]
    struct.pack_into("<I", out, 0x1C, len(out) - 36)
    return out


def empty_quick_sampler_record() -> bytes:
    donor = (Path(__file__).resolve().parent.parent / "fixtures" / "logic-11.0.1-donors-2026-10-30" / "projects"
             / "PR-Test QS empty.logicx" / "Alternatives" / "000" / "ProjectData")
    for r in records(donor.read_bytes()):
        if bytes(r[:4]) == b"UCuA" and bytes(r[156:168]).split(b"\0")[0] == b"Q-Sampler":
            return bytes(r)
    raise RuntimeError("empty Quick Sampler donor missing")


def graft(src: Path, dst: Path, mapping: dict[str, Path], roots: dict[str, int],
          modes: dict[str, str] | None = None) -> list[str]:
    modes = modes or {}
    if dst.exists():
        raise FileExistsError(dst)
    pd_path = src / "Alternatives/000/ProjectData"
    data = pd_path.read_bytes()
    recs = records(data)
    ucua_version = next((r[4] for r in recs if r[:4] == b"UCuA"), 4)
    donor = qs.donor_quick_sampler_record()
    strips = {bytes(r[-16:]): i for i, r in enumerate(recs) if r[:4] == b"OCuA" and r[0x70:0x72] == b"\x29\xf5"}
    # Audio channel strips (config 0xf7ab) need the same per-track ordinal fix: Logic plays only one
    # region at a time per audio channel, so shared strips made tracks cut each other off.
    audio_strips = {bytes(r[-16:]): i for i, r in enumerate(recs) if r[:4] == b"OCuA" and r[0x70:0x72] == b"\xab\xf7"}
    by_name: dict[str, int] = {}
    candidates: list[tuple[str, int]] = []
    for r in recs:
        if r[:4] == b"ivnE":
            name = track_name(r)
            for uuid, idx in strips.items():
                if uuid in r and uuid.strip(b"\0") and recs[idx][0x60:0x68] != b" Inst 64" and name:
                    candidates.append((name, idx))
    # Exact track-name matches first, then the longest prefix; never put two samplers on one strip
    # ("Perc 1" must not grab the "Perc 17" track).
    used: set[int] = set()
    for exact in (True, False):
        for wanted in sorted(mapping, key=len, reverse=True):
            if wanted in by_name:
                continue
            for name, idx in candidates:
                if idx not in used and (name.strip() == wanted if exact else name.startswith(wanted)):
                    by_name[wanted] = idx
                    used.add(idx)
                    break
    missing = sorted(set(mapping) - set(by_name))
    report, inserts = [f"NOT LOADED (no matching Logic track): {m}" for m in missing], {}
    # Each track's environment object stores its channel-strip ordinal 0x11f bytes before the strip UUID
    # (Logic-saved reference: ordinal = (strip index >> 16) + 1). The writer left every light-op track on
    # one ordinal, which put all of them on a single strip; restore the per-strip value.
    for r in recs:
        if r[:4] != b"ivnE":
            continue
        for uuid, idx in {**strips, **audio_strips}.items():
            pos = bytes(r).find(uuid)
            if pos > 0x11F and uuid.strip(b"\0") and recs[idx][0x60:0x68] != b" Inst 64":
                want = (struct.unpack_from("<I", recs[idx], 12)[0] >> 16) + 1
                if r[pos - 0x11F] != want:
                    report.append(f"rewired {track_name(r)}: channel ordinal {r[pos - 0x11F]} -> {want}")
                    r[pos - 0x11F] = want
    for name, idx in by_name.items():
        if mapping[name] is None:
            # Sample not found on the drives: still give the track a Quick Sampler (empty, Logic's
            # own default patch) so the user can drop a sample in.
            strip = recs[idx]
            channel = struct.unpack_from("<I", strip, 12)[0]
            recs[idx] = grow_strip(strip)
            rec = bytearray(empty_quick_sampler_record())
            struct.pack_into("<I", rec, 12, channel)
            if ucua_version is not None:
                rec[4] = ucua_version
            inserts[idx] = bytes(rec)
            report.append(f"{name}: Quick Sampler loaded EMPTY (sample not found - drop your sample in)")
            continue
        info = qs.probe_wav(mapping[name])
        strip = recs[idx]
        channel = struct.unpack_from("<I", strip, 12)[0]
        recs[idx] = grow_strip(strip)
        inserts[idx] = qs.retarget(donor, info, root_key=roots.get(name, 60), channel_index=channel,
                                       playback_mode=modes.get(name, "classic"),
                                   header_version=ucua_version)
        report.append(f"{name}: Quick Sampler <- {info.file_name} ({info.channels}ch {info.bits}-bit"
                      f"{' float' if info.is_float else ''} {info.rate} Hz, {info.frames} frames), root {roots.get(name, 60)}, {modes.get(name, 'classic')}")
    body = bytearray()
    for i, r in enumerate(recs):
        body += r
        if i in inserts:
            body += inserts[i]
    header = bytearray(data[:24])
    struct.pack_into("<I", header, 0x10, len(body))
    shutil.copytree(src, dst)
    (dst / "Alternatives/000/ProjectData").write_bytes(bytes(header + body))
    samples = dst / "Media/Samples"
    samples.mkdir(parents=True, exist_ok=True)
    meta_path = dst / "Alternatives/000/MetaData.plist"
    meta = plistlib.loads(meta_path.read_bytes())
    files = list(meta.get("QuicksamplerFiles", []))
    for name in by_name:
        if mapping[name] is None:
            continue
        target = samples / mapping[name].name
        if not target.exists():
            shutil.copy2(mapping[name], target)
        rel = f"Samples/{mapping[name].name}"
        if rel not in files:
            files.append(rel)
    meta["QuicksamplerFiles"] = files
    meta_path.write_bytes(plistlib.dumps(meta, fmt=plistlib.FMT_BINARY))
    return report


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("src", type=Path)
    ap.add_argument("dst", type=Path)
    ap.add_argument("--map", action="append", default=[])
    ap.add_argument("--root", action="append", default=[])
    a = ap.parse_args()
    mapping = {k: Path(v) for k, v in (m.split("=", 1) for m in a.map)}
    roots = {k: int(v) for k, v in (m.split("=", 1) for m in a.root)}
    for line in graft(a.src, a.dst, mapping, roots):
        print(line)


if __name__ == "__main__":
    main()


def shared_channel_strips(bundle: Path) -> list[str]:
    """Regression guard for the shared-channel-strip bug: return tracks whose environment object
    points at a channel ordinal already used by another track (empty list = OK)."""
    recs = records((bundle / "Alternatives/000/ProjectData").read_bytes())
    kinds = (b"\x29\xf5", b"\xab\xf7")  # instrument, audio strips
    strips = {bytes(r[-16:]): r for r in recs
              if r[:4] == b"OCuA" and r[0x70:0x72] in kinds and bytes(r[-16:]).strip(b"\0")}
    seen: dict[int, str] = {}
    bad = []
    for r in recs:
        if r[:4] != b"ivnE":
            continue
        for uuid, strip in strips.items():
            pos = bytes(r).find(uuid)
            if pos > 0x11F:
                ordinal = r[pos - 0x11F]
                key = (bytes(strip[0x70:0x72]), ordinal)
                name = track_name(r) or "?"
                if key in seen:
                    bad.append(f"{name} shares channel {ordinal} with {seen[key]}")
                else:
                    seen[key] = name
    return bad
