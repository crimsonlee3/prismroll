"""Native Quick Sampler state from a genuine Logic Pro 11.0.1 donor (experimental).

Quick Sampler's instrument state lives in a `UCuA` record (slot 2) right after the
instrument channel's `OCuA` strip in ProjectData. Its payload holds a `.pst` whose body
is the sampler-instrument chunk format (EXS-style 'SOBT' chunks: header, zones, groups,
one sample chunk, parameters) plus a macOS bookmark/URL for the sample.

This module re-targets the donor state to another sample by rewriting documented
fixed-size fields only (names, frame count, rate, bit depth, channels, file size,
directory, file name, zone end points, root key). Every offset below was read from
the donor in fixtures/logic-11.0.1-donors-2026-10-30; nothing is invented. The donor's
bookmark/URL still name the donor path; whether Logic relinks by the fixed fields and
the project's Media/Samples folder must be proven in Logic before claiming playback.
"""
from __future__ import annotations

import struct
from dataclasses import dataclass
from pathlib import Path

DONOR = (Path(__file__).resolve().parent.parent / "fixtures" / "logic-11.0.1-donors-2026-10-30"
         / "projects" / "PR-Test QS loaded.logicx" / "Alternatives" / "000" / "ProjectData")
DONOR_SAMPLE_STEM = b"QS-test-C4-sine"
# Byte diff of the donor record vs. the same project re-saved in Logic 11.0.1 with the
# ONE SHOT tab selected ("PR-Test QS oneshot", 2026-10-31). Zone/group flags + group swap.
# Offsets are absolute within the donor UCuA record (retarget edits it in place, no resizing).
ONE_SHOT_PATCH = ((0x2C8, 1), (0x668, 1), (0x6B3, 1), (0x793, 17), (0xEE6, 1))
SIG = b"TBOS"
CHUNK_HEADER = 84  # 16-byte header + 'TBOS' + 64-byte name
TYPE_ZONE, TYPE_SAMPLE = 1, 3


class QuickSamplerStateError(ValueError):
    pass


def _records(data: bytes):
    pos = 24
    while pos + 36 <= len(data):
        size = 36 + struct.unpack_from("<I", data, pos + 0x1C)[0]
        yield pos, data[pos:pos + 4], data[pos:pos + size]
        pos += size


def donor_quick_sampler_record(donor: Path = DONOR) -> bytes:
    data = donor.read_bytes()
    hits = [rec for _, tag, rec in _records(data) if tag == b"UCuA" and b"Q-Sampler" in rec[:400]
            and DONOR_SAMPLE_STEM in rec]
    if len(hits) != 1:
        raise QuickSamplerStateError(f"expected one loaded Quick Sampler record in donor, found {len(hits)}")
    return hits[0]


def _chunks(rec: bytes):
    """Yield (offset, type, total_len) for each sampler chunk in the record."""
    i = rec.find(SIG)
    while i >= 16:
        start = i - 16
        if rec[start:start + 3] != b"\x01\x01\x00":
            break
        ctype = rec[start + 3]
        size = struct.unpack_from("<I", rec, start + 4)[0]
        yield start, ctype, CHUNK_HEADER + size
        nxt = rec.find(SIG, start + CHUNK_HEADER + size)
        if nxt < 0:
            break
        i = nxt


def _put_cstr(buf: bytearray, at: int, width: int, text: str):
    raw = text.encode("utf-8")
    if len(raw) >= width:
        raise QuickSamplerStateError(f"{text!r} does not fit a {width}-byte field")
    buf[at:at + width] = raw + b"\0" * (width - len(raw))


@dataclass(frozen=True)
class SampleInfo:
    file_name: str
    frames: int
    rate: int
    bits: int
    channels: int
    file_size: int
    data_offset: int = 44
    is_float: bool = False


