#!/usr/bin/env python3
"""Studio One .song -> DAWproject (the same intermediate FL2Logic feeds to daw2logic).

Shape matches what guarded_source_adapter.repair_intermediate produces for FL, because that is the shape
daw2logic + the native validator are proven with: every audio event is rendered to its own trimmed PCM file
at ONE project sample rate (clip gain baked in), placed with playStart 0. Track fader/pan/mute go on the
DAWproject Channel (daw2logic writes them natively).

Returns a "proof" built from the .song itself so migration_guardrails.validate_and_patch_native can compare
the written Logic project against Studio One's own numbers (positions, frame counts, tempo).

Usage: s1_to_dawproject.py SONG.song OUT.dawproject [--media-dir DIR ...] [--placeholder-missing]
"""
from __future__ import annotations

import argparse
import json
import math
import re
import sys
import wave
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
FL = HERE.parent / "fl-logic-tests"
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(FL))

from s1song import read_song, url_to_parts, SongFormatError  # noqa: E402
from guarded_source_adapter import (AudioPlan, MediaInfo, _probe_media, _make_working_audio,  # noqa: E402
                                    _append_audio_clip, _write_dawproject_atomic, _number)


def _event(events, code, severity, message, **details):
    events.append({"code": code, "severity": severity, "message": message, "details": details})


# ---------------------------------------------------------------- media lookup
class MediaFinder:
    """Find a media-pool file: next to the song first (Media/<name>, then the song folder by relative tail),
    then by unique file name in extra search folders. Never guesses between two different files."""

    def __init__(self, song_dir: Path, search_dirs: list[Path]):
        self.song_dir = song_dir
        self.index: dict[str, list[Path]] = defaultdict(list)
        for d in search_dirs:
            for p in Path(d).rglob("*"):
                if p.is_file():
                    self.index[p.name.casefold()].append(p)

    def find(self, url: str) -> tuple[Path | None, str]:
        parts = url_to_parts(url)
        name = parts[-1]
        for cand in (self.song_dir / "Media" / name, self.song_dir / name):
            if cand.is_file():
                return cand, "song folder"
        # absolute path that runs through a folder with the song folder's name -> same relative place here
        sname = self.song_dir.name.casefold()
        for i, p in enumerate(parts[:-1]):
            if p.casefold() == sname:
                cand = self.song_dir.joinpath(*parts[i + 1:])
                if cand.is_file():
                    return cand, "song folder"
        hits = self.index.get(name.casefold(), [])
        if len(hits) == 1:
            return hits[0], "search folder"
        if len(hits) > 1:
            sizes = {h.stat().st_size for h in hits}
            if len(sizes) == 1:
                return hits[0], "search folder (identical copies)"
            return None, f"{len(hits)} different files named '{name}'"
        return None, "not found"


def _silent_wav(path: Path, frames: int, rate: int, channels: int) -> None:
    with wave.open(str(path), "wb") as w:
        w.setnchannels(channels); w.setsampwidth(3); w.setframerate(rate)
        chunk = b"\0" * (3 * channels * 65536)
        left = frames
        while left > 0:
            n = min(left, 65536)
            w.writeframes(chunk[:3 * channels * n])
            left -= n


