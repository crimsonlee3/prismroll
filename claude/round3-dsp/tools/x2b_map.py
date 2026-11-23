#!/usr/bin/env python3
"""Turn Traven's X2B preset capture into a `control -> state index` table.

Logic's own (stock) plug-ins save their whole parameter vector in a `.pst` preset: the
`GAMETSPP` envelope decoded by `decode_stock_state.py`. `CAPTURE-X2B.md` asks for one preset per
control, each with one known, unusual value, plus an `X2B 00 ...` baseline saved with the plug-in
untouched. Diffing a capture preset against its baseline therefore names the state slot the
control writes to: the indices that moved are the control, and the value it moved to is the unit
Logic stores it in.

This tool does that diff for a whole capture folder and prints the mapping table, so a session
can paste the indices straight into `crates/prowave-app/src/stock_plugin_state.rs`.

    python3 x2b_map.py ~/Music/"Audio Music Apps"/"Plug-In Settings"/SilverVerb
    python3 x2b_map.py ~/Music/"Audio Music Apps"/"Plug-In Settings" --json > x2b.json
    python3 x2b_map.py <dir> --markdown > table.md

`PATH` may be one unit's preset folder (with `.pst` inside it, or in subfolders that Logic used
for a circuit type / room) or a folder of unit folders such as `Plug-In Settings/`. A folder is
taken as one unit when its own name is a known Logic stock unit (or when it holds `.pst` files
directly); otherwise each immediate subfolder that holds a known unit is its own unit.
`--single` / `--split` force either reading.

Within a unit every preset whose name starts `X2B 00` is a baseline; a later preset is diffed
against the baseline it differs from least, unless `--baseline NAME` picks one (the Compressor
has seven tier-0 baselines, one per circuit type).

Output, per unit, is the table the work order asks for:

    control -> index(es), the baseline value, the captured value and the delta

plus the three flags: an index claimed by two different presets (**ambiguous**), a preset that
moved nothing (**no movement** — naming or value wrong), and the slots no preset touched
(**never claimed** — still unknown). `--json` carries the same data for a consumer.

## The `--json` shape (schema 1)

The top level is `{"schema": 1, "units": [ ... ]}`. A unit is:

    unit            the preset folder's name
    path            where it was found
    slot_count      the plug-in's declared parameter slots (dataSize)
    baselines       every `X2B 00 ...` preset used
    baseline_values the first baseline's floats, index for index
    controls        [ { control, indices: [int], presets: [str],
                       moves: [ {index, from, to, delta, ratio} ] } ]
    ambiguous       [ { index, controls: [str] } ]
    no_movement     [ preset name ]          (naming or value wrong)
    never_claimed   [ int ]                  (still unknown)
    bad_presets     [ { preset, error } ]
    notes           [ str ]

`controls` is sorted by the lowest index it claims, so it reads as the `control -> index(es)`
table. `moves[].from`/`to` are the exact float32 values Logic stored. The keys do not change
within schema 1; the Rust side (`crates/prowave-app/src/stock_plugin_map.rs`) names the unit and
control a row fills in.

The decoding rules are `decode_stock_state.py`'s, imported rather than copied: a `.pst` is the
fixed 24-byte `GAMETSPP` header followed by `dataSize` little-endian float32 values (clamped to
the bytes the envelope actually holds), and its `fileSize` field is authoritative. Only
**version-1** envelopes are the float parameter vector: Space Designer's factory default is
envelope version 5 (a 10,368-byte payload for 108 declared parameters — it carries the IR), so
it is listed as undecodable rather than diffed as garbage. That limitation is worth knowing
before asking for Space Designer presets.

Stdlib only. Tests: `python3 -m unittest test_x2b_map -v` from this directory.
"""

from __future__ import annotations

import argparse
import json
import math
import re
import struct
import sys
from pathlib import Path

# Same decoder, not a copy of the rules. The import also keeps a bare `.pst` file on exactly the
# path `decode_stock_state.py --pst` takes.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from decode_stock_state import pst_floats  # noqa: E402

PST_SUFFIX = ".pst"

# The stock units `CAPTURE-X2B.md` asks for, plus the four round-3 units. The names are only used
# to tell "one unit's folder" from "a folder of unit folders"; files are never filtered by them.
KNOWN_UNITS = {
    "chromaverb",
    "silververb",
    "flanger",
    "arpeggiator",
    "channel eq",
    "compressor",
    "vintage console eq",
    "vintage graphic eq",
    "vintage tube eq",
    "space designer",
    "tape delay",
    "chorus",
    "phaser",
    "limiter",
    "noise gate",
}

