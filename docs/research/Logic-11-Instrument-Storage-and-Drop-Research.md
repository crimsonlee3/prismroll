# Logic Pro 11.0.1 instrument storage: research notes (2026-10-30)

Scope: interoperability only. All work was done on **copies** of the donor files. No user files were modified.
Labels: **[VERIFIED]** = shown directly by bytes in donor files or in Apple's shipped files. **[DISASM]** = read from disassembly of Logic 11.0.1 (arm64) or its MAFiles framework, with the address given. **[INFERRED]** = based on symbol or string names only. **[UNVERIFIED]** = a hypothesis that still needs a live test.

Tooling: `qs_dump.py` in this folder (read-only parser; run it with `python3 -I qs_dump.py FILE...`).

---

## 0. Tooling status (updated 2026-11-07)

- Installed: Node 26.13.0 (`~/.local/node`), Temurin JDK 25.0.5 (`~/.local/jdk-25`), Ghidra 12.1.4 (`~/Applications/ghidra_12.1.4_PUBLIC`, arm64 decompiler built from source), rea-agents 6.8.0 registered as MCP server `rea` in `~/.claude.json`.
- A full Ghidra import of Logic's arm64 slice takes about 66 minutes with an 8 GB heap. The 2026-11-07 run then stopped because `checkCanAcceptAudioMidiPatchFile:` exists at two addresses (0x100535fdc and 0x1019c4178), so no snapshot was saved. Next time, pass an address, not a name.
- The findings below were read with plain disassembly instead: `objdump` over each function's range, plus helper scripts in `rea-work/` that label calls. `stubmap.py` maps 29,699 `objc_msgSend$selector` and import stubs to names. `dis.py ADDR…` prints one function with labeled calls and string constants. `xref.py NAME…` finds every caller of a selector or function. `cls.py` resolves class refs.

## 1. Drop handling (.patch / .cst / MIDI on the track area)

### Facts from the bundle
- **[VERIFIED]** Logic's Info.plist claims ownership of these types: `.patch` (`com.apple.mainstage.patches`, role Viewer), `.cst` (`com.apple.logic.channelstripsetting`, Editor), `.pst` (`com.apple.logic.pluginsetting`) and `.mid/.midi/.smf/.kar` (`public.midi-audio`).
- **[VERIFIED]** A `.patch` is a folder containing `data.plist` and `#Root.cst`. The `#Root.cst` in the PR-Test SKY patch is **byte-identical** to the standalone `PR-Test SKY Atlas Bounce.cst`. `data.plist` adds only track-level data: `Channel_name`, `Track_icon` = 4642, `Channel_seqColorIndex` = 9, `Channel_instID` = 88, the sends, `UUID` and `VersionPatches` = 40014.

### Symbol evidence from `Contents/MacOS/Logic Pro X`
All of the following are **[INFERRED]** from method and class names.
- Track-area drops go through `dropFileToArrange:onTrackWithID:atClock:sourcePath:properties:preventLoadInstrument:trackName:iconID:overWriteTrackNameAndIconID:` and `dropFilesAtURLs:onTrackWithID:atClock:payload:error:`. The router seems to be a set of branch handlers: `handleDragOntoNewTrack`, `handleDragOntoExistingMidiTrack`, `handleDragOntoExistingAudioTrack`, `handleDragAudioOntoExistingMidiTrack`, `handleIsAudioOrMidiFile`, plus `checkCanAcceptAudioMidiPatchFile:`. `dragJob:withFile:moreToCome:` suggests that a multi-file drop is processed one file at a time.
- Patch and CST loads go through `_importPatchOrCSTAtURL:intoTrack:usePatchMerging:payload:makeUndo:`, `importPatchAtURL:withCategory:toTrack:seqID:inDocument:options:payload:` and `ChannelSettingsUtilities loadSettingFromURL:…enablePatchMerging:importFlags:…`. So patch merging is a flag on the load call.
- MIDI files go through `addMidiFile:onTrackWithID:atClock:beatCount:key:appleLoopKeyType:isMidiFile:properties:tracksMode:…`. Plain SMF files and **MIDI (green) Apple Loops share this call**; the `isMidiFile` flag tells them apart.
- `addPatchToAppleLoopAtURL:` exists. Logic writes a patch *into* an Apple Loop file.

