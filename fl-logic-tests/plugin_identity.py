"""Recover source wrapper identity; never claim that recovery means AU loading."""
import hashlib
import re
import struct


def _ubj_end(b: bytes, o: int):
    """End offset of the UBJSON value at o (UAD style: counted objects, typed byte arrays), or None."""
    def num(o):
        t = b[o:o + 1]
        w = {b'i': 1, b'U': 1, b'I': 2, b'l': 4, b'L': 8}.get(t)
        if not w or o + 1 + w > len(b):
            raise ValueError
        return int.from_bytes(b[o + 1:o + 1 + w], 'big', signed=t != b'U'), o + 1 + w
    def val(o):
        t = b[o:o + 1]
        if t in (b'T', b'F', b'Z'):
            return o + 1
        if t in (b'i', b'U', b'I', b'l', b'L'):
            return num(o)[1]
        if t == b'd':
            return o + 5
        if t == b'D':
            return o + 9
        if t == b'S':
            n, o = num(o + 1)
            return o + n
        if t == b'[' and b[o + 1:o + 2] == b'$':
            et = b[o + 2:o + 3]
            n, o2 = num(o + 4)
            w = {b'i': 1, b'U': 1, b'I': 2, b'l': 4, b'L': 8, b'd': 4, b'D': 8}.get(et)
            if not w or b[o + 3:o + 4] != b'#':
                raise ValueError
            return o2 + n * w
        if t == b'{' and b[o + 1:o + 2] == b'#':
            n, o = num(o + 2)
            for _ in range(n):
                k, o = num(o)
                o = val(o + k)
            return o
        raise ValueError
    try:
        e = val(o)
        return e if e <= len(b) else None
    except (ValueError, IndexError):
        return None


def _vst3_component_states(st: bytes, result: dict) -> None:
    """FL VST3 wrapper state: FL header, u64 component-state size at offset 84, component state from offset 92
    (then the controller state). Only formats proven equal to a Logic AU key are exposed (KNOWN-BUGS 22):
    - pa_efct_b64: Plugin Alliance "BXCk" -> "Efct" payload ("Pmtr" ...) == the PA AU's "data" (bx_digital V3:
      same length and tag layout in Traven's Logic saves, only values differ)
    - arturia_archive_b64: Arturia boost text archive == the Arturia AU's "Controller State" (Analog Lab V)
    - roland_pairs_b64: Roland Cloud u32 BE size + (u32 BE address, u32 BE value) pairs; the pairs ==
      ZENOLOGY AU's "jp.co.roland.ZENOLOGY.data" (FL's addresses are a subset of the newer AU's)
    - juce_fxb_b64 / juce_fxb_id: JUCE VST3 "VstW" + CcnK/FBCh bank whose chunk is the plugin's
      getStateInformation (+ JUCE's private-data tail, stripped) == the AU's "jucePluginState" (Eventide)"""
    import base64
    if len(st) < 92 or st[:4] != b'\x01\x00\x00\x00':
        return
    size = int.from_bytes(st[84:92], 'little')
    if not 8 <= size <= len(st) - 92:
        return
    c = st[92:92 + size]
    b64 = lambda b: base64.b64encode(b).decode('ascii')
    if c[:4] == b'BXCk' and int.from_bytes(c[4:8], 'big') == len(c) - 8:
        o = 8
        while o + 8 <= len(c):
            tag, n = c[o:o + 4], int.from_bytes(c[o + 4:o + 8], 'big')
            if o + 8 + n > len(c):
                break
            if tag == b'Efct' and c[o + 8:o + 12] == b'Pmtr':
                result['pa_efct_b64'] = b64(c[o + 8:o + 8 + n])
                break
            o += 8 + n
    elif c.startswith(b'22 serialization::archive '):
        result['arturia_archive_b64'] = b64(c)
    elif 'roland' in (result.get('vendor') or '').casefold() and len(c) > 4 \
            and int.from_bytes(c[:4], 'big') == len(c) - 4 and (len(c) - 4) % 8 == 0:
        result['roland_pairs_b64'] = b64(c[4:])
    elif c[:2] == b'{#' and b'plugin_state_payload' in c[:200]:
        # UAD (uaudio_*.vst3): the component state IS the UBJSON preset document the UAD AU keeps as "data"
        # (same layout our UAD-legacy translator builds); JUCE's private-data tail is cut off (KNOWN-BUGS 27)
        end = _ubj_end(c, 0)
        if end:
            result['uad_uapw_b64'] = b64(c[:end])
    elif c[:4] == b'VstW' and ((c[16:20] == b'CcnK' and c[24:28] == b'FBCh') or c[16:20] == b'FBCh') and len(c) >= 176:
        # (older JUCE builds, e.g. Acustica 2022, write the bank header without the 'CcnK' magic; offsets unchanged)
        n = int.from_bytes(c[172:176], 'big')
        if 0 < n <= len(c) - 176:
            chunk = c[176:176 + n]
            if chunk.endswith(b'JUCEPrivateData') and len(chunk) >= 23:
                priv = int.from_bytes(chunk[-23:-15], 'little')
                if 0 <= priv <= len(chunk) - 23:
                    chunk = chunk[:len(chunk) - 23 - priv]
            if chunk:
                result['juce_fxb_b64'] = b64(chunk)
                result['juce_fxb_id'] = c[32:36].decode('latin1')


