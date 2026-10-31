# Converter baseline and Quick Sampler route audit — 2026-10-30

Team Converter (🔄), branch `claude/converter-baseline`, off `side/fl-to-logic` (Manus handoff as received). Read-only audit; no source code or capability flags changed.

## 1. Environment

- Python **3.13.18** (handoff tested 3.12.3). FFmpeg with the Rubber Band filter is present.
- **PyPI is blocked** in this workspace: the egress proxy returns 403 to `pypi.org:443` (policy). Not retried or worked around.
- Workaround that stays inside policy:
  - `python3 -m venv --system-site-packages .venv` (system has pytest 9.1.1, numpy, lxml, chardet, bs4, setuptools).
  - `LogicProFormatWriter` and `daw2logic` installed editable with `--no-build-isolation --no-deps` (both are stdlib-only at runtime).
  - Pure-Python DawVert deps cloned from their GitHub sources into `/home/claude/pydeps` and added through a `.pth` file: `fmoo/python-varint@ed8484c`, `mido/mido@7c1de5d`, `nccgroup/blackboxprotobuf@b98861e`, `drj11/pypng@c597737`, `Perlence/rpp@6ea00bb`, `dabeaz/ply` (rpp dependency).
  - **PyAV (`av`) is not installable here**: it's a compiled extension and neither Cython nor FFmpeg dev headers are available.

## 2. Test results vs handoff baseline

| Suite | Handoff (2026-10-28) | Here | Notes |
|---|---|---|---|
| `daw2logic` (`../.venv/bin/python -m pytest -q`) | 57 passed, 4 skipped | **57 passed, 4 skipped** | Exact match. |
| Root (`.venv/bin/python -m pytest -q tests`) | 44 passed | **37 passed, 6 skipped, 1 failed** (44 collected) | See below. |

- **6 skipped:** private Bigglockz/upload fixtures not in the developer bundle (`test_real_project_regressions.py` ×5, `test_sampler_plan.py:317`). Expected per `03-SETUP-AND-REPRODUCTION.md`.
- **1 failed (environmental, not a code regression):** `test_sampler_plan.py::test_plan_uses_actual_playlist_cuts_and_preserves_sampler_contract` expects `probe_method == "pyav_decoded_frames"`. Without PyAV the planner correctly fell back to `ffprobe_decoded_frames`; all other sample fields (path, hash, rate, channels, frames) matched. The test pins the probe backend, so it needs PyAV to pass. No code changed.

## 3. Is there a valid route to genuine Quick Sampler state without a donor?

**No.** Nothing in the bundled libraries or fixtures serializes a native instrument plugin, and no fixture contains Quick Sampler state.

Evidence:

- **The native writer creates empty instrument slots only.** Instrument tracks are synthesized by cloning constant records from donors that have no instrument loaded (`daw2logic/third_party/LogicProFormatWriter/PROJECTDATA_FORMAT.md:825-828`; donor recipes in `DONORS.md`, "add 1 Software Instrument track"). `logicx/projectdata.py` has no plugin, AU-component or state-blob writer.
- **The baked instrument `UCuA` records are not plugin state.** Decoding `logicx/data/infra.json.gz` shows the two `UCuA` records (1957 B and 867 B) are NSKeyedArchiver Smart Controls parameter-mapping archives (`MAPlugInParameterMapping`, `sPluginIdentity`, `Automatic-Modern Synth 8 Single Row`). They contain no AU type/subtype/manufacturer triple.
- **Every "Quick Sampler" hit is an empty manifest key.** Across all fixtures, templates, seeds and LogicFiles examples, the only matches are the `QuicksamplerFiles` array in `MetaData.plist` (documented at `LogicFiles/Sources/Models/LOGICX_FORMAT.md:118`), which is empty in every file.
- **`daw2logic` exports plugins as sidecars for manual loading** (`daw2logic/daw2logic/plugins.py:33-48`).
- **The research docs agree:** `quicksampler-research/findings.md` and `docs/quick-sampler-without-mac.md` found no verified donor.

### Partial lead: the channel strip container format (documented, but not for Quick Sampler or ProjectData)

LogicFiles documents how `.cst` channel strip files store plugins, using the same record tags as ProjectData (`OCuA` strip, `UCuA` per-plugin block):

- Each plugin is a `UCuA` sub-block (`LogicFiles/Sources/Models/CST_FORMAT.md:155`).
- Named AU blocks carry component codes (manufacturer, type, subtype) at prefix +168 (`CST_FORMAT.md:165`).
- Logic reads the plugin to instantiate from prefix offsets 156–175, doesn't cross-check them against the payload, and shows "No Plug-in" for blocks it doesn't recognize (`CST_FORMAT.md:171-175`).
- Logic-native instruments store their state as a `.pst` payload (`CST_FORMAT.md:60`).

This is real documentation, but it's for standalone `.cst` files. It hasn't been verified for `UCuA` records inside ProjectData. LogicFiles' only instrument example is Retro Synth (`Tests/Resources/examples/Retro Synth Defaults/`), not Quick Sampler. Quick Sampler's subtype and how its `.pst` references a sample are unknown. **None of this authorizes synthesizing records.** It does tell us what to capture.

