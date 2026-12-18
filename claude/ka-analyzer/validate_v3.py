#!/usr/bin/env python3
"""validate_v3.py - run ka_analyze_v3.py on the existing v2 prints and compare its numbers
with the saved RESULT_*.json outputs of the old analyzer (ka_analyze.py).

python3 validate_v3.py [--out OUT.md]
"""
import glob, json, os, re, sys
import numpy as np
import ka_analyze_v3 as ka

BASE = os.path.expanduser("~/Downloads/handoffs/refs/accessanalog")
CAP = os.path.expanduser("~/Downloads/handoffs/capture")


def old_results():
    out = {}
    p1 = json.load(open(os.path.join(BASE, "RESULT_1176LN_pass1.json")))
    out[os.path.join(BASE, "AA Print 1_1176LN_r4_a3_r5_in24_out24.wav")] = ("1176LN_pass1", p1, None)
    p2 = json.load(open(os.path.join(BASE, "RESULT_1176LN2_ratio-set.json")))
    for key, run in p2["runs"].items():
        wav = os.path.join(BASE, "1176LN2", run["file"])
        out[wav] = (key, run, None)
    p3 = json.load(open(os.path.join(BASE, "RESULT_other-units_pass1.json")))
    for key, run in p3.items():
        folder = key.split("_")[0]
        wav = os.path.join(BASE, folder, run["file"])
        out[wav] = (key, run, None)
    return out


def compare(old, new):
    row = {}
    n = old.get("latency_samples")
    row["latency"] = (n, new["latency_samples"])
    o_rows = {r["in_db"]: r for r in old["static"]["rows"]}
    n_rows = {r["in_db"]: r for r in new["static"]["rows"]}
    dmax = 0.0
    cols = []
    for lv in sorted(o_rows):
        a = o_rows[lv]; b = n_rows.get(lv)
        if b is None:
            continue
        if b.get("invalid") is not None:
            cols.append(f"{lv}: old {a['gr_db']:.2f} / new INVALID")
            continue
        d = b["gr_db"] - a["gr_db"]
        dmax = max(dmax, abs(d))
    row["static_dmax"] = dmax
    if old.get("static", {}).get("onset_db") is not None and new["static"]["onset_db"] is not None:
        row["onset_d"] = new["static"]["onset_db"] - old["static"]["onset_db"]
    else:
        row["onset_d"] = None
    oa = old.get("attack_release") or {}
    na = new.get("attack_release") or {}
    for k in ("release_63_ms", "release_90_ms", "attack_63_ms", "attack_90_ms"):
        row[k] = (oa.get(k), na.get(k))
    oh = {h["level_db"]: h for h in old.get("harmonics_1k", [])}
    nh = {h["level_db"]: h for h in new["harmonics_1k"]}
    dh2 = dh3 = 0.0
    hnotes = []
    for lv in sorted(oh):
        a = oh[lv]; b = nh.get(lv)
        if b is None:
            continue
        if b.get("invalid") is not None:
            hnotes.append(f"{lv}: old H2 {a['h_dbc'][0]:.1f}/H3 {a['h_dbc'][1]:.1f} / new INVALID")
            continue
        dh2 = max(dh2, abs(b["h_dbc"][0] - a["h_dbc"][0]))
        dh3 = max(dh3, abs(b["h_dbc"][1] - a["h_dbc"][1]))
    row["h2_dmax"] = dh2
    row["h3_dmax"] = dh3
    row["harm_notes"] = hnotes
    row["pink"] = (old.get("pink_gain_db"), new.get("pink_gain_db"))
    row["lr"] = (old.get("lr_diff_db"), new.get("lr_diff_db"))
    row["dropouts_old"] = old.get("dropouts_s")
    row["dropouts_new"] = new.get("dropouts_s")
    row["invalid"] = new.get("invalid")
    row["changed_rows"] = cols
    return row


def fmt(v):
    if v is None:
        return "-"
    if isinstance(v, float):
        return f"{v:.3f}"
    return str(v)


def main():
    outs = []
    oldset = old_results()
    for wav, (name, old, _) in oldset.items():
        if not os.path.exists(wav):
            print("missing", wav)
            continue
        new = ka.analyse(CAP, wav)
        r = compare(old, new)
        print(f"\n== {name}  ({os.path.basename(wav)})")
        print(f"  latency           old {r['latency'][0]} / new {r['latency'][1]}")
        print(f"  static GR max |d| {r['static_dmax']:.3f} dB   onset d {fmt(r.get('onset_d'))} dB")
        print(f"  release 63/90     old {fmt(r['release_63_ms'][0])}/{fmt(r['release_90_ms'][0])}  new {fmt(r['release_63_ms'][1])}/{fmt(r['release_90_ms'][1])} ms")
        print(f"  attack 63/90      old {fmt(r['attack_63_ms'][0])}/{fmt(r['attack_90_ms'][0])}  new {fmt(r['attack_63_ms'][1])}/{fmt(r['attack_90_ms'][1])} ms")
        print(f"  H2/H3 max |d|     {r['h2_dmax']:.3f} / {r['h3_dmax']:.3f} dBc")
        print(f"  pink              old {fmt(r['pink'][0])} / new {fmt(r['pink'][1])}")
        print(f"  L/R               old {fmt(r['lr'][0])} / new {fmt(r['lr'][1])}")
        print(f"  dropouts          old {r['dropouts_old']}  new {r['dropouts_new']}")
        if r["changed_rows"]:
            print("  invalidated rows  " + "; ".join(r["changed_rows"]))
        if r["harm_notes"]:
            print("  invalid harmonics " + "; ".join(r["harm_notes"]))
        outs.append((name, r))


def write_md(path):
    """Run the comparison and write a markdown table (validation report)."""
    import numpy as np
    lines = ["# ka_analyze_v3 validation (v2 prints, old analyzer's saved outputs)", ""]
    lines.append("Old = the saved RESULT_*.json written by ka_analyze.py; new = ka_analyze_v3.py on the same print.")
    lines.append("")
    lines.append("| print | latency old/new | static GR max abs d (dB) | onset d (dB) | rel63 old/new (ms) | rel90 old/new (ms) | H2/H3 max abs d (dBc) | pink old/new (dB) | invalidated rows (new) |")
    lines.append("|---|---|---|---|---|---|---|---|---|")
    oldset = old_results()
    for wav, (name, old, _) in oldset.items():
        if not os.path.exists(wav):
            continue
        new = ka.analyse(CAP, wav)
        r = compare(old, new)
        inv = r["changed_rows"]
        lines.append("| {} | {}/{} | {:.2f} | {} | {}/{} | {}/{} | {:.2f}/{:.2f} | {}/{} | {} |".format(
            name, r["latency"][0], r["latency"][1], r["static_dmax"],
            "-" if r.get("onset_d") is None else f"{r['onset_d']:+.2f}",
            fmt(r["release_63_ms"][0]), fmt(r["release_63_ms"][1]),
            fmt(r["release_90_ms"][0]), fmt(r["release_90_ms"][1]),
            r["h2_dmax"], r["h3_dmax"],
            fmt(r["pink"][0]), fmt(r["pink"][1]),
            "; ".join(inv) if inv else "-"))
    open(path, "w").write("\n".join(lines) + "\n")
    print("wrote", path)


if __name__ == "__main__":
    if "--md" in sys.argv:
        write_md(sys.argv[sys.argv.index("--md") + 1])
    else:
        main()