### What the disassembly shows (2026-11-07)
- **[DISASM 0x100535fdc]** `-[CLgSectionView checkCanAcceptAudioMidiPatchFile:]` accepts a dragged file when any one of these holds:
  - Its type code (from file extension, helper 0x100323530) is `Midi`, `idiM`, `.MID`, `dvc!`, `mpg4`, `M4V `, `MooV`, `MPEG` or `MXF `.
  - Its path ends in `patch`.
  - It conforms to `public.audio` or `public.movie`.

  **`.cst` is not in this list**, so a bare `.cst` drop on the track area is not accepted by this check. Use `.patch` for drag-and-drop. The extension table maps aif/aiff/wav/caf/aac/mp3/m4a/rex/rx2/rcy/sd1 to audio and mid/midi to MIDI.
- **[DISASM 0x1005373c8]** For every file drag update, `-[CLgSectionView dragOperationAndHintsForFileDragUpdateWithSong:…]` fills a `DragOperationAndHintsProviderInputData` with three flags read from the dragged file: **`hasMidiChunk`**, **`hasGenInstChunk`** and `isMovieFile`. These are the Apple Loop chunks below.
- **[DISASM 0x1008d8294, 0x1008d8590]** `process` routes to `handleIsMovieFile` or `handleIsAudioOrMidiFile`. The latter goes to `handleDragOntoExistingTrack` when the track number is at least 1, otherwise to `handleDragOntoNewTrack`. `handleDragOntoNewTrack` asks the loop importer for a `dropType` and only special-cases type 4.
- **[DISASM 0x1008d8ab0]** The hint text on an existing track includes "To keep the original sound, drag to the empty area below the last track". **Dropping a loop below the last track is the route that keeps the loop's own instrument.**
- **[DISASM 0x1005b2a94, 0x1005b31c8]** `-[DfLoopPlusHandler setupTrack:preventLoadInstrument:trackName:iconID:]` works like this:
  - A plain MIDI file goes to `DfSMidiFileHandler` (`initWithDocument:path:targetTrack:trackCreated:`, then `setupTracks`).
  - Otherwise it calls `_initializeGenInstTrack:loadDefaultPatch:`, then **`loadChannelStripOrPatch:`**.
    - That reads the loop's embedded strip with `getAudioFileChannelStrip:`.
    - It applies the strip with `setChaStripWithData:…`.
    - It falls back to the default instrument strip only when the loop has none.
  - **[DISASM 0x1005b1c54]** `extractChannelStrip` returns nothing when `supportCorePatchLoading` (the internal pref `isWurstEnabled`) is on. In that mode the patch chunk is used instead.
- **[DISASM 0x1005b1974]** `extractMidiChunk` reads the loop's MIDI with `getAudioFileMidiChunk:…`, writes it to `/tmp/<loop name>.mid` and imports that file.
- **[DISASM 0x1003fb674]** Logic's own Apple Loop export bounces the audio, then appends, in order:
  1. the MIDI chunk
  2. the EvSeq chunk
  3. the channel strip
  4. the patch
  5. transients
  6. GenInst data
  7. sequencer data
  8. tags
  9. generic model

  So one exported loop file carries audio, MIDI and the full instrument.

