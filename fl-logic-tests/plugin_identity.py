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
    child = re.search(rb'<PluginName>(.*?)</PluginName>', data)
    if result['vendor'] == 'Waves' and child:
        result['product'] = child.group(1).decode('utf-8', errors='replace')
        generic = re.search(rb'GenericType="([^"]+)"', data)
        result['waves_child_generic_type'] = generic.group(1).decode() if generic else None
    return result
