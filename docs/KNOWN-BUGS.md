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

## 17. Shared inserts / buses dropped the whole vocal chain (stand-in v1.19; replaced by real buses v1.20 - see 18)
Sad Boi's lead vocal: 4 channels -> Insert 49 (full chain) -> Main Vocals Bus (40) + Parallel Vox (41) -> sends to
returns. Only single-feeder inserts got plugins, so the lead had nothing. Stand-in: each track gets its insert's chain,
then follows the main path (lowest-numbered single destination) through group buses, never into reverb/delay/FX
returns or master-type buses (master/print/mix bus...), max 4 inserts, 15 plugins. Report: "BUS STAND-IN" lines.
Limits: compressors act per track instead of on the sum; parallel buses, sends, returns, master chain not built.
Real Logic buses need a capture (bus + send + summing stack). Sad Boi: 11 -> 58 plugins loaded.
Since v1.20 the stand-in runs only if writing real buses fails (report: `BUS_WRITER_FAILED`, then "BUS STAND-IN" lines).

## 18. Real Logic buses, outputs and sends (v1.20, structurally verified - needs Logic verification)
Captures: `fixtures/logic-11-routing-captures-2026-11-02/CAP-L0..L5` (Logic 11 saves, one change each; donors extracted
to `routing-donors.bin`). Code: `bus_writer.py`; pipeline: `test_fl_project.py` (phase A before plug-ins, sends after).

**Which FL inserts become auxes**: every live insert (reached from a channel) fed by >= 2 channels, by another insert
(main route, extra full-level route or Fruity Send) or named "...bus" - group buses, returns, PRINT/Pre Master all
become auxes named after the FL insert, with that insert's plug-in chain. Single-channel inserts keep their plug-ins on
the track (as before). Insert 0 = Stereo Out (its plug-ins are not loaded). Main path = lowest-numbered audible route;
FL routes with level 0 are "sidechain only" (no audio). Aux fader = FL insert fader when no channel feeds the insert
directly (otherwise the fader is already on the feeding tracks - KNOWN-BUGS 19).

**Record layout** (all LE):
- Strips (OCuA) are one dense array: `+12 = position << 16`; plug-in UCuA records carry their strip's value. Aux
  strips: config `+0x70 = ab f5`, `+0x28 = 0x42`, `+0x2a = aux number - 1`, name `+0x60` (" Aux 3", 12 bytes),
  active `+0x3c/+0x3d = 1/1`. The template pre-allocates Aux 1-2 (inactive: input 0xffff). Logic makes Aux 3+ by
  inserting after the last aux and adding 1 << 16 to every later OCuA/UCuA of the array; array header nCuA
  (`+0x3e` strip count, `+0x44` aux count) +1 each and one u32 `1` appended.
- `+0x80` u16 output: 0 = Stereo Out, `0x10 + N` = Bus N (any strip). Aux `+0x82` u16 input: `0x0f + N` = Bus N.
- Aux ivnE (environment object, mixer name): ids step by 4; ordinal u16 right after the even-padded name = strip
  position + 1 (ordinals of moved strips move too: Click, Stereo Out, Master, Inst N). Writer format v0x0c =
  Logic's v0x0b with `+0x24 = +0x96 = 0xe0`, `name_end+0x0a = 2`, `name_end+0x0c = 0xfa` and the strip UUID appended.
  gnoS table entry `(u32 0x14, u32 id, uuid)` (the writer pre-registers ids up to 0x158).
- Send = UCuA 80 bytes, class `+0x28 = 0`, slot 0: `+0x34 = 1`, level `+0x35` and `+0x3f` (Logic fader byte,
  0x5a = 0 dB, new send = 0 = -inf), destination `+0x38 = 0x21 + N` (one data point: Bus 2 = 0x23). Logic adds an
  empty-dictionary UCuA (class 7/2, 323 bytes) at slot 8 and marks slots 0 and 8 in the strip slot table.
  **Only one send per strip is known** - further sends go to "SENDS TO ADD BY HAND".
- FL levels: route level `fx/<m>/route/<d>` (12800 = 0 dB) and insert fader use the squared taper
  (`dB = 40 log10(v/12800)`). Fruity Send params = 4 x i32 `[pan, volume (256 = 0 dB, same taper), dry, send-to]`,
  send-to = index into the insert's routes other than its main one (Sad Boi: index 0 = "Parallel Vox N" on every
  vocal bus) - inferred, check in FL.
