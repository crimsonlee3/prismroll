"""Tests for the read-only source sampler plan.

Synthetic objects exercise planner decisions without claiming mocked objects prove
anything about Logic.  The optional private fixture test derives source geometry
from the fixture instead of embedding production counts as planner heuristics.
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
from types import SimpleNamespace as NS
import wave

import pytest

import sampler_plan
from sampler_plan import build_sampler_plan


ROOT = Path(__file__).resolve().parents[1]
BIGGLOCKZ_FLP = ROOT / "runs/20261018T135925Z-Bigglockz/source-copy/Big glockz/Big Glockz.flp"


def _write_pcm_wav(path: Path, *, rate: int = 22_050, channels: int = 1, frames: int = 64) -> None:
    """Create a test-only PCM fixture.  The production planner uses PyAV/ffprobe."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as output:
        output.setnchannels(channels)
        output.setsampwidth(2)
        output.setframerate(rate)
        output.writeframes(b"\x00\x00" * channels * frames)


def _envelope(*, enabled: int) -> NS:
    return NS(
        envlfo_flags=17,
        el_env_enabled=enabled,
        el_env_predelay=101,
        el_env_attack=102,
        el_env_hold=103,
        el_env_decay=104,
        el_env_sustain=105,
        el_env_release=106,
        el_env_aomunt=-107,
        envlfo_lfo_predelay=108,
        envlfo_lfo_attack=109,
        envlfo_lfo_amount=110,
        envlfo_lfo_speed=111,
        envlfo_lfo_shape=112,
        el_env_attack_tension=1.5,
        el_env_decay_tension=2.5,
        el_env_release_tension=3.5,
    )


def _sampler(
    *,
    name: str,
    media: str | None,
    volume_env_enabled: int,
    root_note: int = 60,
    pitch_cents: int = 0,
    volume: float = 1.0,
    sampleflags: int = 10,
    cutcutby: int = 0,
) -> NS:
    return NS(
        type=0,
        name=name,
        samplefilename=media,
        enabled=1,
        middlenote=root_note,
        basicparams=NS(pitch=pitch_cents, volume=volume),
        env_lfo=[_envelope(enabled=0), _envelope(enabled=volume_env_enabled)],
        sampleflags=sampleflags,
        looptype=1,
        poly=NS(max=4, slide=820, flags=3),
        cutcutby=cutcutby,
    )


def _note(position: int, rack: int, *, flags: int = 0) -> NS:
    return NS(pos=position, rack=rack, flags=flags)


def _pattern_item(
    *,
    pattern_id: int = 1,
    patternbase: int = 100,
    startoffset: int = 0xFFFFFFFF,
    length: int = 8,
    flags: int = 0,
) -> NS:
    return NS(
        itemindex=patternbase + pattern_id,
        patternbase=patternbase,
        startoffset=startoffset,
        length=length,
        flags=flags,
    )


def _project(channels: dict[int, NS], notes: list[NS], items: list[NS]) -> NS:
    return NS(
        version="25.2.3-test",
        tempo=143.0,
        ppq=96,
        channels=channels,
        patterns={1: NS(notes=notes)},
        arrangements={0: NS(items=items)},
    )


def _mock_parser(monkeypatch: pytest.MonkeyPatch, project: NS) -> None:
    monkeypatch.setattr(sampler_plan, "_parse_flp", lambda _path: project)


def _warning_codes(plan: dict) -> set[str]:
    return {warning["code"] for warning in plan["warnings"]}