### Can one drop carry both a patch and MIDI?
- **[VERIFIED LIVE, 2026-11-07, Logic 11.0.1]** Yes. A CAF built by `loopplus_make.py` was dragged from Logic's All Files browser into the empty arrange area below the last track. It created **one software-instrument track with the embedded channel strip and a green MIDI region holding the file's notes**:
  - With the PR-Test SKY strip as `CHSV`: a track named "PR-Test SKY Atlas Bounce", instrument **SKY Keys**, strip setting "PR-Test S…", and the 4 notes C-E-G-C in the Piano Roll.
  - With the PR-Test QS C4 sine strip: a **Quick Sampler** track with **QS-test-C4-sine.wav loaded** (Classic mode, root key C3 = MIDI 60, fine −1) and the same 4 notes.
  - **The `trns` chunk is required.** The first build had no `trns`. Logic drew it green while dragging, but the drop made a plain **audio** track with a silent audio region. Adding a sixteenth-note `trns` grid fixed it. Everything else was unchanged: 16-bit PCM audio, `CHSV` rather than `CHST`, no `genI`/`PTCH`/`Sequ`.
  - Controls: Apple's "80s Dance Bass Synth 06" (CHST + midi) made an Alchemy instrument track with MIDI. "Arpeggiated Piano 01" made a Session Player track.
  - Dropping a loop on the empty track-header area instead offers "Create New Track using: Quick Sampler / Drum Machine Designer / Sampler…", which treats the file as plain audio. **Drop in the arrange area.**
  - Side effect: Logic asked to change the project sample rate when it differed (44.1 kHz file into a 48 kHz project). The converter should write the loop at the project's rate.
- **[DISASM + VERIFIED in shipped files]** Yes, through an **Apple Loop file** (CAF or AIFF) with a MIDI chunk plus an embedded channel strip and/or patch chunk. This is the "green loop" format, documented in section 4. Two test files are in `tests/` (see `tests/TESTING.md`, part 2).
- **[UNVERIFIED]** Dropping a `.patch` and a `.mid` together in one multi-file drag. Not needed if the loop route works.

## 2. Quick Sampler state layout

### Container (the UCuA block in ProjectData or a .cst)
**[VERIFIED]** in all four donors.
- Header: `"UCuA"` followed by little-endian u16 fields: `2, 0x0e, 0, 0x24 (header size 36), 0, owner, 0, kind, 0, 2, 0, 2`, then a **u32 payload length at +0x1C**. The next block starts at `start + 36 + length` (checked on every block).
- `kind`: **2 = plugin state**, **6 = name of the loaded .cst**, 7/8/9/10 = NSKeyedArchiver bplists (UI and smart-control data, not decoded). `owner` is 0 in a .cst and 7 or 8 in the projects (it looks like the channel object).
- A kind-2 payload starts with u32 `0x128`, a sub-header, a **preset-name field** (`#default.pst` in the empty project, `PR-Test QS C4 sine.pst` in the loaded one), `Q-Sampler` / `MELC` / `TRRP` tags, and then the **plugin blob**.

### The plugin blob equals the .pst file
**[VERIFIED]**
- The blob is: u32 total length, u32 `0x00010002`, u32 flags, `"MELCPMASTRRP"`, then the body.
- In the loaded project the blob is 5937 bytes; the .pst is 5972. They are **byte-identical except for the sample folder path and the file bookmark** (the diff ranges fall only in the sample chunk path and in chunk 0x0b). **For the converter, writing QS state means writing a .pst-format blob into the kind-2 UCuA block and updating the u32 lengths.**
- In the **empty** QS the flags are `0x86`, and the body is only a list of `(u32 param id, s32 value)` pairs starting at blob offset 0x58 (about 133 pairs, then zero padding). It has no zone or sample chunks.
- In the **loaded** QS the flags are `0`, and the body is an **EXS-style chunk stream**.

### EXS-style chunk stream
**[VERIFIED]** structure. Each chunk has an 84-byte header: `u32 sig (0x0K000101, K = kind)`, `u32 payload size`, `u32 id`, `u32 flags`, `"TBOS"`, `char name[64]`.

