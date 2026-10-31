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

    import av

    key = hashlib.sha256(source.read_bytes()).hexdigest()[:12]
    output = work_dir / f'{source.stem}_pcm24_{key}.wav'
    output.parent.mkdir(parents=True, exist_ok=True)
    with av.open(str(source)) as input_container:
        stream = input_container.streams.audio[0]
        rate = stream.codec_context.sample_rate
        layout = stream.codec_context.layout.name
        with av.open(str(output), 'w', format='wav') as output_container:
            target = output_container.add_stream('pcm_s24le', rate=rate)
            target.layout = layout
            resampler = av.AudioResampler(format='s32', layout=layout, rate=rate)
            for frame in input_container.decode(stream):
                for working in resampler.resample(frame):
                    for packet in target.encode(working):
                        output_container.mux(packet)
            for working in resampler.resample(None):
                for packet in target.encode(working):
                    output_container.mux(packet)
            for packet in target.encode(None):
                output_container.mux(packet)
    return output, [
        f"audio '{source.name}': working copy converted to 24-bit PCM at {rate} Hz "
        '(native writer compatibility); original retained in Media/Original Source Audio'
    ]
