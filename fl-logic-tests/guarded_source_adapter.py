"""Guarded reconstruction of source FL Playlist geometry in a DAWproject.

This module deliberately repairs only information that is present in the FLP and
can be checked against source media.  It is not a plugin translator and it never
writes the FLP or a source asset.  Unsupported/ambiguous source geometry raises
``ValueError`` rather than silently creating a plausible but unverified result.
"""
from __future__ import annotations

from collections import defaultdict
from dataclasses import dataclass
import hashlib
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import unicodedata
import wave
import xml.etree.ElementTree as ET
import zipfile
from typing import Any, Iterable


# FL's raw Playlist pattern-cut sentinels.  Audio offsets are floats and can
# arrive from the patched parser as NaN rather than as either of these values.
_PATTERN_OFFSET_SENTINELS = {0xFFFFFFFF, 3212836864}
_SUPPORTED_FL_MAJORS = frozenset(range(10, 26))  # 24/25 fully validated; 11-23 enabled 2026-10-31
# FL24/25 audio clips also use raw -1 as their default/legacy clip mode.  The
# guarded path still requires explicit approved Rubber Band approximation for
# any timing/pitch change; values outside this enumerated set are rejected.
_SUPPORTED_STRETCH_MODES = {-2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9}
_MIDI_TRACK_RE = re.compile(r"(?:^|__)FLInst(?P<channel>\d+)(?:_|$)")
# The arrangement parser divides FL's raw -1.0 audio-offset sentinel by 125.
_AUDIO_OFFSET_SENTINEL_EXPOSED = -1.0 / 125.0


@dataclass(frozen=True)
class MediaInfo:
    path: Path
    sample_rate: int
    channels: int
    duration_seconds: float
    frames: int


@dataclass
class AudioPlan:
    item: Any
    channel_id: int
    channel: Any
    track_id: str
    media: MediaInfo
    cut_first_frame: int
    cut_last_frame: int
    start_beats: float
    duration_beats: float
    target_frames: int
    pitch_cents: float
    item_gain: float
    basic_gain: float
    full_span_beats: float | None
    derived_end: bool
    out_rate: int | None = None  # one project-wide sample rate (Logic plays other rates at the wrong speed)


def _tag(element: ET.Element) -> str:
    """Return an XML local name, including for a namespace-qualified element."""
    return element.tag.rsplit("}", 1)[-1]


def _event(events: list[dict[str, Any]], code: str, severity: str,
           message: str, **details: Any) -> None:
    events.append({"code": code, "severity": severity, "message": message,
                   "details": details})


def _require_finite(value: Any, label: str, *, nonnegative: bool = False) -> float:
    try:
        result = float(value)
    except (TypeError, ValueError) as exc:
        raise ValueError(f"{label} is not numeric: {value!r}") from exc
    if not math.isfinite(result):
        raise ValueError(f"{label} is not finite")
    if nonnegative and result < 0:
        raise ValueError(f"{label} is negative")
    return result


def _safe_relative(path: Path, root: Path) -> str:
    try:
        return path.resolve().relative_to(root.resolve()).as_posix()
    except ValueError as exc:
        raise ValueError(f"{path} is outside supplied source_root {root}") from exc


def offset_to_seconds(exposed_offset: float) -> float:
    """Convert patched-parser FL24/25 audio offset (raw milliseconds / 125).

    FL stores audio cuts as a raw millisecond float.  DawVert exposes that float
    divided by 125, so its source-time value is exposed/8, not the importer's
    historical musical-tick interpretation.
    """
    return _require_finite(exposed_offset, "audio offset", nonnegative=True) / 8.0


# An explicit name makes this rule convenient to test and less easy to regress.
decode_audio_offset_seconds = offset_to_seconds


def decode_stretching_full_beats(raw_stretchingtime: int | float) -> float:
    """Decode FL24/25 ``stretchingtime`` raw units into a full beat span.

    DawVert exposes the field as the *uint32 bits* of a float.  Reinterpret
    those bits first, then divide the decoded float by 192.  Thus decoded raw
    values 3072 and 9550 become 16 and 49.739583... beats respectively.  It is
    intentionally *not* interpreted using DawVert's older /384 heuristic.
    """
    if isinstance(raw_stretchingtime, bool):
        raise ValueError("stretchingtime must be an integer raw value")
    try:
        raw = int(raw_stretchingtime)
    except (TypeError, ValueError) as exc:
        raise ValueError("stretchingtime must be an integer raw value") from exc
    if raw <= 0 or raw > 0xFFFFFFFF:
        raise ValueError(f"invalid raw stretchingtime {raw!r}")
    decoded = struct.unpack("<f", struct.pack("<I", raw))[0]
    if raw < 0x00800000:
        # Some FL versions store the plain integer (e.g. 3072 = 16 beats x 192) rather than float bits;
        # read as float bits that is a denormal (~1e-42) and every stretched clip came out wrong.
        return raw / 192.0
    if not math.isfinite(decoded) or decoded <= 0:
        raise ValueError(f"invalid floating stretchingtime bits {raw!r}")
    return decoded / 192.0


# Useful semantic alias for callers/tests.
decode_stretching_time_beats = decode_stretching_full_beats


def _source_root(flp_path: Path, source_root: Path | None) -> Path:
    flp = flp_path.resolve()
    if not flp.is_file():
        raise ValueError(f"FLP does not exist: {flp_path}")
    root = (source_root if source_root is not None else flp.parent).resolve()
    if not root.is_dir():
        raise ValueError(f"source_root does not exist: {root}")
    try:
        flp.relative_to(root)
    except ValueError as exc:
        raise ValueError("flp_path must be inside source_root") from exc
    return root


def _source_files(root: Path) -> list[Path]:
    # Parent staging rejects source symlinks.  Still avoid following one if a
    # direct caller bypassed that guard.
    result: list[Path] = []
    for path in root.rglob("*"):
        if path.is_symlink():
            raise ValueError(f"source_root contains symlink: {path}")
        if path.is_file():
            result.append(path)
    return result


def _normal_path_parts(path_text: str) -> tuple[str, ...]:
    text = unicodedata.normalize("NFC", str(path_text)).replace("\\", "/")
    # Strip only a drive root; all remaining suffix components remain evidence.
    text = re.sub(r"^[A-Za-z]:/+", "", text).lstrip("/")
    return tuple(part.casefold() for part in PurePosixPath(text).parts
                 if part not in ("", ".", "/"))


def _same_content(candidates: Iterable[Path]) -> bool:
    digests = set()
    for path in candidates:
        digest = hashlib.sha256()
        with path.open("rb") as stream:
            for block in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(block)
        digests.add(digest.digest())
        if len(digests) > 1:
            return False
    return True


def resolve_media_path(source_reference: str, source_root: Path) -> Path:
    """Resolve a media reference only within ``source_root``.

    A normalized relative suffix is preferred over a basename.  More than one
    non-identical candidate is an ambiguity and is deliberately fatal.  Identical
    duplicate files are acceptable; the lexical first is selected reproducibly.
    """
    if not source_reference:
        raise ValueError("active audio channel has no source media reference")
    root = source_root.resolve()
    parts = _normal_path_parts(source_reference)
    if not parts:
        raise ValueError(f"invalid empty media reference {source_reference!r}")
    files = _source_files(root)
    rel_parts = {
        path: tuple(unicodedata.normalize("NFC", x).casefold()
                    for x in path.relative_to(root).parts)
        for path in files
    }
    # An FLP commonly records an absolute Windows source path while the staged
    # tree starts at the project folder.  Find the *longest* non-basename tail
    # shared by the FL reference and a staged relative path (e.g. Audio/kick).
    matches: list[Path] = []
    for width in range(len(parts), 1, -1):
        wanted_suffix = parts[-width:]
        suffix_matches = [path for path, candidate_parts in rel_parts.items()
                          if len(candidate_parts) >= width
                          and candidate_parts[-width:] == wanted_suffix]
        if suffix_matches:
            matches = suffix_matches
            break
    strategy = "suffix-relative-path"
    if not matches:
        basename = parts[-1]
        matches = [path for path, candidate_parts in rel_parts.items()
                   if candidate_parts[-1] == basename]
        strategy = "casefold-basename"
    if not matches:
        raise ValueError(f"missing active media {source_reference!r} under {root}")
    matches = sorted(matches, key=lambda p: p.relative_to(root).as_posix().casefold())
    if len(matches) > 1 and not _same_content(matches):
        rendered = ", ".join(_safe_relative(path, root) for path in matches)
        if os.environ.get("FL2LOGIC_APP") != "1":
            raise ValueError(f"ambiguous media ({strategy}) for {source_reference!r}: {rendered}")
        # App mode: prefer the copy in the folder type FL used (Audio/ for recordings, Samples/ otherwise).
        want = "audio" if re.search(r"[\\/](Recorded|Rendered|Audio)[\\/]", source_reference, re.I) else "samples"
        matches.sort(key=lambda p: 0 if p.relative_to(root).parts[0].casefold() == want else 1)
    if os.environ.get("FL2LOGIC_APP") == "1" and not matches[0].is_file():
        raise ValueError(f"missing active media {source_reference!r} under {root}")
    return matches[0]


