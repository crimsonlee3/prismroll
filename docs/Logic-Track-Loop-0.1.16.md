# Logic Transfer 0.1.16: one drag = new Logic track with the instrument (AU or Quick Sampler) + MIDI

**Scope:** companion app only (`PrismRoll Logic Transfer.app` 0.1.16). The PrismRoll AU / MIDI FX
components are unchanged, so existing Logic projects that use PrismRoll load exactly as before.

## What the user does

1. In PrismRoll, send an AU channel to Logic as before. The companion opens the AU instrument transfer.
2. Pick the Logic project's sample rate in the companion (default 48 kHz).
3. Drag the top tile, **"New Logic track: this instrument + MIDI"**, into Logic's **arrange area below
   the last track**. Not onto the track-header column, which treats the file as plain audio.

Logic creates one new software-instrument track: the exact AU, its captured state, and the notes as
an editable MIDI region. The two older manual tiles (preset file, MIDI file) are still there.

## How it works

The tile writes a CAF "Apple Loop" to
`~/Library/Application Support/PrismRoll/LogicTracks/<token>/<channel>.caf`, built fresh from the
revalidated `instrument.aupreset` and `notes.mid` on every drag. Logic's own green-loop import path
then does the work: it reads the embedded channel strip and the MIDI chunk. No Logic automation,
no Accessibility, no private API, nothing written into a project.

Code: `MacHelper/Sources/LogicTrackLoop.swift`. Template: `MacHelper/Resources/au-instrument-template.cst`
(a Logic 11.0.1-saved AU instrument strip with a neutral placeholder AU and no plug-in state).

### CAF chunks (in order)

| Chunk | Contents |
|---|---|
| `desc` | 16-bit big-endian stereo PCM at the chosen rate |
| `uuid 29819273-b5bf-4aef-b78d-62d1ef90bb2c` (`basc`) | u32 BE pair count, then `key\0value\0` tags: beat count, key, time signature, category… |
| `uuid 0352811b-9d5d-42e1-882d-6af61a6b330c` (`trns`) | **Required.** u32 BE 0, 0x00010000, divisions, 0, count, then count × (0x00010000, 0, frame): a sixteenth-note grid from 0 to the loop end. Without it Logic imports the file as audio. |
| `uuid 52461c71-6a21-4360-87d8-7493ae78fac8` (`CHSV`) | a channel strip in `.cst` format (`OCuA` + `UCuA` blocks) |
| `midi` | the transfer's Standard MIDI File, unchanged |
| `info`, `data` | comment; silent PCM covering whole 4/4 bars of the MIDI |

Chunk IDs and UUIDs come from `+[AppleLoopChunkIDHelper cafUUIDChunkIDForChunkID:]` in Logic's
MAFiles framework and match all 1,731 Apple Loops shipped with Logic.

### Channel strip: instrument AU block (UCuA kind 2)

| Offset | Field |
|---|---|
| +0x1C u32 | payload length = 0xAC + padded XML length |
| +0x9C | plug-in display name, 12 bytes, NUL padded |
| +0xA8 / +0xAC / +0xB0 u32 LE | manufacturer / type / subtype |
| +0xBC u32 | XML length rounded up to a multiple of 4 |
| +0xD0 | the AU ClassInfo (`.aupreset` dictionary) as an XML plist, zero padded |

The kind-6 block holds the strip's file name, which Logic shows as the new track name; it is set to
the PrismRoll channel name. Rebuilding a Logic-saved SKY Keys strip from its own ClassInfo
reproduces it byte for byte.

## Evidence (Logic Pro 11.0.1, 2026-11-07)

- Disassembly of Logic: `-[DfLoopPlusHandler setupTrack:preventLoadInstrument:…]` loads the loop's
  channel strip (`loadChannelStripOrPatch:` → `getAudioFileChannelStrip:` → `setChaStripWithData:`) and
  `extractMidiChunk` imports the MIDI. Drag hint: "To keep the original sound, drag to the empty area
  below the last track".
