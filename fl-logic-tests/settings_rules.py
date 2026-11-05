"""Which FL plugin settings can be written into the matching Logic AU, and how (KNOWN-BUGS 13-15, 20-22).

Every rule was found by comparing FL's saved plugin data with Logic's own saves of the same AU (the XML plist in
each UCuA record). A rule is gated on the AU's manufacturer code / name AND on the exact FL data layout, so a
plugin never gets bytes it was not seen to write itself. No rule -> None -> the AU loads with default settings.
"""
from __future__ import annotations

import base64
import re
import struct
import uuid

from au_loader import juce_state_xml, keyed_state_xml, symbiosis_state_xml

_d = base64.b64decode


# ---------------------------------------------------------------- UAD legacy ("!UAD") - uapw UBJSON document
def _ubj_int(n: int) -> bytes:
    if -128 <= n <= 127:
        return b'i' + struct.pack('>b', n)
    if 128 <= n <= 255:
        return b'U' + struct.pack('>B', n)
    if -32768 <= n <= 32767:
        return b'I' + struct.pack('>h', n)
    return b'l' + struct.pack('>i', n)


def _ubj_key(k: str) -> bytes:
    b = k.encode('utf-8')
    return _ubj_int(len(b)) + b


def ubjson(value) -> bytes:
    """Minimal UBJSON writer in the exact style of UAD's uapw chunk (counted objects, typed int8 byte arrays)."""
    if isinstance(value, bool):
        return b'T' if value else b'F'
    if isinstance(value, int):
        return _ubj_int(value)
    if isinstance(value, str):
        return b'S' + _ubj_key(value)
    if isinstance(value, (bytes, bytearray)):
        return b'[$i#' + _ubj_int(len(value)) + bytes(value)
    if isinstance(value, dict):
        return b'{#' + _ubj_int(len(value)) + b''.join(_ubj_key(k) + ubjson(v) for k, v in value.items())
    raise TypeError(type(value))


def uad_bank_layout(chunk: bytes):
    """UAD legacy VST2 bank chunk: 12-byte header (u32 LE count at +8), then `count` equal-size programs.
    Returns (count, program_size) or None. Checked on 1176LN/1176SE/LA-2A/Pultec/Helios/VOG/Oxide/Distressor/
    API Vision (FL) and 1176LN/VOG/Thermionic/FATSO/610-A (Logic): Logic's plugin_state_payload is exactly
    this bank, its alternate_state payload exactly one program."""
    if len(chunk) < 12 + 40:
        return None
    n = int.from_bytes(chunk[8:12], 'little')
    if not 1 <= n <= 512 or (len(chunk) - 12) % n:
        return None
    size = (len(chunk) - 12) // n
    if size < 40 or any(chunk[12 + i * size:20 + i * size] != chunk[12:20] for i in range(n)):
        return None
    return n, size


def uad_uapw(chunk: bytes, preset_name: str | None = None, prog0: bytes | None = None) -> bytes:
    if prog0 is None:
        n, size = uad_bank_layout(chunk)
        prog0 = chunk[12:12 + size]
    name = preset_name or 'From FL Studio'
    uid = uuid.uuid4().hex
    return ubjson({
        'uapw_chunk_version': 2, 'active_slot': 'A', 'preset_name': name, 'preset_dirty': True,
        'preset_uid': uid, 'plugin_state_payload': chunk,
        'alternate_state': {'preset_dirty': False, 'preset_name': name, 'preset_uid': uid,
                            'plugin_state_payload': prog0},
        'processing_mode': 'UAD2', 'sidechain_enabled': False, 'daw_routed_sidechain': False})


# ---------------------------------------------------------------- the rules
def _au_short(au: dict) -> str:
    return (au.get('name') or '').split(': ', 1)[-1]


