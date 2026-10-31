"""Adapt working media to the native writer's integer-WAV input requirement.

Original media are preserved separately by convert.py. This does not instantiate
instruments, render effects, normalize loudness, or change the sample rate.
"""
from __future__ import annotations

import hashlib
import wave
from pathlib import Path


def normalize_for_writer(source: Path, work_dir: Path) -> tuple[Path, list[str]]:
    try:
        with wave.open(str(source), 'rb') as audio:
            audio.getparams()
        return source, []
    except wave.Error:
        pass

    # Non-WAV (or WAV variants Python's wave can't read, e.g. float/extensible/MP3): convert with the
    # ffmpeg bundled in the app (same tool the guarded repair uses), to 24-bit PCM at the source rate.
    import subprocess
    key = hashlib.sha256(source.read_bytes()).hexdigest()[:12]
    output = work_dir / f'{source.stem}_pcm24_{key}.wav'
    output.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(['ffmpeg', '-nostdin', '-hide_banner', '-loglevel', 'error', '-y', '-i', str(source),
                    '-map', '0:a:0', '-c:a', 'pcm_s24le', '-map_metadata', '-1', str(output)],
                   check=True, stdin=subprocess.DEVNULL)
    return output, [
        f"audio '{source.name}': working copy converted to 24-bit PCM (source sample rate) "
        '(native writer compatibility); original retained in Media/Original Source Audio'
    ]
