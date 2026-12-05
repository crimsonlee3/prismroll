# TrueMIDI

An audio-to-MIDI plugin for Mac (AU + VST3, plus a standalone app). Put it on a track, then drop in a song, a loop or a recording, or just play. It figures out **which instruments are playing**, the **key** and the **tempo**, and gives you **one MIDI file per instrument** (plus one with every part) that you drag straight onto your DAW tracks.

It works on full mixes and complex, multi-instrument music. The main engine is **MuScriptor**, the open multi-instrument transcription model from Kyutai and Mirelo. It recognises 34 instrument types plus drums: piano, electric piano, organ, acoustic, clean and distorted guitar, acoustic and electric bass, violin, viola, cello, strings, voice, brass, saxes, woodwinds, synth lead, synth pad and more. Everything runs on your Mac. Nothing is uploaded.

## What it does

| Feature | How |
|---|---|
| Drag & drop audio or MIDI | Drop WAV/AIFF/MP3/FLAC/M4A, a clip from your DAW, or a `.mid` file onto the plugin |
| Record what you play | **Record** captures the track's input. **Record when DAW plays** starts and stops with the transport and transcribes automatically |
| Instrument detection | MuScriptor labels each part (e.g. *Distorted Electric Guitar, Electric Bass, Drums*). Optionally limit it to the instruments you know are there |
| Separate MIDI per instrument | One `.mid` per instrument + `All Parts.mid` (multi-track, named tracks). Drag any row onto a track |
| Key + BPM | Key (with its relative major/minor) and tempo, also written into the MIDI files. Time signature detected too |
| Lines up with your project | "Line up with DAW tempo" writes the MIDI at your session tempo with bar 1 at the start of the audio, so it snaps into place |
| Quantize | 0-100% strength, snapped to the detected beat grid |
| Velocity | Estimated from the audio loudness (MuScriptor itself outputs fixed velocity) |
| Preview | Play the MIDI with a built-in synth + drum kit, the original audio, or both. Mute parts to check each one |
| MIDI in | Dropping a MIDI file splits it into per-instrument files and detects key/tempo |

## Install (no Terminal needed)

You need an Apple Silicon Mac (M1 or newer) with macOS 12+ and about 4 GB of free space.

1. Download **TrueMIDI-Installer.pkg** from this repo's **Releases** page and double-click it.
   Because the installer isn't signed with a paid Apple Developer ID, macOS may block it. If it does, open
   **System Settings > Privacy & Security**, scroll down, click **Open Anyway** next to TrueMIDI, and run it again.
2. Open your DAW and rescan plugins. TrueMIDI shows up as an audio effect (AU and VST3), and as an app in Applications.
3. **MuScriptor is built in** in installers built with the HF_TOKEN secret. Otherwise, to unlock it: (the multi-instrument model). It's free:
   - Make an account at https://huggingface.co and click "Agree" on https://huggingface.co/MuScriptor/muscriptor-medium
   - Create a token at https://huggingface.co/settings/tokens ("Read" type is enough)
   - Paste it in the **Hugging Face token** box in TrueMIDI and press **Save token**.
   The model (roughly 1 GB) downloads the first time you transcribe.

Until step 3 is done, TrueMIDI works with its **Classic** engine and shows a yellow note about it.

Developers can still build from source with `bash install_mac.sh`.

## Using it

**Ableton Live:** put TrueMIDI on an audio track (Audio Effects > AU or VST3). To record yourself, set the track's Monitor to *In*. Drag a part row onto a MIDI track.
**Logic Pro:** Audio FX slot > Audio Units > TrueMIDI > TrueMIDI. For live input, enable input monitoring on the track. Drag rows into the tracks area. Logic creates a track for each.
**FL Studio:** add it on a Mixer insert that receives your audio. Drag rows into the Playlist or a Channel.
**GarageBand / Reaper / Bitwig / Studio One / Cubase:** load the AU or VST3 on an audio track.
**Pro Tools** needs AAX and isn't supported.

- **Drop a file** on the dashed area, or click *Choose file...*
- **Record**: press Record, play, press Stop. With *Transcribe when recording stops* on, it starts right away. Takes are saved in `~/Music/TrueMIDI/Recordings`.
- **Record when DAW plays**: arm it, press play in your DAW and play along, then press stop. Each take is transcribed.
- **Model**: *Small* is fastest, *Medium* is the default, *Large* is the most accurate but slow without a strong GPU.
- **Only these instruments**: if the model guesses wrong, list what's really there, e.g. `distorted_electric_guitar, electric_bass, drums`. Full list: `.venv/bin/muscriptor list-instruments` in the engine folder.
- **Engine sleep:** the background engine stops itself after 10 minutes without work and starts again when you transcribe. **Stop engine** (top right) stops it right away.
- Results are saved in `~/Music/TrueMIDI/<file name> <date>/` (*Show files* opens the folder).

## How it works

```
 DAW track ─▶ TrueMIDI plugin (C++/JUCE)            TrueMIDI engine (Python, 127.0.0.1:8765, local only)
             drop / record / preview / drag-out ─▶  MuScriptor: full mix ─▶ notes per instrument
                                                     beat-this: beats, tempo, meter
                                                     key detection, velocity, DAW alignment
                                                     split ─▶ one .mid per instrument
                                                     (fallback: Demucs 6-stem separation + Spotify Basic Pitch)
```

The plugin starts the engine automatically (`run.sh`), and the engine stays running in the background. Run `stop_engine.sh` in the engine folder to free memory. The log is in `~/Library/Logs/TrueMIDI/engine.log`.

**Classic engine** (used when MuScriptor isn't set up, or picked in the menu): Demucs splits the mix into vocals, bass, drums, guitar, piano and other. Stems that are actually playing count as detected instruments. Basic Pitch transcribes each one, and a DSP drum transcriber turns the drum stem into kick, snare and hats. It's good for cleanly separated material and less accurate than MuScriptor on dense mixes.

## Limits, honestly

- No transcriber is perfect. Expect to fix some notes, especially in dense mixes, with heavy effects or with unusual instruments.
- Speed depends on your Mac. The first run downloads models (MuScriptor medium is roughly 1 GB, Demucs under 100 MB).
- **License:** TrueMIDI's code is yours. MuScriptor's code is MIT, but its **model weights are CC BY-NC 4.0, so non-commercial use only**. Using it on your own music is fine. Selling a product built on it needs permission from Kyutai/Mirelo. Basic Pitch (Apache-2.0) and Demucs (MIT) are fine commercially.

## Troubleshooting

- **"Engine offline"**: close and reopen the plugin window, and wait about 30 seconds the first time. The log is in `~/Library/Logs/TrueMIDI/engine.log`.
- **"Hugging Face login needed"**: do step 3 above. If the button says "Try again", hover it to see why (usually the license wasn't accepted yet).
- **Plugin not showing in Logic**: run `killall -9 AudioComponentRegistrar`, then reopen Logic. Or check *Logic > Settings > Plug-in Manager*.
- **MIDI doesn't line up**: keep "Line up with DAW tempo" on and drop the MIDI where the audio clip starts. For songs with tempo drift, turn it off to keep the song's own tempo map.

## Project layout

```
install_mac.sh            build plugin + install engine
plugin/                   JUCE C++ plugin (CMake). Source/, Tests/ (headless test harness)
engine/                   Python engine: truemidi_engine/ (pipeline, MuScriptor wrapper, classic engine, server)
```