def probe_wav(path: Path) -> SampleInfo:
    """Parse RIFF/WAVE chunks (PCM or IEEE float, incl. WAVE_FORMAT_EXTENSIBLE)."""
    raw = path.read_bytes()
    if raw[:4] != b"RIFF" or raw[8:12] != b"WAVE":
        raise QuickSamplerStateError(f"{path.name}: not a RIFF/WAVE file")
    pos, fmt, data = 12, None, None
    while pos + 8 <= len(raw):
        cid, size = raw[pos:pos + 4], struct.unpack_from("<I", raw, pos + 4)[0]
        if cid == b"fmt ":
            tag, ch, rate, _, align, bits = struct.unpack_from("<HHIIHH", raw, pos + 8)
            if tag == 0xFFFE and size >= 40:
                tag = struct.unpack_from("<H", raw, pos + 8 + 24)[0]
            fmt = (tag, ch, rate, align, bits)
        elif cid == b"data":
            data = (pos + 8, size)
        pos += 8 + size + (size & 1)
    if not fmt or not data:
        raise QuickSamplerStateError(f"{path.name}: missing fmt or data chunk")
    tag, ch, rate, align, bits = fmt
    if tag not in (1, 3):
        raise QuickSamplerStateError(f"{path.name}: unsupported WAV format tag {tag}")
    frames = min(data[1], len(raw) - data[0]) // align
    return SampleInfo(path.name, frames, rate, bits, ch, len(raw), data[0], tag == 3)


def retarget(record: bytes, sample: SampleInfo, *, root_key: int = 60, fine_cents: int = 0,
             sample_dir: str = "Samples", channel_index: int | None = None,
             header_version: int | None = None, playback_mode: str = "classic") -> bytes:
    """Return a copy of the donor Quick Sampler UCuA record pointing at `sample`."""
    if not 0 <= root_key <= 127 or not -50 <= fine_cents <= 50:
        raise QuickSamplerStateError("root key / fine tune out of range")
    buf = bytearray(record)
    old_stem = DONOR_SAMPLE_STEM.decode()
    new_stem = Path(sample.file_name).stem
    donor_frames = None
    for start, ctype, _ in _chunks(bytes(buf)):
        name_at = start + 20
        name = bytes(buf[name_at:name_at + 64]).split(b"\0")[0].decode("utf-8", "replace")
        if ctype == TYPE_SAMPLE:
            d = start + CHUNK_HEADER
            donor_frames = struct.unpack_from("<I", buf, d + 4)[0]
            _put_cstr(buf, name_at, 64, sample.file_name)
            struct.pack_into("<IIIIII", buf, d, sample.data_offset, sample.frames, sample.rate,
                             sample.bits, sample.channels, sample.channels)
            struct.pack_into("<I", buf, d + 32, sample.file_size)
            _put_cstr(buf, start + 164, 256, sample_dir)
            _put_cstr(buf, start + 420, 256, sample.file_name)
        elif old_stem in name:
            _put_cstr(buf, name_at, 64, name.replace(old_stem, new_stem))
    if donor_frames is None:
        raise QuickSamplerStateError("donor has no sample chunk")
    for start, ctype, _ in _chunks(bytes(buf)):
        if ctype != TYPE_ZONE:
            continue
        d = start + CHUNK_HEADER
        if buf[d + 1] == 60:  # the zone mapped with the donor's detected root (C3 = MIDI 60)
            buf[d + 1] = root_key
            buf[d + 2] = fine_cents & 0xFF
        for off in range(d, d + 64, 4):
            v = struct.unpack_from("<I", buf, off)[0]
            if v == donor_frames:
                struct.pack_into("<I", buf, off, sample.frames)
            elif v == donor_frames - 1:
                struct.pack_into("<I", buf, off, sample.frames - 1)
    _put_cstr(buf, 50, 60, Path(sample.file_name).stem[:50] + ".pst")  # preset label shown on the strip
    if playback_mode == "one_shot":
        for off, val in ONE_SHOT_PATCH:
            buf[off] = val
    elif playback_mode != "classic":
        raise QuickSamplerStateError(f"unsupported playback mode {playback_mode!r}")
    if channel_index is not None:
        struct.pack_into("<I", buf, 12, channel_index)
    if header_version is not None:
        buf[4] = header_version
    return bytes(buf)
