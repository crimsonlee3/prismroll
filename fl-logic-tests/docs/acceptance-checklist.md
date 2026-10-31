# FL Studio → Logic Acceptance Checklist

**Use this checklist per project/run.** It is designed to prevent structural tests, one-off repair scripts, or copied plug-in metadata from being mistaken for a complete Logic migration. Record paths, counts, hashes, source/Logic versions, and reviewer evidence next to each item.

> **Acceptance levels**
>
> - **Structural package acceptance** — parser/export/package invariants pass and all deviations are documented. This is the maximum claim supported by Linux-side automated checks alone.
> - **Mac runtime acceptance** — a reviewer has opened, checked, auditioned, saved, and reopened the generated project in the target Logic/macOS environment.
> - **Full migration acceptance** — Mac runtime acceptance plus required plug-in loading and all project-specific critical audio/MIDI/tempo requirements have passed. Unsupported items must be explicitly accepted as limitations, never silently omitted.

The current packages have structural evidence only; **no macOS opening/playback validation is recorded**. The implemented default runner and its automated release gates are described in [guarded-pipeline.md](guarded-pipeline.md). Keep using this checklist for the runtime evidence automation cannot supply.

## 1. Gate policy

| Result | Treat as | Required action |
|---|---|---|
| Unsafe ZIP member, source symlink, archive expansion limit exceeded, ambiguous/missing selected FLP | **Fail** | Stop before extraction/conversion. Stage a safe real copy or select the FLP explicitly. |
| Source inventory/hash mismatch, changed source original, missing expected native ProjectData, invalid ZIP, non-round-tripping ProjectData | **Fail** | Stop distribution; regenerate from a fresh staged source and investigate. |
| Parsed Playlist misalignment, unexpected record stride/version, absent expected regions/notes, placement/count mismatch versus derived source truth | **Fail** | Do not patch silently. Preserve the source evidence, add/revise a regression, and either implement a general fix or label a fixture recipe. |
| Supported, installed, explicitly mapped source plug-in does not instantiate in the required Logic slot | **Fail full migration acceptance** | It is a converter failure. Do not reclassify it as a tolerable missing plug-in. |
| Missing active audio/sample reference | **Fail, including partial mode** | Collect the absent assets; do not synthesize a silent placeholder or publish an audio-complete result. |
| Missing unused media, approved approximate audio, unsupported optional feature, unresolved routing/control or pending Mac check | **Warn + explicit limitation** | Name the object and impact; preserve original data; obtain reviewer disposition/audition where material. Mandatory plugin/sampler capability gaps require explicit partial mode and remain unfinished. |
| A plug-in identity/raw state was copied, or a `.aupreset` sidecar exists | **Information only** | Do **not** mark the plug-in instantiated or settings restored. |

## 2. Intake and source-preservation checklist

- [ ] Record project name, copied input path, FL Studio version, source platform, source BPM/tempo map, PPQ, and time signature.
- [ ] Record target macOS version, Logic Pro version, and each required plug-in/AU version when runtime testing will occur.
- [ ] Work from a **copy** of the supplied FLP/project folder/ZIP; never modify the supplied original.
- [ ] Create a SHA-256 inventory of every staged source file before conversion. Retain the inventory with the run.
- [ ] If the input is a ZIP, reject absolute paths, `..` traversal, drive/colon paths, symlinks, excessive member count, and excessive expanded size. The prior runner implements these checks at `test_fl_project.py:33-62`.
- [ ] If the project has multiple FLPs, explicitly identify the selected relative FLP path; do not choose arbitrarily.
- [ ] Scan channel/sample references and produce a **missing-media list**. Missing media is never reconstructed from note data.
- [ ] Preserve the original FLP, original source folder, and when relevant raw FL wrapper state in the deliverable recovery area; hash-compare retained files with staged originals. Prior example: `build_uploaded_tests.py:239-260`.

