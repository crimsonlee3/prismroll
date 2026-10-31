"""Read-only FL Studio sampler planning for a later Logic Quick Sampler import.

``build_sampler_plan`` intentionally describes work; it does not create a Logic
instrument, load a sample in Logic, alter MIDI, render audio, or write to the
source project.  All returned paths are relative to the supplied source root
so that a caller can package the plan and its referenced media portably.
"""
from __future__ import annotations

from collections import Counter
import hashlib
import json
import math
from pathlib import Path
import subprocess
import sys
from typing import Any

from guarded_source_adapter import resolve_media_path


# FL's raw Playlist pattern-cut sentinels, as exposed by the patched parser.
_PATTERN_OFFSET_SENTINELS = frozenset({0xFFFFFFFF, 3212836864})
_VOLUME_ENVELOPE_INDEX = 1
_ENVELOPE_RAW_FIELDS = (
    "envlfo_flags",
    "el_env_enabled",
    "el_env_predelay",
    "el_env_attack",
    "el_env_hold",
    "el_env_decay",
    "el_env_sustain",
    "el_env_release",
    "el_env_aomunt",  # DawVert's source field spelling is retained verbatim.
    "envlfo_lfo_predelay",
    "envlfo_lfo_attack",
    "envlfo_lfo_amount",
    "envlfo_lfo_speed",
    "envlfo_lfo_shape",
    "el_env_attack_tension",
    "el_env_decay_tension",
    "el_env_release_tension",
)


