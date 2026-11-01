"""Studio One inserts -> installed Audio Units (Logic hosts AU only; LESSONS-LEARNED 4).

Identity, strongest first:
  1. VST2 4-char ID inside Studio One's class ID == AU subtype (Pro-Q 3 'FQ3p', ValhallaRoom 'Ruum', Waves,
     UAD ...). Checked against Traven's AU inventory: 15 of 23 VST2 IDs in his songs match an installed AU.
  2. Name match through the FL2Logic matcher (exact / edition / version; never another maker's plugin).
Studio One built-ins ("(Native)/...") have no AU; the report names the nearest Logic plugin instead.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "fl-logic-tests"))
from plugin_matcher import match as match_au, _tokens  # noqa: E402
from s1song import vst2_id_from_class  # noqa: E402

# Studio One built-in -> nearest Logic plug-in (advice only; never loaded automatically)
S1_NATIVE_TO_LOGIC = {
    "vu meter": None,  # metering only: no sound change, nothing to rebuild
    "gate": "Noise Gate", "fat channel": "Channel EQ + Compressor", "x-trem": "Tremolo",
    "pro eq": "Channel EQ", "pro eq2": "Channel EQ", "pro eq3": "Channel EQ", "compressor": "Compressor",
    "limiter": "Adaptive Limiter", "limiter2": "Adaptive Limiter", "room reverb": "ChromaVerb",
    "open air": "Space Designer", "mixverb": "SilverVerb", "analog delay": "Tape Delay", "beat delay": "Stereo Delay",
    "chorus": "Chorus", "flanger": "Flanger", "phaser": "Phaser", "redlightdist": "Overdrive",
    "ampire": "Amp Designer", "channel strip": "Channel EQ + Compressor", "expander": "Expander",
    "tricomp": "Multipressor", "autofilter": "AutoFilter", "binaural pan": "Binaural Post-Processing",
    "dual pan": "Direction Mixer", "rotor": "Rotor Cabinet", "groove delay": "Delay Designer",
}

SKIP_NAMES = ["ada flanger", "purity"]  # same built-in list as FL2Logic (KNOWN-BUGS 8)


def clean_name(name: str) -> str:
    n = re.sub(r"\s*\(\d+\)$", "", name or "")          # "FabFilter Pro-Q 3 (3)" preset copies
    n = re.sub(r"[ _]x64$", "", n, flags=re.I)
    n = re.sub(r"\s+(Stereo|Mono)$", "", n, flags=re.I)  # Waves "C4 Mono", "RVox Stereo"
    return n.strip()


def _prefer_stereo(au: dict, inventory: list[dict]) -> dict:
    if au["name"].endswith(" (m)"):
        s = next((a for a in inventory if a["name"] == au["name"][:-4] + " (s)"), None)
        if s:
            return s
    return au


def _vendor_guess(name: str, inventory: list[dict]) -> str | None:
    first = (_tokens(name) or [""])[0]
    for au in inventory:
        v = au["name"].split(": ", 1)[0]
        if first and (_tokens(v) or [""])[0] == first:
            return v
    return None


def match_insert(ins: dict, inventory: list[dict]) -> dict:
    """-> {status: native|exact|edition|version|missing|unknown, au, note}"""
    sub = ins.get("sub_category") or ""
    if sub.startswith("(Native)"):
        logic = S1_NATIVE_TO_LOGIC.get((ins["name"] or "").casefold(), "a similar Logic plug-in")
        return {"status": "native", "au": None,
                "note": "Studio One built-in (no Audio Unit)" + (f" - use Logic's {logic}" if logic else " - not needed")}
    if not inventory:
        return {"status": "unknown", "au": None, "note": "AU list not available"}
    want = clean_name(ins["name"])
    vid = vst2_id_from_class(ins.get("class_id"))
    if vid:
        wt = set(_tokens(want))
        for au in inventory:
            if au.get("subtype") == vid and au.get("type") in ("aufx", "aumf") and wt & set(_tokens(au["name"])):
                return {"status": "exact", "au": _prefer_stereo(au, inventory), "note": f"same plugin (VST2 ID {vid})"}
    m = match_au(want, _vendor_guess(want, inventory), inventory, instrument=False)
    if m.get("au"):
        m = dict(m, au=_prefer_stereo(m["au"], inventory))
    return m


def skipped(au: dict | None, extra: list[str] = ()) -> bool:
    n = ((au or {}).get("name") or "").casefold()
    return any(k in n for k in [*SKIP_NAMES, *extra])
