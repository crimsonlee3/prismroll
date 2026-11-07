#!/usr/bin/env python3
"""Turn a PrismRoll channel transfer into ONE Logic loop file: instrument + MIDI.

Usage:
  python3 -I transfer_to_loop.py TEMPLATE.cst TRANSFER_DIR OUT_DIR [--rate 44100|48000] [--bpm N]

TRANSFER_DIR is a folder PrismRoll writes to ~/Library/PrismRoll/Channel Transfers (manifest.json,
child-au.aupreset, notes.mid). Drag the resulting .caf into Logic's arrange area below the last track:
Logic creates a software-instrument track with that AU and state, plus the notes as a MIDI region.
The transfer is only read.
"""
import argparse, json, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import au_make_cst, loopplus_make  # noqa: E402


def convert(template, transfer, out_dir, rate=44100, bpm=None):
    m = json.load(open(os.path.join(transfer, 'manifest.json')))
    if m.get('format') != 'prismroll-channel-transfer':
        raise SystemExit('not a PrismRoll channel transfer')
    src = m.get('source', {})
    if src.get('kind') != 'au':
        raise SystemExit(f"source kind {src.get('kind')!r} is not supported yet (only Audio Unit instruments)")
    plugin = src.get('plugin', {})
    plugin_name = plugin.get('name', 'Instrument')
    track = f"{plugin_name} (PrismRoll ch {m.get('channelIndex', '?')})"
    preset = open(os.path.join(transfer, src.get('nativePresetFile', 'child-au.aupreset')), 'rb').read()
    cst = au_make_cst.build(open(template, 'rb').read(), preset, track, plugin_name)
    midi = open(os.path.join(transfer, m.get('midiScoreFile', 'notes.mid')), 'rb').read()
    ppq, end, file_bpm = loopplus_make.smf_info(midi)
    beats = max(4, 4 * -(-end // (ppq * 4)))
    data = loopplus_make.build(cst, midi, beats, bpm or file_bpm or 120.0, rate)
    os.makedirs(out_dir, exist_ok=True)
    out = os.path.join(out_dir, re.sub(r'[/:]', '-', track) + '.caf')
    with open(out, 'wb') as f:
        f.write(data)
    return out, beats


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('template'); ap.add_argument('transfer'); ap.add_argument('out_dir')
    ap.add_argument('--rate', type=int, default=44100); ap.add_argument('--bpm', type=float)
    a = ap.parse_args()
    out, beats = convert(a.template, a.transfer, a.out_dir, a.rate, a.bpm)
    print(f'wrote {out} ({beats} beats)')


if __name__ == '__main__':
    main()