**Gate:** Any source mutation, hash mismatch, unsafe archive member, malformed/unselected FLP, or unrecorded missing media is a **fail**.

## 3. FLP parser and Playlist geometry checklist

- [ ] Confirm the FL major/minor version used to choose Playlist event-233 record stride:
  - **32 bytes** before FL 21;
  - **60 bytes** for FL 21+;
  - **80 bytes** for FL 25 (the extra 20 bytes must be preserved until understood).
  Source: `DawVert/objects/file_proj/_flp/arrangement.py:32-47`.
- [ ] For FL 25, confirm header event 172 is treated as a 3-byte value **only** at exact prefix `ac 01 01 00 c0`; ordinary later event-172 values must not receive this override. Source: `DawVert/objects/file_proj/proj_flp.py:477-490`.
- [ ] Confirm audio Playlist offsets are read as float-encoded fields and pattern offsets as integer fields; keep raw/source evidence for any unusual offset/cut values. Source: `DawVert/objects/file_proj/_flp/arrangement.py:49-79`.
- [ ] Build a per-project source geometry inventory: Playlist item type, source channel/pattern, start, duration, `startoffset`, `endoffset`, flags, track, repeats, muted state, and source path.
- [ ] Compare expected raw Playlist placements with intermediate/output placements. In particular, check repeated audio items and repeated pattern instances individually—do not assume a merged loop represents every placement.
- [ ] When a repair derives a special conversion (for example, Bigglockz’s raw offset `/8` observation), label it **fixture-specific** until it becomes a reusable importer implementation and regression.
- [ ] For nested audio, verify `Clip/Clips/.../Lanes/Warps` paths; for groups, verify audio child tracks are loaded. Existing structural regressions: `daw2logic/tests/test_fl_migration.py:13-42`, `daw2logic/tests/test_audio_warp.py:39-86`.

**Gate:** Misaligned parser data, unspecified stride/version behavior, or missing/incorrect source placements is a **fail**. An unknown FL 25 extension field is a **warn** only if retained verbatim and its unimplemented semantics are recorded.

## 4. Tempo, audio placement, cuts, warps, and WAV compatibility

- [ ] Derive expected audio start/duration in beats from the **source project BPM/tempo map**, not a fixed 120-BPM assumption.
- [ ] Compare each source audio placement’s timeline start/duration and cut against the generated region/working asset. Audit parent/leaf bounds separately for nested warp clips.
- [ ] Verify `playStart` is mapped through warp points to the expected content-time range; the test helper covers interpolation at `daw2logic/tests/test_audio_warp.py:21-37`.
- [ ] For a non-stretched trim, verify the derived WAV contains exactly the expected source PCM sample range and that the original source remains unchanged. Prior regression: `daw2logic/tests/test_fl_migration.py:45-61`.
- [ ] For stretched audio, mark whether the output is pass-through, cropped, resampled, or another derived working file; record algorithm, source range, target frames, sample rate, channel count, pitch/gain changes, and output filename.
- [ ] Do **not** claim FL Auto/elastique equivalence from a derived WAV. Present current resampling/Rubber Band approaches as approximations and audition affected material.
- [ ] Preserve original WAVs byte-for-byte. When float WAV or another incompatible/unsupported source encoding requires conversion, create a separately named integer-PCM working asset, preserve the original, and record the transformation. Do not silently replace the original.
- [ ] Confirm sample width/rate/channel/frame count of each derived working asset; the existing test suite includes 24-bit PCM resampling coverage (`daw2logic/tests/test_audio_warp.py:139-171`).
- [ ] Explicitly review fades, per-clip gain, transpose/pitch, source mutes, and start/end cuts. Current code warns that some clip controls are not written natively (`daw2logic/daw2logic/parser.py:231-243`).

**Gate:** A source-derived expected placement/cut/frame count mismatch is a **fail**. Missing/unsupported source audio, an approximation, an unimplemented control, or a derived compatibility file is a **warn** requiring a named audit entry and audition plan.