- Automation (CAP-L5, not converted yet): events live in a per-track qSvE that already exists (52 bytes, empty);
  16-byte events `50 00 00 00 | u32 pos (38400 + tick@960) | 00 00 00 value (0x5a = 0 dB) | 07 00 00 flag`
  (07 = volume; Logic adds a start point at 38400). Logic also adds a `vEuA` record (88 bytes) and a gnoS entry
  `(0x17, 0x120, uuid)`. Not yet known: which qeSM/qSvE belongs to which track (needs a capture with automation on two
  tracks). FL automation clips are listed in the report instead.

**Guards** (run on the final ProjectData, `bus_writer.verify`): `TWO_AUXES_ONE_BUS`, `OUTPUT_TO_MISSING_AUX` (track/aux
output or send to a bus without aux), `ROUTING_LOOP` (also checked on the FL plan), `STRIP_ARRAY_LAYOUT` (strip
numbering gap, plug-in record on the wrong strip, header count wrong). `SHARED_CHANNEL_STRIP` still runs.
Report: "BUSES" section (aux, input bus, output, fed by, plug-ins, sends, track outputs, sends to add by hand).

## 19. Pre-plugin gain staging (v1.20)
FL channel volume (`channel.basicparams.volume`) was put on the Logic track FADER when the same for a whole track.
The fader is post-plugin, so compressors on the track/aux got a different input level than in FL. Now channel volume
and clip volume are always baked into the rendered audio (pre-plugin); only FL MIXER insert faders go on Logic
faders (`mixer_gain_mode` "track", or baked per clip if channels of different inserts share one DAWproject track).
Not done for MIDI/instrument tracks: their channel volume still sits on the Logic fader (baking it would need a gain
plug-in or velocity scaling - open).

## 20. Waves + FabFilter settings copied from FL (v1.21, needs Logic verification)
Learned from Traven's own Logic projects (Dxno ISO 110, 4Krisp): Logic's Waves AU keeps its preset under
"Waves_XPst" = the same block FL saves (u32 BE size, u32 version, u32 1, subcomponent, "setA", ..., "XPst<PresetChunkXMLTree>"),
found in both FL VST2 chunks and VST3 states (offset = "setA" - 16). FabFilter AU keeps "FabFilterPluginState" = the
"FFBS" block FL saves; copied only when FL and AU are the same version (Pro-Q 3 -> Pro-Q 3). Sad Boi: 7 -> 33 plugins
with settings. Other keys seen in Logic saves (future work): UAD legacy "data" = uapw text (FL has a different UAD chunk),
UADx/Acustica/Eventide/oeksound = jucePluginState (done), Softube/Slate "EplChunk", Serum "Processor State", kHs "data" = zip.

## 21. Plugin Alliance AUs crash on an empty preset (v1.22)
SPL Attacker Plus (Sad Boi, now loaded on a real aux) and ADA Flanger: Logic "reported a problem ... unstable".
FL's VST3 state for Plugin Alliance is a Brainworx "BXCk" block (not JUCE "VC2!"), so no settings could be given and
the AU got an empty preset. Guard: every "Plugin Alliance:" AU is on the built-in never-auto-load list unless real
settings are copied (VST2 chunk on a JUCE-detected AU). Resolved in v1.23 (see 22): BXCk settings are now copied, so
Plugin Alliance AUs load whenever FL has a BXCk/Efct block; the skip list still applies to the rest.

## 22. Settings copied for 9 more brands (v1.23, structurally verified - needs Logic verification by ear)
All rules in fl-logic-tests/settings_rules.py, each gated on AU manufacturer/name AND the exact FL data layout;
no rule -> default settings (as before). Learned by comparing FL data with Traven's Logic saves (+ CAP-PA-ST capture):
- Plugin Alliance (Brainworx framework, incl. SPL): AU key "data" = FL VST3 "BXCk" -> "Efct" payload ("Pmtr" ...).
  bx_digital V3: same 2,540-byte layout/tags in FL and Logic, only values differ. Only for "Plugin Alliance:" AUs.
  With real settings these AUs now load (fixes the KNOWN-BUGS 21 skip); without them they stay skipped.
- Soundtoys: AU string key "soundtoys-data" = FL's VST2 text "WIDGET = <name>; VERSION = 4; ... PRESET =...;"
  (CR -> LF). Gated on WIDGET == AU name and VERSION = 4 (PanMan capture; FL 5.0.1 -> AU 5.5.5).
