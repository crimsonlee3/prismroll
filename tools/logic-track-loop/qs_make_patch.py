#!/usr/bin/env python3
"""Wrap a Quick Sampler .pst blob into a channel strip (.cst) and a Logic patch (.patch).

Usage:
  python3 -I qs_make_patch.py DONOR.cst BLOB.pst OUT.patch --name "Track name"
  python3 -I qs_make_patch.py DONOR.cst BLOB.pst OUT.cst

Channel strip layout (NOTES.md, section 2): an OCuA header, then UCuA blocks chained by length.
The Quick Sampler block is the first kind-2 UCuA. In it:
  +0x1C u32  payload length = 0xAC + padded blob length
  +0xBC u32  blob length rounded up to a multiple of 4
  +0xD0      the .pst blob, then zero padding
The donor is only read.
"""
import argparse, os, plistlib, struct, uuid

PAD_FIELD, BLOB_AT, PRE_BLOB = 0xBC, 0xD0, 0xAC


def qs_block(cst):
    u = cst.find(b"UCuA")
    while u >= 0:
        if struct.unpack_from("<H", cst, u + 0x12)[0] == 2 and cst.find(b"MELCPMASTRRP", u, u + 0x200) > 0:
            return u
        u = cst.find(b"UCuA", u + 4)
    raise SystemExit("no Quick Sampler block in donor channel strip")


def build_cst(donor, blob):
    u = qs_block(donor)
    end = u + 36 + struct.unpack_from("<I", donor, u + 0x1C)[0]
    padded = (len(blob) + 3) & ~3
    head = bytearray(donor[u:u + BLOB_AT])
    struct.pack_into("<I", head, 0x1C, PRE_BLOB + padded)
    struct.pack_into("<I", head, PAD_FIELD, padded)
    return donor[:u] + bytes(head) + blob + b"\0" * (padded - len(blob)) + donor[end:]


def build_patch(cst, out_dir, name):
    os.makedirs(out_dir)
    with open(os.path.join(out_dir, "#Root.cst"), "wb") as f:
        f.write(cst)
    # Same keys and values as the Logic-saved PR-Test SKY patch, with a new name and UUID.
    plist = {
        "VersionPatches": 40014,
        "channels": [{
            "Channel_chaStrCategory": "", "Channel_inputIndex_1": -1, "Channel_inputIsBus": False,
            "Channel_instID": 88, "Channel_isMuted": False, "Channel_isSolo": False,
            "Channel_name": name, "Channel_outputIndex": 0, "Channel_outputIsBus": False,
            "Channel_outputIsStereo": True, "Channel_receiveChannel": -1, "Channel_sends": [{}, {}],
            "Channel_seqColorIndex": 9, "Channel_userDidModifySmartControls": False,
            "Filename": "#Root.cst", "Root": True, "Track_icon": 4642,
            "UUID": str(uuid.uuid4()).upper(),
        }],
    }
    with open(os.path.join(out_dir, "data.plist"), "wb") as f:
        plistlib.dump(plist, f, fmt=plistlib.FMT_XML)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("donor_cst"); ap.add_argument("blob"); ap.add_argument("out")
    ap.add_argument("--name", help="track name for a .patch (default: output file name)")
    a = ap.parse_args()
    cst = build_cst(open(a.donor_cst, "rb").read(), open(a.blob, "rb").read())
    if a.out.endswith(".patch"):
        build_patch(cst, a.out, a.name or os.path.splitext(os.path.basename(a.out))[0])
    else:
        with open(a.out, "wb") as f:
            f.write(cst)
    print(f"wrote {a.out} (channel strip {len(cst)} bytes)")


if __name__ == "__main__":
    main()