def build_sampler_plan(
    flp_path: Path,
    source_root: Path,
    *,
    import_mode: str = "optimized",
) -> dict[str, Any]:
    """Build a JSON-serializable, deterministic Quick Sampler import plan.

    Args:
        flp_path: A copied FLP contained within ``source_root``.
        source_root: The read-only source tree that contains the FLP and media.
        import_mode: The requested Quick Sampler import mode.  Currently only
            ``"optimized"`` is supported deliberately; unsupported modes are
            rejected rather than silently mapped to another behavior.

    Returns:
        A dictionary with a top-level ``samplers`` list.  Each sampler uses the
        stable raw FL ``channel_id`` and records the existing DawVert
        ``FLInst{ordinal}`` naming hint separately.  ``sample`` has portable
        source-relative media fields or ``None`` fields when media did not
        resolve uniquely inside ``source_root``.

    Raises:
        ValueError: If input containment/framing is ambiguous, the copied FLP
            cannot be parsed, or an unsupported import mode is requested.

    The function never writes to the source tree.  Missing media and unsupported
    sampler behaviors are recorded in the returned warnings, not fabricated.
    """
    if import_mode != "optimized":
        raise ValueError(
            "unsupported Quick Sampler import_mode "
            f"{import_mode!r}; only 'optimized' is currently planned"
        )

    flp, root, flp_relative_path = _validated_source_inputs(flp_path, source_root)
    project = _parse_flp(flp)
    arrangement = _single_arrangement(project)
    activation, active_counts, normal_notes = _playlist_activation(project, arrangement)

    warnings: list[dict[str, Any]] = _standard_warnings()
    samplers: list[dict[str, Any]] = []
    excluded_active_instruments: list[dict[str, Any]] = []
    media_cache: dict[str, dict[str, Any]] = {}

    channels = getattr(project, "channels", {})
    if not hasattr(channels, "items"):
        raise ValueError("FLP parser did not expose channels as a mapping")

    # DawVert's mi_flp creates FLInst IDs from this insertion-order enumeration,
    # not necessarily from the raw rack number.  Preserve the hint independently
    # from the stable channel_id used to bind a repaired intermediate project.
    flinst_ordinal: dict[int, int] = {}
    normalized_channels: list[tuple[int, Any]] = []
    for ordinal, (raw_channel_id, channel) in enumerate(channels.items()):
        channel_id = _required_int(raw_channel_id, "FL channel id")
        flinst_ordinal[channel_id] = ordinal
        normalized_channels.append((channel_id, channel))

    for channel_id, channel in sorted(normalized_channels, key=lambda item: item[0]):
        channel_type = _required_int(getattr(channel, "type", None), "FL channel type")
        is_active = channel_id in active_counts
        flinst_hint = f"FLInst{flinst_ordinal[channel_id]}"

        if channel_type == 0:
            entry, entry_warnings = _sampler_entry(
                channel_id=channel_id,
                channel=channel,
                active=is_active,
                normal_trigger_count=active_counts.get(channel_id, 0),
                flinst_hint=flinst_hint,
                root=root,
                import_mode=import_mode,
                media_cache=media_cache,
            )
            samplers.append(entry)
            warnings.extend(entry_warnings)
        elif is_active:
            excluded_active_instruments.append(
                _excluded_instrument_entry(channel_id, channel, channel_type, flinst_hint)
            )

    # A normal trigger to an absent parser channel is accounted as a warning,
    # while complete plans remain representable for callers that need to report
    # all source defects together.
    missing_channel_notes = activation.pop("missing_channel_note_counts")
    for channel_id, count in sorted(missing_channel_notes.items()):
        warnings.append(
            _warning(
                "MISSING_NOTE_CHANNEL",
                "Normal Playlist note triggers reference a channel absent from the parsed FLP.",
                channel_id=channel_id,
                normal_trigger_count=count,
            )
        )

    if activation["slide_control_count"]:
        warnings.append(
            _warning(
                "FL_SLIDE_NOT_MAPPED",
                "FL slide-control notes are excluded from normal sampler trigger activation and are not mapped.",
                slide_control_count=activation["slide_control_count"],
            )
        )
    if activation["cropped_note_count"]:
        warnings.append(
            _warning(
                "NOTES_OUTSIDE_PLAYLIST_CUT",
                "Stored pattern notes outside actual Playlist pattern cuts are not active sampler triggers.",
                cropped_note_count=activation["cropped_note_count"],
            )
        )
    if activation["muted_pattern_placement_count"]:
        warnings.append(
            _warning(
                "MUTED_PLAYLIST_PATTERN_NOT_MAPPED",
                "Muted Playlist pattern placements are not treated as active sampler playback.",
                muted_pattern_placement_count=activation["muted_pattern_placement_count"],
            )
        )
    if activation["missing_pattern_placement_count"]:
        warnings.append(
            _warning(
                "MISSING_PLAYLIST_PATTERN",
                "Playlist pattern placements without a parsed pattern contribute no sampler triggers.",
                missing_pattern_placement_count=activation["missing_pattern_placement_count"],
            )
        )

    return {
        "schema_version": "fl-logic-sampler-plan/v1",
        "source": {
            "flp_relative_path": flp_relative_path,
            "fl_version": _text_or_empty(getattr(project, "version", "")),
            "tempo_bpm": _json_number(getattr(project, "tempo", None)),
            "ppq": _json_int(getattr(project, "ppq", None)),
        },
        "samplers": samplers,
        "excluded_active_instruments": excluded_active_instruments,
        "activation": {
            "normal_midi_trigger_count": len(normal_notes),
            "normal_midi_trigger_counts_by_channel": [
                {"channel_id": channel_id, "count": count}
                for channel_id, count in sorted(active_counts.items())
            ],
            **activation,
        },
        "midi_unchanged": True,
        "audio_rendered": False,
        "optimization_executed": False,
        "native_instrument_instantiated": False,
        "sample_loaded_in_logic": False,
        "logic_runtime_verified": False,
        "warnings": warnings,
    }


def _validated_source_inputs(flp_path: Path, source_root: Path) -> tuple[Path, Path, str]:
    """Validate read-only input containment and return resolved portable paths."""
    flp_supplied = Path(flp_path)
    root_supplied = Path(source_root)
    if root_supplied.is_symlink():
        raise ValueError("source_root must be a real directory, not a symlink")
    if flp_supplied.is_symlink():
        raise ValueError("flp_path must be a copied regular file, not a symlink")
    if not root_supplied.is_dir():
        raise ValueError("source_root does not exist or is not a directory")
    if not flp_supplied.is_file():
        raise ValueError("flp_path does not exist or is not a regular file")

    root = root_supplied.resolve()
    flp = flp_supplied.resolve()
    try:
        flp_relative_path = flp.relative_to(root).as_posix()
    except ValueError as exc:
        raise ValueError("flp_path must be inside source_root") from exc
    return flp, root, flp_relative_path


def _parse_flp(flp_path: Path) -> Any:
    """Parse only through this checkout's patched DawVert FLP parser."""
    dawvert = Path(__file__).resolve().parent / "DawVert"
    if not dawvert.is_dir():
        raise ValueError("patched DawVert checkout is unavailable beside sampler_plan.py")
    dawvert_text = str(dawvert)
    if dawvert_text not in sys.path:
        sys.path.insert(0, dawvert_text)
    try:
        from objects.file_proj import proj_flp  # type: ignore
    except ImportError as exc:  # pragma: no cover - environment setup failure
        raise ValueError("cannot import patched DawVert proj_flp parser") from exc
    try:
        project = proj_flp.flp_project()
        project.read(str(flp_path))
    except Exception as exc:
        raise ValueError("copied FLP could not be parsed") from exc
    return project


