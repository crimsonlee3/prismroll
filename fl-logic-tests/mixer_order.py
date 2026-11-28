"""Logic tracks + buses in FL's mixer-insert order (KNOWN-BUGS 40).

Traven (v1.32): "the mixer looks messy - Logic lumps the auxes together". Logic's mixer (Tracks view) follows the
arrange track list, and v1.27 appended every bus track after all instrument/audio tracks. Now the arrange rows are
sorted by FL insert number: a track sits at the FL insert it plays through (its own insert, or the bus it feeds when
it has none), the bus itself right after the tracks that feed it; tracks on FL's master (insert 0) come first, in
their original order. Uses daw2logic's own arrange reorder (track_order: row ordinal +0x12 / block +0x10, audio
region rows remapped, arrange tables refreshed) - the same code that orders interleaved FL projects since v1.1x.
Guard: every audio region must point at the same Logic channel before and after (else the reorder is undone).
"""
from __future__ import annotations

import re
import struct
from pathlib import Path


def _base(n: str) -> str:
    return re.sub(r"\s*#\d+$", "", n or "").strip()


def _region_channels(pd, rows):
    """[(event offset, channel)] for every audio region in the arrange event list."""
    from logicx.projectdata import ProjectData, REC_HEADER_SIZE, REC_SIZE_OFF, _u32
    aq = ProjectData._arrange_audio_evsq(pd.records)
    if aq is None:
        return []
    pos_ch = {pos: ch for pos, (_, ch) in enumerate(rows, start=1)}
    raw = pd.records[aq].raw
    body = raw[REC_HEADER_SIZE:REC_HEADER_SIZE + _u32(raw, REC_SIZE_OFF)]
    out, o = [], 0
    while o + ProjectData.PLACEMENT_EVENT_SIZE <= len(body):
        if _u32(body, o) in (0x20, 0x24):
            out.append((o, pos_ch.get(body[o + ProjectData.PLACEMENT_TRACK_OFF])))
        o += 4
    return out


def fl_sort_key(pos: int, *, aux_insert: int | None, track_insert: int | None) -> tuple:
    """Bus of FL insert N: after the tracks playing through N. Track: at its insert (0 = FL master -> first).
    Ties keep the original order."""
    if aux_insert is not None:
        return (aux_insert, 1, pos)
    return (track_insert or 0, 0, pos)


def order_like_fl(bundle: Path, *, insert_of_name: dict[str, int], aux_env: dict[int, int]) -> list[str]:
    """Reorder `bundle` in place. insert_of_name: Logic track name (without ' #n') -> FL insert it plays through;
    aux_env: FL insert -> Logic aux object id. -> report lines."""
    from logicx.projectdata import ProjectData, _u32
    from daw2logic.track_order import _arrange_row_channels, _refresh_arrange_tables, _remap_arrange_placements, \
        _reorder_arrange_rows
    from au_loader import track_name
    pd_path = Path(bundle) / "Alternatives/000/ProjectData"
    original = pd_path.read_bytes()
    pd = ProjectData.parse(original)
    rows = _arrange_row_channels(pd)
    if len(rows) < 2:
        return []
    names = {}
    for rec in pd.records:
        if rec.tag == b"ivnE" and len(rec.raw) > 0x0C:
            names[struct.unpack_from("<H", rec.raw, 0x0A)[0]] = track_name(bytearray(rec.raw)) or ""
    ins_of_env = {env: ins for ins, env in aux_env.items()}
    keyed = []
    for pos, (i, ch) in enumerate(rows):
        env = _u32(pd.records[i].raw, 0x2C)
        if env in ins_of_env:
            keyed.append((fl_sort_key(pos, aux_insert=ins_of_env[env], track_insert=None), ch,
                          f"bus \"{names.get(env, '?')}\" (FL Insert {ins_of_env[env]})"))
        else:
            keyed.append((fl_sort_key(pos, aux_insert=None, track_insert=insert_of_name.get(_base(names.get(env, "")))),
                          ch, names.get(env, "?")))
    desired = [ch for _, ch, _ in sorted(keyed)]
    if desired == [ch for _, ch in rows]:
        return ["Mixer already in FL insert order"]
    before = _region_channels(pd, rows)
    pos_map = _reorder_arrange_rows(pd, desired)
    _remap_arrange_placements(pd, pos_map)
    _refresh_arrange_tables(pd, len(desired))
    after = _region_channels(pd, _arrange_row_channels(pd))
    if before != after:  # guard: no audio region may change track
        pd_path.write_bytes(original)
        return ["Mixer order NOT changed: audio regions would have moved to other tracks (kept the old order)"]
    pd_path.write_bytes(pd.serialize())
    return [f"Tracks and buses ordered like the FL mixer ({len(desired)} rows): "
            + ", ".join(label for _, _, label in sorted(keyed)[:12]) + (" ..." if len(keyed) > 12 else "")]