- UAD legacy (!UAD): AU "data" = UBJSON "uapw" document whose plugin_state_payload IS FL's VST2 bank chunk
  (1176LN 1,780 bytes, VOG 332 bytes identical layout); alternate_state = program 0. Writer reproduces all 11 Logic UAD
  documents byte-for-byte. Gated on bank layout (12-byte header, equal-size programs); BAX EQ (Brainworx "BXBa") and
  EMT 140/250 (variable programs) stay default. processing_mode "UAD2" as in Traven's saves.
- Eventide: AU "jucePluginState" = JSON from FL's JUCE VST3 "VstW"+FBCh bank (JUCEPrivateData tail stripped);
  fxID must equal AU subtype (H94d, InF2).
- Arturia (Analog Lab V): AU "Controller State" = FL VST3 component state (boost text archive, FL 5.4.5 -> AU 5.12).
- Roland ZENOLOGY: AU "jp.co.roland.ZENOLOGY.data" = FL component state minus its 4-byte size ((address, value)
  pairs; FL's 19,556 addresses are all present in the newer AU's 20,403).
- Native Instruments Kontakt: AU "vstdata" = FL VST2 chunk (NI "hsin" container, same container version 1.7.14);
  FL had Kontakt 6.7, Mac has Kontakt 8 only -> cross-version, check first.
Still default (capture needed): Kilohearts (FL old binary vs AU zip/JSON - translator unknown), FabFilter across versions
(Pro-Q 3 FFBS = 358 floats, Pro-Q 4 = 600 floats; band mapping not derived), Cableguys/SIR/Listento in this inventory
(JUCE flag missing in the old inventory; real app scan flags them), UAD BAX/EMT, Softube native (not installed; FL's
Tube-Tech maps to UAD's AU - different plugin, left default), Spectrasonics Keyscape (not installed as AU), Serum 2 (no FL
sample). Sad Boi: 33 -> 57 plugins with settings.

## 23. Real buses silently missing in the Mac app (v1.20-v1.23) - FIXED v1.24
Symptom (Sad Boi, user, 2026-11-02): no Aux/bus tracks in Logic; every vocal track carried its bus and FX-return
plugins (reverbs, Instant Flanger 100% wet on dry vocals), so the mix sounded wrong. Cause: the CI build copied only
fixtures/logic-11.0.1-donors-2026-10-30 into the app; bus_writer needs fixtures/logic-11-routing-captures-2026-11-02/
routing-donors.bin, so write_buses raised FileNotFoundError and the converter fell back to the stand-in. The cloud test
copy had the file, so local runs looked correct. Fix: CI copies both fixture folders and fails the build if
routing-donors.bin is missing; the Conversion Report now prints "REAL BUSES FAILED - ... <reason>" whenever the
fallback is used. Lesson: any new data file used at runtime must be added to the CI stage step, and fallbacks must say
so in the user-facing report, not only in conversion-checks.json.

## 24. Instrument's own insert made into an unnamed bus - FIXED v1.25
Symptom (Sad Boi): Keyscape/Analog Lab/ElectraX tracks output to auxes called "Insert 10/11/12". Cause: one FL channel
split into several Logic tracks ("Keyscape", "Keyscape #2", ...) counted as several feeders, so the insert looked like a
bus. Rule (user): an insert fed by ONE source is that source's own channel strip (plugins on the track, track outputs
where the insert went); a bus = fed by 2+ different sources, or fed by another insert, or named "...bus". Feeders are
now de-duplicated by name without the " #N" suffix. Sad Boi: 31 -> 27 auxes.

## 25. Buses only visible in the mixer - v1.26 adds arrange tracks for them
User wants every bus as a named track in the arrange window. Capture CAP-L8 (CAP-L5 + Mixer > Aux 1 > Create Track):
Logic adds ONE 93-byte karT record after the track list's karT run; +0x2c u32 = the aux's ivnE object id, +0x3c =
new 16-byte track uuid; +0x4c/+0x4f bits 0x20/0x40 = selected (cleared). Other diffs were UI state (selection, scroll).
bus_writer now appends one such track per aux (FL2LOGIC_NO_BUS_TRACKS=1 turns it off). Verify in Logic: tracks show
with the bus names and play/record nothing; summing stacks (folders) still to do.
v1.27: v1.26 wrote the bus karTs after the LAST run of 93-byte karTs, which belongs to another sequence; Logic showed
nothing. The arrange list is the FIRST unbroken run (Sad Boi: 25 tracks, then 27 buses -> 52).