# `X2B 00 default`, `X2B 00 studio-vca`, `X2B-00-default`: tier 0, untouched.
BASELINE_RE = re.compile(r"(?i)^x2b[\s_-]*0*0(?![0-9])")
# `X2B 03 size`, `X2B-03-size-alt89`: the control is everything after the number.
ROW_RE = re.compile(r"(?i)^x2b[\s_-]*\d+[\s_-]*")
# The capture's convention for "the default value was already this, use a nearby one".
ALT_RE = re.compile(r"(?i)[\s_-]*alt\S*$")

# A float32 comparison. Two saves of the same unchanged parameter decode to the same Python
# float (the value is an exact f32), so anything larger than this is a real move and not
# re-serialisation noise. The relative part only guards very large sentinel values.
ABS_TOL = 1e-6
REL_TOL = 1e-6


def is_baseline(stem: str) -> bool:
    """Whether a preset file name is one of the `X2B 00 ...` tier-0 baselines."""
    return bool(BASELINE_RE.match(stem))


def control_name(stem: str) -> str:
    """The control a capture preset names: `X2B 03 size` -> `size`."""
    name = ROW_RE.sub("", stem, count=1)
    name = ALT_RE.sub("", name)
    name = name.replace("_", " ").strip()
    # Keep the capture's hyphenated spelling (`room-type`) readable, but collapse repeated
    # spaces that a Finder rename can introduce.
    return re.sub(r"\s+", " ", name)


def same(a: float, b: float) -> bool:
    """Whether two decoded parameter values are the same value (not merely close)."""
    if a == b:
        return True
    if math.isnan(a) and math.isnan(b):
        return True
    scale = max(abs(a), abs(b), 1.0)
    return abs(a - b) <= max(ABS_TOL, REL_TOL * scale)


def fmt(value: float) -> str:
    """A parameter value for the table: short, but exact enough to name a unit."""
    if math.isnan(value):
        return "NaN"
    if math.isinf(value):
        return "+inf" if value > 0 else "-inf"
    if value == 0.0:
        return "0"
    if value == int(value) and abs(value) < 1e9:
        return f"{int(value)}"
    return f"{value:.6g}"


class Preset:
    """One decoded `.pst`: its name, header fields and parameter values."""

    def __init__(self, path: Path):
        self.path = path
        self.stem = path.stem
        self.error: str | None = None
        self.file_size = 0
        self.version = 0
        self.data_size = 0
        self.flags = 0
        self.values: list[float] = []
        try:
            _magic, self.file_size, self.version, self.data_size, self.flags, self.values = (
                pst_floats(path.read_bytes())
            )
        except (OSError, ValueError, struct.error) as exc:  # a bad save, not a crash
            self.error = str(exc)
            return
        # Only the version-1 envelope is the `dataSize` float parameter vector the capture
        # diffing needs. Space Designer's factory default is version 5 (a 10,368-byte payload
        # for 108 declared parameters: it carries the IR, not a float vector), so decoding it
        # as floats would report nonsense moves. Name it instead of guessing.
        if self.version != 1:
            self.error = (
                f"envelope version {self.version}, not the version-1 float parameter vector"
            )
            self.values = []

    def __repr__(self) -> str:  # for the tests' failure messages
        return f"Preset({self.stem!r}, {len(self.values)} values)"


def _moves(base: "Preset", preset: "Preset") -> list[dict]:
    """Every index where `preset` differs from `base`, with both values and the delta."""
    out = []
    for index in range(min(len(base.values), len(preset.values))):
        before = base.values[index]
        after = preset.values[index]
        if same(before, after):
            continue
        out.append(
            {
                "index": index,
                "from": before,
                "to": after,
                "delta": after - before,
                "ratio": (after / before) if before else None,
            }
        )
    return out


