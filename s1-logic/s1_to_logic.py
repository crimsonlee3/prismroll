#!/usr/bin/env python3
"""Studio One .song -> Logic Pro .logicx, through the FL2Logic pipeline. Strict by default; no false success.

  stage a copy (originals never touched) -> s1_to_dawproject -> daw2logic -> native comparison against the .song
  -> own channel strip per track (graft, SHARED_CHANNEL_STRIP guard) -> Audio Units on each track (au_loader)
  -> Conversion Report.

Options mirror test_fl_project.py: --allow-partial (missing audio / not-converted parts),
--allow-audio-approximation (transpose / clip tempo stretch rendered with Rubber Band),
--media-dir DIR (extra folders to look for the song's audio by file name),
--placeholder-missing (TEST ONLY: silent same-length files for missing audio, so the layout can be checked).
"""
from __future__ import annotations

import argparse
import base64
import json
import os
import shutil
import subprocess
import sys
import uuid
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
FL = HERE.parent / "fl-logic-tests"
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(FL))
sys.path.insert(0, str(FL / "daw2logic"))
sys.path.insert(0, str(FL / "daw2logic/third_party/LogicProFormatWriter"))

from migration_guardrails import (CheckReport, GuardrailError, safe_stage, sha256, file_inventory,  # noqa: E402
                                  validate_intermediate, validate_and_patch_native)
from s1song import read_song, SongFormatError, juce_state  # noqa: E402
from s1_to_dawproject import convert_song  # noqa: E402
import s1_plugins  # noqa: E402

PYTHON = Path(os.environ.get("S1LOGIC_PYTHON", "/home/claude/audio-dev/fl-to-logic/fl-logic-tests/.venv/bin/python"))
if not PYTHON.exists():
    PYTHON = FL / ".venv/bin/python" if (FL / ".venv/bin/python").exists() else Path(sys.executable)


LOGIC_SYSTEM_TRACKS = {"Preview", "Click"}  # Logic's own channels in every project, not song tracks


def logic_track_names(bundle: Path, configs=None) -> list[str]:
    """Names of tracks in the written ProjectData whose ivnE points at an audio (default) channel strip.
    Logic's template also has Preview/Click and an 'Inst 1' instrument track; those are not song tracks."""
    from graft_quick_sampler import records
    from au_loader import track_name, INSTRUMENT_CFG, AUDIO_CFG
    recs = records((bundle / "Alternatives/000/ProjectData").read_bytes())
    strips = {bytes(r[-16:]) for r in recs if bytes(r[:4]) == b"OCuA" and len(r) > 0x72
              and bytes(r[0x70:0x72]) in (configs or (AUDIO_CFG,)) and bytes(r[-16:]).strip(b"\0")}
    names = []
    for r in recs:
        if bytes(r[:4]) == b"ivnE":
            n = track_name(r)
            if n and n.strip() not in LOGIC_SYSTEM_TRACKS and any(u in r for u in strips):
                names.append(n.strip())
    return names


