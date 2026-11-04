"""Match FL Studio plugins (VST/VST2/VST3 names) to installed Audio Units.

Logic Pro only loads AU, so every FL plugin is matched to the same product's AU:
  exact      same product (vendor prefix, mono/stereo, x64, format suffixes ignored)
  edition    same product, different edition (ZENOLOGY <-> ZENOLOGY Pro, Pro-MB (Mono) <-> Pro-MB)
  version    same product line, different version number (Ozone 11 Maximizer -> Ozone 12 Maximizer)
  missing    no AU of that product installed

The AU inventory is a JSON list of {name: "Vendor: Product", type, subtype, manufacturer}
(see scan_au_components()).
"""
from __future__ import annotations

import json
import os
import plistlib
import re
from pathlib import Path

AU_DIRS = [Path("/Library/Audio/Plug-Ins/Components"), Path.home() / "Library/Audio/Plug-Ins/Components"]
EDITION_WORDS = {"pro", "se", "lite", "le", "player", "free", "full", "plus", "x", "fx", "mono", "stereo", "m", "s",
                 "x64", "64", "vst", "vst2", "vst3", "au", "aax", "v", "uad", "uadx", "uaudio"}


def _symbiosis_info(comp) -> dict:
    """Symbiosis (Sonic Charge's VST->AU wrapper, used by e.g. SonicCat Purity) keeps the wrapped VST's own
    preset data in the AU state under "vstdata" (a standard .fxp program block). Read its header from a bundled
    .aupreset so FL's VST2 chunk can be written back in the same shape."""
    res = comp / "Contents" / "Resources"
    if not ((comp / "Contents" / "MacOS" / "Symbiosis").exists() or (res / "SYParameters.txt").exists()):
        return {}
    info = {"wrapper": "symbiosis"}
    try:
        for pre in sorted(res.glob("*.aupreset")):
            vd = plistlib.loads(pre.read_bytes()).get("vstdata") or b""
            if vd[:4] == b"CcnK" and vd[8:12] in (b"FPCh", b"FBCh"):
                info.update(vst_fxid=vd[16:20].decode("latin1"), vst_fx_version=int.from_bytes(vd[20:24], "big"),
                            vst_num_programs=int.from_bytes(vd[24:28], "big"))
                break
    except Exception:
        pass
    return info


_JUCE_CACHE: dict = {}


def _is_juce(comp) -> bool:
    """JUCE-built AUs restore their settings from the "jucePluginState" key - the same bytes the plugin's VST2
    version hands FL as its chunk. Detected by looking for that key name inside the AU's executable."""
    import mmap
    key = str(comp)
    if key in _JUCE_CACHE:
        return _JUCE_CACHE[key]
    found = False
    try:
        for exe in (comp / "Contents" / "MacOS").iterdir():
            if exe.is_file() and exe.stat().st_size > 0:
                with open(exe, "rb") as fh, mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ) as mm:
                    if mm.find(b"jucePluginState") != -1:
                        found = True
                        break
    except Exception:
        pass
    _JUCE_CACHE[key] = found
    return found


def scan_au_components(dirs=AU_DIRS) -> list[dict]:
    out, seen = [], set()
    for d in dirs:
        if not d.is_dir():
            continue
        for comp in sorted(d.iterdir()):
            try:
                info = plistlib.loads((comp / "Contents" / "Info.plist").read_bytes())
            except Exception:
                continue
            for ac in info.get("AudioComponents", []) or []:
                key = (ac.get("name"), ac.get("type"), ac.get("subtype"), ac.get("manufacturer"))
                if key in seen or not ac.get("name"):
                    continue
                seen.add(key)
                entry = {"name": ac.get("name"), "type": ac.get("type"), "subtype": ac.get("subtype"),
                         "manufacturer": ac.get("manufacturer"), "bundle": comp.name}
                entry.update(_symbiosis_info(comp))
                if "wrapper" not in entry and _is_juce(comp):
                    entry["wrapper"] = "juce"
                out.append(entry)
    return out


def _tokens(s: str) -> list[str]:
    s = s.lower().replace("&", " and ")
    s = re.sub(r"\((?:m|s|mono|stereo|x64|vst3?|au)\)", " ", s)
    s = re.sub(r"[^a-z0-9]+", " ", s)
    return [t for t in s.split() if t]


def _core(tokens: list[str]) -> list[str]:
    return [t for t in tokens if t not in EDITION_WORDS]


def _split_au(name: str) -> tuple[str, str]:
    vendor, _, product = name.partition(": ")
    return (vendor, product) if product else ("", name)