## 26. "Do you still dmin": blocked on a 7 ms render length difference - FIXED v1.27
A 0.5 s clip rendered 321 frames long (1.4 % ratio, 0.007 s) and the bounded-alignment guard refused (ratio > 0.1 %).
Now: pad/truncate allowed when the difference is <= 10 ms at any length, or <= 50 ms when the ratio is <= 0.1 %.

## 27. More plugin settings + master chain - v1.28 (Do you still dmin, 2026-11-04: 18 of 93 loaded at defaults)
- UAD VST3 (FL names "uaudio_*", vendor "Universal Audio (UADx)"): the VST3 component state IS the UBJSON preset
  document {preset_dirty, preset_name, preset_uid, plugin_state_payload} + JUCE private-data tail. The UAD AU (!UAD)
  keeps the same document as "data" (what the legacy translator builds) -> copied as is (rule "uad-vst3").
- Acustica (Acqua) VST3 = JUCE; older builds write the VST3 bank header without the "CcnK" magic (FBCh at +16,
  fxID +32, size +172). Mac AUs are JUCE with a newer id (BM03 -> BM06, FM03 -> FM06): same 2-letter prefix allowed
  for manufacturer Acst only.
- Waves VST3 "Renaissance Vox/Bass/..." == AU "RVox/RBass/..." (matcher alias).
- FL Master (insert 0) chain -> Logic Stereo Out ("Output 1-2" OCuA, type 0x4c). Monitoring plugins on the master
  (SoundID, Listento, meters, ScaleFinder, Auto-Key) are left off on purpose and say so.
- Report now says WHY an installed plugin was not loaded: unused template insert / monitoring / other version.
- Still default: FabFilter saved by older FL as plain VST2 parameter lists (no FFBS block; FFBS stores real units,
  not 0..1 values - needs a per-plugin mapping), Slate VMR (XML package; needs a Logic capture), Softube Tube-Tech
  -> UAD Tube-Tech (different maker), Kilohearts, cross-version FabFilter.
## 28. App: Start while a batch runs now adds to it ("Queued"); setting "Copy my FL plugin settings" (on/off).

## 29. "Do you still dmin" crashes Logic on open - Acustica AUs - v1.29 stops auto-loading them
Crash reports 2026-11-04 20:42 (v1.27, Acustica at DEFAULT settings) and 21:20 (v1.28, with FL settings): the AU host
process (AUHostingServiceXPC_arrow) segfaults inside AcquaC3Vstgui410x64_arm CorePrcs::setpg -> ldpdm -> ldpsm ->
CoreFsys::rpais/damgs -> fileno(NULL) (a data/preset file it opens is NULL); Logic then aborts in
MAAEAudioUnit::AudioComponentInvalidationObserver. Plugins: BLACK x64, FIRETHECLIP x64, CORALBAXTER x64 (all
"NUW x64" Nebula wrappers). Not caused by our settings (crashed at defaults too). Unknown yet: do these AUs work in a
fresh Logic project at all (Aquarius data / TEMP folder / sandbox)? v1.29: Acustica AUs are never auto-loaded and the
report says why. LESSON: a plugin that crashes the host takes the whole project with it - when a crash report names a
plugin, skip that maker until it is checked on a new track.

## 30. Automation, stage 1: FL mixer volume/pan -> Logic - v1.30
automation_writer.py (layout in its docstring, from CAP-L4 -> CAP-L5). Every mixer object (ivnE) has an
"Automation" qeSM (env id at +0x10e) + karT + qSvE trio; events (16 bytes, ctl 7 volume / 10 pan, position
38400 + ticks@960) go in the qSvE (u16 byte count at +0x1c, end marker f1 00 00 00 ff ff ff 3f). Logic also flips
qeSM +0xbd/+0xc1/+0xee/+0x102, adds an 88-byte vEuA lane after the ivnE and a gnoS class-0x17 entry.
check_against_capture() rebuilds CAP-L5 from CAP-L4: only uuids, selection and edit counters differ.
Source: DawVert Points with Target "group__fxrack_N__param__vol|pan" (vol value = fader/12800 -> 40 log10 dB).
Goes to the aux of insert N, or to the tracks whose own strip insert N is. Sad Boi: Verb 4 volume ride (bars 65-100).
Not yet: channel-rack volume/pan automation, plugin-knob automation, curve shapes (points are linear), offset for
instrument tracks whose fader also carries the channel volume. Off switch: FL2LOGIC_NO_AUTOMATION=1.