| K | kind | contents in the loaded donor |
|---|------|-------------------------------|
| 0 | instrument | 88 bytes |
| 1 | zone ×5 | `Classic Zone`, `OneShot Zone`, `Slicer Zone`, `History zone (QS-test-C4-sine.wav)`, `1.QS-test-C4-sine` (a slice) |
| 2 | group ×4 | `OneShot`, `Classic`, `Slicer`, `History` (in that order, so they are indices 0–3) |
| 3 | sample | frames 72000, rate 48000, 16-bit, 1 ch, `WAVE`, file size 158154, folder at +0x50 (256 bytes), filename at +0x150 (256 bytes) |
| 4 | params | `Default Param` |
| 0x0A | view state | bplist with `viewStartSample` / `viewEndSample` |
| 0x0B | bookmark | bplist with `CFileRef_Bookmark`, `CFileRef_URL`, `CSFPS_FileIndex` |

**Zone record** (148-byte payload). Offsets follow the public EXS24 zone layout:
- +0 options
- **+1 root key**
- +2 fine tune (s8)
- +3 pan
- +4 volume
- +6/+7 key low/high
- +9/+10 velocity low/high
- +12 u32 sample start
- +16 sample end
- +20 loop start
- +24 loop end
- +28 loop crossfade
- **+0x58 s32 group index**
- **+0x5C s32 sample index**

What the donors confirm:
- **[VERIFIED]** Group index: each mode zone points at its own group (Classic→1, OneShot→0, Slicer→2, History→3) and the slice zone points at Slicer.
- **[VERIFIED]** Sample end = 71999 = frames − 1. The sample index is 0, and only one sample exists.
- **[VERIFIED]** Root key = 60 in every mode zone. The params chunk agrees (see below).
- **[UNVERIFIED]** Loop points 19856–20645 with crossfade 16 look like QS's auto-detected loop. Fine tune = −1 is probably auto pitch detection.

**Playback mode.** Quick Sampler keeps **one zone and one group per mode at the same time** (Classic, One Shot, Slicer, and History, which appears to be recorder/history). The zone option byte differs by mode: Classic 0x00, OneShot 0x01, Slicer 0x18, History 0x08; the slice zone is 0x01. **[UNVERIFIED]** which parameter selects the active mode.

**Params chunk.** A u32 count (100), then 100 u8 parameter ids, then 100 s16 values, then `(u16 id, s16 value)` pairs for ids ≥ 256. Diffing the empty and loaded parameters gives only these changes:

| id | empty | loaded | meaning |
|----|-------|--------|---------|
| 308 (0x134) | 55 | **60** | **root key [VERIFIED as matching the zone root]** |
| 309 (0x135) | 0 | **−1** | fine tune [matches zone +2; meaning UNVERIFIED] |
| 306 (0x132) | 1 | 0 | **[UNVERIFIED] candidate for playback mode** |
| 200 (0xC8) | absent | 0 | added on load |

Note on naming: Logic's default display calls MIDI note 60 "C3". The donor is named "C4 sine", so check which naming convention the converter uses.

### Sample path
**[VERIFIED]** The sample path is stored **three ways**: the folder and filename strings in the sample chunk, a `CFileRef_Bookmark` blob, and a `CFileRef_URL`. Saving the .cst or .pst rewrites the folder to its own `…/Samples` folder; the project points to `<project>.logicx/Media/Samples`.

**[UNVERIFIED]** Whether Logic resolves a file from the folder and filename alone when the bookmark is missing or stale. This is the key test for the converter: write a blob with the bookmark chunk removed and see whether Logic relinks.

## 3. Next tests (donors that would close the open items)
1. The same sample saved in each mode (Classic, One Shot, Slicer, Recorder) as 4 .pst files. Diffing them pins down the mode parameter (306?) and the zone option bits.
2. The same sample with the root changed to C2, and with the loop turned off, to confirm the field offsets.
3. A .pst with the bookmark chunk removed, loaded in Logic, to test path resolution.
4. A green Apple Loop with the PR-Test SKY patch attached, dropped below the tracks.
5. Done 2026-11-07: see section 1. New test: drop `tests/PR-LoopPlus SKY Atlas.caf` below the last track (section 4).

