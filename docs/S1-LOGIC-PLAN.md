# Studio One <-> Logic Pro: plan (Team S1)

_2026-11-01. Built from Traven's real songs (Pocket Rocket, Dxno Future, fire kiss master, all saved by
**Studio One 5.5.2**, Document:FormatVersion 6) and the FL2Logic pipeline. Nothing here has been opened in real
Logic or Studio One yet: everything is **structurally verified only**._

## 0. Summary for Traven

- **Studio One -> Logic works as a prototype** for audio songs (your mixing sessions): every audio track,
  every audio event at the right bar/beat, faders/pans/mutes, one sample rate, its own channel strip per
  track, and the track plugins loaded as Audio Units where you have them (JUCE plugins like ValhallaRoom
  get your Studio One settings). Buses, folder tracks, fades and instrument (MIDI) tracks are not rebuilt yet;
  the Conversion Report lists each one.
- **Logic -> Studio One**: the fastest path is a DAWproject file, which **Studio One 6.5 Professional (and
  Studio One+ / later versions) opens directly** (File > Open, or drag it in; Studio One exports with File >
  Convert To > DAWproject File). Your songs are saved by Studio One 5.5.2, which does **not** have DAWproject.
  We need to know which Studio One version you have now. If it is 5.5 or Artist, we need a .song writer instead
  (much more work).
- First reader of our own Logic files works (tracks, audio regions, MIDI notes, tempo); see section 3(c).

## 1. What is inside a Studio One .song (from the real files)

A `.song` is a zip of XML (plus binary plugin presets):

| File | What it holds | Notes from Traven's songs |
|---|---|---|
| `metainfo.xml` | Generator (`Studio One/5.5.2.86528`), FormatVersion 6, SampleRate, Tempo, TrackCount, Length | quick summary only. Use song.xml for real values |
| `Song/song.xml` | `Root/timeContext`: sampleRate, `TempoMap/TempoMapSegment@tempo` = **seconds per quarter note** (0.4651 = 129 BPM), `TimeSignatureMap`, `KeySignatureMap`. `List x:id="Tracks"`: `MarkerTrack`, `ArrangerTrack`, `MediaTrack mediaType="Audio"` (`trackID`, `channelID` UID, `mute`, `tempoFollow`, `parentFolder`), `FolderTrack` | x:id uses an undeclared XML prefix; the reader rewrites it |
| events | `AudioEvent clipID start length offset speed transpose tune normalize` + `volumeCurve@level` (clip gain, linear) + `fadeIn.length`/`fadeOut.length` | **timeFormat="2" = quarter-note beats** (verified: 207.0625 beats @129 = file length 96.308 s). **timeFormat="0" = seconds** (inferred: Dxno Future 121.7647 s = exactly 276 beats @136; time-locked events). `offset` = source position in the same unit |
| `Song/mediapool.xml` | `AudioClip mediaID`, `Url` (absolute `file:///F:/...` or Mac path), `format` frameCount/sampleRate/numChannels/bitDepth, `AudioTempoMap` (the clip's own tempo) | Pocket Rocket: 21 of 23 files live outside the song folder (`F:/KARDEAA IMPORTANT/...`). The two in Media/ (`rec.wav`, `rec(2).wav`) are not used by any event |
| `Devices/audiomixer.xml` | `AudioTrackChannel` (uniqueID == track channelID), `AudioGroupChannel` (buses), `AudioEffectChannel` (FX channels), `AudioOutputChannel` (Main), `AudioInputChannel`; `gain` linear (6.3e-8 = fader fully down), `pan` 0..1 (0.5 centre), `mute`, `solo`, `destination` (routing), `Inserts/FXnn` (classInfo name/classID/subCategory + `presetPath`), `Sends/SendNN` (level, prefader, destination) | Pocket Rocket: 26 track channels, 19 buses in a 4-level tree (track > Synths Bus > All Melodies > All Instr > Print > Main), 2 FX channels |
| `Presets/Channels/<channel>/<n> - <plugin>.*` | each insert's state: `.fxb` (VST2 bank, `CcnK/FBCh` + VST2 ID + chunk), `.vstpreset` (VST3), `.fxpreset`/`.dsppreset` (Studio One built-ins, XML/JSON) | JUCE plugins (ValhallaRoom, soothe2, KNOCK, Auto-Tune, Smooth Operator, ADPTR) carry a `VC2!` block = what the AU reads as `jucePluginState` (same as FL2Logic) |
| `Envelopes/<track>/Volume.envelopex`, `Pan.envelopex` | automation points | every envelope in the 3 songs is 12/23 bytes = no data. Real automation needs a capture |
| `Devices/audiosynthfolder.xml` | instruments | empty in all 3 songs: **none of them has an instrument/MIDI track** |

Plugin identity: Studio One VST2 class IDs are `"VST" + 4-char VST2 ID + name` (`{56535446-5133-7066-...}` =
`FQ3p` = Pro-Q 3). **The VST2 ID equals the AU subtype** for most of Traven's plugins (FabFilter, Valhalla,
Waves, UAD, Listento, SIR, bx), so matching by ID is stronger than by name. VST3 class IDs are the VST3 UID.
`(Native)/...` = Studio One built-ins (VU Meter, Gate, Fat Channel, X-Trem, Pro EQ ...), no AU exists.