def _single_arrangement(project: Any) -> Any:
    """Follow inspect_source's fail-closed single-Playlist arrangement rule."""
    arrangements = getattr(project, "arrangements", None)
    if not hasattr(arrangements, "__len__") or not hasattr(arrangements, "get"):
        raise ValueError("FLP parser did not expose Playlist arrangements")
    if len(arrangements) != 1:
        raise ValueError("multiple FL Playlist arrangements require explicit selection")
    arrangement = arrangements.get(0)
    if arrangement is None:
        raise ValueError("the sole FL Playlist arrangement is not arrangement 0")
    if not isinstance(getattr(arrangement, "items", None), list):
        raise ValueError("FLP parser did not expose Playlist items")
    return arrangement


def _playlist_activation(
    project: Any, arrangement: Any
) -> tuple[dict[str, Any], Counter[int], list[tuple[int, Any]]]:
    """Count only normal notes intersecting actual, unmuted Playlist pattern cuts."""
    patterns = getattr(project, "patterns", {})
    channels = getattr(project, "channels", {})
    if not hasattr(patterns, "get") or not hasattr(channels, "__contains__"):
        raise ValueError("FLP parser did not expose patterns/channels as mappings")

    active_counts: Counter[int] = Counter()
    normal_notes: list[tuple[int, Any]] = []
    missing_channel_counts: Counter[int] = Counter()
    slide_controls = cropped = missing_patterns = muted_placements = 0
    normal_pattern_placements = 0

    for item in arrangement.items:
        try:
            itemindex = int(item.itemindex)
            patternbase = int(item.patternbase)
        except (AttributeError, TypeError, ValueError) as exc:
            raise ValueError("Playlist item has invalid pattern framing") from exc
        if itemindex <= patternbase:
            continue
        if _json_int(getattr(item, "flags", 0)) is not None and int(item.flags) & 4096:
            muted_placements += 1
            continue
        try:
            length = int(item.length)
        except (AttributeError, TypeError, ValueError) as exc:
            raise ValueError("Playlist pattern cut has non-numeric length") from exc
        if length <= 0:
            continue
        try:
            raw_offset = int(item.startoffset)
        except (AttributeError, TypeError, ValueError) as exc:
            raise ValueError("Playlist pattern cut has invalid start offset") from exc
        offset = 0 if raw_offset in _PATTERN_OFFSET_SENTINELS else raw_offset
        pattern_id = itemindex - patternbase
        pattern = patterns.get(pattern_id)
        if pattern is None:
            missing_patterns += 1
            continue
        notes = getattr(pattern, "notes", None)
        if not isinstance(notes, list):
            raise ValueError("FLP pattern did not expose notes as a list")
        normal_pattern_placements += 1
        for note in notes:
            try:
                note_position = int(note.pos)
            except (AttributeError, TypeError, ValueError) as exc:
                raise ValueError("FLP note has invalid position") from exc
            if not offset <= note_position < offset + length:
                cropped += 1
                continue
            try:
                note_flags = int(note.flags)
            except (AttributeError, TypeError, ValueError) as exc:
                raise ValueError("FLP note has invalid flags") from exc
            if note_flags & 8:
                slide_controls += 1
                continue
            try:
                channel_id = int(note.rack)
            except (AttributeError, TypeError, ValueError) as exc:
                raise ValueError("FLP note has invalid channel rack") from exc
            if channel_id not in channels:
                missing_channel_counts[channel_id] += 1
                continue
            active_counts[channel_id] += 1
            normal_notes.append((channel_id, note))

    return (
        {
            "playlist_pattern_placement_count": normal_pattern_placements,
            "slide_control_count": slide_controls,
            "cropped_note_count": cropped,
            "missing_pattern_placement_count": missing_patterns,
            "muted_pattern_placement_count": muted_placements,
            "missing_channel_note_counts": missing_channel_counts,
        },
        active_counts,
        normal_notes,
    )