def _unit_from_dir(directory: Path, baseline: str | None) -> dict:
    """Analyse one unit folder (all `.pst` under it belong to the same unit)."""
    paths = sorted(directory.rglob(f"*{PST_SUFFIX}"))
    presets = [Preset(path) for path in paths]
    unit = {
        "unit": directory.name,
        "path": str(directory),
        "slot_count": 0,
        "baselines": [],
        "controls": [],
        "ambiguous": [],
        "no_movement": [],
        "never_claimed": [],
        "bad_presets": [],
        "notes": [],
        "baseline_values": [],
    }
    good = [p for p in presets if p.error is None]
    for broken in (p for p in presets if p.error is not None):
        unit["bad_presets"].append({"preset": broken.stem, "error": broken.error})
    if not good:
        unit["notes"].append("no decodable .pst in this folder")
        return unit

    # Every `X2B 00 ...` preset is a baseline (the Compressor has one per circuit type). When
    # `--baseline` picks one, the others stay out of the rows too: they are reference states,
    # not captured controls.
    all_baselines = [p for p in good if is_baseline(p.stem)]
    baselines = all_baselines
    if baseline:
        wanted = baseline.lower()
        chosen = [p for p in baselines if wanted in p.stem.lower()]
        if not chosen:
            unit["notes"].append(f'no baseline matching "--baseline {baseline}"')
            return unit
        baselines = chosen
    if not baselines:
        unit["notes"].append(
            "no X2B 00 baseline: save the plug-in untouched as `X2B 00 default` first"
        )
        # Nothing to diff, but the table can still show the presets' states.
        unit["slot_count"] = max((p.data_size for p in good), default=0)
        unit["baseline_values"] = list(good[0].values)
        return unit

    # The slot universe is what the plug-in declares (dataSize), not the bytes of one save:
    # Channel EQ's envelope pads 51 parameters into 236 bytes, and the Arpeggiator's carries a
    # binary-plist tail after its 65 floats.
    unit["slot_count"] = max(p.data_size for p in baselines)
    unit["baselines"] = [p.stem for p in baselines]
    unit["baseline_values"] = list(baselines[0].values)

    rows = [p for p in good if p not in all_baselines]
    claims: dict[str, set[int]] = {}
    moves_by_control: list[dict] = []
    claimed: set[int] = set()
    claimed_by: dict[int, list[str]] = {}

    for row in rows:
        control = control_name(row.stem) or row.stem
        # A preset saved on top of a *specific* baseline (the seven Compressor circuit types)
        # differs from the baseline it was built on least; that is the one to report against.
        diffs = [(_moves(base, row), i, base) for i, base in enumerate(baselines)]
        diffs.sort(key=lambda item: (len(item[0]), item[1]))
        moved, _i, base = diffs[0]
        if not moved:
            unit["no_movement"].append(row.stem)
            continue
        if len(row.values) != len(base.values):
            unit["notes"].append(
                f"{row.stem}: {len(row.values)} values vs baseline {base.stem}'s "
                f"{len(base.values)}; only the shared indices were compared"
            )
        claims.setdefault(control, set()).update(m["index"] for m in moved)
        claimed.update(m["index"] for m in moved)
        moves_by_control.append(
            {
                "control": control,
                "preset": row.stem,
                "baseline": base.stem,
                "indices": [m["index"] for m in moved],
                "moves": moved,
            }
        )
        for move in moved:
            controls = claimed_by.setdefault(move["index"], [])
            if control not in controls:
                controls.append(control)

    for index, controls in sorted(claimed_by.items()):
        if len(controls) > 1:
            unit["ambiguous"].append({"index": index, "controls": controls})

    unit["controls"] = [
        {
            "control": control,
            "indices": sorted(indices),
            "presets": sorted({e["preset"] for e in moves_by_control if e["control"] == control}),
            "moves": [
                move
                for e in moves_by_control
                if e["control"] == control
                for move in e["moves"]
            ],
        }
        for control, indices in sorted(claims.items(), key=lambda kv: min(kv[1]))
    ]
    unit["never_claimed"] = [
        index for index in range(unit["slot_count"]) if index not in claimed
    ]
    return unit


def _immediate_unit_dirs(root: Path) -> list[Path]:
    """Immediate subfolders that hold presets, known unit names first."""
    dirs = [
        child
        for child in sorted(root.iterdir())
        if child.is_dir() and any(child.rglob(f"*{PST_SUFFIX}"))
    ]
    known = [child for child in dirs if child.name.strip().lower() in KNOWN_UNITS]
    return known or dirs