Sample rate: the song rate (48 kHz in all three) is what the mix was heard at; Studio One resamples other
files live. Logic does not (KNOWN-BUGS 9), so every clip is converted to the song rate.

## 2. Studio One -> Logic (implemented as a prototype)

```
.song --(s1-logic/s1song.py: read)--> s1_to_dawproject.py --> DAWproject + proof (numbers from the .song)
   --> daw2logic (unchanged) --> validate_and_patch_native (unchanged FL2Logic guard, fed the S1 proof)
   --> graft_quick_sampler.graft (own channel strip per track) + SHARED_CHANNEL_STRIP guard
   --> track-name/order guard --> au_loader.insert_plugins (matched AUs, JUCE state) --> Conversion Report
```
Entry: `s1-logic/s1_to_logic.py SONG.song [--allow-partial] [--allow-audio-approximation] [--media-dir DIR]`.
`repair_intermediate` is FL-specific (needs an .flp), so the S1 reader produces the already-repaired shape
directly and reuses its PCM renderer (`_make_working_audio`): one trimmed file per event, clip gain baked in,
one project rate.

| Studio One | Logic | Status |
|---|---|---|
| audio track, name, order | audio track, same name and order | done, guarded (`S1_TRACKS_MATCH`) |
| audio event start/length/offset (beats or seconds) | region at the same tick, same frame count | done, guarded (`NATIVE_SOURCE_COMPARISON`) |
| clip gain (`volumeCurve@level`) | baked into the region audio | done (assumes linear; verify by ear) |
| transpose / tune | pitch rendered with Rubber Band | only with `--allow-audio-approximation` |
| clip at another tempo on a tempo-following track | stretched with Rubber Band | only with the approximation flag; not seen on real files yet |
| fader / pan / mute | channel strip fader / pan / mute (daw2logic, Logic-validated on Bitwig fixtures) | done |
| track inserts | AUs on the track in chain order; JUCE settings copied; others default + report | done (same rules as FL2Logic) |
| Studio One built-ins | nearest Logic plugin named in the report | report only |
| constant tempo, meter | tempo, meter | done; tempo changes block (`S1_TEMPO_CHANGES`) |
| buses / FX channels / sends | not built: tracks go to Stereo Out; report lists the bus tree with plugins and levels | needs Logic bus/aux capture (also next FL2Logic milestone) |
| folder tracks | flat track list; folder names in the report | needs track-stack capture |
| fades | report | needs Logic region-fade capture (same gap as FL, KNOWN-BUGS "not fixed yet") |
| automation | report (no data in these songs) | needs an S1 song with automation + Logic automation capture |
| instrument tracks / MIDI (`mediaType="Music"`) | not converted; listed as `S1_TRACKS_NOT_CONVERTED` | **needs a real song with instruments** (the format is not guessed) |
| plugin bypass | the XML `bypass` attribute is `"1"` on all 107 inserts in Pocket Rocket, so its meaning is unknown; plugins are loaded active | needs a capture |
| missing audio files | events left out and named in the report; `--media-dir` searches by file name | done |

## 3. Logic -> Studio One

Needs (a) a **.logicx reader** (inverse of LogicProFormatWriter) and (b) an output Studio One can open.