## 31. FL slot mix knob / slot on-off ignored - FIXED v1.30
User heard ~20 dB of compression on CLA-76s: FL had them at 4-11 % wet (Do you still: Snare/Hat/Open Hat) and
Logic plays plugins at 100 %. FL keeps per slot fx/<m>/slot/<s>/wet (12800 = 100 %) and /on. Now: slot OFF or wet 0 %
-> not loaded (report says why); partial wet -> loaded + "FL MIX KNOB n%" note in the report. Sad Boi: Instant
Flanger 37 % on Verb 4, ValhallaSupermassive 2 % on Insert 71 - explains "the flanger sounds wrong".

## 32. UAD Dangerous BAX EQ Mix loaded at defaults - rule added (in the next build)
FL's VST2 chunk for UAD's Brainworx-made plugins is a Brainworx bank ("BXBa", u32 BE size, 32 "Prog" blocks with
Name + Data = "Pmtr" parameter block), not UAD's own bank layout, so the UAD rule skipped it. Now wrapped in the same
uapw document (payload = the VST2 chunk, as for UAD's own plugins). UNVERIFIED in Logic - check BAX EQ Mix in Sad Boi
(mixer 1 slot 8). Fallback if the UAD AU ignores it: load the Plugin Alliance AU with the program's Pmtr block.
Still open: Softube Tube-Tech (VST2 = plain parameter list, VST3 = 137-byte Softube state) -> UAD Tube-Tech: needs
one capture of each with the same knob settings; FabFilter plain parameter lists -> FFBS (needs per-plugin value
mapping, learned from one calibration save per plugin).

## 33. Report hard to read - SUMMARY section added (next build)
Conversion Report now starts with a SUMMARY: plugins loaded (with FL settings / default, which ones at default),
not loaded by reason (instrument not used in the Playlist, switched off, 0% mix, unused template insert, monitoring,
Acustica, skip list, other version), not installed (top names), TO FIX BY HAND (FL mix knob < 100%), buses + extra
sends to add, automation converted / not, missing samples. Instruments whose channel has no Logic track (MIDI not
used in the Playlist - e.g. Sad Boi's Analog Lab V and Arcade, which play as rendered audio) now say so instead of
a bare "OK". Legend fixed: LOADED is not "default settings" - each line says which.

## 34. Channel-rack volume/pan automation, and no automation at all in songs without buses - v1.31 (structurally verified - needs Logic verification by ear)
Two gaps: (a) FL channel-rack volume/pan automation clips were listed as "not converted"; (b) the automation step sat
inside `if bus_plan and bus_info`, so a song with NO FL buses got no automation at all (not even insert volume).
Now: the automation step runs after the bus step whether or not buses exist (guard: test_automation_runs_without_buses).
Channel lanes (DawVert target `track__<id>__param__vol|pan`) go to the Logic strip with the track's name.
Volume value = FL knob 0..1, gain = knob**1.5 (DawVert's own static: imported.dawproject Volume = knob**1.5, e.g.
0.78125 -> 0.6905 -> -3.2 dB). Logic dB(t) = strip fader dB + 30 log10(v(t) / v_static): right for instrument tracks
(channel volume on the fader) and for audio tracks (channel volume baked into the audio, fader 0 dB) alike. An
instrument's own insert volume on the same strip is now RELATIVE too (40 log10(v/v_static)) and adds in dB with the
channel lane at every point of either lane (closes "offset for instrument tracks" from 30). Pan 0..1 -> byte 0..127
(0.5 -> 64). One pan curve per strip (channel pan + insert pan don't add): the second is listed as not converted.
Report: new AUTOMATION section (was under BUSES). Proof: generated FL 25 test project (ML Studio os-flp, one sampler
channel, volume 100% -> 25% -> 100%, pan C -> L -> C over 16 beats): Logic events 74 -> 32 -> 74 (ctl 7) and
64 -> 0 -> 64 (ctl 10), qeSM flags set as in CAP-L5. Guards: tests/test_automation_channel.py.
Limitation: Logic's fader is post-plugin, FL channel volume is pre-insert - a compressor on that track hears a
different level change than in FL. Same as static channel volume on instrument tracks (19).

## 35. FL Studio 2026 (FL 26) playlist read wrong - parser fixed, still blocked by the version guard (by design)
FL 26 writes 88-byte playlist clip records (FL 24.2-25: 80; source: ML Studio os-flp `CLIP_LEN`, spec flp/layouts.md).
DawVert's record_size returned 80 for every version >= 25 -> "Playlist event size ... not divisible by 80".
record_size now returns 88 for >= 26 and the extra 8 bytes are kept (fl26_extension). The converter's
source-repair guard still blocks FL 26 ("outside the source-repair versions currently validated") - lift it only
after a real FL 2026 project from Traven converts correctly. Guard: test_fl26_playlist_records_are_88_bytes.
Also: a channel saved without envelope/LFO events (FL writes 5) no longer crashes DawVert (IndexError env_lfo[1]):
missing ones get FL's defaults.

## 36. Plugin-knob automation - stage 1: identified and reported (Logic writing needs capture CAP-L9)
`plugin_knob_lanes()` reads every FL plugin-knob lane (DawVert `plugin__<id>__param__ext_param_<n>`) with the plugin
name, format, FL's parameter number (VST2 index / VST3 parameter id), parameter name and strip. The report lists
them one per line. To WRITE them into Logic we need the event layout of AU parameter automation:
CAP-L9 recipe for Traven (5 minutes, Logic 11): open CAP-L0 from ~/Music/Logic/_captures, put Channel EQ (Logic's
own) on track "Vox A", press A, choose the lane "Channel EQ > Band 1 Frequency" (any one parameter), draw 2 points
(bar 1 and bar 3, different values), File > Save As "CAP-L9". Then a second one, CAP-L10: same but with a
third-party AU (FabFilter Pro-Q 3 Band 1 Frequency). Diff vs CAP-L0 gives the parameter field in the qSvE event.
Then: map FL parameter number -> AU parameter id by NAME (load the AU, read its parameter list; cache per plugin
version) and rescale 0..1.
Captures made 2026-11-18 (by Claude on Traven's Mac, Logic 11, originals untouched): CAP-L9 = CAP-L4 + Channel EQ
on Vox A (slot 1); CAP-L10 = CAP-L9 + Channel EQ "Master Gain" automation (+4.3 dB, Mix > Create Track Automation >
2 points for visible parameter). Both in fixtures/. First read of the diff: the strip's automation qSvE gets
16-byte events `51 00 00 80 | u32 position (0x95ff, 0x9600 = bar 1) | 4 bytes value b9 87 e0 4a | 20 00 00 00`
(type 0x51 = plugin parameter vs 0x50 = volume/pan; byte 0x20 = parameter/slot id - to confirm), plus an 88-byte
vEuA lane after the ivnE (as for volume). Still needed: a capture with two DIFFERENT values (value encoding) and one
on a third-party AU (Pro-Q 3; its slot menu needs a click Claude can't make in the background - Traven to add it,
1 minute).
CAP-L11 = CAP-L9 + FabFilter Pro-Q 3 (stereo AU) in slot 2 of Vox A (inserted by Traven); CAP-L12 = CAP-L11 + Pro-Q 3
"Output Level" automation (+1.07 dB). Decoded (L9->L10 and L11->L12 agree):
  plugin-parameter automation event (16 bytes, in the strip's own automation qSvE, sorted by position):
    +0  u8  0x50 + insert slot (0x51 = slot 1 Channel EQ, 0x52 = slot 2 Pro-Q 3; 0x50 = the strip = volume/pan)
    +3  u8  0x80 (plugin parameter flag)
    +4  u32 position (38400 = bar 1; Logic also writes a point one tick before, 0x95ff)
    +8  u32 value - hypothesis: normalized 0..1 x 2^31 (Channel EQ Gain +4.3 dB -> 0.585 vs (4.3+24)/48 = 0.590;
            Pro-Q 3 Output +1.07 -> 0.511 vs (1.07+36)/72 = 0.515). CONFIRM with a capture holding two different values.
    +12 u32 AU parameter id (Channel EQ Master Gain = 32, Pro-Q 3 Output Level = 315)
  plus an 88-byte vEuA lane after the strip's ivnE carrying the same type byte (+0x0e) and parameter id (+0x14).
Next: FL parameter index -> AU parameter id map per plugin (by name, from the AU's parameter list on Traven's Mac),
then write_automation() for type 0x50+slot events.

## 37. Gain plug-ins used as gain stages were lost: mvMeter2 PreGain - FIXED v1.32 (needs Logic verification by ear)
Traven (Sad Boi, v1.31): "Analog Lab, ElectraX and the lead vocal don't have the right gain - I can't hear Analog Lab
and ElectraX". Cause: TBProAudio mvMeter2 is a meter AND a gain stage ("PreGain Left/Right", up to +25 dB) and the
converter skipped it as monitoring. Sad Boi: Insert 11 (Analog Lab render) +24.9 dB, 25 (HH) +18.4, 12 (ElectraX)
+12.7, 18 (Rim) +12.0, 51 (ooo ahh) +11.1, 50 (Ad lib) +6.6, 49 (Lead) +6.2, 36 (808) -7.8. The FL renders
themselves are quiet (Analog Lab V.wav peaks -33.8 dBFS): FL's level comes from that PreGain.
Now: guarded_source_adapter reads every insert's slot states in order; mvMeter2 PreGain (state = PresetXMLTree text,
L/R averaged, slot mix knob honoured, switched-off slots ignored) BEFORE the first other plug-in = pre-plug-in gain,
baked into the audio like clip gain and channel volume (19); AFTER another plug-in = with the insert level on the
fader (approximation, reported). Instrument (MIDI) tracks get it on the fader. A boost that would clip the 24-bit
working audio moves to the track fader, the same amount for every clip of that track. Report: GAIN STAGES section.
Also: FL sampler "Normalize" (event 215 byte 80) is now applied (1 / whole-file peak) - Sad Boi "HH 17 #2".
Guards: test_mvmeter2_pregain_is_read_from_the_fl_state. Still open: Fruity Balance / Fruity Gain / other gain
plug-ins, sampler Amp (event 74), instrument-channel volume law (needs a measurement).

## 38. Audio clip channel volume used the raw knob - FIXED v1.32
FL plays an audio clip at the DEFAULT channel volume (78.125 %) at unity; the level curve is (11^x - 1)/10 relative
to the default (ML Studio os-dsp level.rs, measured: `audio_clip_level_cancels_the_default_channel`). The converter
baked the raw knob: every default clip -2.1 dB, low knobs too loud (Cymatics riser at 13.7 %: -17.3 dB instead of
-23.0). Now fl_audio_channel_gain(); channel-volume automation (34) uses the same curve. Guard:
test_fl_audio_channel_volume_law. Faders are unchanged (Traven: the faders are right).

## Open from Traven's v1.32 test (Sad Boi, 2026-11-18) - conversion paused (away from the Apollo; UAD AUs don't load)
- Halftime section missing: plugin-knob automation of HalfTime "Mix level" (2 lanes) + kHs Pitch Shifter "Mix level"
  -> needs plugin-knob automation writing (36).
- Instrumental low-pass sweep missing: OneKnob Filter Stereo on the Pre Master insert (2 lanes) -> same (36).
- Mixer looks messy: Logic lumps the auxes together; strips should follow FL's insert order (FL names/colours,
  summing stacks for groups) so the mixer reads like Traven's FL mixer.
- Package reuse (Traven): on a rerun, take the files from the existing conversion package first; search the drives
  only for what's missing; no numbered duplicate packages.
- Gain plugins (Traven): option to swap mvMeter2-style gain stages for Logic's Gain plugin in the same slot, and name
  them as gain plugins in the report.

## 39. FL slot mix knob / plug-in knob automation lost; automated-in plug-ins not even loaded - FIXED v1.33 (structurally verified; needs Logic verification by ear)
Traven (Sad Boi, v1.32): "Halftime section missing, the low-pass on the instrumental missing". Causes, in order:
(a) DawVert keeps only mixer volume/pan automation; clips on a slot MIX KNOB, a slot on/off or a plug-in knob were
dropped (its slot/plugin target mapping fails) - and so was Delay 2's insert volume. (b) Sad Boi's Halftime (Pre
Master slot 3, Melody Bus), kHs Pitch Shifter (slot 4) and the ad-lib Doubler are NOT plug-in knobs: FL automates the
SLOT MIX KNOB from 0 to 100 % - and because the static mix is 0 %, v1.30's rule (31) did not even load them.
(c) The low-pass is a real plug-in knob: OneKnob Filter "Filter" on Pre Master.
Now: fl_automation.py reads every automation clip from the FLP (event 227 target via DawVert's flp_autoloc, event
234 points as beat deltas, playlist pieces with start offset = value / 0.008 beats, muted items skipped, FL holds the
last value between pieces). A slot whose mix is automated up from 0 % is loaded IF the plug-in has its own Mix /
Dry-Wet control (otherwise it would play at 100 % all song - left out and reported). Plug-in lanes
(automation_writer.plugin_lanes / write_automation kind "plugin"): event type 0x4F + au_loader slot, flag 0x80,
value = AU-normalized x 2^31, AU parameter id; a start point one tick before bar 1; the plug-in lane vEuA after the
strip's ivnE (template CAP-L10, type at +0x0e, parameter id at +0x12 - NOT +0x14 as first noted in 36, value at
+0x54); the plug-in's UCuA +0xbb |= 0x10. check_plugin_against_capture rebuilds CAP-L10 / CAP-L12 from CAP-L9 /
CAP-L11: only counters, selection, the plug-in's own saved state and the lane's +0x30 display float differ.
Static FL mix knobs between 0 and 100 % (Instant Flanger 37 %, ValhallaDelay 59 %, Supermassive 2 %) now get a
one-point lane on the plug-in's own Mix control instead of only a report line. Insert volume/pan clips that DawVert
dropped are added from the FLP (fl_lanes extra=).
AU parameter ids: the app asks the AU itself (app/auparams.swift, Universal 2, bundled in bin/, one process per
plug-in with a 25 s timeout; cache ~/Library/Caches/FL2Logic/au-params.json). Matching: slot mix -> a parameter
named Mix / Dry-Wet / Wet / Blend...; plug-in knob -> the AU parameter with the name from FL's clip name
("<plug-in> - [<insert> - ]<parameter>"), exact then unambiguous partial. Renamed clips or name differences are
reported, never guessed.
UNVERIFIED: the value encoding (hypothesis fits both captures within ~1 %) - a Logic save with two DIFFERENT values
on one lane (CAP-L13) settles it; FL's mix law vs the plug-in's own mix law (equal for 0 % / 100 %, Sad Boi's clips
are mostly 0 <-> 100 %). Not yet: slot on/off automation, instrument-channel knobs, pattern-based automation,
point tension (curves are linear). Guards: tests/test_plugin_automation.py.

## 40. Mixer "messy": buses lumped at the end - FIXED v1.33 (structurally verified; needs a look in Logic)
Logic's mixer (Tracks view) follows the arrange track list; v1.27 appended every bus track after all instrument and
audio tracks, so the mixer read tracks...tracks, then every aux. Now mixer_order.order_like_fl() sorts the arrange rows
by FL insert number: a track sits at the insert it plays through (its own insert, or the bus it feeds), the bus right
after its feeders, FL-master tracks first. It reuses daw2logic's track_order reorder (row ordinal +0x12, block +0x10,
audio-region row bytes remapped, arrange-order table + height refreshed). Guard: every audio region must point at the
same Logic channel before and after, else the old order is kept and the report says so. Off switch:
FL2LOGIC_NO_MIXER_ORDER=1. Sad Boi: PRINT, Pre Master, All Vocals, All melody, All Drums, All EFX, Melody Bus, then
the instruments, Drum Bus + its drums, Bass/808 Bus + 808s, the vocal buses, the vocals, the delay/verb returns.
Not yet: FL colours, FL names for the instrument tracks' own inserts, Summing Stacks for FL groups (each needs a capture).
Guard: tests/test_plugin_automation.py::test_mixer_order_follows_fl_inserts.

## 41. Beta build failed under macOS App Translocation — FIXED v1.33c replacement
Beta tester's Cupid project passed source framing and found all 62 media files, then the importer failed before
reading FL geometry with `OSError: [Errno 30] Read-only file system`. DawVert created
`./__config/plugins_external.db` during module import, while `import_fl_for_test.py` had changed its working directory
to the bundled DawVert folder. A quarantined downloaded app runs from macOS App Translocation, whose app bundle is
read-only. The importer now enters a per-conversion `dawvert-runtime` folder beside `imported.dawproject` before
loading any DawVert module; its legacy relative database is therefore created in FL2Logic's writable cache run.
Guard: `tests/test_import_runtime.py::test_dawvert_runtime_is_writable_and_outside_the_app_bundle`.