# Semantic alias used by embedding code that calls it a resolver.
resolve_source_media = resolve_media_path


def _probe_media(path: Path) -> MediaInfo:
    command = [
        "ffprobe", "-v", "error", "-select_streams", "a:0",
        "-show_entries", "stream=sample_rate,channels,duration,nb_frames",
        "-show_entries", "format=duration", "-of", "json", str(path),
    ]
    try:
        completed = subprocess.run(command, check=True, capture_output=True, text=True)
        data = json.loads(completed.stdout)
    except (OSError, subprocess.CalledProcessError, json.JSONDecodeError) as exc:
        raise ValueError(f"cannot inspect source media {path}") from exc
    streams = data.get("streams") or []
    if len(streams) != 1:
        raise ValueError(f"source media must have one inspectable primary audio stream: {path}")
    stream = streams[0]
    try:
        rate = int(stream["sample_rate"])
        channels = int(stream["channels"])
        duration = float(stream.get("duration") or data.get("format", {}).get("duration"))
    except (KeyError, TypeError, ValueError) as exc:
        raise ValueError(f"source media lacks finite audio geometry: {path}") from exc
    if rate <= 0 or channels <= 0 or not math.isfinite(duration) or duration <= 0:
        raise ValueError(f"source media has invalid audio geometry: {path}")
    frames = round(duration * rate)
    if frames <= 0:
        raise ValueError(f"source media has zero frames: {path}")
    return MediaInfo(path=path, sample_rate=rate, channels=channels,
                     duration_seconds=duration, frames=frames)


def _read_flp(flp_path: Path) -> Any:
    """Load exclusively through this checkout's patched DawVert parser."""
    root = Path(__file__).resolve().parent
    dawvert = root / "DawVert"
    if not dawvert.is_dir():
        raise ValueError(f"patched DawVert checkout is unavailable at {dawvert}")
    dawvert_text = str(dawvert)
    if dawvert_text not in sys.path:
        sys.path.insert(0, dawvert_text)
    try:
        from objects.file_proj import proj_flp  # type: ignore
    except ImportError as exc:
        raise ValueError("cannot import patched DawVert proj_flp parser") from exc
    project = proj_flp.flp_project()
    project.read(str(flp_path))
    return project


def _fl_major(project: Any) -> int:
    version = getattr(project, "version_split", None) or []
    try:
        major = int(version[0])
    except (IndexError, TypeError, ValueError) as exc:
        raise ValueError("FLP parser did not expose a version") from exc
    if major not in _SUPPORTED_FL_MAJORS:
        raise ValueError(f"unsupported FL geometry version {getattr(project, 'version', major)!r}; only FL10-25")
    return major


def _read_dawproject(path: Path) -> tuple[ET.Element, dict[str, bytes]]:
    if not path.is_file():
        raise ValueError(f"imported DAWproject does not exist: {path}")
    try:
        with zipfile.ZipFile(path) as archive:
            names = archive.namelist()
            if names.count("project.xml") != 1:
                raise ValueError("DAWproject must contain exactly one project.xml")
            non_dirs = [name for name in names if not name.endswith("/")]
            if len(non_dirs) != len(set(non_dirs)):
                raise ValueError("DAWproject has duplicate file entries")
            root = ET.fromstring(archive.read("project.xml"))
            payload = {name: archive.read(name) for name in non_dirs if name != "project.xml"}
    except (zipfile.BadZipFile, ET.ParseError) as exc:
        raise ValueError(f"cannot read imported DAWproject {path}") from exc
    return root, payload


def validate_fixed_tempo_transport(root: ET.Element, source_bpm: float | None = None) -> float:
    """Return a fixed DAWproject BPM or reject tempo automation/maps."""
    transports = [node for node in root.iter() if _tag(node) == "Transport"]
    if len(transports) != 1:
        raise ValueError("DAWproject must have exactly one Transport for fixed-tempo repair")
    transport = transports[0]
    tempos = [node for node in transport if _tag(node) == "Tempo"]
    if len(tempos) != 1:
        raise ValueError("unsupported variable or absent DAWproject tempo")
    # DAWproject tempo automation appears beneath/alongside Transport; reject
    # all point/lane/automation structures rather than guessing their semantics.
    forbidden = {"Automation", "Lanes", "Points", "Point", "RealPoint", "BoolPoint"}
    if any(_tag(node) in forbidden for node in transport.iter() if node is not transport):
        raise ValueError("unsupported variable tempo map in DAWproject transport")
    tempo = tempos[0]
    if list(tempo) or any(key.casefold() in {"automation", "points", "curve"} for key in tempo.attrib):
        raise ValueError("unsupported variable tempo map in DAWproject transport")
    bpm = _require_finite(tempo.get("value"), "DAWproject transport tempo", nonnegative=True)
    if bpm <= 0:
        raise ValueError("DAWproject transport tempo must be positive")
    if source_bpm is not None and not math.isclose(bpm, source_bpm, abs_tol=1e-7, rel_tol=1e-9):
        raise ValueError(f"DAWproject BPM {bpm:g} does not match source FLP BPM {source_bpm:g}")
    return bpm


def _index_tracks_and_lanes(root: ET.Element) -> tuple[dict[str, ET.Element], dict[str, ET.Element]]:
    tracks: dict[str, ET.Element] = {}
    for track in root.findall("./Structure//Track"):
        track_id = track.get("id")
        if not track_id:
            raise ValueError("DAWproject Track has no id")
        if track_id in tracks:
            raise ValueError(f"ambiguous duplicate DAWproject track id {track_id!r}")
        tracks[track_id] = track
    lanes: dict[str, ET.Element] = {}
    for lane in root.findall("./Arrangement//Lanes"):
        track_id = lane.get("track")
        if not track_id:
            continue
        if track_id in lanes:
            raise ValueError(f"ambiguous duplicate DAWproject lane for {track_id!r}")
        lanes[track_id] = lane
    return tracks, lanes


def _midi_track_map(tracks: dict[str, ET.Element], lanes: dict[str, ET.Element]) -> dict[int, str]:
    mapping: dict[int, str] = {}
    for track_id in tracks:
        match = _MIDI_TRACK_RE.search(track_id)
        if not match:
            continue
        channel = int(match.group("channel"))
        if track_id not in lanes:
            raise ValueError(f"FLInst source channel {channel} has no arrangement lane")
        if channel in mapping:
            # One FL channel whose patterns sit on several Playlist lanes: the importer makes one track
            # per lane (and sometimes a group/folder track). All MIDI is rebuilt from the FLP onto ONE
            # note track per channel: prefer a real note track over a group, then the first sorted;
            # empty the others (see clear in repair_intermediate) to avoid doubled notes.
            def rank(t):
                el = tracks.get(t)
                notes = el is not None and "notes" in (el.get("contentType") or "")
                return (0 if (notes and t.startswith("track__")) else 1, t)
            keep, extra = sorted((mapping[channel], track_id), key=rank)
            mapping[channel] = keep
            _DUPLICATE_MIDI_TRACKS.append(extra)
            continue
        mapping[channel] = track_id
    return mapping


_DUPLICATE_MIDI_TRACKS: list[str] = []
_CUT_CLAMPED: list[float] = []
_CUT_CONFLICTS: list[tuple] = []