**(b) Output, fastest first:**
1. **DAWproject**: Studio One 6.5 Professional and later import it natively (PreSonus co-designed the format with
   Bitwig). Supported in both directions: audio and instrument tracks, folders, automation, mixer channels,
   inserts/sends, VST2/VST3 plugin settings, markers, clips/fades/transpose/time-warp. **Limits:** Studio One
   Professional / Studio One+ only (not Artist), and not 5.5.2, the version Traven's songs were saved with.
   AU plugin state through DAWproject is unproven (the PreSonus notes only say Bitwig ignores Studio One's AU data).
   DawVert already has a DAWproject **output** plugin, and daw2logic's parser shows the exact XML.
2. **.song writer**: only if Traven stays on 5.5 / Artist. Needs a donor-song approach (copy a real .song,
   patch tracks/events/mediapool/mixer), like the Logic donors. Larger: event/clip IDs, mediapool, mixer UIDs
   and preset files all have to agree.

**(a) Reader: what PROJECTDATA_FORMAT.md already lets us read**

| Record | Meaning | Reader status |
|---|---|---|
| container framing, record tags | all | `ProjectData.parse` (round-trips byte-identical) |
| tempo `qSvE` | tempo map | `get_tempo_map()` |
| meter `qSvE` | time signatures | `get_meter_map()` |
| marker events + `qSxT` | markers | encoder known, decoder easy |
| `ivnE` | track name (+ channel-strip UUID link) | `track_name()` in au_loader/graft |
| arrange `qSvE` placement events (0x24 audio / 0x20 MIDI) | region track (1-based) + position | used by the native validator |
| `gRuA` + `lFuA` (id = regionIndex*0x40000, placement link = regionIndex*4) | audio region length (frames), name, file name, rate/bits/channels (EVAW) | `audio_track_filenames()`, offsets in `patch_audio_region` |
| MIDI region `qeSM` + paired note `qSvE` | region length (+0x78), notes (pos/pitch/vel/len) | `decode_note_events()` |
| `OCuA` channel strip | fader @0x98, pan, mute (mixer_logic.py, Logic-validated) | offsets known |
| `UCuA` plug-in | AU codes, slot, aupreset plist | layout in au_loader.py |
| region **offset into the file**, region gain, fades, sends/buses, automation, track stacks, flex/time-stretch | | **unknown: need captures** |

**(c) Implemented: `s1-logic/logic_reader.py`** (`read_logicx`, `to_dawproject`). Reads tempo, meter, arrange
rows (`karT` -> channel -> `ivnE` name, instrument/audio kind), audio placements -> `gRuA`/`lFuA` (frames, name,
file, rate, channels), MIDI placements -> region `qeSM` + note `qSvE`. Writes a DAWproject with embedded audio.
Proven by round trips (`s1-logic/tests/test_logic_reader.py`): Bitwig fixture DAWproject -> Logic -> read ->
DAWproject -> Logic -> read gives identical notes/regions/tempo; the Pocket Rocket Logic project reads back
equal to the .song (26 names in order, 76 regions at the same tick with the same frame count).
Limits (raise `LogicReadError`, never guess): only projects written by our writer (Logic's own saves link
MIDI regions differently: needs a check on a Logic-saved capture), regions that use part of their file
(offset not decoded), tempo changes. Not read: mixer values (offsets are known, easy next step), plug-ins,
fades, buses/sends, automation, stacks.

## 4. Fastest path to something Traven can test

1. **Now:** open the S1 -> Logic prototype on a song whose audio we have. Pocket Rocket's stems are on
   `F:/KARDEAA IMPORTANT/...`, not in the upload. **Ask Traven for the song folder plus its audio** (or a
   "Save To New Folder" copy from Studio One, which collects all media into Media/).
2. Then a real instrument song (for the MIDI path) and one song with automation.
3. Logic -> Studio One: once Traven says which Studio One version he has (Help > About). If 6.5+ Professional:
   build `logic_to_dawproject.py` output (reader exists, section 5) and test by opening it in Studio One.

## 5. Captures needed (tiny projects Traven saves; each one answers one question)

Studio One (save as .song, "Save To New Folder" so media is included):
1. **S1-instrument**: empty song + 1 instrument track (any synth), one part with 3 notes (C1/C3/C5, velocities
   32/64/100, 16th/8th/quarter): decodes Music tracks, parts and notes.
2. **S1-bypass**: one audio track, two plugins, the second bypassed: what `bypass="1"` means.
3. **S1-automation**: one audio track with a volume ramp and a pan move: `.envelopex` format.
4. **S1-fades**: one audio event with a fade-in and fade-out of known lengths (e.g. 1 beat / 2 beats): fade units and shape.
5. **S1-tempo**: song with a tempo change at bar 5 (120 -> 90): tempo-map segments.
6. **S1-timebase**: one event set to "seconds"/time-locked: confirms timeFormat 0.
7. **S1 from DAWproject** (if 6.5+): open one of our DAWproject files and re-save: what survives.

Logic (empty project + one change, saved by Logic, as in LESSONS-LEARNED 3):
1. **PR-Test bus**: one audio track routed to Bus 1 with an aux carrying one plugin (buses/auxes, also for FL2Logic).
2. **PR-Test send**: same, as a send at -6 dB.
3. **PR-Test fade**: one region with a fade-in and fade-out.
4. **PR-Test region offset**: one region trimmed so it starts 1 s into its file (needed by the Logic reader).
5. **PR-Test stack**: two tracks in a summing stack (for Studio One folder tracks).
6. **PR-Test automation**: volume automation on one track.