- Live drops into a new, unsaved test project created four tracks from real PrismRoll transfers:
  Cymatics Pandora, Scorch 2, Serum 2 (opened with its transferred patch "MVG [PAD] – GLITTERR"),
  UADx Ravel Grand Piano. Earlier: SKY Keys with its strip setting, and Quick Sampler with its sample.
- The companion's Swift output is byte-identical to the Python reference files that produced those
  tracks (`--write-logic-track-file`, four transfers).
- `--self-test` and `--drag-payload-self-test` include `LogicTrackLoop.runSelfTests`.

### Installed end-to-end acceptance (2026-11-09)

- Installed `PrismRoll Logic Transfer.app` 0.1.16 (signature verified) opened the user's real
  `prismroll-au-instrument-transfer` written by the installed PrismRoll (Serum 2, token `89709873…`).
- The top tile was dragged from the companion window into a new, unsaved Logic 11.0.1 project
  (another user project stayed open and untouched). Logic showed a green "Serum 2" loop preview and,
  on drop, created track "Serum 2" with the Serum 2 AU, patch "MVG [PAD] – GLITTERR" and a MIDI region.
- The dropped file is byte-identical to `--write-logic-track-file` output for the same transfer.
- The region lands where it is dropped (Logic's normal loop behaviour), not forced to bar 1.

## Quick Sampler (sample) channels

Sample transfers (schema 1 and 2) get the same top tile, **"New Logic track: Quick Sampler + MIDI"**.
Code: `MacHelper/Sources/QuickSamplerTrackLoop.swift`. Template: `MacHelper/Resources/quick-sampler-template.cst`
(a Logic 11.0.1-saved Quick Sampler strip, scrubbed to a placeholder sample with no path and no bookmark).

- The transfer's WAV is copied byte for byte to
  `~/Library/Application Support/PrismRoll/LogicTracks/<token>/Samples/<channel>.wav`; Quick Sampler
  references that copy. No normalising, rendering or resampling.
- The Quick Sampler blob is the `.pst` format (an EXS-style chunk stream). The writer rewrites the
  sample chunk (frames, rate, bits, channels, file size, folder, file name), all five zones (root key,
  fine 0, sample end, loop points clamped, names), params 308 (root key), 309 (fine, 0) and
  **300 (mode: 0 = Classic, used for PrismRoll "gated"; 1 = One Shot)**, the view-state end sample,
  and adds a fresh macOS bookmark chunk (`CFileRef_Bookmark`, `CFileRef_URL`, `CSFPS_FileIndex`).
- Param 300 comes from the only difference between Logic-saved Classic and One Shot donors.
- Without a bookmark the Swift output is byte-identical to the Python reference (`qs_make_pst.py` +
  `qs_make_patch.py` + `loopplus_make.py`); `--write-sample-track-file` reproduces it.

Live result (Logic 11.0.1, 2026-11-09, Untitled test project, dragged from the companion window):
a 2 s stereo 44.1 kHz tone with root key 69 created a Quick Sampler track "A4 Tone" with the sample
loaded, Root Key A3 (= MIDI 69), Classic mode, no loop, and the MIDI region; the same bundle in
`oneShot` created "A4 OneShot" in ONE SHOT mode.

Known limits: channel gain/pan and Cut Itself are not mapped; the strip's setting name shows
"#default"; Logic references the sample in Application Support until the project's own
consolidate/copy-files settings copy it into the project.

## Not yet proven

- Logic versions other than 11.0.1. The format comes from Logic's own loop format, so it should be
  stable, but re-check after Logic updates.
- AU instruments with sidechain/multi-output setups, and MIDI with several tracks or tempo changes
  (the first tempo event sets the loop tempo).

## Boundary with AGENTS.md

AGENTS.md forbids *inventing* a `.cst`. This route uses a layout read from Logic-saved files and
Logic's binary and proven by live Logic results on the named version, which is the "version-specific
native route" that AGENTS.md asks for. It never automates Logic and never touches an existing project.