def wrapper_identity(data: bytes) -> dict:
    chunks = {}
    offset = 4
    while offset + 12 <= len(data):
        tag, size, _ = struct.unpack_from('<III', data, offset)
        offset += 12
        if offset + size > len(data):
            break
        chunks[tag] = data[offset:offset + size]
        offset += size
    text = lambda tag: chunks.get(tag, b'').decode('utf-8', errors='replace').rstrip('\0')
    kind = int.from_bytes(chunks[50][:4], 'little') if len(chunks.get(50, b'')) >= 4 else None
    result = {
        'source_wrapper_name': text(54), 'product': text(54), 'vendor': text(56),
        'source_format': 'vst2' if kind in (0, 4) else 'vst3' if kind in (7, 8) else 'unknown',
        'source_wrapper_format_id': kind,
        'source_vst2_id': int.from_bytes(chunks[51], 'little') if 51 in chunks else None,
        'source_vst3_id_hex': chunks[52].hex() if 52 in chunks else None,
        'raw_wrapper_bytes': len(data), 'raw_wrapper_sha256': hashlib.sha256(data).hexdigest(),
        'source_state_bytes': len(chunks.get(53, b'')),
        'native_au_instantiated': False, 'settings_restored': False,
    }
    # JUCE-framework plugins (Valhalla, oeksound soothe, many others) save their settings as a "VC2!" block
    # (getStateInformation). The same bytes are what the plugin's AU version reads back as "jucePluginState",
    # in both VST2 and VST3 FL saves. Kept base64 so the profile stays JSON.
    st = chunks.get(53, b'')
    # Plain VST2 "chunk" state (FL wrapper header f7ffffff ?? feffffff, kind 12/13): the plugin's own getChunk()
    # bytes. Symbiosis-wrapped AUs (SonicCat Purity...) accept exactly these bytes as their preset data.
    if len(st) > 21 and st[0:4] == b'\xf7\xff\xff\xff' and st[5:9] == b'\xfe\xff\xff\xff' and st[4] in (12, 13):
        import base64
        result['vst2_chunk_b64'] = base64.b64encode(st[21:]).decode('ascii')
        # Patch name: only for makers whose chunk starts with a plain program name (checked on real projects:
        # LUXONIX/SonicCat Purity "FM Sticky", UAD preset names, Tone2 ElectraX). Others hold internal tags.
        vendor_l = (result['vendor'] or '').casefold()
        if any(v in vendor_l for v in ('luxonix', 'soniccat', 'universal audio', 'tone2')):
            names = re.findall(rb'[A-Za-z][A-Za-z0-9 \-_.,\'&()#+/]{2,27}', st[21:21 + 64])
            if names and (len(names[0]) >= 5 or b' ' in names[0]) and not names[0].endswith((b'setA', b'Bank')):
                result['vst2_program_name'] = names[0].decode('ascii', 'replace').strip()
    import base64 as _b64
    # Waves: FL's chunk (VST2) or VST3 state holds the same preset block Logic's Waves AU keeps as "Waves_XPst":
    # u32 BE total size, u32 version, u32 1, 4-char subcomponent, "setA", ..., "XPst<PresetChunkXMLTree ...>".
    k = st.find(b'setA')
    if k >= 16 and b'XPst' in st[k:k + 64]:
        s0 = k - 16
        size = int.from_bytes(st[s0:s0 + 4], 'big')
        if 16 < size <= len(st) - s0:
            result['waves_xpst_b64'] = _b64.b64encode(st[s0:s0 + size]).decode('ascii')
    # FabFilter: "FFBS" block = Logic's FabFilter AU "FabFilterPluginState" (same product version only)
    f = st.find(b'FFBS')
    if f >= 0:
        result['ffbs_b64'] = _b64.b64encode(st[f:]).decode('ascii')
    _vst3_component_states(st, result)
    i = st.find(b'VC2!')
    if i >= 0 and i + 8 <= len(st):
        size = int.from_bytes(st[i + 4:i + 8], 'little')
        if 0 < size and i + 8 + size <= len(st):
            import base64
            result['juce_state_b64'] = base64.b64encode(st[i:i + 8 + size]).decode('ascii')
    child = re.search(rb'<PluginName>(.*?)</PluginName>', data)
    if result['vendor'] == 'Waves' and child:
        result['product'] = child.group(1).decode('utf-8', errors='replace')
        generic = re.search(rb'GenericType="([^"]+)"', data)
        result['waves_child_generic_type'] = generic.group(1).decode() if generic else None
    return result