## 5. MIDI and pattern-placement checklist

- [ ] Derive expected MIDI regions and note events from **each** source pattern placement, including repeats and clipped placements.
- [ ] Verify native MIDI region starts and decoded note data: pitch, timing, velocity, duration, and count. The prior structural verifier compares decoded events and placement ticks at `verify_native_tests.py:22-61`.
- [ ] Materialize/verify every valid DAWproject MIDI loop iteration. Existing regression: `daw2logic/tests/test_fl_migration.py:64-71`.
- [ ] Ensure native note duration is at least one tick after rounding. Current conversion applies `max(1, beats_to_note_tick(...))` at `daw2logic/daw2logic/convert.py:187-202`.
- [ ] Separate **ordinary note triggers** from FL slide controls. Do not turn slide-control notes into ordinary MIDI notes just to satisfy a count. Preserve slide controls in source/recovery data and record the missing pitch-bend/portamento translation.
- [ ] Apply source placement crop boundaries before counting/emitting notes. Notes outside the clipped source region must not be used as normal triggers.
- [ ] Validate the native MIDI region length field against source clip duration where a native-level repair is used; this was structurally checked for the Bigglockz fixture (`finalize_bigglockz_test.py:18-37`).
- [ ] Record any MIDI fades, articulations, sampler tuning, envelopes, or expression data that is not represented in native Logic output.

**Gate:** Unexpected placement, note, duration, or crop-boundary mismatch is a **fail**. A deliberately excluded FL slide/control is a **warn** only when preserved and explicitly reported as unsupported—not silently counted or discarded.

## 6. Plug-in identity, AU loading, and sampler checklist

- [ ] Inventory every source generator and effect in original source order: track/mixer, role (instrument/effect), mixer ID, slot, enabled state, vendor, product, source format, VST2/VST3 ID, and raw-state hash/size.
- [ ] For Waves WaveShell, identify the **child plug-in** (`PluginName`/`GenericType`) rather than treating the shell as the product. Existing extraction evidence: `build_uploaded_tests.py:32-59`.
- [ ] Preserve plug-in identity/state metadata even when a native target cannot yet instantiate it; this preserves recovery evidence but does not make it active processing.
- [ ] Maintain an explicit source-product → AU component mapping registry. Verify vendor/product/component/type and distinguish an instrument slot from an audio-FX insert slot.
- [ ] On the target Mac, for each compatible installed mapped AU, verify that Logic automatically instantiates the exact corresponding AU in the required slot. **Default settings are acceptable for the initial loading milestone; manual loading is not.**
- [ ] Verify track/instrument assignment, effect-chain order, enabled/bypass state, and audio/MIDI routing after automatic load.
- [ ] Treat source-state restoration as a separate check: record `settings_restored` independently from `native_au_instantiated`.
- [ ] If no compatible installed AU exists, report the product as unresolved; do not silently replace it with another product. If the AU is compatible/installed/mapped but not instantiated, fail full acceptance.
- [ ] Check FL sampler drums separately: audio files being copied is insufficient. Confirm a Logic sampler/instrument mapping or another explicitly acceptable audible representation for required drum content.

**Current limitation:** non-AU devices have no native Logic slot in the current writer; AU presets are sidecars for manual load, not auto-instantiated (`daw2logic/daw2logic/parser.py:198-212`, `daw2logic/daw2logic/plugins.py:75-100`). The requirements make compatible-AU default loading mandatory and currently unimplemented (`requirements.md:31-53`).

## 7. Structural package checklist

