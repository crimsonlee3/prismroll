"""Settings-transfer rules (KNOWN-BUGS 22): formats copied from Traven's Logic saves, gated per AU."""
import plistlib
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import base64  # noqa: E402

from plugin_identity import wrapper_identity  # noqa: E402
from settings_rules import state_for, ubjson, uad_bank_layout  # noqa: E402

b64 = lambda b: base64.b64encode(b).decode()


def _vst3(component: bytes, product='X', vendor='V') -> dict:
    st = b'\x01\x00\x00\x00' + b'\x00' * 80 + struct.pack('<Q', len(component)) + component + b'\x02' + b'\x00' * 11
    payload = b'\x01\x00\x00\x00'
    for tag, content in [(50, struct.pack('<I', 7)), (54, product.encode()), (56, vendor.encode()), (53, st)]:
        payload += struct.pack('<III', tag, len(content), 0) + content
    return wrapper_identity(payload)


def _au(name, mf, sub, typ='aufx'):
    return {'name': name, 'manufacturer': mf, 'subtype': sub, 'type': typ}


def test_plugin_alliance_efct_payload_becomes_data():
    pmtr = b'Pmtr' + struct.pack('>I', 8) + b'\x00' * 8
    efct = b'Efct' + struct.pack('>I', len(pmtr)) + pmtr
    body = efct + b'Bypa' + struct.pack('>I', 4) + b'\x00' * 4
    info = _vst3(b'BXCk' + struct.pack('>I', len(body)) + body, 'bx_digital V3', 'Plugin Alliance')
    xml, rule = state_for(info, _au('Plugin Alliance: bx_digital V3', 'Brwx', 'bxd3'))
    assert rule == 'plugin-alliance' and plistlib.loads(xml)['data'] == pmtr
    # not a Plugin Alliance AU -> nothing
    assert state_for(info, _au('Other: thing', 'Brwx', 'bxd3')) is None


def test_eventide_juce_vst3_bank_strips_private_data():
    js = b'{"pluginID": "H94d"}'
    vt = b'JUCEPrivateData\x00\x01\x01Bypass\x00\x01\x01\x03\x00'
    chunk = js + vt + struct.pack('<q', len(vt)) + b'JUCEPrivateData'
    fxb = b'CcnK' + struct.pack('>I', 0) + b'FBCh' + struct.pack('>I', 2) + b'H94d' + b'\x00' * 136 + struct.pack('>I', len(chunk)) + chunk
    info = _vst3(b'VstW' + struct.pack('>III', 8, 1, 0) + fxb, 'H949 Dual Harmonizer', 'Eventide')
    xml, rule = state_for(info, _au('Eventide: H949 Dual Harmonizer', 'Tide', 'H94d', 'aumf'))
    assert rule == 'juce-vst3' and plistlib.loads(xml)['jucePluginState'] == js
    assert state_for(info, _au('Eventide: Other', 'Tide', 'XXXX', 'aumf')) is None  # fxID must equal subtype


def test_uad_bank_wrapped_as_uapw_document():
    prog = struct.pack('<II', 1, 0) + b'Default'.ljust(32, b'\0') + struct.pack('<6f', *[0.5] * 6)
    bank = struct.pack('<III', 1, 0, 5) + prog * 5
    assert uad_bank_layout(bank) == (5, 64)
    plug = {'vst2_chunk_b64': b64(bank), 'source_format': 'vst2', 'vst2_program_name': 'Default'}
    xml, rule = state_for(plug, _au('Universal Audio: UAD Little Labs VOG', '!UAD', 'P9AU'))
    data = plistlib.loads(xml)['data']
    assert rule == 'uad' and data.startswith(b'{#i\ni\x12uapw_chunk_versioni\x02')
    assert b'plugin_state_payload[$i#I\x01L' + bank in data
    assert ubjson(200) == b'U\xc8' and ubjson(1780) == b'I\x06\xf4'
    assert state_for(dict(plug, vst2_chunk_b64=b64(b'BXBa' + bank)), _au('Universal Audio: UAD X', '!UAD', 'P9AU')) is None


def test_soundtoys_text_needs_matching_widget():
    text = b'WIDGET = PanMan;\rVERSION = 4;\rSAVED_BY_VERSION = 5.0.1;\rPRESET =0101abc;\r'
    plug = {'vst2_chunk_b64': b64(text)}
    xml, rule = state_for(plug, _au('Soundtoys: PanMan', 'SToy', 'PMN '))
    assert plistlib.loads(xml)['soundtoys-data'] == 'WIDGET = PanMan;\nVERSION = 4;\nSAVED_BY_VERSION = 5.0.1;\nPRESET =0101abc;\n'
    assert state_for(plug, _au('Soundtoys: EchoBoy', 'SToy', 'EB  ')) is None


def test_zenology_and_arturia_keys():
    pairs = struct.pack('>II', 0x15e0, 0) * 3
    info = _vst3(struct.pack('>I', len(pairs)) + pairs, 'ZENOLOGY', 'Roland Cloud')
    xml, _ = state_for(info, _au('Roland Cloud: ZENOLOGY', 'RoCl', 'Px00', 'aumu'))
    assert plistlib.loads(xml)['jp.co.roland.ZENOLOGY.data'] == pairs
    arch = b'22 serialization::archive 10 0 7 0 7 4 Cudi'
    info = _vst3(arch, 'Analog Lab V', 'Arturia')
    xml, _ = state_for(info, _au('Arturia: Analog Lab V', 'Artu', 'Alav', 'aumu'))
    assert plistlib.loads(xml)['Controller State'] == arch
