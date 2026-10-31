"""Regression tests for structures encountered in the user's FL test uploads."""
import struct
import wave
import xml.etree.ElementTree as ET
import zipfile

from daw2logic.audio import resolve_audio_clip
from daw2logic.flatten import clips_from_lanes
from daw2logic.ir import AudioClip, Transport, WarpPoint
from daw2logic.parser import cleanup, load


def test_warps_inside_clip_lanes_and_outer_trim_are_preserved():
    xml = '''<Lanes><Clips><Clip time="48" duration="16" playStart="11.25">
      <Clips><Clip time="0" duration="24"><Lanes><Warps timeUnit="beats" contentTimeUnit="seconds">
      <Audio algorithm="none" sampleRate="48000" channels="2"><File path="audio/bass.wav"/></Audio>
      <Warp time="0" contentTime="0"/><Warp time="24" contentTime="24"/>
      </Warps></Lanes></Clip></Clips></Clip></Clips></Lanes>'''
    _, clips = clips_from_lanes(ET.fromstring(xml))
    assert len(clips) == 1
    assert clips[0].start == 48
    assert clips[0].duration == 16
    assert clips[0].play_start == 11.25


def test_grouped_audio_track_is_loaded(tmp_path):
    xml = '''<Project><Transport><Tempo value="85"/><TimeSignature numerator="4" denominator="4"/></Transport>
    <Structure><Track id="group" contentType="tracks"><Track id="audio" contentType="audio" name="Vocals">
    <Channel role="regular"/></Track></Track></Structure>
    <Arrangement><Lanes><Lanes track="audio"><Clips><Clip time="32" duration="32">
    <Warps><Audio><File path="audio/vocals.wav"/></Audio><Warp time="0" contentTime="0"/>
    <Warp time="32" contentTime="24"/></Warps></Clip></Clips></Lanes></Lanes></Arrangement></Project>'''
    path = tmp_path / 'grouped.dawproject'
    with zipfile.ZipFile(path, 'w') as archive:
        archive.writestr('project.xml', xml)
    project = load(path)
    try:
        assert len(project.tracks) == 1
        assert project.tracks[0].name == 'Vocals'
        assert project.tracks[0].audio_clips[0].start == 32
    finally:
        cleanup(project)


def test_nonstretched_trim_copies_exact_pcm_samples(tmp_path):
    source = tmp_path / 'source.wav'
    pcm = b''.join(struct.pack('<h', i) for i in range(1000))
    with wave.open(str(source), 'wb') as audio:
        audio.setnchannels(1)
        audio.setsampwidth(2)
        audio.setframerate(100)
        audio.writeframes(pcm)
    clip = AudioClip(start=0, duration=2, path='source.wav', play_start=4,
                     warps=(WarpPoint(0, 0), WarpPoint(8, 8)), algorithm='none')
    output, notes = resolve_audio_clip(clip, source, tmp_path / 'working', Transport(120, 4, 4))
    assert output != source
    with wave.open(str(output)) as audio:
        assert audio.readframes(1000) == pcm[400 * 2:600 * 2]
    assert 'source trim applied' in notes[0]
    with wave.open(str(source)) as audio:
        assert audio.readframes(1000) == pcm


def test_midi_loop_is_materialized_at_every_pattern_placement():
    xml = '''<Lanes><Clips><Clip time="0" duration="64" playStart="0" loopStart="0" loopEnd="8">
    <Notes><Note time="0" duration="0.25" key="36" vel="0.8"/>
    <Note time="7" duration="0.5" key="38" vel="0.5"/></Notes></Clip></Clips></Lanes>'''
    clips, _ = clips_from_lanes(ET.fromstring(xml))
    assert [clip.start for clip in clips] == list(range(0, 64, 8))
    assert sum(len(clip.notes) for clip in clips) == 16
    assert all(clip.duration == 8 for clip in clips)
