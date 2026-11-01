# FL → Logic converter: fixed bugs that must never come back

Each entry has a permanent fix in the converter **and** an automatic check that fails the conversion if it reappears.

## 1. Shared channel strip (linked faders, audio cutting out)

**Symptoms seen in Logic**
- Moving one fader moves every instrument track; solo doesn't work (Bigglockz, 2026-10-30).
- Audio tracks play, go silent while the meter still moves, then play again; verse starts missing (Bad Things, 2026-10-31).
  Logic plays only one region at a time per audio channel strip, so tracks sharing a strip cut each other off.

**Cause**: the daw2logic writer gives every converted track the same channel-strip ordinal (instruments → 103, audio → 2).
In ProjectData, a track's environment object (`ivnE`) stores its strip ordinal 0x11F bytes before the strip UUID;
Logic's own saves use `(strip index >> 16) + 1`.

**Fix**: `graft_quick_sampler.graft()` rewrites the ordinal for every instrument (OCuA config `0x29f5`) **and**
audio (`0xf7ab`) strip. `test_fl_project.py` runs it on *every* conversion, even projects with no samplers.

**Guard**: `graft_quick_sampler.shared_channel_strips(bundle)` must return `[]`; otherwise the run stops with
`SHARED_CHANNEL_STRIP`. A passing run records `CHANNEL_STRIPS_UNIQUE`.

## 2. Sampler matched to the wrong track by name prefix

"Batmans DarkSoul Perc 1" grabbed the "Perc 17" track. Fix: exact names first, then longest prefix, and a strip is never reused.

## 3. Clip parked at the end of the FL Playlist

A clip at position ~2^31 ticks made the song look ~4,000 hours long and blocked the run (NOTHING NEW 140).
Fix: such clips are skipped and reported as `PARKED_CLIP_SKIPPED`.

## 4. Importer audio lane suffix

The importer may name an audio lane `track__N_audio_K` (K ≠ 0). The converter now accepts the single matching lane.

## Not fixed yet
- FL clip fade-in/out (vocal comp fades) are not carried to Logic region fades.
- Plugins: VST/VST3 → same-vendor AU loading not implemented; listed in the Conversion Report instead.

## 5. Root cause of #1 for audio tracks, and garbled long track names (fixed 2026-10-31)
`daw2logic/mixer_logic.py` wrote fader data at fixed ivnE offsets measured on 7-character names.
The byte it called "volume active" (0xCC, set to 4) is really the **track's channel-strip ordinal**
(Logic saves: "Audio 1" -> 1, "Inst 1" -> 9), and the fields after the name move with name length.
Effects: audio tracks pointed at one strip; long names got their 9th character replaced; faders of
long-named tracks were written to the wrong place. Fix: name-relative offsets, never write the ordinal.
The writer's track activation (`activate_audio_track`) also used fixed offsets on a possibly renamed
clone; it now clones from a 7-char-normalized copy. The #1 guard stays on as a safety net.

## 6. Automatic AU loading (Logic 11.0.1 captures "PR-Test AU inserts" / "PR-Test inst fx")
`au_loader.py`: UCuA plug-in records after the strip; slot = 2 + chain position (instrument = position 0);
+117/+154/+155 = channel count (1 mono, 2 stereo; converted tracks are stereo); payload prefix byte 0 =
channel count for effects; instrument records need +184 = 8 (zeroing it made Logic report "not available").
Verified in Logic: Kontakt 8, ZENOLOGY, ValhallaRoom, CLA-76 (s), Pro-Q 3 all load at default settings.

## 7. Stretch length decoded wrong on some FL versions (fixed v1.12)
FL 24/25 store a clip's full-span `stretchingtime` as float bits (3072.0 -> 16 beats); some older FL 21 builds
store the plain integer (3072). Reading the integer as float bits gave ~1e-44 beats, so every stretched clip
"conflicted" and was stretched wrongly (My Sins 120). Raw values < 0x00800000 are now read as integers.

## 8. Plugins that misbehave at default state
Some AUs (Plugin Alliance ADA Flanger; SonicCat Purity - the FL project had the old LUXONIX VST2, added v1.17) make Logic warn "reported a problem... unstable" when created with no
saved settings. They are never auto-loaded: built-in skip list + user list
`~/Library/Application Support/FL2Logic/skip-plugins.txt` (one name per line).

