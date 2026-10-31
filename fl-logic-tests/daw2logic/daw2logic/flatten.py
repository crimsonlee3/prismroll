"""Flatten nested DAWproject clip trees into timeline clips."""

from __future__ import annotations

import xml.etree.ElementTree as ET
from dataclasses import replace

from .ir import AudioClip, MidiClip, Note, WarpPoint


def _float_attr(el: ET.Element, name: str, default: float = 0.0) -> float:
    raw = el.get(name)
    return float(raw) if raw is not None else default


def _optional_float(el: ET.Element, name: str) -> float | None:
    raw = el.get(name)
    return float(raw) if raw is not None else None


def _parse_warps(clip: ET.Element) -> AudioClip | None:
    warps_el = clip.find("Warps")
    if warps_el is None:
        warps_el = clip.find("./Lanes/Warps")
    if warps_el is None:
        return None
    audio = warps_el.find("Audio")
    if audio is None:
        return None
    file_el = audio.find("File")
    if file_el is None or not file_el.get("path"):
        return None
    rate_raw = audio.get("sampleRate")
    ch_raw = audio.get("channels")
    warp_pts = tuple(
        WarpPoint(time=_float_attr(w, "time"), content_time=_float_attr(w, "contentTime"))
        for w in warps_el.findall("Warp")
    )
    return AudioClip(
        start=0.0,
        duration=_float_attr(clip, "duration"),
        path=file_el.get("path"),
        name=clip.get("name"),
        sample_rate=int(float(rate_raw)) if rate_raw else None,
        channels=int(ch_raw) if ch_raw else None,
        play_start=_float_attr(clip, "playStart"),
        fade_in=_optional_float(clip, "fadeInTime"),
        fade_out=_optional_float(clip, "fadeOutTime"),
        fade_time_unit=clip.get("fadeTimeUnit"),
        warps=warp_pts,
        warp_time_unit=warps_el.get("timeUnit", "beats"),
        content_time_unit=warps_el.get("contentTimeUnit", "seconds"),
        algorithm=audio.get("algorithm"),
    )


def _expand_midi_loop(clip: MidiClip, loop_start: float | None, loop_end: float | None) -> list[MidiClip]:
    if loop_start is None or loop_end is None or loop_end <= loop_start:
        return [clip]
    length = loop_end - loop_start
    phase = clip.play_start
    elapsed = 0.0
    result: list[MidiClip] = []
    while elapsed < clip.duration - 1e-9:
        if phase >= loop_end:
            phase = loop_start + ((phase - loop_start) % length)
        segment = min(clip.duration - elapsed, loop_end - phase)
        if segment <= 1e-9:
            phase = loop_start
            continue
        notes = tuple(
            replace(note, duration=min(note.duration, phase + segment - note.time))
            for note in clip.notes if phase <= note.time < phase + segment
        )
        if notes:
            result.append(replace(clip, start=clip.start + elapsed, duration=segment,
                                  play_start=phase, notes=notes))
        elapsed += segment
        phase = loop_start
    return result


def _collect_notes(clips_el: ET.Element, offset: float) -> list[MidiClip]:
    out: list[MidiClip] = []
    for clip in clips_el.findall("Clip"):
        start = offset + _float_attr(clip, "time")
        duration = _float_attr(clip, "duration")
        notes_el = clip.find("Notes")
        if notes_el is not None:
            notes = tuple(
                Note(
                    time=_float_attr(n, "time"),
                    duration=_float_attr(n, "duration"),
                    pitch=int(n.get("key", "60")),
                    velocity=float(n.get("vel", "1.0")),
                    release=float(n.get("rel")) if n.get("rel") else None,
                )
                for n in notes_el.findall("Note")
            )
            if notes:
                out.extend(_expand_midi_loop(
                    MidiClip(
                        start=start,
                        duration=duration,
                        notes=notes,
                        name=clip.get("name"),
                        play_start=_float_attr(clip, "playStart"),
                        color=clip.get("color"),
                        fade_in=_optional_float(clip, "fadeInTime"),
                        fade_out=_optional_float(clip, "fadeOutTime"),
                        fade_time_unit=clip.get("fadeTimeUnit"),
                    ),
                    _optional_float(clip, "loopStart"),
                    _optional_float(clip, "loopEnd"),
                ))
        nested = clip.find("Clips")
        if nested is not None:
            out.extend(_collect_notes(nested, start))
    return out


def _warp_timeline_span(warps: tuple[WarpPoint, ...]) -> float:
    if not warps:
        return 0.0
    return max(w.time for w in warps)


def _is_full_span_reference(duration: float, warps: tuple[WarpPoint, ...], tol: float = 0.02) -> bool:
    span = _warp_timeline_span(warps)
    if span <= 0:
        return False
    return abs(duration - span) / span <= tol


def _collect_audio(
    clips_el: ET.Element,
    offset: float,
    parent: ET.Element | None = None,
    inherited_color: str | None = None,
) -> list[AudioClip]:
    out: list[AudioClip] = []
    for clip in clips_el.findall("Clip"):
        start = offset + _float_attr(clip, "time")
        clip_color = clip.get("color") or inherited_color
        parsed = _parse_warps(clip)
        nested = clip.find("Clips")
        if parsed is not None and nested is None:
            duration = parsed.duration or _float_attr(clip, "duration")
            play_start = parsed.play_start
            if parent is not None and parsed.warps and _is_full_span_reference(duration, parsed.warps):
                parent_duration = _float_attr(parent, "duration")
                if parent_duration > 0:
                    duration = parent_duration
                    play_start = _float_attr(parent, "playStart")
            out.append(
                AudioClip(
                    start=start,
                    duration=duration,
                    path=parsed.path,
                    name=parsed.name or clip.get("name"),
                    sample_rate=parsed.sample_rate,
                    channels=parsed.channels,
                    play_start=play_start,
                    color=clip_color,
                    fade_in=parsed.fade_in,
                    fade_out=parsed.fade_out,
                    fade_time_unit=parsed.fade_time_unit,
                    warps=parsed.warps,
                    warp_time_unit=parsed.warp_time_unit,
                    content_time_unit=parsed.content_time_unit,
                    algorithm=parsed.algorithm,
                )
            )
        if nested is not None:
            out.extend(_collect_audio(nested, start, parent=clip, inherited_color=clip_color))
    return out


def clips_from_lanes(
    lanes_el: ET.Element,
) -> tuple[tuple[MidiClip, ...], tuple[AudioClip, ...]]:
    """Extract MIDI and audio clips from a track's arrangement lane."""
    clips_el = lanes_el.find("Clips")
    if clips_el is None:
        return (), ()
    return tuple(_collect_notes(clips_el, 0.0)), tuple(_collect_audio(clips_el, 0.0))
