# Quick Sampler prototype kit — development only

This kit resumes the experimental FL-to-Logic backend **without direct Mac access**. It includes the prior guarded backend source/patches plus the new source sampler planner, mock loader, MIDI-only shell builder, read-only native reference inspector, tests, and a Bigglockz development fixture.

**It does not load Quick Sampler in Logic.** No native Quick Sampler state or Apple's Optimized analysis is fabricated. The example native shell contains MIDI and packaged samples but retains empty instrument slots. Do not use it as a replacement for the earlier full audio test project.

## Start here

Read `docs/quick-sampler-without-mac.md` for current capabilities and the genuine donor path. `docs/quick-sampler-milestone.md` describes native loading acceptance. `quicksampler-research/findings.md` records the targeted public-donor research; no genuine donor was found or downloaded.

## Core files

- `sampler_plan.py`: read-only source channel/asset/root/envelope planning using actual Playlist cuts.
- `quick_sampler_mock.py`: exact-asset packaging and empty/loaded application-contract fixtures; native backend fails closed.
- `build_quick_sampler_mock.py`: generate and validate a native MIDI-only development shell from a source-repaired DAWproject, then attach mock requests.
- `inspect_logic_reference.py`: compare authentic empty/loaded native reference records without applying guessed patches.
- `test_fl_project.py`: updated guarded runner that saves `sampler-plan.json` on preflight-approved attempts; strict sampler/plugin gates remain unchanged.
- `tests/`: existing safeguards and new sampler/mock/inspector regressions.
- `DevelopmentExample/`: Bigglockz MIDI-only mock shell, exact required sample assets, source plan, empty/loaded JSON requests, and verification reports.

The fixture JSON files are our own contract format. They are **not** `.pst`/`.aupreset` files, are not interpreted by Logic, and are not usable native donor records. The shell ProjectData remains unchanged by the mock backend. The 808 recommendation is Classic due to its enabled source volume envelope; clap recommendation is One Shot. Imported waveform tuning and mode still need Mac testing.

## Dependencies and setup

Use the pinned checkouts and installation instructions in `README-GUARDRAILS.md` (historical base setup). This kit's newer `test_fl_project.py` and sampler modules replace the earlier defaults. Python 3.11+, FFmpeg/FFprobe and the native writer/DawVert dependencies are needed. The optional private real-upload tests skip if those source projects are absent; the kit does not contain the original FLPs or full audio loops.

```bash
.venv/bin/python -m pytest -q tests
# Build from a copied source FLP and an already source-repaired DAWproject:
.venv/bin/python build_quick_sampler_mock.py \
  --flp '/path/source/Project.flp' --source-root '/path/source' \
  --intermediate '/path/source-repaired.dawproject' --output '/path/new-mock-folder'
# Inspect a future authentic donor pair read-only:
.venv/bin/python inspect_logic_reference.py \
  '/path/empty.logicx' '/path/loaded.logicx' --output '/path/new-diff.json'
```

Outputs must be new paths; source projects are read-only. The development example includes user-supplied sample content and is intended for this project's private testing, not public asset redistribution. Third-party source/patches retain upstream licenses.

## Recorded verification

The safeguards/sampler/mock/inspector suite reports **44 passed** in this environment. The example derives 12 active sampler requests, 12 exact packaged sample assets, 189 MIDI regions and 2,368 normal notes at 143 BPM. Native-shell note vectors, placement, tempo and round-trip structure are checked. These numbers are fixture evidence, not production hard-coded assumptions.

Strict preflight still blocks unfinished sampler/plugin loading. The generated mock does not count as native instantiation, sample loading, optimization, Mac opening/playback or complete migration. A genuine native donor can come from any consenting licensed Logic user; it need not require remote access to your own Mac.
