from __future__ import annotations

from pathlib import Path
from types import SimpleNamespace
import struct
import sys
import wave
import xml.etree.ElementTree as ET

import pytest

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

import guarded_source_adapter as adapter


def _item(*, start=0, length=192, startoffset=0, endoffset=-1):
    return SimpleNamespace(position=start, length=length, startoffset=startoffset,
                           endoffset=endoffset, itemindex=0, patternbase=20480)


def _note(pos: int, dur: int, flags: int = 0, rack: int = 2):
    return SimpleNamespace(pos=pos, dur=dur, flags=flags, rack=rack, key=60,
                           velocity=100, rel=64)


def _write_wav(path: Path, *, rate: int = 8000, channels: int = 1, frames: int = 16) -> None:
    with wave.open(str(path), "wb") as out:
        out.setnchannels(channels)
        out.setsampwidth(2)
        out.setframerate(rate)
        out.writeframes(b"\0\0" * channels * frames)


def _stretch_bits(raw_float: float) -> int:
    return struct.unpack("<I", struct.pack("<f", raw_float))[0]


def test_fl24_audio_offset_and_raw_stretch_units() -> None:
    # DawVert exposes raw milliseconds / 125; the source seconds conversion is
    # therefore /8, equivalent to raw milliseconds / 1000.
    assert adapter.offset_to_seconds(125.0) == pytest.approx(15.625)
    assert adapter._raw_audio_offset(-1.0 / 125.0, "start") == 0.0
    assert adapter._raw_audio_offset(-1.0 / 125.0, "end", end=True) is None
    with pytest.raises(ValueError, match="negative"):
        adapter._raw_audio_offset(-0.01, "start")
    assert adapter.decode_stretching_full_beats(_stretch_bits(3072.0)) == pytest.approx(16.0)
    assert adapter.decode_stretching_time_beats(_stretch_bits(6144.0)) == pytest.approx(32.0)
    assert adapter.decode_stretching_full_beats(_stretch_bits(9550.0)) == pytest.approx(49.739583333333336)
    with pytest.raises(ValueError, match="invalid raw"):
        adapter.decode_stretching_full_beats(0)


def test_media_resolution_uses_suffix_then_rejects_nonidentical_basename_ambiguity(tmp_path: Path) -> None:
    root = tmp_path / "source"
    (root / "Audio").mkdir(parents=True)
    (root / "Elsewhere").mkdir()
    wanted = root / "Audio" / "Kick.WAV"
    wanted.write_bytes(b"one")
    (root / "Elsewhere" / "kick.wav").write_bytes(b"two")

    assert adapter.resolve_media_path(r"C:\session\Audio\kick.wav", root) == wanted
    with pytest.raises(ValueError, match="ambiguous media"):
        adapter.resolve_media_path("kick.wav", root)
    with pytest.raises(ValueError, match="missing active media"):
        adapter.resolve_media_path("missing.wav", root)


def test_identical_duplicate_basename_is_deterministic_not_ambiguous(tmp_path: Path) -> None:
    root = tmp_path / "source"
    (root / "A").mkdir(parents=True)
    (root / "B").mkdir()
    (root / "A" / "same.wav").write_bytes(b"same bytes")
    (root / "B" / "same.wav").write_bytes(b"same bytes")
    assert adapter.resolve_source_media("same.wav", root) == root / "A" / "same.wav"


def test_pattern_classification_keeps_zero_tick_but_excludes_slide_and_cropped() -> None:
    item = _item(length=96, startoffset=adapter._PATTERN_OFFSET_SENTINELS.pop() if False else 0)
    pattern = SimpleNamespace(notes=[
        _note(0, 0),                 # represented later as one source tick
        _note(20, 12, flags=8),       # FL slide control, not a trigger
        _note(96, 10),                # exactly clip-end: outside
        _note(110, 10),               # outside
    ])
    ordinary, slides, outside = adapter.classify_pattern_notes(pattern, item, 96)
    assert [note.dur for note in ordinary] == [0]
    assert len(slides) == 1
    assert len(outside) == 2


def test_variable_tempo_transport_is_rejected() -> None:
    root = ET.fromstring(
        "<Project><Transport><Tempo value='120'><Automation><Point time='1' value='130'/></Automation>"
        "</Tempo></Transport></Project>"
    )
    with pytest.raises(ValueError, match="variable tempo map"):
        adapter.validate_fixed_tempo_transport(root, 120.0)