# ---------------------------------------------------------------- conversion
def convert_song(song_path: Path, out_path: Path, working_dir: Path, *, media_dirs=(), placeholder_missing=False,
                 allow_audio_approximation=False, project_rate: int | None = None) -> dict:
    song = read_song(song_path)
    events: list[dict] = []
    if len(song["tempos"]) != 1:
        raise SongFormatError("S1_TEMPO_CHANGES", "Songs with tempo changes are not supported yet.",
                              {"segments": len(song["tempos"])})
    bpm = song["tempos"][0][1]
    spb = 60.0 / bpm
    # One project sample rate (LESSONS 2 / KNOWN-BUGS 9): Studio One's own song rate is what the mix was heard at.
    out_rate = int(project_rate or song["sample_rate"])
    finder = MediaFinder(Path(song_path).parent, [Path(d) for d in media_dirs])
    working_dir.mkdir(parents=True, exist_ok=True)

    root = ET.Element("Project", {"version": "1.0"})
    ET.SubElement(root, "Application", {"name": "S1toLogic (Studio One reader)", "version": "0.1"})
    tr = ET.SubElement(root, "Transport")
    ET.SubElement(tr, "Tempo", {"unit": "bpm", "value": _number(bpm), "id": "tempo", "name": "Tempo"})
    ET.SubElement(tr, "TimeSignature", {"numerator": str(song["meters"][0][1] if song["meters"] else 4),
                                        "denominator": str(song["meters"][0][2] if song["meters"] else 4), "id": "ts"})
    structure = ET.SubElement(root, "Structure")
    arrangement = ET.SubElement(root, "Arrangement", {"id": "arr"})
    top_lanes = ET.SubElement(arrangement, "Lanes", {"timeUnit": "beats", "id": "lanes"})

    proof = {"source": "studio_one", "song": str(song_path), "tempo_bpm": bpm, "project_rate": out_rate,
             "midi_triggers": [], "normal_midi_triggers": 0, "audio_placements": [], "tracks": [],
             "missing_media": [], "skipped_events": [], "not_converted_tracks": [], "folders": [],
             "profile": song["profile"], "events": events}
    payload: dict[str, bytes] = {}
    media_cache: dict[str, tuple[MediaInfo | None, str]] = {}
    used_names: Counter = Counter()
    lanes_by_track: dict[str, ET.Element] = {}

    for idx, t in enumerate(song["tracks"]):
        if t["kind"] == "folder":
            proof["folders"].append(t["name"])
            continue
        if t["kind"] != "audio":
            proof["not_converted_tracks"].append({"name": t["name"], "kind": t["kind"],
                                                  "events": len(t["events"]),
                                                  "reason": "instrument/MIDI tracks are not read yet"})
            continue
        ch = song["channels"].get(t["channel_id"]) or {}
        name = (t["name"] or "").strip() or f"Audio {idx}"
        used_names[name] += 1
        if used_names[name] > 1:  # Logic matching (plugins, guards) is by name: keep names unique
            name = f"{name} ({used_names[name]})"
        tid = f"t{idx}"
        track = ET.SubElement(structure, "Track", {"contentType": "audio", "loaded": "true", "id": tid, "name": name})
        chan = ET.SubElement(track, "Channel", {"audioChannels": "2", "destination": "master", "role": "regular",
                                                "solo": "false", "id": f"{tid}c"})
        mute = bool(t["mute"] or ch.get("mute"))
        ET.SubElement(chan, "Mute", {"value": "true" if mute else "false", "id": f"{tid}m", "name": "Mute"})
        ET.SubElement(chan, "Pan", {"max": "1", "min": "0", "unit": "normalized",
                                    "value": _number(ch.get("pan", 0.5)), "id": f"{tid}p", "name": "Pan"})
        ET.SubElement(chan, "Volume", {"max": "2", "min": "0", "unit": "linear",
                                       "value": _number(min(2.0, ch.get("gain", 1.0))), "id": f"{tid}v", "name": "Volume"})
        if ch.get("gain", 1.0) > 2.0:
            _event(events, "S1_FADER_ABOVE_RANGE", "warning", "Fader above +6 dB was limited to +6 dB.", track=name)
        lanes = ET.SubElement(top_lanes, "Lanes", {"track": tid, "id": f"{tid}l"})
        clips_el = ET.SubElement(lanes, "Clips", {"id": f"{tid}k"})
        lanes_by_track[tid] = clips_el
        tinfo = {"name": name, "s1_name": t["name"], "track_id": tid, "channel_id": t["channel_id"],
                 "folder": t.get("folder_name"), "destination": ch.get("destination"), "gain": ch.get("gain"),
                 "pan": ch.get("pan"), "mute": mute, "events": len(t["events"]), "placed": 0}
        proof["tracks"].append(tinfo)

        for k, ev in enumerate(t["events"]):
            where = f"'{name}' event {k + 1} ({ev['name']})"
            clip = song["clips"].get(ev["clip_id"])
            if ev["tag"] != "AudioEvent" or not clip or clip["kind"] != "AudioClip" or not clip.get("url"):
                proof["skipped_events"].append({"track": name, "event": k, "reason": f"unsupported event {ev['tag']}"})
                continue
            if ev["mute"]:
                proof["skipped_events"].append({"track": name, "event": k, "reason": "event muted in Studio One"})
                continue
            if abs(ev["speed"] - 1.0) > 1e-9:
                raise SongFormatError("S1_EVENT_SPEED", f"{where}: event speed {ev['speed']} is not supported yet.")
            # timeline (song) geometry
            if ev["time_unit"] == "beats":
                start_b, len_b = ev["start"], ev["length"]
            else:
                start_b, len_b = ev["start"] / spb, ev["length"] / spb
            # source geometry: beats follow the clip's own tempo when it has one (Studio One stretches it)
            clip_bpm = clip.get("clip_bpm")
            stretched = (ev["time_unit"] == "beats" and clip_bpm and t["tempo_follow"] not in (None, "0")
                         and abs(clip_bpm - bpm) > 1e-6)
            src_spb = 60.0 / clip_bpm if stretched else spb
            if ev["time_unit"] == "beats":
                src_off_s, src_len_s = ev["offset"] * src_spb, ev["length"] * src_spb
            else:
                src_off_s, src_len_s = ev["offset"], ev["length"]
            if clip["url"] not in media_cache:
                path, how = finder.find(clip["url"])
                info = None
                if path is not None:
                    info = _probe_media(path)
                    if clip.get("frames") and clip.get("sample_rate") and (
                            info.sample_rate != clip["sample_rate"] or abs(info.frames - clip["frames"]) > 2):
                        how = (f"found '{path.name}' but it differs from the song's file "
                               f"({info.frames} frames @ {info.sample_rate} vs {clip['frames']} @ {clip['sample_rate']})")
                        info = None
                if info is None and placeholder_missing and clip.get("frames") and clip.get("sample_rate"):
                    ph = working_dir / ("MISSING - " + re.sub(r"[^A-Za-z0-9 _.()-]+", "_", url_to_parts(clip["url"])[-1]))
                    if not ph.exists():
                        _silent_wav(ph, clip["frames"], clip["sample_rate"], clip.get("channels") or 2)
                    info = _probe_media(ph)
                    how = "PLACEHOLDER (silent, same length) - " + how
                media_cache[clip["url"]] = (info, how)
                if info is None or how.startswith("PLACEHOLDER"):
                    proof["missing_media"].append({"file": url_to_parts(clip["url"])[-1], "url": clip["url"],
                                                   "why": how, "placeholder": info is not None})
            info, how = media_cache[clip["url"]]
            if info is None:
                proof["skipped_events"].append({"track": name, "event": k, "reason": "audio file missing"})
                continue
            first = round(src_off_s * info.sample_rate)
            target = round(len_b * spb * out_rate)
            last = first + (round(src_len_s * info.sample_rate) if stretched else round(target * info.sample_rate / out_rate))
            if first < 0 or last > info.frames + 2:
                raise SongFormatError("S1_EVENT_PAST_FILE_END", f"{where}: event reads past the end of its audio file.",
                                      {"first": first, "last": last, "file_frames": info.frames})
            last = min(last, info.frames)
            pitch = ev["transpose"] * 100.0 + ev["tune"]
            plan = AudioPlan(item=None, channel_id=idx, channel=SimpleNamespace(name=ev["name"] or name), track_id=tid,
                             media=info, cut_first_frame=first, cut_last_frame=last, start_beats=start_b,
                             duration_beats=len_b, target_frames=target, pitch_cents=pitch, item_gain=ev["gain"],
                             basic_gain=1.0, full_span_beats=None, derived_end=False, out_rate=out_rate)
            try:
                working, approx = _make_working_audio(plan, working_dir, baked_gain=ev["gain"],
                                                      allow_audio_approximation=allow_audio_approximation, events=events)
            except ValueError as exc:
                if "approximation" in str(exc):
                    raise SongFormatError("S1_NEEDS_STRETCH_OR_PITCH",
                                          f"{where}: needs time-stretch/pitch ({'transpose %+g' % ev['transpose'] if pitch else 'clip tempo %.3f BPM' % clip_bpm}); "
                                          "re-run with --allow-audio-approximation.") from exc
                raise
            emb = f"audio/{working.name}"
            payload[emb] = working.read_bytes()
            _append_audio_clip(clips_el, plan, emb, working)
            tinfo["placed"] += 1
            proof["audio_placements"].append({
                "track": tid, "track_name": name, "event_index": k, "start_beats": start_b, "duration_beats": len_b,
                "target_frames": target, "sample_rate": out_rate, "source_file": info.path.name,
                "source_sample_rate": info.sample_rate, "source_first_frame": first, "source_last_frame": last,
                "clip_gain": ev["gain"], "pitch_cents": pitch, "stretched_from_bpm": clip_bpm if stretched else None,
                "fade_in": ev["fade_in"], "fade_out": ev["fade_out"], "media": how,
                "processing": "Rubber Band approximation" if approx else "exact PCM crop"})
            if approx:
                _event(events, "audio_approximation_applied", "warning",
                       "Pitch/tempo rendered with Rubber Band, not Studio One's own stretch.", track=name, event=k)
            if ev["fade_in"] or ev["fade_out"]:
                _event(events, "S1_FADE_NOT_CARRIED", "warning", "Event fade not carried to the Logic region.",
                       track=name, event=k, fade_in=ev["fade_in"], fade_out=ev["fade_out"])

    master = ET.SubElement(structure, "Track", {"contentType": "audio notes", "loaded": "true", "id": "mtrack",
                                                "name": "Master"})
    mch = ET.SubElement(master, "Channel", {"audioChannels": "2", "role": "master", "solo": "false", "id": "master"})
    ET.SubElement(mch, "Mute", {"value": "false", "id": "mm", "name": "Mute"})
    ET.SubElement(mch, "Pan", {"max": "1", "min": "0", "unit": "normalized", "value": "0.5", "id": "mp", "name": "Pan"})
    ET.SubElement(mch, "Volume", {"max": "2", "min": "0", "unit": "linear", "value": "1", "id": "mv", "name": "Volume"})
    ET.SubElement(ET.SubElement(top_lanes, "Lanes", {"track": "mtrack", "id": "ml"}), "Clips", {"id": "mk"})
    ET.SubElement(root, "Scenes")
    _write_dawproject_atomic(out_path, root, payload)
    return proof


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("song", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--media-dir", action="append", default=[])
    ap.add_argument("--placeholder-missing", action="store_true")
    ap.add_argument("--allow-audio-approximation", action="store_true")
    a = ap.parse_args(argv)
    proof = convert_song(a.song, a.out, a.out.with_suffix(".media"), media_dirs=a.media_dir,
                         placeholder_missing=a.placeholder_missing,
                         allow_audio_approximation=a.allow_audio_approximation)
    print(json.dumps({k: proof[k] for k in ("tempo_bpm", "project_rate", "missing_media", "not_converted_tracks")},
                     indent=1))
    print(f"{len(proof['audio_placements'])} audio placements, {len(proof['tracks'])} audio tracks")


if __name__ == "__main__":
    main()
