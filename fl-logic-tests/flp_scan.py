"""Scan an FL Studio project: which channel goes to which mixer insert, what plugins sit on each insert,
where each insert sends its sound, and which channels are actually used in the Playlist.

    python flp_scan.py "Song.flp" [--vocals]      (prints a readable report)

Used to answer "where is my vocal chain?" and as the base for an in-app "Scan FLP" feature.
"""
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import guarded_source_adapter as g  # noqa: E402
from plugin_identity import wrapper_identity  # noqa: E402


def slot_name(slot) -> str | None:
    if not slot or not getattr(slot, "plugin", None) or not slot.plugin.name:
        return None
    if slot.plugin.name.casefold() == "fruity wrapper" and slot.plugin.params:
        w = wrapper_identity(slot.plugin.params)
        return w["product"] or "VST"
    return slot.plugin.name  # FL's own plugins (Fruity Reeverb 2, Fruity Limiter...)


def scan(path: str) -> dict:
    p = g._read_flp(Path(path))
    used = defaultdict(int)
    for it in p.arrangements[0].items:
        if int(it.itemindex) <= int(it.patternbase):
            used[int(it.itemindex)] += 1  # audio clip channel
        else:
            pat = p.patterns.get(int(it.itemindex) - int(it.patternbase))
            for n in getattr(pat, "notes", []) or []:
                used[int(n.rack)] += 1
    mixers = {}
    for mid, fx in p.mixer.items():
        chain = [(i, slot_name(s)) for i, s in enumerate(fx.slots) if slot_name(s)]
        routes = list(getattr(fx, "routing", []) or [])
        if chain or fx.name or routes:
            mixers[mid] = {"name": fx.name, "chain": chain, "sends_to": routes}
    channels = {}
    for cid, ch in p.channels.items():
        channels[cid] = {"name": ch.name or Path(str(getattr(ch, "samplefilename", "") or "")).stem,
                         "mixer": int(getattr(ch, "fxchannel", 0) or 0), "playlist_uses": used.get(cid, 0),
                         "sample": Path(str(getattr(ch, "samplefilename", "") or "").replace("\\", "/")).name}
    return {"version": p.version, "tempo": p.tempo, "mixers": mixers, "channels": channels}


def report(path: str, only_vocals: bool = False) -> str:
    s = scan(path)
    out = [f"== {Path(path).name}  (FL {s['version']}, {s['tempo']} BPM)"]
    by_mixer = defaultdict(list)
    for cid, c in s["channels"].items():
        by_mixer[c["mixer"]].append((cid, c))
    for mid in sorted(set(by_mixer) | set(s["mixers"])):
        chans = by_mixer.get(mid, [])
        names = " ".join(c["name"] or "" for _, c in chans).casefold()
        if only_vocals and not any(k in names for k in ("vocal", "lead", "ad lib", "adlib", "back", "ooo", "insert 49", "vox", "hook")):
            continue
        m = s["mixers"].get(mid, {})
        label = "Master" if mid == 0 else f"Insert {mid}"
        out.append(f"\n{label}{' (' + m['name'] + ')' if m.get('name') else ''}"
                   + (f"  -> sends to {m['sends_to']}" if m.get("sends_to") else ""))
        for cid, c in chans:
            out.append(f"   ch {cid:3} {c['name'] or '?':32} {'used ' + str(c['playlist_uses']) + 'x' if c['playlist_uses'] else 'NOT USED in playlist'}")
        for slot, name in m.get("chain", []):
            out.append(f"      slot {slot}: {name}")
    return "\n".join(out)


if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    for a in args:
        print(report(a, "--vocals" in sys.argv))
