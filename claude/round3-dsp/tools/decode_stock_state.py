#!/usr/bin/env python3
"""Decode the state blobs Logic stores for its own (stock) plug-ins.

A stock plug-in insert in `ProjectData` is one `UCuA` record. Inside its payload:

    +0x78  12 bytes   display name, NUL padded ("ChromaVerb", "SilverVerb", "Flanger",
                      "Arpeggiator", also instruments such as "Klopfgeist")
    +0x84   4 bytes   "GAME"
    +0x88  ..         fixed fields (not decoded here)
    +0xAC  ..         a Logic `.pst` preset: the plug-in's state

The `.pst` format is the fixed "GAMETSPP" envelope (also documented in
`fl2logic-ref/fl-logic-tests/daw2logic/third_party/LogicFiles/Sources/Models/PST_FORMAT.md`):

    0x00 u32 LE  file size in bytes (`24 + 4 * dataSize` for the effects here)
    0x04 u32 LE  format version (1)
    0x08 u32 LE  data size: the number of parameter floats
    0x0C 8 bytes magic "GAMETSPP"
    0x14 u32 LE  flags (a plug-in-specific constant, e.g. 0x11f for ChromaVerb)
    0x18 ...     payload: `dataSize` little-endian IEEE-754 float32 parameter values

So the values start at the magic + 12, not at a 4-byte boundary of the file: the record
starts at an odd offset and the 24-byte PST header is not a multiple of 16. The bytes after
the parameter floats (when the envelope is longer than the parameters) hold Logic's padding
sentinel `caf24971` or a nested binary plist (the Arpeggiator's step grid).

Usage:
    python3 decode_stock_state.py path/to/proj.logicx [--json]
    python3 decode_stock_state.py path/to/ProjectData [--json]
    python3 decode_stock_state.py --pst file.pst

Prints one line per parameter: `Plug-in: index = value`.
"""

from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

MAGIC = b"\x23\x47\xc0\xab"  # ProjectData signature
ROOT_HEADER = 0x18
RECORD_HEADER = 0x24
NAME_AT = 0x78  # in the UCuA payload
GAME_AT = 0x84
PST_AT = 0xAC  # name + GAME + 40 bytes of fixed fields
PST_HEADER = 24
PST_MAGIC = b"GAMETSPP"
PST_MAGIC_AT = 0x0C
PST_VERSION_AT = 0x04
PST_DATA_SIZE_AT = 0x08
PST_FILE_SIZE_AT = 0x00
PST_FLAGS_AT = 0x14


def u32(b: bytes, off: int) -> int:
    return struct.unpack_from("<I", b, off)[0]


def records(data: bytes) -> list[tuple[bytes, int, bytes]]:
    """`ProjectData`'s flat record list as (tag, file offset, whole record bytes)."""
    if data[:4] != MAGIC:
        raise ValueError("not a ProjectData (bad signature)")
    end = ROOT_HEADER + u32(data, 0x10)
    if end > len(data):
        raise ValueError(f"root frame claims {end} bytes, file has {len(data)}")
    out: list[tuple[bytes, int, bytes]] = []
    pos = ROOT_HEADER
    while pos + RECORD_HEADER <= end:
        tag = data[pos : pos + 4]
        if tag == MAGIC:
            size = ROOT_HEADER + u32(data, pos + 0x10)
        else:
            if not all(0x20 <= c < 0x7F for c in tag):
                raise ValueError(f"desync: non-printable tag at {pos:#x}")
            size = RECORD_HEADER + u32(data, pos + 0x1C)
        if size < RECORD_HEADER or pos + size > end:
            raise ValueError(f"bad record size {size} for {tag!r} at {pos:#x}")
        out.append((tag, pos, data[pos : pos + size]))
        pos += size
    if pos != end:
        raise ValueError(f"record walk ended at {pos:#x}, root end is {end:#x}")
    return out