def analyze(
    path: Path, baseline: str | None = None, mode: str = "auto"
) -> dict:
    """Analyse `path`: one unit folder, or a folder whose subfolders are units.

    `mode` is `auto` (default), `single` (the path is one unit even if it has subfolders) or
    `split` (each immediate subfolder that holds presets is its own unit).
    """
    path = Path(path)
    if not path.exists():
        raise SystemExit(f"no such folder: {path}")
    if path.is_file():
        if path.suffix.lower() != PST_SUFFIX:
            raise SystemExit(f"not a preset folder or .pst file: {path}")
        # A single preset has no baseline to diff against, but the table still shows its state.
        unit = _unit_from_dir(path.parent, baseline)
        unit["unit"] = path.stem
        return {"schema": 1, "units": [unit]}

    holds_presets = any(path.rglob(f"*{PST_SUFFIX}"))
    if not holds_presets:
        raise SystemExit(f"no .pst presets under: {path}")

    if mode == "split":
        units = [_unit_from_dir(directory, baseline) for directory in _immediate_unit_dirs(path)]
    elif mode == "single":
        units = [_unit_from_dir(path, baseline)]
    elif any(child.is_file() and child.suffix.lower() == PST_SUFFIX for child in path.iterdir()):
        # Presets sit directly here: this is one unit, subfolders and all.
        units = [_unit_from_dir(path, baseline)]
    elif path.name.strip().lower() in KNOWN_UNITS:
        units = [_unit_from_dir(path, baseline)]
    else:
        units = [_unit_from_dir(directory, baseline) for directory in _immediate_unit_dirs(path)]
    return {"schema": 1, "units": units}


def _row_text(unit: dict) -> str:
    """The `control -> index(es)` table, plus the three flags, for one unit."""
    lines = []
    lines.append(
        f"## {unit['unit']} — {unit['slot_count']} slots, "
        f"baseline {', '.join(unit['baselines']) or '(none)'}"
    )
    for note in unit["notes"]:
        lines.append(f"  note: {note}")
    for bad in unit["bad_presets"]:
        lines.append(f"  bad preset: {bad['preset']}: {bad['error']}")
    if unit["controls"]:
        lines.append("")
        lines.append("| control | index(es) | preset | baseline → captured | delta |")
        lines.append("|---|---|---|---|---|")
        for control in unit["controls"]:
            for move in control["moves"]:
                lines.append(
                    "| {control} | {index} | {preset} | {before} → {after} | {delta:+g} |".format(
                        control=control["control"],
                        index=move["index"],
                        preset=control["presets"][0],
                        before=fmt(move["from"]),
                        after=fmt(move["to"]),
                        delta=move["delta"],
                    )
                )
    else:
        lines.append("  (no preset moved a parameter)")
    lines.append("")
    for flag in unit["ambiguous"]:
        lines.append(
            f"  AMBIGUOUS index {flag['index']}: claimed by "
            f"{', '.join(repr(c) for c in flag['controls'])}"
        )
    if unit["no_movement"]:
        lines.append("  NO MOVEMENT (naming/value wrong?): " + ", ".join(unit["no_movement"]))
    if unit["never_claimed"]:
        lines.append(
            "  NEVER CLAIMED (still unknown): "
            + ", ".join(str(i) for i in unit["never_claimed"])
        )
    return "\n".join(lines)


def print_text(result: dict) -> None:
    print(f"X2B capture: {len(result['units'])} unit(s)")
    for unit in result["units"]:
        print()
        print(_row_text(unit))


def print_markdown(result: dict) -> None:
    print(
        "| unit | control | index(es) | baseline → captured | flags |\n"
        "|---|---|---|---|---|"
    )
    for unit in result["units"]:
        if not unit["controls"]:
            continue
        for control in unit["controls"]:
            moves = ", ".join(
                f"{fmt(move['from'])} → {fmt(move['to'])}" for move in control["moves"]
            )
            flags = []
            if any(f["index"] in control["indices"] for f in unit["ambiguous"]):
                flags.append("ambiguous")
            print(
                "| {unit} | {control} | {indices} | {moves} | {flags} |".format(
                    unit=unit["unit"],
                    control=control["control"],
                    indices=", ".join(str(i) for i in control["indices"]),
                    moves=moves,
                    flags=", ".join(flags),
                )
            )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Diff Traven's X2B .pst capture into a control -> state index table."
    )
    parser.add_argument("path", type=Path, help="one unit folder, or a folder of unit folders")
    parser.add_argument("--json", action="store_true", help="machine-readable output")
    parser.add_argument(
        "--markdown", action="store_true", help="print the rows as a markdown table"
    )
    parser.add_argument(
        "--baseline",
        metavar="NAME",
        help='pick the X2B 00 baseline whose name contains NAME (default: the closest one)',
    )
    parser.add_argument(
        "--single",
        action="store_true",
        help="treat the path as one unit even when it has subfolders",
    )
    parser.add_argument(
        "--split",
        action="store_true",
        help="treat each immediate subfolder that holds presets as its own unit",
    )
    args = parser.parse_args(argv[1:])
    mode = "single" if args.single else ("split" if args.split else "auto")
    result = analyze(args.path, args.baseline, mode)
    if args.json:
        print(json.dumps(result, indent=1))
    elif args.markdown:
        print_markdown(result)
    else:
        print_text(result)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
