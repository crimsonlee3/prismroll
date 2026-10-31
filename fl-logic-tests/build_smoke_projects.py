#!/usr/bin/env python3
"""Build no-stem-render test inputs and native Logic packages; not FLP validation."""
from __future__ import annotations

import hashlib
import json
import math
import shutil
import struct
import subprocess
import wave
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
OUTPUT = ROOT / 'smoke-projects'
PYTHON = ROOT / '.venv/bin/python'


def audio_signature(path: Path) -> tuple:
    with wave.open(str(path), 'rb') as audio:
        return (audio.getparams(), hashlib.sha256(audio.readframes(audio.getnframes())).hexdigest())


def make_wav(path: Path) -> None:
    rate = 48000
    peak = 32767 * 10 ** (-18 / 20)
    with wave.open(str(path), 'wb') as audio:
        audio.setnchannels(1)
        audio.setsampwidth(2)
        audio.setframerate(rate)
        values = []
        for i in range(rate):
            seconds = i / rate
            value = peak * math.sin(2 * math.pi * 440 * seconds) * math.exp(-seconds * 8)
            values.append(struct.pack('<h', round(value)))
        audio.writeframes(b''.join(values))


def main() -> None:
    if OUTPUT.exists():
        raise SystemExit('Refusing to overwrite smoke-projects. Preserve or rename the earlier trial.')
    OUTPUT.mkdir()
    assets = OUTPUT / 'source-assets'
    assets.mkdir()
    wav = assets / 'reference-pulse.wav'
    make_wav(wav)
    notes = ''.join(f'<Note time="{t}" duration="0.25" channel="0" key="{pitch}" vel="0.8"/>'
                    for t, pitch in [(0, 60), (0.5, 64), (1, 67), (1.5, 72)])
    midi = ''.join(f'<Clip time="{start}" duration="4" playStart="0" name="Repeated phrase"><Notes>{notes}</Notes></Clip>'
                   for start in [4, 20])
    audio = ''.join(f'''<Clip time="{start}" duration="2" playStart="0" name="Reference pulse">
      <Warps contentTimeUnit="seconds" timeUnit="beats">
        <Audio algorithm="none" channels="1" sampleRate="48000"><File path="audio/reference-pulse.wav"/></Audio>
        <Warp time="0" contentTime="0"/><Warp time="2" contentTime="1"/>
      </Warps></Clip>''' for start in [4, 16])
    project = f'''<?xml version="1.0" encoding="UTF-8"?>
<Project version="1.0"><Application name="Controlled conversion fixture" version="1"/>
<Transport><Tempo unit="bpm" value="120" id="tempo"/><TimeSignature numerator="4" denominator="4" id="meter"/></Transport>
<Structure>
<Track contentType="audio" loaded="true" id="a" name="Reference audio"><Channel audioChannels="1" role="regular" id="ac"/></Track>
<Track contentType="notes" loaded="true" id="m" name="Repeated MIDI"><Channel audioChannels="2" role="regular" id="mc"/></Track>
</Structure><Arrangement><Lanes timeUnit="beats">
<Lanes track="a"><Clips>{audio}</Clips></Lanes><Lanes track="m"><Clips>{midi}</Clips></Lanes>
</Lanes></Arrangement></Project>'''
    source = OUTPUT / '01-audio-and-midi.dawproject'
    with zipfile.ZipFile(source, 'w', compression=zipfile.ZIP_DEFLATED) as archive:
        archive.writestr('project.xml', project)
        archive.writestr('metadata.xml', '<MetaData><Title>Audio and repeated MIDI baseline</Title></MetaData>')
        archive.write(wav, 'audio/reference-pulse.wav')
    shutil.copy2(ROOT / 'daw2logic/tests/fixtures/bitwig_extended.dawproject',
                 OUTPUT / '02-tempo-map.dawproject')
    summaries = []
    for name in ['01-audio-and-midi', '02-tempo-map']:
        subprocess.run([str(PYTHON), '-m', 'daw2logic.cli', str(OUTPUT / (name + '.dawproject')),
                        '-o', str(OUTPUT / (name + '.logicx')), '--report', str(OUTPUT / (name + '.json'))],
                       cwd=ROOT / 'daw2logic', check=True)
        summaries.append({'fixture': name, **json.loads((OUTPUT / (name + '.json')).read_text())})
    expected_hash = hashlib.sha256(wav.read_bytes()).hexdigest()
    expected_signature = audio_signature(wav)
    copied = [p for p in (OUTPUT / '01-audio-and-midi.logicx').rglob('*')
              if p.is_file() and p.suffix.lower() == '.wav']
    preserved = [str(p.relative_to(OUTPUT)) for p in copied
                 if audio_signature(p) == expected_signature]
    if not preserved:
        raise RuntimeError('Reference audio samples or format changed.')
    (OUTPUT / 'baseline-results.json').write_text(json.dumps({
        'logic_open_playback_verified': False,
        'fl_studio_import_tested': False,
        'audio_source_sha256': expected_hash,
        'audio_pcm_sha256': expected_signature[1],
        'sample_identical_audio_copies': preserved,
        'wav_header_may_change': True,
        'reports': summaries,
    }, indent=2) + '\n')
    (OUTPUT / 'READ-ME.txt').write_text(
        'CONTROLLED LOGIC SMOKE PROJECTS — NOT FL STUDIO CONVERSIONS\n\n'
        'Unzip on your Mac, then open each .logicx in Logic Pro.\n'
        '01: 120 BPM, 4/4. Reference audio starts at bars 2 and 5.\n'
        'Repeated MIDI regions start at bars 2 and 6, each containing four notes.\n'
        'Note pitches are MIDI 60, 64, 67, 72 at relative beats 0, 0.5, 1, 1.5.\n'
        'The one-second reference audio has identical PCM samples, rate, channels and length.\n'
        'Logic WAV metadata is added, so the whole-file hash changes; no audio bounce is used.\n'
        'The MIDI instrument is intentionally unassigned; select a Logic instrument to audition.\n\n'
        '02: 120 BPM initially, changing to 140 at bar 2. Intro and Verse markers.\n'
        'One MIDI region with notes 60 and 64 at beats 0 and 2.\n'
        'This second input is the daw2logic MIT-licensed extended fixture.\n\n'
        'These exercise only intermediate-format -> Logic native writing.\n'
        'They do not prove real FLP import, FL Sampler mapping, plugin loading, or Logic playback.\n'
        'Current engine does NOT automatically load imported plugins.\n'
        'Reports and intermediate sources are included for inspection.\n')
    (OUTPUT / 'THIRD-PARTY-NOTICES.txt').write_text(
        'daw2logic: https://github.com/audiohacking/daw2logic — MIT\n'
        'LogicProFormatWriter: https://github.com/jonkubis/LogicProFormatWriter\n\n'
        + (ROOT / 'daw2logic/third_party/LogicProFormatWriter/LICENSE').read_text()
        if (ROOT / 'daw2logic/third_party/LogicProFormatWriter/LICENSE').is_file()
        else 'Libraries: daw2logic and LogicProFormatWriter; see their repositories for license terms.\n')
    package = shutil.make_archive(str(ROOT / 'Logic-Conversion-Smoke-Tests'), 'zip', root_dir=OUTPUT)
    print(json.dumps({'package': package, 'audio_hash_verified': True, 'reports': summaries}, indent=2))


if __name__ == '__main__':
    main()