def convert(song_path: Path, *, allow_partial=False, allow_audio_approximation=False, media_dirs=(),
            placeholder_missing=False, work_root: Path | None = None) -> dict:
    song_path = song_path.expanduser().absolute()
    if not song_path.is_file() or song_path.suffix.casefold() != ".song":
        raise GuardrailError("SOURCE_NOT_FOUND", "Give the path of a Studio One .song file.")
    run_id = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ") + "-s1-" + uuid.uuid4().hex[:8]
    work = Path(work_root or os.environ.get("S1LOGIC_WORK", HERE / "runs")) / run_id
    work.mkdir(parents=True)
    report = CheckReport(work / "conversion-checks.json")
    report.data["options"] = {"allow_partial": allow_partial, "allow_audio_approximation": allow_audio_approximation,
                              "placeholder_missing": placeholder_missing}
    digest = sha256(song_path)
    try:
        # 1. stage: copy the song file + its Media folder only (never write near the original)
        staged = work / "source-copy"
        staged.mkdir()
        shutil.copy2(song_path, staged / song_path.name)
        if (song_path.parent / "Media").is_dir():
            safe_stage(song_path.parent / "Media", staged / "Media")
        inventory = file_inventory(staged)
        report.record("SAFE_INTAKE", "pass", "Song and its Media folder copied; work happens on the copy.",
                      details={"files": len(inventory)})
        song_copy = staged / song_path.name
        song = read_song(song_copy)
        prof = song["profile"]
        report.record("S1_FORMAT", "pass" if prof["verified_on_real_files"] else "warn",
                      f"{song['meta'].get('Document:Generator')} (format {song['meta'].get('Document:FormatVersion')}).",
                      details=prof, partial=not prof["verified_on_real_files"])

        # 2. .song -> DAWproject (+ proof from the song's own numbers)
        dawp = work / "s1-intermediate.dawproject"
        proof = convert_song(song_copy, dawp, work / "working-media", media_dirs=media_dirs,
                             placeholder_missing=placeholder_missing,
                             allow_audio_approximation=allow_audio_approximation)
        validate_intermediate(dawp)
        for e in proof["events"]:
            report.record(e["code"], "warn" if e["severity"] == "warning" else "repaired", e["message"],
                          phase="s1_read", details=e["details"], partial=e["severity"] == "warning")
        if proof["missing_media"]:
            report.record("S1_MISSING_AUDIO", "warn", f"{len(proof['missing_media'])} audio file(s) not found.",
                          phase="s1_read", details={"files": proof["missing_media"]}, partial=True)
        if placeholder_missing and any(m["placeholder"] for m in proof["missing_media"]):
            report.record("S1_PLACEHOLDER_AUDIO", "warn", "TEST MODE: missing files replaced by silence.",
                          phase="s1_read", partial=True)
        if proof["not_converted_tracks"]:
            report.record("S1_TRACKS_NOT_CONVERTED", "warn", "Some Studio One tracks are not converted yet.",
                          phase="s1_read", details={"tracks": proof["not_converted_tracks"]}, partial=True)
        if not proof["audio_placements"]:
            raise GuardrailError("S1_NOTHING_TO_CONVERT", "No audio event could be placed (all audio files missing?). "
                                 "Point --media-dir at the folder with the song's audio.",
                                 {"missing": [m["file"] for m in proof["missing_media"]]})
        rates = {p["sample_rate"] for p in proof["audio_placements"]}
        if len(rates) != 1:
            raise GuardrailError("AUDIO_SAMPLE_RATE_MIXED", "Clips would play at different rates.", {"rates": sorted(rates)})
        report.record("audio_sample_rate_unified", "pass", f"Every clip rendered at {rates.pop()} Hz (the song's rate).")
        (work / "s1-proof.json").write_text(json.dumps({k: v for k, v in proof.items() if k != "events"}, indent=1))

        # 3. DAWproject -> Logic (daw2logic, shared with FL2Logic)
        bundle = work / (song_path.stem + ".logicx")
        env = dict(os.environ, PYTHONPATH=os.pathsep.join([str(FL / "daw2logic"),
                                                            str(FL / "daw2logic/third_party/LogicProFormatWriter")]))
        with (work / "logic-export.log").open("w") as log:
            r = subprocess.run([str(PYTHON), "-m", "daw2logic.cli", str(dawp), "-o", str(bundle), "--report",
                                str(work / "logic-report.json")], cwd=FL / "daw2logic", stdout=log,
                               stderr=subprocess.STDOUT, timeout=1200, env=env)
        if r.returncode:
            raise GuardrailError("STAGE_EXECUTION_FAILED", "Logic writer failed; see logic-export.log")

        # 4. native comparison: positions, frame counts, tempo vs the .song (existing FL2Logic guard)
        validate_and_patch_native(bundle, dawp, proof, report)

        # 5. own channel strip for every track (KNOWN-BUGS 1/5 guard; always run)
        from graft_quick_sampler import graft, shared_channel_strips
        tmp = work / (bundle.name + ".qs-tmp")
        strip_lines = graft(bundle, tmp, {}, {}, {})
        shutil.rmtree(bundle); tmp.rename(bundle)
        shared = shared_channel_strips(bundle)
        if shared:
            raise GuardrailError("SHARED_CHANNEL_STRIP", "Two or more tracks still share one Logic channel strip.",
                                 {"shared": shared})
        report.record("CHANNEL_STRIPS_UNIQUE", "pass", "Every audio track has its own channel strip.")

        # 6. track names / count vs the song
        expected = [t["name"] for t in proof["tracks"] if t["placed"]]
        actual = logic_track_names(bundle)
        if actual != expected:  # same names, same order as Studio One's track list
            raise GuardrailError("S1_TRACK_NAMES_MISMATCH", "Logic tracks differ from the Studio One tracks.",
                                 {"missing": list((Counter(expected) - Counter(actual)).elements()),
                                  "extra": list((Counter(actual) - Counter(expected)).elements())})
        report.record("S1_TRACKS_MATCH", "pass", f"{len(actual)} Logic audio tracks, same names as in Studio One.")
        from au_loader import INSTRUMENT_CFG
        template_inst = logic_track_names(bundle, (INSTRUMENT_CFG,))
        if template_inst:
            report.record("TEMPLATE_INSTRUMENT_TRACK", "info", "Logic's template keeps an empty instrument track.",
                          details={"tracks": template_inst})

        # 7. plugins: every track insert matched to an installed AU; matched ones loaded (in chain order)
        try:
            from plugin_matcher import load_inventory
            inv = load_inventory()
        except Exception as exc:  # advisory: never block on it
            inv = []
            report.record("AU_INVENTORY_UNAVAILABLE", "warn", f"Could not read installed Audio Units: {exc}")
        skip_extra = []
        skip_file = Path.home() / "Library/Application Support/FL2Logic/skip-plugins.txt"
        try:
            skip_extra = [l.strip().casefold() for l in skip_file.read_text().splitlines()
                          if l.strip() and not l.startswith("#")]
        except OSError:
            pass
        rows, plan = [], {}
        for t in proof["tracks"]:
            ch = song["channels"].get(t["channel_id"]) or {}
            for ins in ch.get("inserts", []):
                m = s1_plugins.match_insert(ins, inv)
                state = juce_state(ins.get("preset_bytes"))
                loadable = (t["placed"] and m["status"] in ("exact", "edition", "version") and m.get("au")
                            and (state or not s1_plugins.skipped(m["au"], skip_extra)))
                if loadable:
                    au = dict(m["au"])
                    if state and os.environ.get("FL2LOGIC_NO_SETTINGS") != "1":
                        from au_loader import juce_state_xml
                        au["_state"] = juce_state_xml(au, state)
                    plan.setdefault(t["name"], {"instrument": None, "effects": []})["effects"].append(au)
                rows.append({"track": t["name"], "slot": ins["position"] + 1, "s1": ins["name"],
                             "format": ins.get("sub_category"), "status": m["status"], "note": m["note"],
                             "au": (m.get("au") or {}).get("name"), "to_load": bool(loadable),
                             "settings": bool(state) and bool(loadable)})
        au_lines = []
        if plan:
            from au_loader import insert_plugins
            tmp = work / (bundle.name + ".au-tmp")
            au_lines = insert_plugins(bundle, tmp, plan)
            shutil.rmtree(bundle); tmp.rename(bundle)
            if shared_channel_strips(bundle):
                raise GuardrailError("SHARED_CHANNEL_STRIP", "Plugin loading broke channel strips.")
            report.record("AU_PLUGINS_LOADED", "repaired", "Matched Audio Units inserted on their tracks.",
                          phase="plugins", details={"lines": au_lines}, partial=True)
        failed = {l.split("'")[1] for l in au_lines if l.startswith("NOT LOADED")}
        for row in rows:
            row["loaded"] = row["to_load"] and row["track"] not in failed

        # 8. Conversion Report (for a musician)
        text = conversion_report(song, proof, rows, strip_lines, placeholder_missing)
        (bundle / "Media").mkdir(exist_ok=True)
        (bundle / "Media/Conversion Report.txt").write_text(text)
        (work / "Conversion Report.txt").write_text(text)
        keep = bundle / "Media/Studio One Migration Data"
        keep.mkdir(parents=True, exist_ok=True)
        shutil.copy2(song_copy, keep / "original.song")
        shutil.copy2(work / "s1-proof.json", keep / "s1-proof.json")

        if sha256(song_path) != digest:
            raise GuardrailError("INPUT_CHANGED_DURING_RUN", "The .song changed during conversion.")
        report.record("ORIGINALS_PRESERVED", "pass", "The original .song is byte-identical to its intake hash.")
        if report.data["partial_reasons"] and not allow_partial:
            raise GuardrailError("UNAPPROVED_PARTIAL_EXPORT", "Parts of the song could not be converted; "
                                 "re-run with --allow-partial to get a labelled partial project.",
                                 {"reasons": report.data["partial_reasons"]})
        status = "partial_structurally_verified" if report.data["partial_reasons"] else "structurally_verified_runtime_pending"
        report.finish(status)
        shutil.rmtree(work / "working-media", ignore_errors=True)  # disk is tight on Traven's Mac (LESSONS 5)
        return {"status": status, "bundle": str(bundle), "conversion_report": str(work / "Conversion Report.txt"),
                "report": str(report.path), "run": str(work), "proof": proof, "plugin_rows": rows}
    except (GuardrailError, SongFormatError) as exc:
        report.record(exc.code, "block", str(exc), phase="failure", details=getattr(exc, "details", {}))
        report.finish("blocked")
        (work / "failure.txt").write_text(f"{exc.code}: {exc}\n")
        return {"status": "blocked", "code": exc.code, "error": str(exc), "report": str(report.path), "run": str(work)}


