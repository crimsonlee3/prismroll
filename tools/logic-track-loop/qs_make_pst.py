#!/usr/bin/env python3
"""Build a Quick Sampler .pst for a WAV file, using a donor .pst as the template.

Usage:
  python3 -I qs_make_pst.py DONOR.pst SAMPLE.wav OUT.pst --root 60 [--fine 0] [--keep-bookmark]

What it rewrites (layout documented in NOTES.md, section 2):
  - sample chunk (kind 3): frames, rate, bits, channels, file size, folder, filename
  - every zone (kind 1): root key, fine tune, sample end, loop points clamped to the new length,
    and zone names that embed the old filename
  - params chunk (kind 4): param 308 (root key) and 309 (fine tune)
  - view-state chunk (0x0A): viewEndSample
  - bookmark chunk (0x0B): dropped by default so Logic must resolve folder + filename
  - leading u32 total length
The donor file is only read.
"""
import argparse, os, struct, wave

HDR = 84  # chunk header: sig, size, id, flags, 'TBOS', name[64]


def chunks(b):
    """Yield (offset, kind, size) for each chunk in a .pst blob."""
    i = b.find(b"TBOS") - 16
    while 0 <= i and i + HDR <= len(b) and b[i + 16:i + 20] == b"TBOS":
        sig, size = struct.unpack_from("<II", b, i)
        yield i, sig >> 24, size
        i += HDR + size


def set_name(b, off, name):
    raw = name.encode()[:63]
    b[off + 20:off + 84] = raw + b"\0" * (64 - len(raw))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("donor"); ap.add_argument("wav"); ap.add_argument("out")
    ap.add_argument("--root", type=int, required=True, help="MIDI note of the sample's pitch (60 = middle C)")
    ap.add_argument("--fine", type=int, default=0, help="fine tune in cents")
    ap.add_argument("--keep-bookmark", action="store_true", help="keep the donor's bookmark chunk (it will point at the donor's sample)")
    a = ap.parse_args()

    donor = open(a.donor, "rb").read()
    wav_path = os.path.abspath(a.wav)
    with wave.open(wav_path) as w:
        frames, rate, bits, ch = w.getnframes(), w.getframerate(), w.getsampwidth() * 8, w.getnchannels()
    folder, fname = os.path.split(wav_path)
    stem = os.path.splitext(fname)[0]

    parts = [bytearray(donor[:next(chunks(donor))[0]])]  # blob header up to first chunk
    old_name, old_frames = None, None
    for off, kind, size in chunks(donor):
        c = bytearray(donor[off:off + HDR + size])
        p = HDR
        if kind == 3:  # sample
            old_name = c[p + 0x150:p + 0x250].split(b"\0", 1)[0].decode()
            old_frames = struct.unpack_from("<I", c, p + 4)[0]
            struct.pack_into("<III", c, p + 4, frames, rate, bits)
            struct.pack_into("<II", c, p + 16, ch, ch)
            struct.pack_into("<I", c, p + 0x20, os.path.getsize(wav_path))
            for o, s in ((0x50, folder), (0x150, fname)):
                raw = s.encode()
                assert len(raw) < 256, f"path too long for the 256-byte field: {s}"
                c[p + o:p + o + 256] = raw + b"\0" * (256 - len(raw))
            set_name(c, 0, fname)
        elif kind == 0x0B and not a.keep_bookmark:
            continue
        parts.append(c)

    # Second pass: fields that reference the sample, now that the old filename is known.
    for c in parts[1:]:
        kind = struct.unpack_from("<I", c, 0)[0] >> 24
        p = HDR
        if kind == 1:  # zone
            # A slice zone sits on one key and is rooted there (donor: 36/36/36); it keeps its key.
            is_slice = c[p + 6] == c[p + 7] == c[p + 1]
            if not is_slice:
                c[p + 1] = a.root
                c[p + 2] = a.fine & 0xFF
            end = frames - 1
            struct.pack_into("<I", c, p + 16, end)
            ls, le = struct.unpack_from("<II", c, p + 20)
            if le == old_frames or le > frames:  # "to end of file" follows the new length; others get clamped
                ls, le = min(ls, end), frames
            struct.pack_into("<II", c, p + 20, ls, le)
            name = c[20:84].split(b"\0", 1)[0].decode()
            if old_name:
                name = name.replace(old_name, fname).replace(os.path.splitext(old_name)[0], stem)
            set_name(c, 0, name)
        elif kind == 4:  # params: u32 n, n u8 ids, n s16 values, then (u16 id, s16 value) pairs
            n = struct.unpack_from("<I", c, p)[0]
            j = p + 4 + 3 * n
            while j + 4 <= len(c):
                pid = struct.unpack_from("<H", c, j)[0]
                if pid == 308:
                    struct.pack_into("<h", c, j + 2, a.root)
                elif pid == 309:
                    struct.pack_into("<h", c, j + 2, a.fine)
                j += 4
        elif kind == 0x0A:  # NSKeyedArchiver int for viewEndSample, stored as 0x12 + big-endian u32
            k = c.find(b"\x12" + struct.pack(">I", old_frames))
            if k >= 0:
                c[k + 1:k + 5] = struct.pack(">I", frames)

    out = b"".join(parts)
    out = struct.pack("<I", len(out)) + out[4:]
    open(a.out, "wb").write(out)
    print(f"wrote {a.out}: {len(out)} bytes, sample {fname} ({frames} frames, {rate} Hz, {bits}-bit, {ch} ch), root {a.root}, fine {a.fine}")


if __name__ == "__main__":
    main()