## 4. Apple Loop "Plus" file format (one file = audio + MIDI + instrument)

**[VERIFIED]** Chunk IDs and CAF UUIDs come from MAFiles' own lookup table, `+[AppleLoopChunkIDHelper cafUUIDChunkIDForChunkID:]` at MAFiles arm64 0x13628. The table was then checked against all 1,731 shipped loops in `/Library/Audio/Apple Loops`. In a CAF, each Logic chunk is a `uuid` chunk (16-byte UUID, then the payload). In an AIFF, the 4-character ID is the chunk tag (the export writes with file type `AIFF`).

| ID | Helper method | CAF uuid | Payload (from shipped green loops) |
|----|---------------|----------|-----------------------------------|
| `basc` | basicTaggingChunkID | 29819273-b5bf-4aef-b78d-62d1ef90bb2c | u32 BE pair count, then `key\0value\0` pairs: beat count, key signature, key type, time signature, category, subcategory, genre, descriptors |
| `trns` | transientChunkID | 0352811b-9d5d-42e1-882d-6af61a6b330c | transients (binary) |
| `CHST` | channelStrip0ChunkID | a7bd1b9d-dc29-4b64-be7e-513f684bdd79 | older GarageBand-style strip (11 GarageBand loops) |
| `CHSU` | channelStrip1ChunkID | bcc51a46-4280-4f5f-aa43-7dbdadac0979 | not seen in shipped loops |
| `CHSV` | channelStrip2ChunkID | 52461c71-6a21-4360-87d8-7493ae78fac8 | **a full channel strip in `.cst` format (starts with `OCuA`)**; 45 Session Player loops |
| `PTCH` | patchChunkID | 1fb1573d-9daa-49b1-b997-b430b75c6b19 | NSKeyedArchiver bplist (patch) |
| `genI` | genInstChunkID | 103e1cd9-e7dc-ef4a-bfc0-0964320c73d3 | keyed archive; sets `hasGenInstChunk` |
| `Sequ` | evSeqChunkID | ef014ace-b31a-4532-88c0-20255dc22ecd | Logic's own event sequence (starts `qSvE`) |
| `StSq` | stepSeqChunkID | 18b9bfbd-15b7-4e54-8d37-d5f927d82aa5 | step sequencer data |
| `adLD` | additionalChunkID | 04072018-1707-2016-0508-198106101980 | keyed archive |
| `geMo` | genericModelChunkID | 26b5790e-2453-4644-ac4e-9d33fef4af5c | generic model |
| `.mid` | midiFileID | (CAF uses the standard `midi` chunk) | **a Standard MIDI File (`MThd…`)** |

- **[VERIFIED]** All 56 shipped loops with a `midi` chunk also carry an instrument: 45 have `CHSV` (OCuA strip), 11 have `CHST`. None of them uses Quick Sampler.
- **[INFERRED]** The minimum for "new track with this instrument and these notes" is probably `desc` + `data` (audio) + `basc` + `midi` + `CHSV`. `genI`/`PTCH`/`Sequ` are extras that Logic writes on export. `loopplus_make.py` writes exactly this minimum, using any `.cst` (third-party AU or Quick Sampler) as the `CHSV` payload.
- **[VERIFIED LIVE]** Minimum that works: `desc` + `basc` + `trns` + `CHSV` + `midi` + `info` + `data` (silent 16-bit PCM). Without `trns`, the file imports as audio.
- **`trns` layout [VERIFIED from shipped loops]:** u32 BE values 0, 0x00010000, divisions (16 for 4 beats), 0, count (divisions+1), then `count` records of (0x00010000, 0, frame), evenly spaced from frame 0 to the loop's last frame.
- **[UNVERIFIED]** Region length and tempo handling with real-length parts (more than 4 beats), and whether the silent audio is ever heard (it shouldn't be: the track is MIDI).