def _db(g: float | None) -> str:
    import math
    # Studio One's lowest fader position is stored as 6.3e-8 (-144 dB)
    return "-inf (all the way down)" if not g or g < 1e-6 else f"{20 * math.log10(g):+.1f} dB"


def conversion_report(song, proof, rows, strip_lines, placeholder) -> str:
    L = ["CONVERSION REPORT - Studio One -> Logic", "",
         f"Song: {Path(proof['song']).name}   ({song['meta'].get('Document:Generator')})",
         f"Tempo {proof['tempo_bpm']:g} BPM, {song['meters'][0][1]}/{song['meters'][0][2]}, "
         f"project sample rate {proof['project_rate']} Hz (every clip converted to this rate)", ""]
    placed = sum(t["placed"] for t in proof["tracks"])
    total = sum(t["events"] for t in proof["tracks"])
    L += ["TRACKS", f"  {len([t for t in proof['tracks'] if t['placed']])} audio tracks in Logic, {placed} of {total} "
          "audio events placed at the same bar/beat as in Studio One. Fader, pan and mute copied."]
    for t in proof["tracks"]:
        flag = "" if t["placed"] == t["events"] else f"   <- only {t['placed']} of {t['events']} events (audio missing)"
        L.append(f"  - {t['name']}: fader {_db(t['gain'])}, {'MUTED, ' if t['mute'] else ''}"
                 f"Studio One output -> {t['destination']}{flag}")
    if proof["folders"]:
        L += ["", f"FOLDER TRACKS (not rebuilt - Logic shows the tracks flat): {', '.join(proof['folders'])}"]
    L += ["", "MISSING AUDIO FILES (not found - their events are left out" +
          (", TEST MODE used silent placeholders" if placeholder else "") + ")"]
    L += [f"- {m['file']}   (Studio One looked in: {m['url'].split('://', 1)[-1]})" for m in proof["missing_media"]] or ["(none)"]
    L += ["", "PLUGINS  (LOADED = on the Logic track now; OK = installed, add it yourself; X = no Audio Unit installed;",
          "          S1 = Studio One built-in, no Audio Unit exists)"]
    icon = {"exact": "OK", "edition": "~ ", "version": "~ ", "missing": "X ", "native": "S1", "unknown": "? "}
    for r in rows:
        if r["s1"] == "VU Meter":
            continue
        if r.get("loaded"):
            how = "your Studio One settings copied" if r["settings"] else "default settings - re-apply your preset"
            L.append(f"  LOADED  {r['track']} [insert {r['slot']}]: {r['s1']} -> {r['au']} ({how})")
        else:
            use = f'AU "{r["au"]}" ({r["note"]})' if r.get("au") else r["note"]
            L.append(f"  {icon.get(r['status'], '? ')}      {r['track']} [insert {r['slot']}]: {r['s1']} -> {use}")
    vu = sum(1 for r in rows if r["s1"] == "VU Meter")
    if vu:
        L.append(f"  ({vu} Studio One VU Meters left out - metering only, no effect on the sound)")
    buses = [c for c in song["channels"].values() if c["kind"] in ("AudioGroupChannel", "AudioEffectChannel")]
    if buses:
        L += ["", "BUSES AND FX CHANNELS (not built in Logic yet - every track plays straight to the Stereo Out;",
              "the bus plugins and bus levels below are NOT applied, so the mix will sound drier/different)"]
        for c in buses:
            fx = ", ".join(i["name"] for i in c["inserts"] if i["name"] != "VU Meter") or "no plugins"
            L.append(f"  - {c['label'].strip()} ({'FX channel' if c['kind'] == 'AudioEffectChannel' else 'bus'}, "
                     f"{_db(c['gain'])}) -> {c['destination']}: {fx}")
    sends = [(t["name"], s) for t in proof["tracks"] for s in (song["channels"].get(t["channel_id"]) or {}).get("sends", [])]
    if sends:
        L.append("  Sends: " + "; ".join(f"{n} -> {s['to']} ({_db(s['level'])})" for n, s in sends))
    fades = [p for p in proof["audio_placements"] if p["fade_in"] or p["fade_out"]]
    pitched = [p for p in proof["audio_placements"] if p["pitch_cents"]]
    stretched = [p for p in proof["audio_placements"] if p["stretched_from_bpm"]]
    autos = [n for n, size in song["envelopes"].items() if size > 23]
    L += ["", "NOT CARRIED OVER YET"]
    L += [f"- {len(fades)} event fade(s) (e.g. {fades[0]['track_name']}) - add region fades in Logic"] if fades else []
    L += [f"- {len(autos)} automation lane(s) with data"] if autos else ["- automation: none with data in this song"]
    L += [f"- {t['name']} ({t['kind']} track, {t['events']} parts): {t['reason']}" for t in proof["not_converted_tracks"]]
    L += ["", "CHANGED ON THE WAY"]
    L += [f"- {len(pitched)} event(s) transposed in Studio One: pitch rendered into the audio (Rubber Band)"] if pitched else []
    L += [f"- {len(stretched)} event(s) time-stretched to the song tempo (Rubber Band)"] if stretched else []
    L += ["- clip gain (Studio One event volume) is rendered into each region's audio",
          f"- every track has its own mixer channel ({sum(1 for l in strip_lines if l.startswith('rewired'))} channel assignments fixed)",
          "", "Not yet checked by opening in Logic: this project is structurally verified only."]
    return "\n".join(L) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("song", type=Path)
    ap.add_argument("--allow-partial", action="store_true")
    ap.add_argument("--allow-audio-approximation", action="store_true")
    ap.add_argument("--media-dir", action="append", default=[])
    ap.add_argument("--placeholder-missing", action="store_true")
    a = ap.parse_args(argv)
    res = convert(a.song, allow_partial=a.allow_partial, allow_audio_approximation=a.allow_audio_approximation,
                  media_dirs=a.media_dir, placeholder_missing=a.placeholder_missing)
    print(json.dumps({k: v for k, v in res.items() if k not in ("proof", "plugin_rows")}, indent=2))
    return 1 if res["status"] == "blocked" else 0


if __name__ == "__main__":
    raise SystemExit(main())