def _audio_track_id(item: Any, playlist_tracks: int = 500) -> str:
    """DawVert numbers Playlist lines as playlist_tracks - trackindex (FL 12: 200 lines, newer FL: 500);
    track ids use that line minus one. Must match DawVert exactly (FL 12 'About Last night'/'bad_2')."""
    try:
        index = int(item.trackindex)
    except (AttributeError, TypeError, ValueError) as exc:
        raise ValueError("source Playlist item has invalid track index") from exc
    if index < 0 or index > playlist_tracks - 1:
        raise ValueError(f"source Playlist track index out of bounds: {index}")
    return f"track__{playlist_tracks - 1 - index}_audio_0"


def _get_clips(lane: ET.Element) -> ET.Element:
    clips = lane.find("Clips")
    if clips is None:
        clips = ET.SubElement(lane, "Clips")
    return clips


def _clear_clips(lane: ET.Element) -> None:
    clips = lane.find("Clips")
    if clips is not None:
        clips.clear()


def _number(value: float) -> str:
    # repr keeps enough precision for exact tick fractions and avoids locale.
    return repr(float(value))


def _pattern_offset(item: Any) -> int:
    raw = getattr(item, "startoffset", 0)
    try:
        offset = int(raw)
    except (TypeError, ValueError, OverflowError) as exc:
        raise ValueError("pattern placement start offset is invalid") from exc
    if offset in _PATTERN_OFFSET_SENTINELS:
        return 0
    if offset < 0:
        raise ValueError("pattern placement start offset is negative")
    return offset


def classify_pattern_notes(pattern: Any, item: Any, ppq: int) -> tuple[list[Any], list[Any], list[Any]]:
    """Return (ordinary, FL-slide-controls, outside-cut) raw notes for one item."""
    if ppq <= 0:
        raise ValueError("FL PPQ must be positive")
    offset = _pattern_offset(item)
    length = int(item.length)
    if length < 0:
        raise ValueError("pattern placement length is negative")
    ordinary: list[Any] = []
    slides: list[Any] = []
    outside: list[Any] = []
    for note in getattr(pattern, "notes", []):
        position = int(note.pos)
        if not offset <= position < offset + length:
            outside.append(note)
        elif int(note.flags) & 8:
            slides.append(note)
        else:
            ordinary.append(note)
    return ordinary, slides, outside


def _raw_audio_offset(value: Any, label: str, *, end: bool = False) -> float | None:
    """Return seconds, or None for FL's audio end sentinel."""
    try:
        raw = float(value)
    except (TypeError, ValueError) as exc:
        raise ValueError(f"{label} is invalid") from exc
    # FL24/25 source audio uses raw -1.0 (exposed as -0.008) as a Playlist
    # offset sentinel.  It means zero for a start and a derived end for an end.
    # Do not generalize that exception to arbitrary negative source cuts.
    sentinel = math.isfinite(raw) and math.isclose(raw, _AUDIO_OFFSET_SENTINEL_EXPOSED,
                                                    abs_tol=1e-10, rel_tol=0.0)
    if sentinel:
        return None if end else 0.0
    if end and not math.isfinite(raw):
        return None
    return offset_to_seconds(raw)


def _channel_pitch_cents(channel: Any) -> float:
    try:
        cents = float(channel.basicparams.pitch) + float(channel.params.stretchingpitch)
    except (AttributeError, TypeError, ValueError) as exc:
        raise ValueError("source audio channel has invalid pitch metadata") from exc
    if not math.isfinite(cents):
        raise ValueError("source audio channel pitch is not finite")
    return cents


def _source_tick_seconds(bpm: float, ppq: int, sample_rate: int) -> float:
    return max(2.0 / sample_rate, 60.0 / bpm / ppq)


def _audio_plan(item: Any, channel_id: int, channel: Any, track_id: str,
                media: MediaInfo, bpm: float, ppq: int) -> AudioPlan:
    duration_beats = int(item.length) / ppq
    start_beats = int(item.position) / ppq
    if not math.isfinite(duration_beats) or duration_beats <= 0 or start_beats < 0:
        raise ValueError("source audio placement has nonpositive/invalid duration or position")
    target_frames = round(duration_beats * 60.0 / bpm * media.sample_rate)
    if target_frames <= 0:
        raise ValueError("source audio placement rounds to zero target frames")
    cut_start = _raw_audio_offset(getattr(item, "startoffset", None), "audio start offset")
    assert cut_start is not None
    explicit_end = _raw_audio_offset(getattr(item, "endoffset", None), "audio end offset", end=True)
    pitch_cents = _channel_pitch_cents(channel)
    try:
        raw_full_span = int(channel.params.stretchingtime)
        stretch_mode = int(channel.params.stretchingmode)
    except (AttributeError, TypeError, ValueError) as exc:
        raise ValueError("source audio channel lacks stretching metadata") from exc
    if stretch_mode not in _SUPPORTED_STRETCH_MODES:
        raise ValueError(f"unsupported FL audio stretching mode {stretch_mode}")
    full_span = decode_stretching_full_beats(raw_full_span) if raw_full_span else None
    if full_span is None:
        # No declared source musical span is only unambiguous for a native-time
        # crop.  The later frame comparison proves it really is native-time.
        if pitch_cents != 0 and stretch_mode == 0:
            # FL "Resample" playback: no declared musical span, pitch changes speed too (like a turntable).
            # Source consumed = clip time x 2^(cents/1200). Later the stretch runs with tempo = pitch = that
            # ratio, which is the same as resampling.
            rate = 2.0 ** (pitch_cents / 1200.0)
            span = duration_beats * 60.0 / bpm * rate
            cut_end = explicit_end if explicit_end is not None else min(media.duration_seconds, cut_start + span)
            derived_end = explicit_end is None
        elif pitch_cents != 0:
            # FL stretch mode (not Resample) with only a pitch change: timing stays native, pitch moves.
            native = duration_beats * 60.0 / bpm
            cut_end = explicit_end if explicit_end is not None else min(media.duration_seconds, cut_start + native)
        elif explicit_end is None:
            if cut_start != 0:
                raise ValueError("audio sentinel end with nonzero start lacks FL full-span geometry")
            cut_end = media.duration_seconds
        else:
            cut_end = explicit_end
        derived_end = explicit_end is None
    else:
        expected_source_span = duration_beats / full_span * media.duration_seconds
        if not math.isfinite(expected_source_span) or expected_source_span <= 0:
            raise ValueError("invalid declared FL audio full-span geometry")
        if explicit_end is None:
            cut_end = cut_start + expected_source_span
            derived_end = True
        else:
            cut_end = explicit_end
            derived_end = False
            tolerance = _source_tick_seconds(bpm, ppq, media.sample_rate)
            if not math.isclose(cut_end - cut_start, expected_source_span,
                                abs_tol=tolerance, rel_tol=0.0):
                if os.environ.get("FL2LOGIC_APP") != "1":
                    raise ValueError("explicit FL audio cut conflicts with declared clip/full-span geometry")
                # App mode: FL's own clip cut wins; the stretch ratio is then computed from it.
                _CUT_CONFLICTS.append((channel_id, round(cut_start,4), round(cut_end,4), round(expected_source_span,4), round(duration_beats,4), full_span, round(media.duration_seconds,4), pitch_cents))
    if not math.isfinite(cut_end) or cut_start < 0 or cut_end <= cut_start:
        raise ValueError("source audio cut is nonfinite or empty")
    tolerance = _source_tick_seconds(bpm, ppq, media.sample_rate)
    if cut_start >= media.duration_seconds:
        raise ValueError("source audio cut starts after the end of the source file")
    if cut_end > media.duration_seconds + tolerance:
        # FL clip runs past the end of its sample (FL plays silence there): use the audio that exists.
        _CUT_CLAMPED.append(float(cut_end - media.duration_seconds))
        cut_end = media.duration_seconds
    # Tiny decoded-float rounding can reach one/two source frames; never clamp a
    # meaningful cut silently.
    cut_start = max(0.0, cut_start)
    cut_end = min(media.duration_seconds, cut_end)
    first = round(cut_start * media.sample_rate)
    last = round(cut_end * media.sample_rate)
    if first < 0 or last > media.frames + 2 or last <= first:
        raise ValueError("source audio cut rounds outside media frame bounds")
    last = min(last, media.frames)
    try:
        item_gain = float(item.vol)
        basic_gain = fl_audio_channel_gain(float(channel.basicparams.volume))
    except (AttributeError, TypeError, ValueError) as exc:
        raise ValueError("source audio gain is invalid") from exc
    if not all(math.isfinite(x) and x >= 0 for x in (item_gain, basic_gain)):
        raise ValueError("source audio gain must be finite and nonnegative")
    return AudioPlan(item=item, channel_id=channel_id, channel=channel, track_id=track_id,
                     media=media, cut_first_frame=first, cut_last_frame=last,
                     start_beats=start_beats, duration_beats=duration_beats,
                     target_frames=target_frames, pitch_cents=pitch_cents,
                     item_gain=item_gain, basic_gain=basic_gain,
                     full_span_beats=full_span, derived_end=derived_end)