def test_fixed_tempo_transport_requires_source_bpm_match() -> None:
    root = ET.fromstring("<Project><Transport><Tempo value='120'/></Transport></Project>")
    assert adapter.validate_fixed_tempo_transport(root, 120.0) == 120.0
    with pytest.raises(ValueError, match="does not match"):
        adapter.validate_fixed_tempo_transport(root, 121.0)


def test_cache_validation_checks_rate_channels_and_exact_frame_count(tmp_path: Path) -> None:
    cached = tmp_path / "cached.wav"
    _write_wav(cached, rate=8000, channels=1, frames=16)
    assert adapter._cached_working_ok(cached, rate=8000, channels=1, frames=16)
    assert not adapter._cached_working_ok(cached, rate=8000, channels=2, frames=16)
    assert not adapter._cached_working_ok(cached, rate=8000, channels=1, frames=17)


def test_audio_plan_rejects_explicit_cut_that_conflicts_with_declared_span(tmp_path: Path) -> None:
    media_path = tmp_path / "source.wav"
    _write_wav(media_path, rate=100, frames=1000)
    media = adapter.MediaInfo(media_path, 100, 1, 10.0, 1000)
    # Decoded raw value 192 = one full beat.  A two-beat Playlist region declares a
    # 20-second source span, but the explicit FL cut here is only one second.
    channel = SimpleNamespace(
        params=SimpleNamespace(stretchingtime=_stretch_bits(192.0), stretchingmode=0, stretchingpitch=0),
        basicparams=SimpleNamespace(pitch=0, volume=1.0),
    )
    # Parser-exposed 0 -> 0 sec, 8 -> 1 sec.
    with pytest.raises(ValueError, match="conflicts"):
        adapter._audio_plan(_item(length=192, startoffset=0, endoffset=8), 4, channel,
                            "track__0_audio_0", media, 120.0, 96)


def test_audio_plan_rejects_nonfinite_and_out_of_bounds_cuts(tmp_path: Path) -> None:
    media_path = tmp_path / "source.wav"
    _write_wav(media_path, rate=100, frames=1000)
    media = adapter.MediaInfo(media_path, 100, 1, 10.0, 1000)
    channel = SimpleNamespace(
        params=SimpleNamespace(stretchingtime=_stretch_bits(192.0), stretchingmode=0, stretchingpitch=0),
        basicparams=SimpleNamespace(pitch=0, volume=1.0),
    )
    with pytest.raises(ValueError, match="not finite"):
        adapter._audio_plan(_item(startoffset=float("nan")), 4, channel,
                            "track__0_audio_0", media, 120.0, 96)
    # exposed 8001 maps to slightly over 1000 seconds: definitively beyond media.
    native_time_channel = SimpleNamespace(
        params=SimpleNamespace(stretchingtime=0, stretchingmode=0, stretchingpitch=0),
        basicparams=SimpleNamespace(pitch=0, volume=1.0),
    )
    with pytest.raises(ValueError, match="outside source file"):
        adapter._audio_plan(_item(startoffset=8001, endoffset=8002), 4, native_time_channel,
                            "track__0_audio_0", media, 120.0, 96)


def _write_24bit_constant(path: Path, frames: int, rate: int = 8000):
    with wave.open(str(path), 'wb') as wav:
        wav.setnchannels(1); wav.setsampwidth(3); wav.setframerate(rate)
        wav.writeframes(b'\x00\x10\x00' * frames)


def test_bounded_encoder_alignment_is_logged_and_does_not_pad_silence(tmp_path):
    source = tmp_path / 'encoded.wav'; output = tmp_path / 'aligned.wav'
    _write_24bit_constant(source, 8000)
    events = []
    adapter._align_bounded_pcm(source, output, 8005, events, channel_id=13)
    with wave.open(str(output), 'rb') as wav:
        assert wav.getnframes() == 8005 and wav.getframerate() == 8000
        assert wav.readframes(8005) == b'\x00\x10\x00' * 8005
    assert events[0]['code'] == 'bounded_encoder_duration_alignment'
    assert events[0]['details']['additional_pitch_offset_cents'] < 0
    assert events[0]['severity'] == 'warning'


def test_substantial_encoder_drift_is_not_filled_or_hidden(tmp_path):
    source = tmp_path / 'encoded.wav'; output = tmp_path / 'aligned.wav'
    _write_24bit_constant(source, 8000)
    with pytest.raises(ValueError, match='exceeds bounded alignment limits'):
        adapter._align_bounded_pcm(source, output, 8200, [], channel_id=13)
    assert not output.exists()