def test_plan_uses_actual_playlist_cuts_and_preserves_sampler_contract(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Only placed, in-cut, non-slide notes activate a sampler; no Logic action occurs."""
    flp = tmp_path / "Project.flp"
    flp.write_bytes(b"copied source placeholder")
    media = tmp_path / "Samples" / "kick.wav"
    _write_pcm_wav(media)
    clap = tmp_path / "Samples" / "clap.wav"
    _write_pcm_wav(clap, rate=44_100, channels=2, frames=12)

    project = _project(
        {
            # Non-contiguous raw IDs prove that FLInst naming is an ordinal hint,
            # while the public channel_id remains the source rack number.
            2: _sampler(
                name="808",
                media=r"C:\old\Samples\kick.wav",
                volume_env_enabled=1,
                root_note=60,
                pitch_cents=-25,
                volume=0.4225,
                sampleflags=8,
                cutcutby=131074,
            ),
            3: _sampler(name="Clap", media="Samples/clap.wav", volume_env_enabled=0),
            9: NS(
                type=2,
                name="Kontakt Piano",
                enabled=1,
                plugin=NS(name="Kontakt", params=b""),
            ),
        },
        [
            _note(0, 2),  # actual normal sampler trigger
            _note(2, 2, flags=8),  # in cut but FL slide control, not a normal trigger
            _note(4, 9),  # actual normal third-party instrument trigger
            _note(9, 3),  # stored in the pattern but outside this Playlist cut
        ],
        [_pattern_item(length=8)],
    )
    _mock_parser(monkeypatch, project)

    plan = build_sampler_plan(flp, tmp_path)
    same_plan = build_sampler_plan(flp, tmp_path)

    # JSON serialization and byte-for-byte equal successive plans establish the
    # portable/deterministic contract without asserting any mocked Logic state.
    serialized = json.dumps(plan, sort_keys=True)
    assert json.loads(serialized) == plan
    assert same_plan == plan
    assert str(tmp_path.resolve()) not in serialized

    assert plan["source"] == {
        "flp_relative_path": "Project.flp",
        "fl_version": "25.2.3-test",
        "tempo_bpm": 143.0,
        "ppq": 96,
    }
    assert plan["activation"]["normal_midi_trigger_count"] == 2
    assert plan["activation"]["slide_control_count"] == 1
    assert plan["activation"]["cropped_note_count"] == 1
    assert plan["activation"]["normal_midi_trigger_counts_by_channel"] == [
        {"channel_id": 2, "count": 1},
        {"channel_id": 9, "count": 1},
    ]

    assert [entry["channel_id"] for entry in plan["samplers"]] == [2, 3]
    bass, clap_entry = plan["samplers"]
    assert bass["active"] is True and bass["normal_midi_trigger_count"] == 1
    assert bass["intermediate_instrument_id_hint"] == "FLInst0"
    assert bass["intermediate_track_id_prefix_hint"] == "track__FLInst0"
    assert bass["sample"] == {
        "source_relative_path": "Samples/kick.wav",
        "sha256": hashlib.sha256(media.read_bytes()).hexdigest(),
        "sample_rate": 22_050,
        "channels": 1,
        "frames": 64,
        "probe_method": "pyav_decoded_frames",
    }
    assert bass["target"] == {
        "instrument": "Quick Sampler",
        "import_mode": "optimized",
        "optimization_executed": False,
        "playback_mode": "classic",
        "root_midi_note": 60,
        "pitch_cents": -25,
        "channel_volume": 0.4225,
    }
    assert bass["volume_envelope"]["enabled"] is True
    assert bass["volume_envelope"]["raw_fields"]["el_env_release"] == 106
    assert bass["loop"] == {
        "sampleflags_raw": 8,
        "loop_type_raw": 1,
        "sampleflags_bit8_loop_eligible": True,
        "actual_loop_markers_verified": False,
        "loop_active": None,
    }
    assert bass["polyphony_raw"] == {"max": 4, "slide": 820, "flags": 3}
    assert bass["cut_group_raw"] == {"cutcutby": 131074}
    assert bass["unmapped_effects"] == ["loop", "choke_cut_group", "slide"]

    assert clap_entry["active"] is False
    assert clap_entry["target"]["playback_mode"] == "one_shot"
    assert clap_entry["volume_envelope"]["enabled"] is False

    assert plan["excluded_active_instruments"] == [
        {
            "channel_id": 9,
            "active": True,
            "name": "Kontakt Piano",
            "channel_type": 2,
            "intermediate_instrument_id_hint": "FLInst2",
            "source_plugin_name": "Kontakt",
            "excluded_reason": "Active non-sampler instrument is excluded; no substitute synthesizer is planned.",
            "substitute_synth_planned": False,
            "native_instrument_instantiated": False,
            "logic_runtime_verified": False,
        }
    ]
    assert plan["midi_unchanged"] is True and plan["audio_rendered"] is False
    assert plan["optimization_executed"] is False
    assert not plan["native_instrument_instantiated"]
    assert not plan["sample_loaded_in_logic"]
    assert not plan["logic_runtime_verified"]
    assert {
        "NATIVE_INSTRUMENT_NOT_INSTANTIATED",
        "SAMPLE_NOT_LOADED_IN_LOGIC",
        "LOGIC_RUNTIME_NOT_VERIFIED",
        "MIDI_UNCHANGED_NO_RENDER",
        "OPTIMIZED_IMPORT_NOT_EXECUTED",
        "LOOP_SETTINGS_NOT_MAPPED",
        "CHOKE_CUT_GROUP_NOT_MAPPED",
        "FL_SLIDE_NOT_MAPPED",
        "LOOP_ELIGIBILITY_NOT_MAPPED",
        "CHOKE_CUT_GROUP_NOT_MAPPED",
        "NOTES_OUTSIDE_PLAYLIST_CUT",
    }.issubset(_warning_codes(plan))


def test_plan_never_escapes_root_or_invents_missing_active_media(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The only resolver is guarded_source_adapter; missing active media stays unresolved."""
    flp = tmp_path / "Project.flp"
    flp.write_bytes(b"copied source placeholder")
    project = _project(
        {12: _sampler(name="Missing", media=r"C:\outside\missing.wav", volume_env_enabled=0)},
        [_note(0, 12)],
        [_pattern_item()],
    )
    _mock_parser(monkeypatch, project)

    plan = build_sampler_plan(flp, tmp_path)
    sample = plan["samplers"][0]["sample"]
    assert sample == {
        "source_relative_path": None,
        "sha256": None,
        "sample_rate": None,
        "channels": None,
        "frames": None,
        "probe_method": None,
    }
    assert plan["samplers"][0]["active"] is True
    assert plan["samplers"][0]["target"]["playback_mode"] == "one_shot"
    assert {"SAMPLER_MEDIA_UNRESOLVED", "ACTIVE_SAMPLER_MEDIA_UNRESOLVED"}.issubset(
        _warning_codes(plan)
    )
    portable = json.dumps(plan)
    assert "C:\\outside" not in portable and str(tmp_path.resolve()) not in portable

    outside_flp = tmp_path.parent / "outside.flp"
    outside_flp.write_bytes(b"outside")
    with pytest.raises(ValueError, match="inside source_root"):
        build_sampler_plan(outside_flp, tmp_path)
    with pytest.raises(ValueError, match="only 'optimized'"):
        build_sampler_plan(flp, tmp_path, import_mode="original")


def _derived_normal_trigger_counts(project: object) -> dict[int, int]:
    """Direct raw geometry oracle for the optional real-source regression."""
    counts: dict[int, int] = {}
    for item in project.arrangements[0].items:
        if item.itemindex <= item.patternbase or item.flags & 4096:
            continue
        offset = 0 if item.startoffset in (0xFFFFFFFF, 3212836864) else item.startoffset
        pattern = project.patterns[item.itemindex - item.patternbase]
        for note in pattern.notes:
            if offset <= int(note.pos) < offset + item.length and not int(note.flags) & 8:
                channel_id = int(note.rack)
                counts[channel_id] = counts.get(channel_id, 0) + 1
    return counts


@pytest.mark.skipif(not BIGGLOCKZ_FLP.exists(), reason="Private Bigglockz fixture is not distributed.")
def test_bigglockz_sampler_plan_matches_derived_source_geometry() -> None:
    """Read-only fixture regression: derive count/grouping, do not hard-code it."""
    sys_path = str(ROOT / "DawVert")
    import sys

    if sys_path not in sys.path:
        sys.path.insert(0, sys_path)
    from objects.file_proj import proj_flp

    source_project = proj_flp.flp_project()
    source_project.read(str(BIGGLOCKZ_FLP))
    expected = _derived_normal_trigger_counts(source_project)
    expected_sampler_counts = {
        channel_id: count
        for channel_id, count in expected.items()
        if source_project.channels[channel_id].type == 0
    }

    plan = build_sampler_plan(BIGGLOCKZ_FLP, BIGGLOCKZ_FLP.parent)
    active_sampler_counts = {
        entry["channel_id"]: entry["normal_midi_trigger_count"]
        for entry in plan["samplers"]
        if entry["active"]
    }
    assert active_sampler_counts == expected_sampler_counts
    assert plan["activation"]["normal_midi_trigger_count"] == sum(expected.values())
    assert sum(active_sampler_counts.values()) == sum(expected_sampler_counts.values())

    by_name = {entry["name"]: entry for entry in plan["samplers"]}
    assert by_name["808 - [Ontario]"]["target"]["root_midi_note"] == 60
    assert by_name["808 - [Ontario]"]["volume_envelope"]["enabled"] is True
    assert by_name["Clap (Rags to Riches)"]["volume_envelope"]["enabled"] is False
    assert all(entry["sample"]["source_relative_path"] for entry in plan["samplers"] if entry["active"])


def test_ffprobe_fallback_counts_samples_not_decoder_frames(tmp_path):
    import shutil
    if not shutil.which('ffprobe'):
        pytest.skip('ffprobe unavailable')
    sample = tmp_path / 'short.wav'
    _write_pcm_wav(sample, rate=44100, channels=2, frames=12345)
    probe = sampler_plan._probe_audio_ffprobe(sample)
    assert probe['frames'] == 12345
    assert probe['channels'] == 2
    assert probe['sample_rate'] == 44100
    assert sampler_plan._ffprobe_frame_count(
        {'nb_read_frames': '2'}, {'frames': [{'nb_samples': 4096}, {'nb_samples': 2048}]}, 44100
    ) == 6144
    with pytest.raises(ValueError, match='decoded audio sample counts'):
        sampler_plan._ffprobe_frame_count({'nb_read_frames': '2', 'duration': '1.0'}, {}, 44100)