def pst_floats(blob: bytes) -> tuple[bytes, int, int, int, int, list[float]]:
    """Header fields and parameter floats of one `GAMETSPP` blob."""
    if len(blob) < PST_HEADER:
        raise ValueError("shorter than the 24-byte PST header")
    file_size = u32(blob, PST_FILE_SIZE_AT)
    version = u32(blob, PST_VERSION_AT)
    data_size = u32(blob, PST_DATA_SIZE_AT)
    flags = u32(blob, PST_FLAGS_AT)
    magic = blob[PST_MAGIC_AT : PST_MAGIC_AT + 8]
    if magic != PST_MAGIC:
        raise ValueError(f"missing GAMETSPP magic, found {magic!r}")
    if version < 1 or data_size == 0:
        raise ValueError(f"implausible PST header: version {version}, data size {data_size}")
    # `dataSize` is the parameter count for the effects, but not for every plug-in: the
    # metronome (Klopfgeist) declares 15 and stores 10 floats. Decode what the bytes hold.
    available = (len(blob) - PST_HEADER) // 4
    count = min(data_size, available)
    if count == 0:
        raise ValueError("no parameter floats")
    values = list(struct.unpack_from(f"<{count}f", blob, PST_HEADER))
    return magic, file_size, version, data_size, flags, values


def insert_name(payload: bytes) -> str:
    raw = payload[NAME_AT : NAME_AT + 12]
    return raw.split(b"\x00", 1)[0].decode("latin-1").strip()


def game_inserts(data: bytes):
    """Every `UCuA` record whose payload carries a GAME (stock plug-in) insert."""
    for tag, offset, raw in records(data):
        if tag != b"UCuA":
            continue
        payload = raw[RECORD_HEADER:]
        if payload[GAME_AT : GAME_AT + 4] != b"GAME":
            continue
        name = insert_name(payload)
        pst = payload[PST_AT:]
        if not name or len(pst) < PST_HEADER:
            continue
        magic, file_size, version, data_size, flags, values = pst_floats(pst)
        if file_size > len(pst):
            # The envelope is padded up to Logic's record boundary (the Arpeggiator's 586-byte
            # preset sits in 588 record bytes), so the header's own size is authoritative.
            raise ValueError(f"{name}: PST claims {file_size} bytes, {len(pst)} available")
        yield name, offset, raw, magic, file_size, version, data_size, flags, values


def decode_project(path: Path) -> list[dict]:
    if path.is_dir():
        data = (path / "Alternatives" / "000" / "ProjectData").read_bytes()
    else:
        data = path.read_bytes()
    out = []
    for name, offset, _raw, magic, file_size, version, data_size, flags, values in game_inserts(data):
        out.append(
            {
                "plugin": name,
                "record_offset": offset,
                "pst_file_size": file_size,
                "pst_version": version,
                "parameter_count": data_size,
                "pst_flags": flags,
                "values": values,
            }
        )
    return out


def print_project(path: Path) -> None:
    inserts = decode_project(path)
    print(f"{path}: {len(inserts)} stock plug-in state blob(s)")
    for insert in inserts:
        print(
            f"\n{insert['plugin']}  (UCuA record at {insert['record_offset']}, "
            f"PST {insert['pst_file_size']} bytes, version {insert['pst_version']}, "
            f"flags 0x{insert['pst_flags']:x}, {insert['parameter_count']} parameters)"
        )
        for index, value in enumerate(insert["values"]):
            print(f"  {index:3d} = {value!r}")


def print_pst(path: Path) -> None:
    magic, file_size, version, data_size, flags, values = pst_floats(path.read_bytes())
    print(
        f"{path}: {file_size} bytes, version {version}, flags 0x{flags:x}, "
        f"{data_size} parameters"
    )
    for index, value in enumerate(values):
        print(f"  {index:3d} = {value!r}")


def main(argv: list[str]) -> int:
    rest = argv[1:]
    as_json = "--json" in rest
    as_pst = "--pst" in rest
    # Both switches consume no value: drop them before taking the path, or `--pst file.pst`
    # looks for a file called "--pst".
    args = [a for a in rest if a not in ("--json", "--pst")]
    if not args:
        print(__doc__)
        return 2
    target = Path(args[0])
    if as_pst or target.suffix.lower() == ".pst":
        print_pst(target)
        return 0
    if as_json:
        print(json.dumps(decode_project(target), indent=1))
    else:
        print_project(target)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