- [ ] Confirm native `Alternatives/000/ProjectData` exists.
- [ ] Parse and serialize ProjectData without byte change before distribution; use this as a structural integrity check, not a playback claim.
- [ ] Confirm the generated archive passes `testzip()` and contains the read-me, audit/report, and expected native project bytes.
- [ ] Compare intermediate-project placement/note expectations to native decoded events and placement ticks; retain the comparison result.
- [ ] For generated/derived audio, compare frame-count/sample-rate expectations with packaged media.
- [ ] Ensure source audit calls out: source versions; missing media; expected/materialized MIDI totals; audio mapping; transformation/approximation status; plug-in identity, `native_au_instantiated`, and `settings_restored`; limitations; and `logic_open_playback_verified`.
- [ ] Label the read-me accurately: **partial/experimental**, **structurally verified**, or **Mac-runtime verified** as applicable. Do not use “complete” until the full acceptance gate is passed.

Reference structural checks: `verify_native_tests.py:1-69`; Bigglockz additional checks: `finalize_bigglockz_test.py:40-68`.

## 8. Mandatory macOS Logic runtime checklist

Complete this section on the actual target Mac; attach screen capture, saved project hash/path, reviewer name/date, and test notes.

- [ ] Open the `.logicx` project in the target Logic Pro version without malformed-project or missing-media surprises beyond the recorded warnings.
- [ ] Confirm the intended project tempo, time signature, tempo changes, and bar alignment against FL/source references.
- [ ] Confirm track order, names, groups, mute/solo state, and intended audio/MIDI placement starts/lengths.
- [ ] Confirm all available media relinks; reconcile every missing-media audit entry.
- [ ] Audition representative starts/ends/cuts, repeated clips, nested/warped clips, tempo-sensitive content, and every derived/approximate audio asset against FL/source references.
- [ ] Confirm ordinary MIDI note timing, length, pitch, velocity, repeated pattern placement, and cropped pattern behavior; verify slides are either translated by an implemented feature or reported as unsupported.
- [ ] Confirm each required compatible AU auto-instantiates in the exact instrument/insert slot and chain order; test a default sound if source-state restoration is not yet in scope.
- [ ] Confirm plugin state behavior separately from loading. If state is not restored, verify the limitation and recovery materials are accurately reported.
- [ ] Confirm required drum/sample content is audibly mapped, not merely copied into the bundle.
- [ ] Save the opened project, close Logic, reopen it, and re-check media, plug-ins, routing, and playback.
- [ ] Set `logic_open_playback_verified: true` **only after** the above evidence is attached; otherwise leave it false.

**Gate:** Without this completed section, the package remains structurally checked only. It cannot be described as Logic opening/playback validated.

## 9. Per-project acceptance record template

Copy this block into the run record or audit notes.

```markdown
### Acceptance record — <project/run identifier>

- Source: <copied input path>; FL version: <version>; source hashes/inventory: <path>
- Target: macOS <version>; Logic <version>; reviewer/date: <name/date>
- Structural result: PASS / FAIL — <links to report, native verifier, ZIP test>
- Source media: <N present>; <N missing>; audit: <path>
- Geometry: BPM/PPQ <values>; audio placements <derived>/<output>; MIDI regions/notes <derived>/<output>
- Derived media: <none or list with source → working asset, format and reason>
- Plug-ins: <product/role/slot>; AU mapping <component>; instantiated <yes/no>; state restored <yes/no>
- Open limitations/warnings: <object-specific list and reviewer disposition>
- Mac open/audition/save-reopen: PASS / FAIL / NOT RUN — <evidence path>
- Final level: Structural package / Mac runtime / Full migration / Rejected
```

## 10. Fixture-count warning

The historical **Bigglockz** source has recorded expectations of **16 WAVs, 18 files, 143 BPM, 48 audio placements, 189 MIDI regions, 2,368 ordinary note triggers, 72 slide controls, and 8 outside-cut notes**. These are **fixture-specific facts**, not global acceptance heuristics. Derive new expected values from every new source project; do not fail a different project merely because it does not match them. Source: `results/Bigglockz-Logic-Test/source-audit.json:3-6,705-710`.
