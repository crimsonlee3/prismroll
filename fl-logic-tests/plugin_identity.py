"""Recover source wrapper identity; never claim that recovery means AU loading."""
import hashlib
import re
import struct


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