def _strip_version(tokens: list[str]) -> list[str]:
    return [t for t in tokens if not re.fullmatch(r"\d+|v\d+|mk\d+|\d+x", t)]


def match(product: str, vendor: str | None, inventory: list[dict], *, instrument: bool | None = None) -> dict:
    """Best AU for one FL plugin. Returns {status, au, note}."""
    # Waves VST3 names differ from their AU names: "Renaissance Vox" (VST3) == "RVox" (AU) (KNOWN-BUGS 27)
    if "waves" in (vendor or "").casefold():
        product = re.sub(r"(?i)^renaissance\s+(vox|bass|compressor|channel|deesser|reverb|equalizer|axx|eq)\b",
                         lambda m: "R" + {"equalizer": "EQ", "reverb": "Verb"}.get(m.group(1).lower(), m.group(1)),
                         (product or "").strip())
    want = _tokens(product or "")
    # FL often prefixes the vendor ("FabFilter Pro-Q 3"); drop it if it matches the vendor
    vtok = _tokens(vendor or "")
    if vtok and want[:len(vtok)] == vtok and len(want) > len(vtok):
        want = want[len(vtok):]
    if not want:
        return {"status": "missing", "au": None, "note": "no plugin name in the FL project"}
    cands = []
    for au in inventory:
        if instrument is True and au.get("type") not in ("aumu", "aumf"):
            continue
        if instrument is False and au.get("type") == "aumu":
            continue
        v, p = _split_au(au["name"])
        ptok = _tokens(p)
        same_vendor = bool(vtok) and _core(vtok)[:1] == _core(_tokens(v))[:1]
        stereo_bonus = 0.1 if re.search(r"\((?:s)\)|stereo", au["name"], re.I) else 0.0
        cw, cp = _core(want), _core(ptok)
        jw, jp = "".join(cw), "".join(cp)
        if ptok == want or (cw and cw == cp) or (jw and jw == jp):
            cands.append((3 + same_vendor + stereo_bonus, "exact", au))
        elif same_vendor and cw and cp and (set(cw) <= set(cp) or set(cp) <= set(cw)) \
                and sum(len(t) for t in set(cw) & set(cp)) >= 3:
            cands.append((2 + stereo_bonus - 0.01 * abs(len(cp) - len(cw)), "edition", au))
        elif same_vendor and len(jw) >= 4 and (jp.startswith(jw) or jw.startswith(jp)) and len(jp) >= 4:
            cands.append((1.8 + stereo_bonus - 0.01 * abs(len(jp) - len(jw)), "edition", au))
        elif jw and re.sub(r"\d+", "", jw) == re.sub(r"\d+", "", jp) and len(re.sub(r"\d+", "", jw)) >= 4 \
                and (same_vendor or not vtok):
            cands.append((1 + same_vendor + stereo_bonus, "version", au))
        elif same_vendor and re.sub(r"\d+", "", "".join(want)) == re.sub(r"\d+", "", "".join(ptok)) \
                and len(re.sub(r"\d+", "", "".join(want))) >= 3:
            # Same product, other version, where edition words ("Pro") are part of the name: FabFilter "Pro-Q"
            # (v1, not installed) -> newest installed Pro-Q 4/3/2. Newest wins via the version sort below.
            cands.append((1 + same_vendor + stereo_bonus, "version", au))
    if not cands:
        return {"status": "missing", "au": None, "note": "not installed as an Audio Unit on this Mac"}
    # Same score: prefer the newest installed version (e.g. WaveShell1-AU 15.x over 14.x) and short names.
    def _ver(au):
        nums = re.findall(r"\d+(?:\.\d+)*", au.get("bundle") or "") or re.findall(r"\d+(?:\.\d+)*", au.get("name") or "")
        return tuple(int(x) for x in nums[-1].split(".")) if nums else ()
    cands.sort(key=lambda c: (-c[0], tuple(-x for x in _ver(c[2])), len(c[2]["name"])))
    score, status, au = cands[0]
    alts = sorted({re.sub(r" \((?:m|s|m->s)\)$", "", c[2]["name"]) for c in cands if c[1] == status} - {re.sub(r" \((?:m|s|m->s)\)$", "", au["name"])})
    note = {"exact": "same plugin (AU)", "edition": "same product, different edition",
            "version": "different version of the same product"}[status]
    if alts:
        note += "; other choices: " + ", ".join(alts[:3])
    return {"status": status, "au": au, "note": note}


def load_inventory(path: str | os.PathLike | None = None) -> list[dict]:
    path = path or os.environ.get("FL2LOGIC_AU_INVENTORY")
    if path and Path(path).is_file():
        return json.loads(Path(path).read_text())
    return scan_au_components()