## 9. 48 kHz audio played slow and flat in Logic (fixed v1.14)
Sad Boi: FL renders (Keyscape/ElectraX/Analog Lab, recorded takes) were 48 kHz, vocals 44.1 kHz. With mixed rates
the writer left the project at its default 44.1 kHz and Logic played the 48 kHz files ~9% slow and ~1.5 semitones
flat (off beat / off key while MIDI was fine). Guard: every clip is converted to ONE project rate (the rate
covering the most clip time) and the project is set to it; event `audio_sample_rate_unified`.
Also: a pitch set in FL's time-stretch panel with a stretch mode (not Resample) and no stretch length is now a
pure pitch shift at native timing; only Resample (mode 0) changes speed with pitch.

## 10. FL 12 projects: audio clips on the wrong/missing track (fixed v1.16)
DawVert numbers Playlist lines as `N - trackindex` with N = 200 for FL 12 and 500 for newer FL. The adapter
assumed 500, so FL 12 audio clips looked for tracks that don't exist ("no exact DP audio track/lane
'track__303_audio_0'", bad_2). `_audio_track_id` now uses the same N as DawVert.

## 11. Odd text in VST2 preset names crashed the FL reader (fixed v1.16)
A VST2 plugin's program names weren't UTF-8 (bad_2: "utf-8 codec can't decode byte 0xb4"). DawVert's plugin
reader now decodes those names with errors='replace'.

## 12. Compressed WAV samples (ADPCM) blocked Quick Sampler (fixed v1.16)
Old kits use ADPCM WAVs (format tag 2). The run's staged copy is converted to 24-bit PCM before the sampler
step; if that fails the channel gets an empty Quick Sampler instead of failing the song.

## 13. Plugin settings transfer - JUCE plugins (v1.16, needs Logic verification)
FL's wrapper state (chunk 53) holds a JUCE "VC2!" block for JUCE plugins (Valhalla, soothe2...) in both VST2 and
VST3 saves; it's written into the AU's aupreset as `jucePluginState`. Report says "your FL settings copied".
Env FL2LOGIC_NO_SETTINGS=1 turns it off.

## 14. Symbiosis-wrapped AUs get the FL sound (v1.17, needs Logic verification)
SonicCat Purity (formerly LUXONIX Purity) is Sonic Charge's Symbiosis VST->AU wrapper around the VST. Its AU state
key "vstdata" is a standard .fxp program block (CcnK/FPCh, fxID LXCR, 128 programs) around the VST2 chunk - the same
chunk FL saves. The converter now writes FL's chunk into "vstdata" (header copied from the bundled factory
.aupreset; verified byte-identical layout, 115,244 bytes for bAE WAIT's "FM Sticky"). With real settings the plugin
is loaded even if it is on the skip list (the skip list only guards EMPTY presets). Report lines show the FL patch
name when the plugin stores one: "[FL sound: FM Sticky]".

## 15. More plugins get their FL settings: any JUCE-built AU (v1.18, needs Logic verification)
The AU scan marks an AU as JUCE when its executable contains "jucePluginState". For those, FL's plain VST2 chunk
(e.g. Cableguys HalfTime/ShaperBox, SIR StandardCLIP, many Plugin Alliance bx_) is written as jucePluginState, same as
the "VC2!" case. Not covered yet (each needs one Logic capture): Waves, UAD, FabFilter, Soundtoys, Arturia, NI, Roland.

## 16. Older plugin version not installed -> load the newest installed one (fixed, next build)
"FabFilter Pro-Q" (v1) matched nothing because "pro" is an edition word and was stripped, leaving "q". A
version rule on the full name now maps it to the newest installed Pro-Q (4 > 3 > 2); same for Pro-C -> Pro-C 2.
Report: "different version of the same product" (settings start at default - formats differ between versions).

## 17. Shared inserts / buses dropped the whole vocal chain (stand-in v1.19; real buses still to build)
Sad Boi's lead vocal: 4 channels -> Insert 49 (full chain) -> Main Vocals Bus (40) + Parallel Vox (41) -> sends to
returns. Only single-feeder inserts got plugins, so the lead had nothing. Stand-in: each track gets its insert's chain,
then follows the main path (lowest-numbered single destination) through group buses, never into reverb/delay/FX
returns or master-type buses (master/print/mix bus...), max 4 inserts, 15 plugins. Report: "BUS STAND-IN" lines.
Limits: compressors act per track instead of on the sum; parallel buses, sends, returns, master chain not built.
Real Logic buses need a capture (bus + send + summing stack). Sad Boi: 11 -> 58 plugins loaded.
