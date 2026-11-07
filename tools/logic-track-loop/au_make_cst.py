#!/usr/bin/env python3
"""Make a Logic channel strip (.cst) that loads any instrument Audio Unit with a given state.

Usage:
  python3 -I au_make_cst.py TEMPLATE.cst PRESET.aupreset OUT.cst [--name TRACK_NAME] [--plugin-name NAME]

TEMPLATE is a Logic-saved .cst whose instrument is an Audio Unit (here: PR-Test SKY Atlas Bounce.cst).
PRESET is an .aupreset (the AU ClassInfo plist, as PrismRoll's channel transfer writes it).

Instrument UCuA block (kind 2), layout read from the template (NOTES.md, section 5):
  +0x1C u32  payload length = 0xAC + padded XML length
  +0x9C      plugin display name, 12 bytes, NUL padded
  +0xA8 u32  manufacturer   +0xAC u32 type   +0xB0 u32 subtype   (little-endian four-char codes)
  +0xBC u32  XML length rounded up to a multiple of 4
  +0xD0      the AU ClassInfo as an XML plist, then zero padding
The kind-6 block holds the strip's file name (shown as the track name); it is rewritten to NAME.
Everything else is copied from the template. Inputs are only read.
"""
import argparse, plistlib, struct

PAYLOAD_PRE, PAD_FIELD, XML_AT, NAME_AT, CODES_AT = 0xAC, 0xBC, 0xD0, 0x9C, 0xA8


def blocks(cst):
    u = cst.find(b'UCuA')
    while 0 <= u < len(cst):
        ln = struct.unpack_from('<I', cst, u + 0x1C)[0]
        yield u, struct.unpack_from('<H', cst, u + 0x12)[0], ln
        u += 36 + ln
        if cst[u:u + 4] != b'UCuA':
            break


def build(template, preset, name, plugin_name):
    info = plistlib.loads(preset)
    for k in ('type', 'subtype', 'manufacturer'):
        if not isinstance(info.get(k), int):
            raise SystemExit(f'preset has no integer {k!r}; is it an .aupreset?')
    xml = plistlib.dumps(info, fmt=plistlib.FMT_XML)
    padded = (len(xml) + 3) & ~3
    out = bytearray(template)
    for u, kind, ln in reversed(list(blocks(template))):   # back to front, so earlier offsets stay valid
        if kind == 2 and b'<?xml' in template[u + XML_AT:u + XML_AT + 64]:
            head = bytearray(template[u:u + XML_AT])
            struct.pack_into('<I', head, 0x1C, PAYLOAD_PRE + padded)
            struct.pack_into('<I', head, PAD_FIELD, padded)
            struct.pack_into('<3I', head, CODES_AT, info['manufacturer'], info['type'], info['subtype'])
            head[NAME_AT:NAME_AT + 12] = plugin_name.encode('utf-8')[:11].ljust(12, b'\0')
            out[u:u + 36 + ln] = bytes(head) + xml + b'\0' * (padded - len(xml))
            break
    else:
        raise SystemExit('template has no Audio Unit instrument block')
    for u, kind, ln in blocks(bytes(out)):
        if kind == 6:   # file-name block: name at body +0x10, NUL padded to the block's fixed size
            area = 36 + 0x10, 36 + ln - 0x30
            label = (name + '.patch').encode('utf-8')[:area[1] - area[0] - 1]
            out[u + area[0]:u + area[1]] = label.ljust(area[1] - area[0], b'\0')
    return bytes(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('template'); ap.add_argument('preset'); ap.add_argument('out'); ap.add_argument('--name'); ap.add_argument('--plugin-name')
    a = ap.parse_args()
    info = plistlib.loads(open(a.preset, 'rb').read())
    name = a.name or str(info.get('name', 'Instrument'))
    with open(a.out, 'wb') as f:
        f.write(build(open(a.template, 'rb').read(), open(a.preset, 'rb').read(), name, a.plugin_name or name))
    print(f'wrote {a.out}')


if __name__ == '__main__':
    main()
