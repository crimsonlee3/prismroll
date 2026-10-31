# Quick Sampler development without direct Mac access

We can build and test the **conversion contract and native project shell** in Linux. We cannot establish that Quick Sampler loads merely by inventing a project folder or putting a WAV inside it. The current work separates those two layers so the eventual native writer can replace the mock without changing source extraction.

## What is implemented

`sampler_plan.py` extracts source-derived sampler requests from a copied FLP and its supplied media tree. Active sample channels carry exact sample identity, numeric MIDI root, pitch/level and source sampler-control metadata. The requested target is Quick Sampler with Optimized import. The plan distinguishes enabled volume-envelope behavior from ordinary full-hit triggering and leaves unsupported behavior visible.

`quick_sampler_mock.py` creates `empty.mock.json` and `loaded.mock.json`. These are **our own application-contract fixtures**, not files that Logic reads as plugin state. The loaded fixture binds each active source channel to a requested sampler configuration and an exact, hash-checked packaged WAV. Mock checks keep `native_instrument_instantiated`, `sample_loaded_in_logic`, `optimization_executed`, `logic_runtime_verified` and `complete_migration` false. Optimized import is requested; Apple's tuning, loudness, trimming and loop analysis are not emulated.

`build_quick_sampler_mock.py` can use an existing source-repaired DAWproject to build a real serialized, MIDI-only `.logicx` shell using the existing native writer. It binds source channels to generated instrument ordinals/environment channels, verifies notes and placements/tempo, and repairs the already-understood native MIDI region lengths. The mock backend then copies assets into that shell without changing `ProjectData`. **That shell still has empty instrument slots and is not a new playable conversion.** It is intentionally named and documented as a development fixture.

The guarded default converter also saves `sampler-plan.json` for attempts that pass its existing preflight. Its strict native-sampler capability gate remains disabled/unimplemented. A strict attempt does not become successful because the plan exists. Mock handling is isolated from the production loading capability.

`inspect_logic_reference.py` is a read-only tool ready for an authentic donor pair. It compares native record hashes, sizes, order and sample/preset assets. It does not guess Audio Unit component codes, slot offsets or sample-reference byte locations, and it never applies a patch from that comparison automatically.

## Run the mock builder

Use the existing conversion workspace, including its pinned DawVert/native-writer checkouts and Python environment. The earlier guardrails kit contains the base setup instructions. Example:

```bash
.venv/bin/python build_quick_sampler_mock.py \
  --flp 'runs/20261018T135925Z-Bigglockz/source-copy/Big glockz/Big Glockz.flp' \
  --source-root 'runs/20261018T135925Z-Bigglockz/source-copy' \
  --intermediate 'runs/20261018T144121Z-guarded-026cfbd9/source-repaired.dawproject' \
  --output 'results/Bigglockz-QuickSampler-Mock'
```

The builder refuses existing output directories and does not write into the source tree. The `.dawproject` must come from the verified source-repair stage, not the baseline import with known timing defects. A mock package contains only the MIDI development shell and required sampler assets; it is not intended to replace the earlier full audio test project.

To inspect a future authentic empty/loaded reference:

```bash
.venv/bin/python inspect_logic_reference.py \
  '/path/QuickSampler-empty.logicx' '/path/QuickSampler-loaded.logicx' \
  --output 'results/quick-sampler-native-diff.json'
```

## What could replace access to your Mac

A reference does **not** have to come from your own Mac. Any consenting licensed Logic user can provide a purpose-built empty/loaded project pair and matching sample with redistribution permission. A publicly distributed Quick Sampler example could also work after inspecting its actual contents and provenance. The targeted search for this task found no verified distributable native Quick Sampler donor. [2]

Apple documents the desired loaded-sample behavior, but it does not provide the corresponding complete native `ProjectData` serialization contract in that guide. [1] A saved Quick Sampler `.pst` is also potentially useful: it can expose instrument settings/sample references, although it alone would not prove correct project channel-slot insertion. Quick Sampler must not be confused with EXS/Sampler or Apple's separate AUSampler instrument. [2] [3]

Once a lawful native reference is available, use the inspector to isolate candidate plugin/slot/sample-state changes. Additional captures changing one field at a time establish root, mode and sample-path semantics. Implement a version-aware native backend, then validate a generated single-track project in Logic, followed by multiple sample channels and save/reopen relinking. That is the stage that turns preserved MIDI into audible drums.

## Limits that remain

No native Quick Sampler insert/state writer has been implemented or verified. No source stems or MIDI-driven audio preview have been rendered here. Optimized-import analysis is not simulated as though it were Apple's result. Unsupported FL slide/choke/envelope/loop details still require deliberate mapping or a loss report. The existing audio-placement progress does not constitute plugin playback validation.

The mock is useful for testing channel selection, sample packaging, tuning requests, track binding and error handling now. It cannot by itself prove that the instrument appears, that its sample is loaded, or that a drum note makes sound in Logic.

## References

[1]: https://support.apple.com/en-us/102041 "Apple: Edit and play single samples with Quick Sampler"
[2]: ../quicksampler-research/findings.md "Targeted native Quick Sampler donor research and source links"
[3]: https://www.soundonsound.com/techniques/logic-pro-housekeeping-tips "Sound On Sound: Logic Pro Housekeeping Tips"

## Verified development checkpoint — 2026-10-27

The Bigglockz mock fixture contains **12 active sampler requests and 12 hash-verified sample assets**, bound to a MIDI-only native shell at **143 BPM**, with **189 MIDI regions and 2,368 ordinary notes**. The shell passed native note-vector, placement, tempo and byte-round-trip checks. The mock asset/assignment stage left its native `ProjectData` byte-identical; no fabricated Quick Sampler records were inserted.

The planned 808 uses root MIDI 60 and Classic behavior because its source volume envelope is enabled. The inspected clap uses root MIDI 60 and One Shot because its volume envelope is disabled. Both request Optimized import, but neither optimization nor native sampler loading has run. These are source-derived requests, not verified audible results.

The regression suite currently reports **44 passed** across existing guardrails and new sampler/mock/inspector coverage. This includes the real Bigglockz planner fixture and a fallback-probe test ensuring decoded packet counts are not mistaken for audio sample-frame counts. Strict Bigglockz preflight still blocks for unimplemented instrument/plugin loading. Explicitly partial preflight records its sampler plan without claiming playback success.

The full guarded Bigglockz pipeline with sampler-plan export also completed as `partial_structurally_verified`. Its original-source and final ZIP checks passed; the source sampler plan is retained inside `Media/FL Migration Data`. The explicitly partial status and unimplemented native instrument loading remain unchanged. This validates integration/report packaging, not sampler playback.
