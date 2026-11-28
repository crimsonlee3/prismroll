"""Audio Unit parameter lists, for plug-in automation (KNOWN-BUGS 39).

Logic stores plug-in automation by the AU's own parameter id (KNOWN-BUGS 36), so FL's parameter (VST index, or the
slot mix knob) has to be matched to an AU parameter. The app asks the AU itself with the bundled `auparams` helper
(app/auparams.swift; one process per plug-in, with a timeout, so a plug-in that hangs or crashes cannot stop the
conversion). Results are cached per component + bundle modification time in
~/Library/Caches/FL2Logic/au-params.json.

Tests / Linux: FL2LOGIC_AUPARAMS_JSON=<file> gives {"Maker: Plugin": [{"id", "name", "min", "max"}, ...]}.
"""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

CACHE = Path.home() / "Library" / "Caches" / "FL2Logic" / "au-params.json"
TIMEOUT = 25


def _helper() -> str | None:
    env = os.environ.get("FL2LOGIC_AUPARAMS_BIN")
    if env and Path(env).exists():
        return env
    found = shutil.which("auparams")
    if found:
        return found
    for base in (Path(sys.executable).parent, Path(__file__).resolve().parents[2] / "bin",
                 Path(__file__).resolve().parents[1] / "bin"):
        if (base / "auparams").exists():
            return str(base / "auparams")
    return None


def _bundle_mtime(au: dict) -> float:
    d = (au.get("dir") or "").replace("--", "/")
    for root in (Path.home() / d, Path("/") / d):
        p = root / (au.get("bundle") or "")
        try:
            return p.stat().st_mtime
        except OSError:
            continue
    return 0.0


def _key(au: dict) -> str:
    return f"{au.get('type')}/{au.get('subtype')}/{au.get('manufacturer')}@{_bundle_mtime(au):.0f}"


def params_for(au: dict) -> tuple[list[dict] | None, str]:
    """-> (params or None, why). Never raises."""
    fixture = os.environ.get("FL2LOGIC_AUPARAMS_JSON")
    if fixture:
        try:
            data = json.loads(Path(fixture).read_text())
            got = data.get(au.get("name") or "")
            return (got, "fixture") if got is not None else (None, "not in the test parameter list")
        except (OSError, ValueError) as exc:
            return None, f"test parameter list unreadable ({exc})"
    if sys.platform != "darwin":
        return None, "parameter lists can only be read on a Mac"
    if not (au.get("type") and au.get("subtype") and au.get("manufacturer")):
        return None, "no component code for this Audio Unit"
    key = _key(au)
    try:
        cache = json.loads(CACHE.read_text())
    except (OSError, ValueError):
        cache = {}
    if key in cache:
        hit = cache[key]
        return (hit.get("params"), "cached") if hit.get("params") is not None else (None, hit.get("error", "failed before"))
    exe = _helper()
    if not exe:
        return None, "auparams helper missing from the app"
    try:
        r = subprocess.run([exe, au["type"], au["subtype"], au["manufacturer"]], capture_output=True, text=True,
                           timeout=TIMEOUT)
        doc = json.loads(r.stdout or "{}")
    except subprocess.TimeoutExpired:
        doc = {"error": f"the plug-in did not answer within {TIMEOUT} s"}
    except (OSError, ValueError) as exc:
        doc = {"error": f"helper failed ({type(exc).__name__})"}
    if "params" not in doc and "error" not in doc:
        doc = {"error": "the plug-in closed while opening (it may need its hardware or licence)"}
    cache[key] = doc
    try:
        CACHE.parent.mkdir(parents=True, exist_ok=True)
        CACHE.write_text(json.dumps(cache))
    except OSError:
        pass
    return (doc.get("params"), "read from the plug-in") if doc.get("params") is not None else (None, doc["error"])


def _norm(s: str) -> str:
    return re.sub(r"[^a-z0-9]+", "", (s or "").casefold())


MIX_NAMES = ("mix", "drywet", "wetdry", "dw", "wet", "mixlevel", "blend", "amount", "globalmix", "mastermix",
             "outputmix", "dry/wet")


def find_mix(params: list[dict]) -> dict | None:
    """The plug-in's own dry/wet control (stands in for FL's slot mix knob)."""
    by = {_norm(p.get("name")): p for p in params}
    for n in MIX_NAMES:
        if _norm(n) in by:
            return by[_norm(n)]
    cands = [p for p in params if re.search(r"\b(mix|dry ?/ ?wet|wet ?/ ?dry)\b", p.get("name") or "", re.I)]
    return cands[0] if len(cands) == 1 else None


def find_named(params: list[dict], fl_name: str, index: int | None = None) -> tuple[dict | None, str]:
    """AU parameter for FL's parameter `fl_name` (from the automation clip name). Exact name first, then a single
    unambiguous containment match; `index` (FL's VST parameter number) only breaks ties when it equals an AU id."""
    want = _norm(fl_name)
    if not want:
        return None, "FL gives no parameter name"
    exact = [p for p in params if _norm(p.get("name")) == want]
    if len(exact) == 1:
        return exact[0], "same name"
    if len(exact) > 1:
        tie = [p for p in exact if index is not None and int(p.get("id", -1)) == index]
        return (tie[0], "same name and number") if tie else (None, f"{len(exact)} AU parameters are called '{fl_name}'")
    part = [p for p in params if want in _norm(p.get("name")) or (_norm(p.get("name")) and _norm(p.get("name")) in want)]
    if len(part) == 1:
        return part[0], f"closest name ('{part[0].get('name')}')"
    return None, f"no AU parameter called '{fl_name}'" if not part else f"'{fl_name}' matches {len(part)} AU parameters"