def state_for(plug: dict, au: dict) -> tuple[bytes, str] | None:
    """(aupreset XML, rule name) carrying the FL settings for this AU, or None (= default settings)."""
    mf, sub = au.get('manufacturer'), au.get('subtype')
    name = (au.get('name') or '')
    chunk = plug.get('vst2_chunk_b64')
    if plug.get('juce_state_b64'):
        return juce_state_xml(au, _d(plug['juce_state_b64'])), 'juce'
    if au.get('wrapper') == 'juce' and chunk:
        # JUCE AU: its VST2 chunk == getStateInformation bytes == AU "jucePluginState"
        return juce_state_xml(au, _d(chunk)), 'juce'
    if au.get('wrapper') == 'symbiosis' and chunk:
        return symbiosis_state_xml(au, _d(chunk), plug.get('vst2_program_name')), 'symbiosis'
    if mf == 'ksWV' and plug.get('waves_xpst_b64'):
        # Waves: same preset block in FL and in Logic's Waves AU (KNOWN-BUGS 20)
        return keyed_state_xml(au, 'Waves_XPst', _d(plug['waves_xpst_b64'])), 'waves'
    if mf == 'FabF' and plug.get('ffbs_b64') and \
            re.findall(r'\d+', (plug.get('product') or '').split('FabFilter')[-1]) == re.findall(r'\d+', _au_short(au)):
        # FabFilter, same version only (Pro-Q 3 -> Pro-Q 3); other versions use different layouts
        return keyed_state_xml(au, 'FabFilterPluginState', _d(plug['ffbs_b64'])), 'fabfilter'
    # ---- KNOWN-BUGS 22 (v1.23)
    if plug.get('pa_efct_b64') and name.startswith('Plugin Alliance:'):
        # Brainworx framework AU "data" == FL VST3 BXCk/Efct payload ("Pmtr" block ...)
        return keyed_state_xml(au, 'data', _d(plug['pa_efct_b64'])), 'plugin-alliance'
    if mf == 'Artu' and plug.get('arturia_archive_b64'):
        return keyed_state_xml(au, 'Controller State', _d(plug['arturia_archive_b64'])), 'arturia'
    if mf == 'RoCl' and sub == 'Px00' and plug.get('roland_pairs_b64') and 'zenology' in (plug.get('product') or '').casefold():
        return keyed_state_xml(au, 'jp.co.roland.ZENOLOGY.data', _d(plug['roland_pairs_b64'])), 'roland'
    fxid = plug.get('juce_fxb_id') or ''
    same_id = fxid == sub or (mf == 'Acst' and len(fxid) == 4 and fxid[:2] == (sub or '')[:2])  # Acustica BM03 -> BM06
    if plug.get('juce_fxb_b64') and same_id and (mf in ('Tide', 'Acst') or au.get('wrapper') == 'juce'):
        # JUCE VST3 bank chunk (fxID == AU subtype) == getStateInformation == AU "jucePluginState" (Eventide JSON)
        return juce_state_xml(au, _d(plug['juce_fxb_b64'])), 'juce-vst3'
    if mf == 'SToy' and chunk:
        # Soundtoys: FL's VST2 chunk is the "WIDGET = <name>; VERSION = 4; ... PRESET =<encoded>;" text that Logic's
        # Soundtoys AU keeps as the string "soundtoys-data" (PanMan capture, Logic 11). FL (Windows) uses CR line ends.
        raw = _d(chunk)
        try:
            text = raw.decode('ascii').replace('\r\n', '\n').replace('\r', '\n')
        except UnicodeDecodeError:
            text = ''
        head = re.match(r'WIDGET = ([^;\n]+);\nVERSION = 4;\n', text)
        if head and head.group(1).strip() == _au_short(au).strip() and '\nPRESET =' in text and text.endswith(';\n'):
            return keyed_state_xml(au, 'soundtoys-data', text), 'soundtoys'
    if mf == '!UAD' and plug.get('uad_uapw_b64'):
        # UAD VST3 (uaudio_*): FL already holds the UAD preset document (KNOWN-BUGS 27)
        return keyed_state_xml(au, 'data', _d(plug['uad_uapw_b64']), extra={'program_num': 0}), 'uad-vst3'
    if mf == '!UAD' and chunk and plug.get('source_format') == 'vst2':
        raw = _d(chunk)
        if raw[:4] == b'BXBa' and int.from_bytes(raw[4:8], 'big') == len(raw) - 8:
            # UAD's Brainworx-made plugins (BAX EQ, bx_digital...): the VST2 chunk is a Brainworx bank; the UAD AU
            # carries the plugin's own VST2 chunk as plugin_state_payload, as for UAD's own plugins (KNOWN-BUGS 32)
            return keyed_state_xml(au, 'data', uad_uapw(raw, plug.get('vst2_program_name'), prog0=raw),
                                   extra={'program_num': 0}), 'uad-brainworx'
        if uad_bank_layout(raw):
            return keyed_state_xml(au, 'data', uad_uapw(raw, plug.get('vst2_program_name')),
                                   extra={'program_num': 0}), 'uad'
    if mf == '-NI-' and chunk and 'kontakt' in name.casefold() and 'kontakt' in (plug.get('product') or '').casefold():
        raw = _d(chunk)
        # NI container: u64 LE size, u32 1, "hsin" - the same block Logic's Kontakt 8 AU keeps as "vstdata"
        if len(raw) > 64 and raw[12:16] == b'hsin' and int.from_bytes(raw[:8], 'little') == len(raw):
            return keyed_state_xml(au, 'vstdata', raw, extra={'data': b''}), 'kontakt'
    return None