def fl_volume_curve(x: float) -> float:
    """FL's level curve (11^x - 1) / 10 (ML Studio os-dsp level::curve, measured against FL; curve(1) = 1)."""
    return (11.0 ** max(0.0, x) - 1.0) / 10.0


def fl_audio_channel_gain(knob: float) -> float:
    """Gain FL gives an audio clip / sample on a channel whose volume knob is `knob` (0..1, 0.78125 = FL default):
    relative to the default, so the default plays at unity (KNOWN-BUGS 38; before v1.32 the raw knob was used:
    -2.1 dB at the default, too loud for low knobs)."""
    return fl_volume_curve(knob) / fl_volume_curve(0.78125)

def mvmeter_pregain_db(wrapper_state: bytes) -> float | None:
    """mvMeter2 (TBProAudio) PreGain in dB from an FL plug-in state, or None when the state is another plug-in.
    The state holds a PresetXMLTree: <Param name="PreGain Left" val="24.889830" /> (+ Right, Gain Link)."""
    if b"mvMeter2" not in wrapper_state or b"PreGain Left" not in wrapper_state:
        return None
    import re as _re
    vals = {}
    for name in (b"PreGain Left", b"PreGain Right"):
        m = _re.search(name + rb'" val="(-?[0-9.]+)"', wrapper_state)
        if m:
            vals[name] = float(m.group(1))
    if not vals:
        return None
    lin = [10.0 ** (v / 20.0) for v in vals.values()]  # unlinked L/R: average level
    return 20.0 * math.log10(sum(lin) / len(lin))


def _normalize_on(channel) -> bool:
    """FL sampler / audio clip 'Normalize' switch (channel params event 215, byte 80)."""
    return bool(int(getattr(getattr(channel, "params", None), "normalize", 0) or 0)) if channel is not None else False


_PEAK_CACHE: dict[str, float] = {}


def _file_peak(path) -> float:
    """Sample peak (linear) of a whole audio file, decoded by ffmpeg; 0.0 when it cannot be read."""
    key = str(path)
    if key not in _PEAK_CACHE:
        import subprocess
        import numpy as _np
        try:
            raw = subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-i", key, "-f", "f32le", "-acodec",
                                  "pcm_f32le", "-"], capture_output=True, check=True).stdout
            _PEAK_CACHE[key] = float(_np.abs(_np.frombuffer(raw, dtype="<f4")).max()) if raw else 0.0
        except Exception:
            _PEAK_CACHE[key] = 0.0
    return _PEAK_CACHE[key]


def _normalize_gain(plan) -> float:
    """FL normalizes the whole sample to 0 dBFS peak before playing it: gain = 1 / file peak."""
    peak = _file_peak(plan.media.path)
    return 1.0 / peak if peak > 1e-6 else 1.0


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def _wav_geometry(path: Path) -> tuple[int, int, int]:
    try:
        with wave.open(str(path), "rb") as audio:
            return audio.getframerate(), audio.getnchannels(), audio.getnframes()
    except (wave.Error, OSError) as exc:
        raise ValueError(f"working PCM is unreadable: {path}") from exc


def _cached_working_ok(path: Path, *, rate: int, channels: int, frames: int) -> bool:
    if not path.is_file():
        return False
    try:
        got_rate, got_channels, got_frames = _wav_geometry(path)
    except ValueError:
        return False
    return (got_rate, got_channels, got_frames) == (rate, channels, frames)