def _sampler_entry(
    *,
    channel_id: int,
    channel: Any,
    active: bool,
    normal_trigger_count: int,
    flinst_hint: str,
    root: Path,
    import_mode: str,
    media_cache: dict[str, dict[str, Any]],
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """Return one raw sampler record and containment-safe media information."""
    sample, media_warnings = _sample_info(
        getattr(channel, "samplefilename", None), root, media_cache, channel_id, active
    )
    envelope = _volume_envelope(channel)
    volume_envelope_enabled = envelope["enabled"] is True
    basicparams = getattr(channel, "basicparams", None)
    poly = getattr(channel, "poly", None)
    sampleflags = _json_int(getattr(channel, "sampleflags", None))
    loop_bit8 = bool(sampleflags & 8) if sampleflags is not None else False

    entry = {
        "channel_id": channel_id,
        "active": active,
        "normal_midi_trigger_count": normal_trigger_count,
        "name": _text_or_empty(getattr(channel, "name", "")),
        "intermediate_instrument_id_hint": flinst_hint,
        "intermediate_track_id_prefix_hint": f"track__{flinst_hint}",
        "source_channel_enabled": _json_bool(getattr(channel, "enabled", None)),
        "sample": sample,
        "target": {
            "instrument": "Quick Sampler",
            "import_mode": import_mode,
            "optimization_executed": False,
            "playback_mode": "classic" if volume_envelope_enabled else "one_shot",
            "root_midi_note": _json_int(getattr(channel, "middlenote", None)),
            "pitch_cents": _json_number(getattr(basicparams, "pitch", None)),
            "channel_volume": _json_number(getattr(basicparams, "volume", None)),
        },
        "volume_envelope": envelope,
        "loop": {
            "sampleflags_raw": sampleflags,
            "loop_type_raw": _json_int(getattr(channel, "looptype", None)),
            "sampleflags_bit8_loop_eligible": loop_bit8,
            "actual_loop_markers_verified": False,
            "loop_active": None,
        },
        "polyphony_raw": {
            "max": _json_int(getattr(poly, "max", None)),
            "slide": _json_int(getattr(poly, "slide", None)),
            "flags": _json_int(getattr(poly, "flags", None)),
        },
        "cut_group_raw": {"cutcutby": _json_int(getattr(channel, "cutcutby", None))},
        "native_instrument_instantiated": False,
        "sample_loaded_in_logic": False,
        "logic_runtime_verified": False,
        "unmapped_effects": ["loop", "choke_cut_group", "slide"],
    }
    if loop_bit8:
        media_warnings.append(
            _warning(
                "LOOP_ELIGIBILITY_NOT_MAPPED",
                "FL sampleflags bit 8 is preserved only as loop eligibility; no source loop marker or Logic loop-active state is inferred.",
                channel_id=channel_id,
            )
        )
    if _json_int(getattr(channel, "cutcutby", None)) not in (None, 0):
        media_warnings.append(
            _warning(
                "CHOKE_CUT_GROUP_NOT_MAPPED",
                "Raw FL cut/choke group metadata is preserved but no Logic choke behavior is applied.",
                channel_id=channel_id,
            )
        )
    if active and sample["source_relative_path"] is None:
        media_warnings.append(
            _warning(
                "ACTIVE_SAMPLER_MEDIA_UNRESOLVED",
                "An active sampler has no uniquely resolvable media inside source_root and cannot be loaded from this plan.",
                channel_id=channel_id,
            )
        )
    return entry, media_warnings


def _sample_info(
    source_reference: Any,
    root: Path,
    cache: dict[str, dict[str, Any]],
    channel_id: int,
    active: bool,
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """Resolve, hash, and probe media only through the guarded in-root resolver."""
    blank = {
        "source_relative_path": None,
        "sha256": None,
        "sample_rate": None,
        "channels": None,
        "frames": None,
        "probe_method": None,
    }
    warnings: list[dict[str, Any]] = []
    if not source_reference:
        warnings.append(
            _warning(
                "SAMPLER_MEDIA_REFERENCE_ABSENT",
                "Sampler source contains no media reference.",
                channel_id=channel_id,
                active=active,
            )
        )
        return blank, warnings

    reference = str(source_reference)
    cached = cache.get(reference)
    if cached is not None:
        return dict(cached), warnings

    try:
        # The resolver deliberately rejects missing, ambiguous, and symlinked
        # source files.  No manual absolute-path fallback is permitted here.
        media_path = resolve_media_path(reference, root)
        relative = media_path.resolve().relative_to(root).as_posix()
        probe = _probe_audio(media_path)
        result = {
            "source_relative_path": relative,
            "sha256": _sha256(media_path),
            "sample_rate": probe["sample_rate"],
            "channels": probe["channels"],
            "frames": probe["frames"],
            "probe_method": probe["method"],
        }
    except Exception:
        # Do not expose an arbitrary input's absolute source reference or local
        # root path in the portable plan.  The failure category is deliberate.
        result = dict(blank)
        warnings.append(
            _warning(
                "SAMPLER_MEDIA_UNRESOLVED",
                "Sampler media could not be resolved and probed uniquely inside source_root.",
                channel_id=channel_id,
                active=active,
            )
        )
    cache[reference] = dict(result)
    return result, warnings


def _probe_audio(path: Path) -> dict[str, Any]:
    """Probe actual decoded audio frames with PyAV, then ffprobe if needed.

    This intentionally does not use ``wave``: source samples can be float WAVs
    or another decoder-supported audio format.  Decoding provides a frame count
    even when a container omits a reliable stream frame-count header.
    """
    try:
        import av  # type: ignore

        with av.open(str(path), mode="r") as container:
            streams = list(container.streams.audio)
            if not streams:
                raise ValueError("no audio stream")
            stream = streams[0]
            context = stream.codec_context
            sample_rate = int(context.sample_rate or 0)
            channels = int(context.channels or 0)
            frames = sum(int(frame.samples) for frame in container.decode(stream))
            if sample_rate <= 0 or channels <= 0 or frames <= 0:
                raise ValueError("invalid decoded audio geometry")
            return {
                "sample_rate": sample_rate,
                "channels": channels,
                "frames": frames,
                "method": "pyav_decoded_frames",
            }
    except Exception:
        return _probe_audio_ffprobe(path)


def _probe_audio_ffprobe(path: Path) -> dict[str, Any]:
    """Use ffprobe's decoded frame count when PyAV cannot read a source."""
    command = [
        "ffprobe",
        "-v",
        "error",
        "-select_streams",
        "a:0",
        "-show_frames",
        "-show_entries",
        "stream=sample_rate,channels:frame=nb_samples",
        "-of",
        "json",
        str(path),
    ]
    try:
        completed = subprocess.run(command, check=True, capture_output=True, text=True, timeout=120)
        data = json.loads(completed.stdout)
        streams = data.get("streams") or []
        if not streams:
            raise ValueError("no audio stream")
        stream = streams[0]
        sample_rate = int(stream["sample_rate"])
        channels = int(stream["channels"])
        frames = _ffprobe_frame_count(stream, data, sample_rate)
        if sample_rate <= 0 or channels <= 0 or frames <= 0:
            raise ValueError("invalid ffprobe audio geometry")
        return {
            "sample_rate": sample_rate,
            "channels": channels,
            "frames": frames,
            "method": "ffprobe_decoded_frames",
        }
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError, json.JSONDecodeError) as exc:
        raise ValueError("source media audio geometry could not be probed") from exc


def _ffprobe_frame_count(stream: dict[str, Any], data: dict[str, Any], sample_rate: int) -> int:
    # nb_read_frames counts decoder frames/packets, NOT per-channel audio
    # sample frames. Duration rounding is also not exact geometry evidence.
    decoded = data.get("frames") or []
    if not decoded or any("nb_samples" not in frame for frame in decoded):
        raise ValueError("ffprobe did not report decoded audio sample counts")
    samples = [int(frame["nb_samples"]) for frame in decoded]
    if any(count <= 0 for count in samples):
        raise ValueError("ffprobe reported invalid decoded sample counts")
    return sum(samples)


def _volume_envelope(channel: Any) -> dict[str, Any]:
    """Preserve the mi_flp sampler volume-envelope slot without translating it."""
    envelopes = getattr(channel, "env_lfo", None)
    if not isinstance(envelopes, (list, tuple)) or len(envelopes) <= _VOLUME_ENVELOPE_INDEX:
        return {
            "envelope_index": _VOLUME_ENVELOPE_INDEX,
            "available": False,
            "enabled": None,
            "raw_fields": {field: None for field in _ENVELOPE_RAW_FIELDS},
        }
    envelope = envelopes[_VOLUME_ENVELOPE_INDEX]
    raw = {field: _json_number(getattr(envelope, field, None)) for field in _ENVELOPE_RAW_FIELDS}
    enabled_raw = raw["el_env_enabled"]
    return {
        "envelope_index": _VOLUME_ENVELOPE_INDEX,
        "available": True,
        "enabled": bool(enabled_raw) if enabled_raw is not None else None,
        "raw_fields": raw,
    }


def _excluded_instrument_entry(
    channel_id: int, channel: Any, channel_type: int, flinst_hint: str
) -> dict[str, Any]:
    """Describe active non-sampler MIDI without inventing a replacement synth."""
    plugin = getattr(channel, "plugin", None)
    plugin_name = _text_or_none(getattr(plugin, "name", None))
    entry: dict[str, Any] = {
        "channel_id": channel_id,
        "active": True,
        "name": _text_or_empty(getattr(channel, "name", "")),
        "channel_type": channel_type,
        "intermediate_instrument_id_hint": flinst_hint,
        "source_plugin_name": plugin_name,
        "excluded_reason": "Active non-sampler instrument is excluded; no substitute synthesizer is planned.",
        "substitute_synth_planned": False,
        "native_instrument_instantiated": False,
        "logic_runtime_verified": False,
    }
    # Fruity Wrapper conceals the third-party product name in a raw state blob.
    # Recover identity only for reporting; never infer that it can be loaded.
    if plugin_name and plugin_name.casefold() == "fruity wrapper":
        params = getattr(plugin, "params", None)
        if isinstance(params, bytes):
            try:
                from plugin_identity import wrapper_identity

                identity = wrapper_identity(params)
                entry["source_plugin_identity"] = {
                    key: value
                    for key, value in identity.items()
                    if key
                    in {
                        "source_wrapper_name",
                        "product",
                        "vendor",
                        "source_format",
                        "source_wrapper_format_id",
                        "source_vst2_id",
                        "source_vst3_id_hex",
                    }
                }
            except Exception:
                # This is optional descriptive metadata, not a loading attempt.
                pass
    return entry


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def _standard_warnings() -> list[dict[str, Any]]:
    """Return fixed limitations on every plan; no plan timestamp is generated."""
    return [
        _warning(
            "NATIVE_INSTRUMENT_NOT_INSTANTIATED",
            "This plan does not instantiate a native Logic Quick Sampler instrument.",
        ),
        _warning(
            "SAMPLE_NOT_LOADED_IN_LOGIC",
            "This plan does not load source media into Logic.",
        ),
        _warning(
            "LOGIC_RUNTIME_NOT_VERIFIED",
            "No Logic open, playback, or runtime verification is performed by this plan.",
        ),
        _warning(
            "MIDI_UNCHANGED_NO_RENDER",
            "MIDI remains unchanged and no audio render is produced by this plan.",
        ),
        _warning(
            "OPTIMIZED_IMPORT_NOT_EXECUTED",
            "Quick Sampler optimized import is requested for a later backend; it is not executed by this plan.",
        ),
        _warning(
            "LOOP_SETTINGS_NOT_MAPPED",
            "FL loop flags are preserved as raw metadata only; no Logic loop behavior is applied.",
        ),
        _warning(
            "CHOKE_CUT_GROUP_NOT_MAPPED",
            "FL choke/cut-group metadata is preserved as raw metadata only; no Logic choke behavior is applied.",
        ),
        _warning(
            "FL_SLIDE_NOT_MAPPED",
            "FL slide controls are not mapped to ordinary MIDI or Quick Sampler behavior.",
        ),
    ]


def _warning(code: str, message: str, **details: Any) -> dict[str, Any]:
    result: dict[str, Any] = {"code": code, "message": message}
    if details:
        result["details"] = details
    return result


def _required_int(value: Any, label: str) -> int:
    try:
        return int(value)
    except (TypeError, ValueError) as exc:
        raise ValueError(f"{label} is not an integer") from exc


def _json_int(value: Any) -> int | None:
    if isinstance(value, bool):
        return int(value)
    try:
        result = int(value)
    except (TypeError, ValueError, OverflowError):
        return None
    return result


def _json_number(value: Any) -> int | float | None:
    if isinstance(value, bool):
        return int(value)
    if isinstance(value, int):
        return value
    try:
        result = float(value)
    except (TypeError, ValueError, OverflowError):
        return None
    return result if math.isfinite(result) else None


def _json_bool(value: Any) -> bool | None:
    if value is None:
        return None
    return bool(value)


def _text_or_empty(value: Any) -> str:
    return "" if value is None else str(value)


def _text_or_none(value: Any) -> str | None:
    return None if value is None else str(value)


__all__ = ["build_sampler_plan"]