## 4. What the donor capture should include

On a Mac with Logic, using a redistributable test WAV (a C4 sine was generated for this):

1. **Empty `.logicx`:** one Software Instrument track with Quick Sampler inserted and no sample loaded.
2. **Loaded `.logicx`:** same project with the WAV dragged into Quick Sampler (Optimized), saved with File ▸ Save As and "Copy audio files" enabled.
3. **Same strip saved as a channel strip setting (`.cst`) and as a patch (`.patch`)**, plus the Quick Sampler `.pst` (Save As in the plugin header). LogicFiles can already parse these formats, which narrows the ProjectData diff.
4. **Logic and macOS versions**, a screenshot of the plugin header showing "Quick Sampler", and confirmation that a note sounds and the project reopens with the sample relinked.

Then run `inspect_logic_reference.py` on the empty/loaded pair, cross-check against the `.cst` structure, and build a one-track proof before anything else.

## 5. Blocking

- No Quick Sampler donor exists (needs Traven's Mac).
- PyPI blocked here; PyAV can't be built here, so one sampler-plan test stays environment-failed in this workspace.

## 6. ProWave Logic-format notes vs LogicFiles and our writer (added 2026-10-30)

Reference: `fabox-os/Pro-Wave` @ `34afc76` (GPL-3.0), cloned outside this repo at `/home/claude/references/Pro-Wave`. Read only; no ProWave code or text is copied here. Paths below are relative to that clone unless prefixed with `daw2logic/`.

**What ProWave actually has.** Its `LOGICX-FORMAT-SPEC.md` is a research/spec document, not an implementation. Its own crates (`prowave-app`, `prowave-engine`, `prowave-project`) contain no ProjectData scanner or AU-descriptor code; `crates/prowave-project/src/lib.rs:1` only describes ProWave's own `.prowave` format. The spec says its ProjectData notes come from the third-party `logicx-analyzer` and `lpx-explorer` projects (`LOGICX-FORMAT-SPEC.md:56`, `:68`, `:324`), so it is a secondary source.

**Third-party AU identity (spec "Shape 1", `LOGICX-FORMAT-SPEC.md:95-109`).** Describes a third-party plugin in ProjectData as three consecutive little-endian FourCCs, manufacturer then type then subtype, found by scanning for a reversed AU type code (instrument, effect, MIDI effect, MIDI processor). This order (manufacturer, type, subtype) agrees with LogicFiles' `.cst` UCuA prefix for XML AU blocks, where the component codes sit at prefix +168 (`daw2logic/third_party/LogicFiles/Sources/Models/CST_FORMAT.md:165`, `:171`). Two sources agreeing on the field order is useful corroboration for *reading* identity.

**Stock plugins (spec "Shape 2", `LOGICX-FORMAT-SPEC.md:111-123`).** Apple plugins are found by a literal `GAME` marker with a 12-byte name before it and role flags. The spec states the AU fingerprint is not recoverable from storage and must be looked up from a name table (`:123`). This matches LogicFiles' PST prefix, which has the plugin name at +156 and `GAME` at +168 (`CST_FORMAT.md:164`).

**Writing.** The spec itself says ProjectData must not be written directly and points to the seed/donor synthesis method of our own LogicProFormatWriter (`LOGICX-FORMAT-SPEC.md:62`, `:175`). Our writer's instrument activation clones donor `ivnE`/`UCuA`/trio records for empty instrument channels (`daw2logic/third_party/LogicProFormatWriter/PROJECTDATA_FORMAT.md:825-828`; `logicx/projectdata.py:3005`, `:3111`). In ProjectData those `UCuA` records are NSKeyedArchiver channel-infrastructure plists, so they are not shown to be the same thing as the `.cst` plugin blocks.

### Answers

1. **Donor-free insertion of a third-party AU instrument slot (identity only): not supported by the evidence.** ProWave documents a *read* pattern only, has no code for it, and explicitly defers writing to the donor method. Nothing shows where an AU triple sits relative to an instrument channel's records, which flags mark the slot as loaded, or what accompanying state Logic requires. **Hypothesis (unverified):** a loaded third-party instrument in ProjectData carries a UCuA-style prefix with the triple at a fixed offset, like `.cst`. Testing it needs a donor pair: the same project saved with an empty slot and with one third-party AU instrument loaded (e.g. SKY Keys), plus the same strip saved as `.cst`.
2. **Quick Sampler / stock-instrument state: nothing usable.** Shape 2 gives only a stock plugin's display name and role, with no state. The spec lists stock-instrument state (Alchemy presets, Sampler zones, Drum Machine Designer pads) as undecoded future work (`LOGICX-FORMAT-SPEC.md:314`, `:318`). Quick Sampler is not mentioned. The Quick Sampler donor pair remains the only route.

**Net effect on the donor request:** add a third-party AU donor pair (empty instrument slot vs SKY Keys loaded, same project, plus `.cst`) alongside the Quick Sampler pair. That would test the AU-identity hypothesis for both the converter and PrismRoll.