def _run_ffmpeg(command: list[str], label: str) -> None:
    try:
        subprocess.run(command, check=True, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    except FileNotFoundError as exc:
        raise ValueError("ffmpeg is required for guarded working PCM") from exc
    except subprocess.CalledProcessError as exc:
        detail = exc.stderr.decode("utf-8", errors="replace").strip()
        raise ValueError(f"ffmpeg failed while {label}: {detail[-500:]}") from exc


def _align_bounded_pcm(source: Path, destination: Path, target_frames: int,
                       events: list[dict[str, Any]], *, channel_id: int) -> None:
    """Resample only tiny duration drift, under explicit approximate-audio opt-in.

    This is not pitch-preserving: its small pitch offset is recorded. Never use
    it for a source geometry error or substantial renderer-length discrepancy.
    """
    import numpy as np
    with wave.open(str(source), 'rb') as wav:
        rate, channels, frames, width = wav.getframerate(), wav.getnchannels(), wav.getnframes(), wav.getsampwidth()
        pcm = wav.readframes(frames)
    if width != 3 or frames < 2 or target_frames < 2:
        raise ValueError('bounded duration alignment requires nonempty 24-bit PCM')
    seconds = abs(frames - target_frames) / rate
    ratio_error = abs(frames / target_frames - 1.0)
    # Short clips: a few ms is a large RATIO but inaudible; allow up to 10 ms at any length (KNOWN-BUGS 26).
    if seconds > 0.05 or (seconds > 0.01 and ratio_error > 0.001):
        raise ValueError(f'audio render frame mismatch exceeds bounded alignment limits; refusing pad/truncate (channel {channel_id}: rendered {frames} frames, expected {target_frames}, {seconds:.3f}s off)')
    bytes3 = np.frombuffer(pcm, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
    integers = bytes3[:, 0] | (bytes3[:, 1] << 8) | (bytes3[:, 2] << 16)
    integers = np.where(integers & 0x800000, integers - 0x1000000, integers)
    samples = integers.reshape(frames, channels)
    output = np.empty((target_frames, channels), dtype=np.float64)
    original_grid = np.arange(frames)
    target_grid = np.linspace(0, frames - 1, target_frames)
    for channel in range(channels):
        output[:, channel] = np.interp(target_grid, original_grid, samples[:, channel])
    unsigned = (np.clip(np.rint(output), -0x800000, 0x7fffff).astype(np.int32).ravel() & 0xffffff)
    packed = np.column_stack((unsigned & 255, (unsigned >> 8) & 255, (unsigned >> 16) & 255)).astype(np.uint8).tobytes()
    with wave.open(str(destination), 'wb') as wav:
        wav.setnchannels(channels); wav.setsampwidth(3); wav.setframerate(rate); wav.writeframes(packed)
    _event(events, 'bounded_encoder_duration_alignment', 'warning',
           'Aligned tiny encoder duration drift by uniform PCM interpolation, not silence padding. This introduces a small recorded pitch offset.',
           source_channel=channel_id, raw_frames=frames, target_frames=target_frames,
           discrepancy_seconds=seconds, relative_duration_error=ratio_error,
           additional_pitch_offset_cents=1200 * math.log2(frames / target_frames),
           method='linear PCM interpolation', maximum_seconds=0.01, maximum_relative_error=0.001)


def _make_working_audio(plan: AudioPlan, working_dir: Path, *, baked_gain: float,
                        allow_audio_approximation: bool, events: list[dict[str, Any]]) -> tuple[Path, bool]:
    """Create/cache verified integer PCM and return (path, approximation_used)."""
    source_frames = plan.cut_last_frame - plan.cut_first_frame
    out_rate = plan.out_rate or plan.media.sample_rate
    # source length expressed in output-rate frames (equal to source_frames when rates match)
    source_frames_out = source_frames * out_rate / plan.media.sample_rate
    needs_timing = abs(source_frames_out - plan.target_frames) > 1
    needs_pitch = not math.isclose(plan.pitch_cents, 0.0, abs_tol=1e-10)
    approximation = needs_timing or needs_pitch
    if approximation and not allow_audio_approximation:
        raise ValueError("audio stretch/pitch needs approximation; pass allow_audio_approximation=True")
    if not approximation and abs(source_frames_out - plan.target_frames) > 1:
        raise ValueError("native-time PCM crop does not agree with target frame geometry")
    source_hash = _sha256_file(plan.media.path)
    key = {
        "source_sha256": source_hash,
        "first": plan.cut_first_frame,
        "last": plan.cut_last_frame,
        "target": plan.target_frames,
        "rate": plan.media.sample_rate,
        "out_rate": out_rate,
        "channels": plan.media.channels,
        "pitch_cents": round(plan.pitch_cents, 10),
        "gain": round(baked_gain, 12),
        "approximation": approximation,
        "duration_alignment_policy": "bounded-linear-v1",
    }
    digest = hashlib.sha256(json.dumps(key, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
    stem = re.sub(r"[^A-Za-z0-9_.-]+", "_", plan.media.path.stem)[:48] or "audio"
    destination = working_dir / f"{stem}-{digest[:20]}.wav"
    if _cached_working_ok(destination, rate=out_rate,
                          channels=plan.media.channels, frames=plan.target_frames):
        return destination, approximation
    # A stale or malformed cache entry is not trusted.  Replace it only in the
    # private working directory, never near the supplied source.
    destination.unlink(missing_ok=True)
    raw_temp = destination.with_suffix(".raw.wav")
    raw_temp.unlink(missing_ok=True)
    try:
        filters = [f"atrim=start_sample={plan.cut_first_frame}:end_sample={plan.cut_last_frame}",
                   "asetpts=PTS-STARTPTS"]
        if approximation:
            tempo = source_frames_out / plan.target_frames
            pitch = 2.0 ** (plan.pitch_cents / 1200.0)
            filters.append(f"rubberband=tempo={tempo:.16g}:pitch={pitch:.16g}")
        if not math.isclose(baked_gain, 1.0, abs_tol=1e-12):
            filters.append(f"volume={baked_gain:.16g}")
        _run_ffmpeg([
            "ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
            "-i", str(plan.media.path), "-af", ",".join(filters),
            "-ar", str(out_rate), "-ac", str(plan.media.channels),
            "-c:a", "pcm_s24le", "-map_metadata", "-1", str(raw_temp),
        ], "rendering guarded PCM")
        rate, channels, raw_frames = _wav_geometry(raw_temp)
        # Rubber Band can land slightly off the requested length on long stretched clips
        # (seen: 0.069 s short over 29 s). Re-render with the measured correction instead of
        # padding/truncating; pitch is unaffected because only the tempo ratio changes.
        tries = 0
        while approximation and abs(raw_frames - plan.target_frames) > 2 and tries < 3:
            tries += 1
            tempo *= raw_frames / plan.target_frames
            filters[2] = f"rubberband=tempo={tempo:.16g}:pitch={pitch:.16g}"
            _run_ffmpeg([
                "ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
                "-i", str(plan.media.path), "-af", ",".join(filters),
                "-ar", str(out_rate), "-ac", str(plan.media.channels),
                "-c:a", "pcm_s24le", "-map_metadata", "-1", str(raw_temp),
            ], "re-rendering stretched PCM with length correction")
            rate, channels, raw_frames = _wav_geometry(raw_temp)
            _event(events, "stretch_length_corrected", "info",
                   "Re-rendered a time-stretched clip with a corrected tempo ratio to match its FL length.",
                   source_channel=plan.channel_id, attempt=tries, raw_frames=raw_frames,
                   target_frames=plan.target_frames)
        if (rate, channels) != (out_rate, plan.media.channels):
            raise ValueError("ffmpeg working PCM changed source rate/channel geometry")
        frame_delta = raw_frames - plan.target_frames
        if frame_delta:
            if abs(frame_delta) > 2:
                if not allow_audio_approximation or not approximation:
                    raise ValueError("audio render frame mismatch is substantial; refusing pad/truncate")
                _align_bounded_pcm(raw_temp, destination, plan.target_frames, events, channel_id=plan.channel_id)
            else:
                _event(events, "audio_frame_quantization_aligned", "warning",
                       "Aligned a tiny FFmpeg frame quantization difference.",
                       source_channel=plan.channel_id, raw_frames=raw_frames,
                       target_frames=plan.target_frames)
                _run_ffmpeg([
                    "ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
                    "-i", str(raw_temp), "-af", f"apad=whole_len={plan.target_frames},atrim=end_sample={plan.target_frames}",
                    "-ar", str(out_rate), "-ac", str(plan.media.channels),
                    "-c:a", "pcm_s24le", "-map_metadata", "-1", str(destination),
                ], "aligning tiny PCM frame quantization")
        else:
            os.replace(raw_temp, destination)
        if not _cached_working_ok(destination, rate=out_rate,
                                  channels=plan.media.channels, frames=plan.target_frames):
            raise ValueError("working PCM cache validation failed")
    finally:
        raw_temp.unlink(missing_ok=True)
    return destination, approximation


def _channel_volume(track: ET.Element) -> ET.Element:
    channel = track.find("Channel")
    if channel is None:
        raise ValueError(f"audio target track {track.get('id')!r} has no Channel")
    volume = channel.find("Volume")
    if volume is None:
        volume = ET.SubElement(channel, "Volume", {"value": "1"})
    value = _require_finite(volume.get("value", "1"), "DAWproject channel volume", nonnegative=True)
    volume.set("value", _number(value))
    return volume


def _append_audio_clip(clips: ET.Element, plan: AudioPlan, embedded_path: str, working: Path) -> None:
    name = plan.channel.name or plan.media.path.stem
    outer = ET.SubElement(clips, "Clip", {
        "time": _number(plan.start_beats), "duration": _number(plan.duration_beats),
        "playStart": "0", "name": str(name),
    })
    nested = ET.SubElement(outer, "Clips")
    leaf = ET.SubElement(nested, "Clip", {"time": "0", "duration": _number(plan.duration_beats),
                                           "name": str(name)})
    lanes = ET.SubElement(leaf, "Lanes")
    warps = ET.SubElement(lanes, "Warps", {"timeUnit": "beats", "contentTimeUnit": "seconds"})
    seconds = plan.target_frames / (plan.out_rate or plan.media.sample_rate)
    ET.SubElement(warps, "Warp", {"time": "0", "contentTime": "0"})
    ET.SubElement(warps, "Warp", {"time": _number(plan.duration_beats), "contentTime": _number(seconds)})
    audio = ET.SubElement(warps, "Audio", {"duration": _number(seconds), "algorithm": "none"})
    ET.SubElement(audio, "File", {"path": embedded_path})


def _write_dawproject_atomic(output_path: Path, root: ET.Element, payload: dict[str, bytes]) -> None:
    output_path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary_name = tempfile.mkstemp(prefix=f".{output_path.name}.", suffix=".tmp", dir=output_path.parent)
    os.close(fd)
    temporary = Path(temporary_name)
    try:
        with zipfile.ZipFile(temporary, "w", compression=zipfile.ZIP_STORED) as archive:
            archive.writestr("project.xml", ET.tostring(root, encoding="utf-8", xml_declaration=True))
            for name, data in sorted(payload.items()):
                normalized = name.replace("\\", "/")
                pure = PurePosixPath(normalized)
                if pure.is_absolute() or ".." in pure.parts or normalized == "project.xml":
                    raise ValueError(f"unsafe embedded DAWproject path {name!r}")
                archive.writestr(normalized, data)
        os.replace(temporary, output_path)
    except Exception:
        temporary.unlink(missing_ok=True)
        raise


def repair_intermediate(
    flp_path: Path,
    imported_path: Path,
    output_path: Path,
    working_dir: Path,
    *,
    allow_audio_approximation: bool = False,
    source_root: Path | None = None,
) -> dict[str, Any]:
    """Repair raw FL Playlist MIDI/audio geometry in an imported DAWproject.

    ``source_root`` confines source-media resolution to the staged upload tree;
    it defaults to ``flp_path.parent``.  The output and private cache must be
    outside that tree, ensuring supplied originals/assets cannot be modified.

    Raises ``ValueError`` for unsupported source semantics, ambiguous metadata,
    unsafe target geometry, missing active media, or audio that would require an
    unapproved approximation.  On success a JSON-serializable proof is returned
    and ``output_path`` is atomically replaced.
    """
    flp_path = Path(flp_path)
    imported_path = Path(imported_path)
    output_path = Path(output_path)
    working_dir = Path(working_dir)
    root_source = _source_root(flp_path, source_root)
    if output_path.suffix.lower() == ".flp" or output_path.resolve() == flp_path.resolve():
        raise ValueError("output_path must not be the supplied FLP")
    for protected, label in ((output_path, "output_path"), (working_dir, "working_dir")):
        try:
            protected.resolve().relative_to(root_source)
        except ValueError:
            pass
        else:
            raise ValueError(f"{label} must be outside source_root; never write staged source assets")
    if imported_path.resolve() == output_path.resolve():
        raise ValueError("output_path must differ from imported_path")
    working_dir.mkdir(parents=True, exist_ok=True)
    if any(part == ".." for part in working_dir.parts):
        raise ValueError("working_dir must not contain parent traversal")

    fl = _read_flp(flp_path.resolve())
    _fl_major(fl)
    ppq = int(getattr(fl, "ppq", 0))
    bpm = _require_finite(getattr(fl, "tempo", None), "FLP tempo", nonnegative=True)
    if ppq <= 0 or bpm <= 0:
        raise ValueError("FLP PPQ and tempo must be positive")
    arrangements = getattr(fl, "arrangements", {})
    if 0 not in arrangements:
        raise ValueError("FLP has no primary arrangement")
    if any(number != 0 and getattr(arrangement, "items", []) for number, arrangement in arrangements.items()):
        raise ValueError("multiple populated FL arrangements are unsupported")
    arrangement = arrangements[0]

    # Fail before emitting any target if mute/layer semantics could change what is
    # audible.  Layered child copies are particularly prone to double MIDI notes.
    for channel_id, channel in getattr(fl, "channels", {}).items():
        if getattr(channel, "layer_chans", []):
            raise ValueError(f"unsupported FL layer child-channel duplication on channel {channel_id}")
    for item in getattr(arrangement, "items", []):
        if int(getattr(item, "flags", 0)) & 4096:
            raise ValueError("unsupported muted FL Playlist clip")

    xml_root, payload = _read_dawproject(imported_path)
    validate_fixed_tempo_transport(xml_root, bpm)
    tracks, lanes = _index_tracks_and_lanes(xml_root)
    _DUPLICATE_MIDI_TRACKS.clear()
    midi_tracks = _midi_track_map(tracks, lanes)
    events: list[dict[str, Any]] = []
    for extra in _DUPLICATE_MIDI_TRACKS:
        _clear_clips(lanes[extra])
        _event(events, "duplicate_fl_channel_lane_merged", "warning",
               "An FL channel used on several Playlist lanes was rebuilt on one Logic track; the extra track is empty.",
               track=extra)
    proof: dict[str, Any] = {
        "normal_midi_triggers": 0,
        "fl_slide_controls_not_converted": 0,
        "notes_outside_source_clip_cuts": 0,
        "stored_placed_note_records": 0,
        "audio_placements": [],
        "midi_triggers": [],
        "events": events,
    }

    # Imported loops/merged clips are replaced only on source-owned mapped lanes.
    # This happens in-memory; no input archive is ever modified.
    for lane in lanes.values():
        pass
    used_midi_tracks: set[str] = set()
    used_audio_tracks: set[str] = set()
    audio_plans: list[AudioPlan] = []

    for item_index, item in enumerate(getattr(arrangement, "items", [])):
        try:
            position = int(item.position)
            length = int(item.length)
            item_source = int(item.itemindex)
            pattern_base = int(item.patternbase)
        except (AttributeError, TypeError, ValueError) as exc:
            raise ValueError(f"invalid raw Playlist metadata for item {item_index}") from exc
        if position < 0 or length < 0:
            raise ValueError(f"negative raw Playlist geometry for item {item_index}")
        if item_source > pattern_base:
            pattern_number = item_source - pattern_base
            pattern = getattr(fl, "patterns", {}).get(pattern_number)
            if pattern is None:
                raise ValueError(f"Playlist item refers to missing pattern {pattern_number}")
            ordinary, slides, outside = classify_pattern_notes(pattern, item, ppq)
            proof["stored_placed_note_records"] += len(getattr(pattern, "notes", []))
            proof["fl_slide_controls_not_converted"] += len(slides)
            proof["notes_outside_source_clip_cuts"] += len(outside)
            if slides:
                _event(events, "fl_slide_control_not_converted", "warning",
                       "FL slide controls were retained only in the original FLP, not emitted as MIDI notes.",
                       placement=item_index, count=len(slides), pattern=pattern_number)
            if outside:
                _event(events, "note_outside_source_clip_cut", "warning",
                       "Pattern notes outside the raw Playlist cut were not emitted.",
                       placement=item_index, count=len(outside), pattern=pattern_number)
            offset = _pattern_offset(item)
            region_duration = length / ppq
            per_channel: dict[int, list[Any]] = defaultdict(list)
            for note in ordinary:
                channel_id = int(note.rack)
                if channel_id not in getattr(fl, "channels", {}):
                    raise ValueError(f"pattern {pattern_number} note references missing source channel {channel_id}")
                track_id = midi_tracks.get(channel_id)
                if track_id is None:
                    raise ValueError(f"no unique DP FLInst track for source MIDI channel {channel_id}")
                per_channel[channel_id].append(note)
            for channel_id, notes in per_channel.items():
                track_id = midi_tracks[channel_id]
                used_midi_tracks.add(track_id)
                clips = _get_clips(lanes[track_id])
                clip_name = getattr(pattern, "name", None) or getattr(fl.channels[channel_id], "name", None) or f"FL channel {channel_id}"
                clip = ET.SubElement(clips, "Clip", {
                    "time": _number(position / ppq), "duration": _number(region_duration),
                    "playStart": "0", "name": str(clip_name),
                })
                notes_xml = ET.SubElement(clip, "Notes")
                for note in notes:
                    note_time = (int(note.pos) - offset) / ppq
                    raw_duration = int(note.dur) / ppq
                    note_duration = min(raw_duration, region_duration - note_time)
                    if raw_duration == 0:
                        # DAWproject/Logic require a duration.  A native FL zero
                        # tick is represented by exactly one source tick when one
                        # fits inside the raw clip, with an explicit audit event.
                        note_duration = min(1.0 / ppq, region_duration - note_time)
                        _event(events, "zero_duration_stage1tick", "warning",
                               "A zero-duration source note was represented as one FL tick.",
                               placement=item_index, channel=channel_id,
                               note_position_ticks=int(note.pos), ppq=ppq)
                    if note_duration <= 0:
                        _event(events, "zero_duration_note_not_emitted", "warning",
                               "A note had no positive duration inside the raw source clip.",
                               placement=item_index, channel=channel_id,
                               note_position_ticks=int(note.pos))
                        continue
                    velocity = _require_finite(getattr(note, "velocity", None), "FL note velocity", nonnegative=True) / 100.0
                    ET.SubElement(notes_xml, "Note", {
                        "time": _number(note_time), "duration": _number(note_duration),
                        "key": str(int(note.key)), "vel": _number(velocity), "channel": "0",
                        "rel": _number(int(getattr(note, "rel", 0)) / 128.0),
                    })
                    proof["midi_triggers"].append({
                        "track": track_id, "channel": channel_id,
                        "start_beats": position / ppq, "region_duration_beats": region_duration,
                        "note_time_beats": note_time, "pitch": int(note.key),
                        "velocity_normalized": velocity, "note_duration_beats": note_duration,
                    })
                    proof["normal_midi_triggers"] += 1
            continue

        channel_id = item_source
        channel = getattr(fl, "channels", {}).get(channel_id)
        if channel is None:
            raise ValueError(f"Playlist item references missing source channel {channel_id}")
        channel_type = int(getattr(channel, "type", -1))
        if channel_type == 5:
            _event(events, "fl_automation_item_ignored", "warning",
                   "FL type-5 Playlist automation is intentionally not reconstructed.",
                   placement=item_index, source_channel=channel_id)
            continue
        if channel_type != 4:
            continue
        # A disabled source channel has no active media to recreate.  Do not
        # turn a missing disabled asset into fake audio; preserve the source FLP.
        if not bool(getattr(channel, "enabled", True)):
            _event(events, "disabled_audio_channel_not_repaired", "warning",
                   "Disabled FL audio channel was not reconstructed as active audio.",
                   placement=item_index, source_channel=channel_id)
            continue
        if not getattr(channel, "samplefilename", None):
            # An FL audio-clip channel with nothing loaded plays silence in FL too: skip, but report it.
            _event(events, "empty_fl_audio_channel_skipped", "warning",
                   "FL audio clip channel has no file loaded (silent in FL); its clips were skipped.",
                   placement=item_index, source_channel=channel_id)
            continue
        try:
            media_path = resolve_media_path(str(channel.samplefilename), root_source)
        except ValueError:
            if os.environ.get("FL2LOGIC_APP") != "1":
                raise
            _event(events, "missing_audio_clip_skipped", "warning",
                   "Audio file not found on your drives; its clip was left out (listed in the report).",
                   placement=item_index, source_channel=channel_id, reference=str(channel.samplefilename))
            continue
        track_id = _audio_track_id(item, 200 if _fl_major(fl) == 12 else 500)
        if track_id not in tracks or track_id not in lanes:
            # The importer suffixes audio lanes per source lane (track__N_audio_K); accept the one it made.
            prefix = track_id.rsplit("_", 1)[0] + "_"
            alts = sorted((t for t in tracks if t.startswith(prefix) and t in lanes and t[len(prefix):].isdigit()),
                          key=lambda t: int(t[len(prefix):]))
            if alts:  # several audio channels on one Playlist track -> one Logic audio track (siblings emptied)
                track_id = alts[0]
        if track_id not in tracks or track_id not in lanes:
            raise ValueError(f"no exact DP audio track/lane {track_id!r} for source Playlist track")
        media = _probe_media(media_path)
        audio_plans.append(_audio_plan(item, channel_id, channel, track_id, media, bpm, ppq))
        used_audio_tracks.add(track_id)
        if float(getattr(item, "f_in_dur", 0.0)) or float(getattr(item, "f_out_dur", 0.0)):
            _event(events, "fl_audio_fades_not_implemented", "warning",
                   "FL Playlist audio fades are not reconstructed.", placement=item_index,
                   source_channel=channel_id,
                   fade_in_ms=float(getattr(item, "f_in_dur", 0.0)),
                   fade_out_ms=float(getattr(item, "f_out_dur", 0.0)))

    # Clear source-owned lanes only after all source validation above succeeded.
    # This avoids producing partial state if metadata failed during inspection.
    for track_id in used_midi_tracks | used_audio_tracks:
        _clear_clips(lanes[track_id])
    # The importer can split one FL Playlist track into several audio lanes (track__N_audio_K);
    # stale importer clips (e.g. zero-length) on sibling lanes must not survive next to the
    # source-rebuilt lane. All audio on that Playlist track is rebuilt from source above.
    # All FL audio is rebuilt from the FLP: any importer audio lane not used by the rebuild (sibling
    # lanes, skipped empty/missing-media channels) must be emptied so no stale clip survives.
    for other in lanes:
        if re.fullmatch(r"track__\d+_audio_\d+", other) and other not in used_audio_tracks:
            _clear_clips(lanes[other])

    # MIDI XML is appended after clearing, using proof records as the canonical
    # source rather than importer material.  Recreate once more in placement
    # order to avoid keeping stale/multiple importer loops.
    # (The temporary MIDI nodes above lived in the just-cleared target lanes.)
    # Re-run the raw MIDI materialization with a compact local helper.
    for item_index, item in enumerate(getattr(arrangement, "items", [])):
        if int(item.itemindex) <= int(item.patternbase):
            continue
        pattern_number = int(item.itemindex) - int(item.patternbase)
        pattern = fl.patterns[pattern_number]
        ordinary, _, _ = classify_pattern_notes(pattern, item, ppq)
        offset = _pattern_offset(item)
        region_duration = int(item.length) / ppq
        grouped: dict[int, list[Any]] = defaultdict(list)
        for note in ordinary:
            if int(note.rack) in midi_tracks:
                grouped[int(note.rack)].append(note)
        for channel_id, notes in grouped.items():
            track_id = midi_tracks[channel_id]
            if track_id not in used_midi_tracks:
                continue
            clips = _get_clips(lanes[track_id])
            name = getattr(pattern, "name", None) or getattr(fl.channels[channel_id], "name", None) or f"FL channel {channel_id}"
            clip = ET.SubElement(clips, "Clip", {"time": _number(int(item.position) / ppq),
                "duration": _number(region_duration), "playStart": "0", "name": str(name)})
            notes_xml = ET.SubElement(clip, "Notes")
            for note in notes:
                note_time = (int(note.pos) - offset) / ppq
                raw_duration = int(note.dur) / ppq
                note_duration = min(raw_duration, region_duration - note_time)
                if raw_duration == 0:
                    note_duration = min(1.0 / ppq, region_duration - note_time)
                if note_duration <= 0:
                    continue
                velocity = float(note.velocity) / 100.0
                ET.SubElement(notes_xml, "Note", {"time": _number(note_time),
                    "duration": _number(note_duration), "key": str(int(note.key)),
                    "vel": _number(velocity), "channel": "0",
                    "rel": _number(int(getattr(note, "rel", 0)) / 128.0)})

    # FL mixer fader levels: Logic has no FL-style insert buses here, so each channel's mixer-insert fader
    # is folded into its own level (audio: per-clip/track gain; instruments: track fader). Master (0) excluded.
    initvals = getattr(getattr(fl, "initfxvals", None), "initvals", {}) or {}

    def _fader_gain(mixer_id: int) -> float:
        raw = initvals.get(f"fx/{int(mixer_id)}/param/vol")
        if not mixer_id or raw is None:
            return 1.0
        return max(0.0, float(raw) / 12800.0) ** 2   # same taper DawVert uses for FL mixer faders

    # Gain plug-ins used as gain stages (KNOWN-BUGS 37): mvMeter2 "PreGain" (TBProAudio) is skipped as a meter, so
    # its gain was lost (Sad Boi: +24.9 dB on Analog Lab, +12.7 dB on ElectraX, +6.2 dB on the lead vocal).
    # Gain before the first other plug-in of the insert is PRE-plugin -> baked into the audio; gain after one is
    # post -> on the fader with the insert level (approximation, reported).
    pregain_of: dict[int, tuple[float, float]] = {}

    def _insert_gain_stages(mixer_id: int) -> tuple[float, float]:
        if mixer_id in pregain_of:
            return pregain_of[mixer_id]
        pre = post = 1.0
        seen_other = False
        mx = getattr(fl, "mixer", {}).get(int(mixer_id)) if mixer_id else None
        for slot_no, slot in enumerate(getattr(mx, "slots", None) or []):
            data = getattr(getattr(slot, "plugin", None), "params", None) if slot is not None else None
            if not data:
                continue
            on = initvals.get(f"fx/{int(mixer_id)}/slot/{slot_no}/on")
            if on is not None and not int(on):
                continue
            db = mvmeter_pregain_db(bytes(data))
            if db is None:
                seen_other = True
                continue
            wet = initvals.get(f"fx/{int(mixer_id)}/slot/{slot_no}/wet")
            w = 1.0 if wet is None else max(0.0, min(1.0, float(wet) / 12800.0))
            g = (1.0 - w) + w * (10.0 ** (db / 20.0))
            if seen_other:
                post *= g
            else:
                pre *= g
            if abs(db) > 0.01:
                _event(events, "fl_gain_plugin_applied", "info",
                       "FL gain stage (mvMeter2 PreGain) applied " + ("after other plug-ins (on the fader)" if seen_other
                                                                       else "before the insert's plug-ins (baked)"),
                       mixer=int(mixer_id), slot=slot_no, gain_db=round(db, 2), mix=round(w, 3))
        pregain_of[mixer_id] = (pre, post)
        return pre, post

    def _mixer_gain(mixer_id: int) -> float:
        """Post-plug-in level of an insert: its fader times any gain stage that sits after other plug-ins."""
        return _fader_gain(mixer_id) * _insert_gain_stages(int(mixer_id or 0))[1]

    def _pre_gain(mixer_id: int) -> float:
        return _insert_gain_stages(int(mixer_id or 0))[0]

    # Gain staging (KNOWN-BUGS 19): FL channel basic volume and clip volume act BEFORE the insert plugins, so they
    # are always baked into the rendered audio (a Logic fader is post-plugin: compressors would get the wrong level).
    # Only the FL mixer insert fader goes on the Logic fader.
    mixer_gain_of: dict[int, float] = {}
    for plan in audio_plans:
        ch = fl.channels.get(plan.channel_id)
        mixer_gain_of[plan.channel_id] = _mixer_gain(int(getattr(ch, "fxchannel", 0) or 0)) if ch is not None else 1.0
    for cid, track_id in midi_tracks.items():
        ch = fl.channels.get(cid)
        mx_ = int(getattr(ch, "fxchannel", 0) or 0) if ch is not None else 0
        g = _mixer_gain(mx_) * _pre_gain(mx_) if ch is not None else 1.0
        if g != 1.0 and track_id in tracks:
            volume = _channel_volume(tracks[track_id])
            volume.set("value", _number(float(volume.get("value", "1")) * g))
            _event(events, "fl_mixer_level_applied", "info", "FL mixer insert fader level applied to the track.",
                   track=track_id, mixer_gain=round(g, 4))

    # One sample rate for every audio file: Logic plays a file whose rate differs from the
    # project's at the wrong speed and pitch (seen: 48 kHz FL renders in a 44.1 kHz project
    # played ~9% slow and ~1.5 semitones flat). Pick the rate covering the most clip time.
    if audio_plans:
        weight: dict[int, float] = defaultdict(float)
        for plan in audio_plans:
            weight[plan.media.sample_rate] += plan.duration_beats
        out_rate = max(weight, key=lambda r: (weight[r], r))
        forced = os.environ.get("FL2LOGIC_SAMPLE_RATE", "auto").strip()
        if forced in ("44100", "48000"):
            # user setting (app Settings: project sample rate); Logic's writer knows 44.1 and 48 kHz
            out_rate = int(forced)
        if len(weight) > 1 or out_rate not in weight:
            _event(events, "audio_sample_rate_unified", "info",
                   "Source audio used several sample rates; all clips were converted to one project rate.",
                   project_rate=out_rate, source_rates=sorted(weight))
        from dataclasses import replace as _dc_replace
        audio_plans = [_dc_replace(plan, out_rate=out_rate,
                                   target_frames=round(plan.duration_beats * 60.0 / bpm * out_rate))
                       for plan in audio_plans]

    gains_by_track: dict[str, set[float]] = defaultdict(set)
    for plan in audio_plans:
        gains_by_track[plan.track_id].add(round(mixer_gain_of[plan.channel_id], 12))
    uniform_track_gain: dict[str, float | None] = {}
    for track_id, gains in gains_by_track.items():
        if len(gains) == 1:
            gain = next(iter(gains))
            volume = _channel_volume(tracks[track_id])
            volume.set("value", _number(float(volume.get("value", "1")) * gain))
            uniform_track_gain[track_id] = gain
        else:
            uniform_track_gain[track_id] = None
            _event(events, "per_clip_mixer_gain_baked", "warning",
                   "Channels on different FL mixer inserts share one DP audio track; insert fader gains were baked per clip.",
                   track=track_id, source_gains=sorted(gains))

    headroom_moved: dict[str, float] = {}
    for plan in audio_plans:  # pass 1: how much boost each track's clips can take before 24-bit clipping
        ch_ = fl.channels.get(plan.channel_id)
        mixer_ = int(getattr(ch_, "fxchannel", 0) or 0) if ch_ is not None else 0
        boost = _pre_gain(mixer_) * (_normalize_gain(plan) if _normalize_on(ch_) else 1.0)
        if boost > 1.0:
            g = plan.item_gain * plan.basic_gain * boost
            if uniform_track_gain[plan.track_id] is None:
                g *= mixer_gain_of[plan.channel_id]
            peak = _file_peak(plan.media.path) * g
            if peak > 0.989:
                headroom_moved[plan.track_id] = max(headroom_moved.get(plan.track_id, 1.0), peak / 0.989)
    for track_id, extra in headroom_moved.items():
        volume = _channel_volume(tracks[track_id])
        volume.set("value", _number(float(volume.get("value", "1")) * extra))
        _event(events, "gain_moved_to_fader", "warning",
               "An FL gain stage would clip the 24-bit audio; that part of the boost is on the Logic track fader.",
               track=track_id, fader_db=round(20 * math.log10(extra), 2))
    for plan in audio_plans:
        # item.vol and channel basic volume are always baked (pre-plugin); the mixer insert fader only when it
        # cannot be one shared native track volume.
        baked_gain = plan.item_gain * plan.basic_gain
        ch_ = fl.channels.get(plan.channel_id)
        mixer_ = int(getattr(ch_, "fxchannel", 0) or 0) if ch_ is not None else 0
        pre_gain = _pre_gain(mixer_)
        baked_gain *= pre_gain
        norm_gain = _normalize_gain(plan) if _normalize_on(ch_) else 1.0
        baked_gain *= norm_gain
        # 24-bit working files clip above 0 dBFS: the part of a boost that would pass -0.1 dBFS goes to the track
        # fader instead, the same amount for every clip of the track (computed in the pass above)
        baked_gain /= headroom_moved.get(plan.track_id, 1.0)
        if uniform_track_gain[plan.track_id] is None:
            baked_gain *= mixer_gain_of[plan.channel_id]
        working, approximation = _make_working_audio(
            plan, working_dir, baked_gain=baked_gain,
            allow_audio_approximation=allow_audio_approximation, events=events)
        embedded_path = f"audio/{working.name}"
        if embedded_path in payload and payload[embedded_path] != working.read_bytes():
            raise ValueError(f"embedded audio path collision: {embedded_path}")
        payload[embedded_path] = working.read_bytes()
        _append_audio_clip(_get_clips(lanes[plan.track_id]), plan, embedded_path, working)
        proof["audio_placements"].append({
            "track": plan.track_id,
            "source_channel": plan.channel_id,
            "source_file": _safe_relative(plan.media.path, root_source),
            "source_cut_first_frame": plan.cut_first_frame,
            "source_cut_last_frame": plan.cut_last_frame,
            "start_beats": plan.start_beats,
            "duration_beats": plan.duration_beats,
            "target_frames": plan.target_frames,
            "sample_rate": plan.out_rate or plan.media.sample_rate,
            "source_sample_rate": plan.media.sample_rate,
            "channels": plan.media.channels,
            "working_file": embedded_path,
            "pitch_semitones_applied": plan.pitch_cents / 100.0,
            "clip_gain_applied": plan.item_gain,
            "basic_gain": plan.basic_gain,
            "basic_gain_mode": "baked_per_clip",
            "pre_plugin_gain": pre_gain,
            "normalize_gain": norm_gain,
            "mixer_gain": mixer_gain_of[plan.channel_id],
            "mixer_gain_mode": "track" if uniform_track_gain[plan.track_id] is not None else "baked_per_clip",
            "derived_end_offset": plan.derived_end,
            "processing": "Rubber Band tempo/pitch approximation" if approximation else "exact PCM crop/normalization",
        })
        if approximation:
            _event(events, "audio_approximation_applied", "warning",
                   "Audio timing and/or pitch used FFmpeg Rubber Band approximation, not FL elastique.",
                   source_channel=plan.channel_id, track=plan.track_id,
                   pitch_cents=plan.pitch_cents, target_frames=plan.target_frames)

    _write_dawproject_atomic(output_path, xml_root, payload)
    return proof


__all__ = [
    "repair_intermediate", "offset_to_seconds", "decode_audio_offset_seconds",
    "decode_stretching_full_beats", "decode_stretching_time_beats",
    "resolve_media_path", "resolve_source_media", "validate_fixed_tempo_transport",
    "classify_pattern_notes",
]
