#!/usr/bin/env python3
"""Dump Quick Sampler (EXS-style) chunk streams found in Logic .pst/.cst/ProjectData files.

Read-only. Usage: python3 -I qs_dump.py FILE [FILE...]

Chunk header (84 bytes, little-endian), as observed in the donors:
  u32 sig      0x0X000101 where X = chunk kind (0 instrument, 1 zone, 2 group,
               3 sample, 4 params, 0x0a view-state bplist, 0x0b file bookmark bplist)
  u32 size     payload length that follows the 84-byte header
  u32 id       index of this chunk among chunks of its kind
  u32 flags
  4s  magic    b'TBOS'
  64s name     NUL-terminated
"""
import struct, sys

KIND = {0: "instrument", 1: "zone", 2: "group", 3: "sample", 4: "params",
        0x0a: "viewstate", 0x0b: "bookmark"}


def cstr(b):
    return b.split(b"\0", 1)[0].decode("utf-8", "replace")


def s8(x):
    return x - 256 if x > 127 else x


def zone(p):
    # Offsets inside the zone payload; meanings follow the public EXS24 layout,
    # checked against the donors where noted in NOTES.
    return dict(
        opts=hex(p[0]), root=p[1], fine=s8(p[2]), pan=s8(p[3]), vol=s8(p[4]),
        volscale=p[5], keylo=p[6], keyhi=p[7], vello=p[9], velhi=p[10],
        start=struct.unpack_from("<I", p, 12)[0], end=struct.unpack_from("<I", p, 16)[0],
        loopstart=struct.unpack_from("<I", p, 20)[0], loopend=struct.unpack_from("<I", p, 24)[0],
        loopxfade=struct.unpack_from("<I", p, 28)[0],
        group=struct.unpack_from("<i", p, 0x58)[0] if len(p) > 0x5c else None,
        sample=struct.unpack_from("<i", p, 0x5c)[0] if len(p) > 0x60 else None,
    )


def sample(p):
    length, rate, bits = struct.unpack_from("<III", p, 4)
    ch = struct.unpack_from("<II", p, 16)
    return dict(frames=length, rate=rate, bits=bits, ch=ch, type=p[0x1c:0x20][::-1].decode("latin1"),
                filesize=struct.unpack_from("<I", p, 0x20)[0],
                folder=cstr(p[0x50:0x150]), file=cstr(p[0x150:0x250]))


def walk(data, label):
    i = 0
    while True:
        i = data.find(b"TBOS", i)
        if i < 0:
            return
        h = i - 16
        if h < 0:
            i += 4
            continue
        sig, size, cid, flags = struct.unpack_from("<IIII", data, h)
        if sig & 0xffff != 0x0101:
            i += 4
            continue
        kind = sig >> 24
        name = cstr(data[i + 4:i + 68])
        p = data[h + 84:h + 84 + size]
        info = ""
        if kind == 1:
            info = zone(p)
        elif kind == 3:
            info = sample(p)
        print(f"{label} @0x{h:06x} {KIND.get(kind, hex(kind)):10} id={cid} flags=0x{flags:08x} size={size} name={name!r} {info}")
        i = h + 84 + size


for f in sys.argv[1:]:
    with open(f, "rb") as fh:
        walk(fh.read(), f.rsplit("/", 1)[-1][:28])
