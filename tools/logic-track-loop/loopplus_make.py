#!/usr/bin/env python3
"""Build an "Apple Loop Plus" CAF: one file that gives Logic a new track with an instrument AND a MIDI part.

Usage:
  python3 -I loopplus_make.py STRIP OUT.caf [--midi PART.mid] [--beats N] [--bpm N] [--rate 44100|48000] [--force]

STRIP is a Logic .cst, or a .patch folder (its #Root.cst is used).
Drag OUT.caf into Logic's arrange area BELOW the last track (not onto the track headers).
Verified live in Logic 11.0.1 on 2026-11-07 (NOTES.md, sections 1 and 4).

Layout, copied from Logic's shipped green loops and MAFiles' chunk-ID table:
  caff header, then chunks:
    desc                       16-bit big-endian stereo PCM
    uuid 29819273-...  'basc'  u32 pair count, then key\\0value\\0 pairs (beat count, key, category...)
    uuid 0352811b-...  'trns'  header (0, 0x00010000, divisions, 0, count), then count x (0x00010000, 0, frame):
                               a sixteenth-note grid from 0 to the loop end. REQUIRED: without it Logic
                               imports the file as plain audio.
    uuid 52461c71-...  'CHSV'  a channel strip in the same OCuA/UCuA format as a .cst file
    midi                       a Standard MIDI File
    info                       comments
    data                       u32 edit count, then the PCM frames (silence)
Length: --beats, else the MIDI part's length rounded up to whole 4/4 bars, else 4 beats.
Tempo: --bpm, else the MIDI part's first tempo event, else 120. Inputs are only read.
"""
import argparse, math, os, struct

UUID = {'basc': '29819273b5bf4aefb78d62d1ef90bb2c', 'trns': '0352811b9d5d42e1882d6af61a6b330c',
        'CHSV': '52461c716a21436087d87493ae78fac8'}


def chunk(tag, body):
    return tag + struct.pack('>q', len(body)) + body


def uuid_chunk(kind, body):
    return chunk(b'uuid', bytes.fromhex(UUID[kind]) + body)


def var(n):
    out = [n & 0x7F]
    while n > 0x7F:
        n >>= 7; out.insert(0, (n & 0x7F) | 0x80)
    return bytes(out)


def read_var(d, i):
    n = 0
    while True:
        b = d[i]; i += 1; n = (n << 7) | (b & 0x7F)
        if not b & 0x80:
            return n, i


def smf_info(d):
    """Return (ppq, end tick of the longest track, first tempo in BPM or None)."""
    if d[:4] != b'MThd':
        raise SystemExit('MIDI part must be a Standard MIDI File')
    hlen, _fmt, ntrk, div = struct.unpack('>IHHH', d[4:14])
    if div & 0x8000:
        raise SystemExit('SMPTE-timed MIDI files are not supported; save with ticks per quarter note')
    i, end, bpm = 8 + hlen, 0, None
    for _ in range(ntrk):
        if d[i:i + 4] != b'MTrk':
            break
        n = struct.unpack('>I', d[i + 4:i + 8])[0]; j, stop, t, run = i + 8, i + 8 + n, 0, 0
        while j < stop:
            dt, j = read_var(d, j); t += dt
            s = d[j]
            if s == 0xFF:
                typ = d[j + 1]; ln, j = read_var(d, j + 2)
                if typ == 0x51 and bpm is None:
                    bpm = 60_000_000 / int.from_bytes(d[j:j + 3], 'big')
                j += ln
            elif s in (0xF0, 0xF7):
                ln, j = read_var(d, j + 1); j += ln
            else:
                if s & 0x80:
                    run = s; j += 1
                j += 1 if (run & 0xF0) in (0xC0, 0xD0) else 2
        end = max(end, t); i = stop
    return div, end, bpm


def default_midi(bpm, beats, ppq=480):
    ev = bytearray()
    ev += var(0) + b'\xff\x51\x03' + round(60_000_000 / bpm).to_bytes(3, 'big')
    ev += var(0) + b'\xff\x58\x04\x04\x02\x18\x08'
    notes = [60, 64, 67, 72]
    for i in range(beats):
        n = notes[i % 4]
        ev += var(0 if i == 0 else 10) + bytes([0x90, n, 100])
        ev += var(ppq - 10) + bytes([0x80, n, 0])
    ev += var(0) + b'\xff\x2f\x00'
    return b'MThd' + struct.pack('>IHHH', 6, 0, 1, ppq) + b'MTrk' + struct.pack('>I', len(ev)) + bytes(ev)


def build(cst, midi, beats, bpm, rate=44100, key='C'):
    frames = round(rate * 60 * beats / bpm)
    tags = [('beat count', str(beats)), ('key signature', key), ('key type', 'major'),
            ('time signature', '4/4'), ('category', 'Keyboards'), ('subcategory', 'Synthesizer'),
            ('genre', 'Other Genre'), ('descriptors', 'Single,Part,Melodic')]
    basc = struct.pack('>I', len(tags)) + b''.join(k.encode() + b'\0' + v.encode() + b'\0' for k, v in tags)
    div = beats * 4
    trns = struct.pack('>5I', 0, 0x10000, div, 0, div + 1) + b''.join(
        struct.pack('>3I', 0x10000, 0, round(i * frames / div)) for i in range(div + 1))
    desc = struct.pack('>d4sIIIII', float(rate), b'lpcm', 0, 4, 1, 2, 16)
    info = struct.pack('>I', 1) + b'comments\0Creator: PrismRoll\0'
    data = struct.pack('>I', 0) + b'\0' * (frames * 4)
    return (b'caff' + struct.pack('>HH', 1, 0) + chunk(b'desc', desc) + uuid_chunk('basc', basc)
            + uuid_chunk('trns', trns) + uuid_chunk('CHSV', cst) + chunk(b'midi', midi)
            + chunk(b'info', info) + chunk(b'data', data))


def read_strip(path):
    if os.path.isdir(path):
        path = os.path.join(path, '#Root.cst')
    cst = open(path, 'rb').read()
    if not cst.startswith(b'OCuA'):
        raise SystemExit('channel strip must start with OCuA (a Logic .cst or .patch)')
    return cst


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('strip'); ap.add_argument('out')
    ap.add_argument('--midi'); ap.add_argument('--beats', type=int); ap.add_argument('--bpm', type=float)
    ap.add_argument('--rate', type=int, default=44100, choices=[44100, 48000, 88200, 96000])
    ap.add_argument('--force', action='store_true', help='overwrite OUT if it exists')
    a = ap.parse_args()
    cst = read_strip(a.strip)
    if a.midi:
        midi = open(a.midi, 'rb').read()
        ppq, end, file_bpm = smf_info(midi)
        beats = a.beats or max(4, 4 * math.ceil(end / ppq / 4))
        bpm = a.bpm or file_bpm or 120.0
    else:
        bpm = a.bpm or 120.0; beats = a.beats or 4
        midi = default_midi(bpm, beats)
    if os.path.exists(a.out) and not a.force:
        raise SystemExit(f'{a.out} exists; not overwriting (use --force)')
    with open(a.out, 'wb') as f:
        f.write(build(cst, midi, beats, bpm, a.rate))
    print(f'wrote {a.out} ({beats} beats at {bpm:g} BPM, {a.rate} Hz)')


if __name__ == '__main__':
    main()
