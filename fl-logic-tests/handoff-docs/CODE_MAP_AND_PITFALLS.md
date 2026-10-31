# FL → Logic: Code Map and Known Pitfalls

**Purpose.** This is a current-local-workspace handoff for continuing the guarded FLP/folder → Logic work. The product goal is **automatic** conversion that preserves arranged audio and MIDI in a native Logic project, without asking for manual stem export or manual instrument/sample loading. The current code does **not** meet the native-instrument portion of that goal yet. In particular, the sampler subsystem records a Quick Sampler request and packages evidence; it does not insert or load Quick Sampler.

Do not turn a structural result into a claim that Logic opened, played, or loaded plug-ins. The relevant status fields are deliberately `false` throughout the sampler path.

## Current end-to-end order

The guarded entry point is [`test_fl_project.py`](../test_fl_project.py).

1. **Safe intake and selection** — `convert_project()` stages an independent copy, inventories/hashes it, and selects a unique main FLP or requires `--project` ([`test_fl_project.py:52-76`](../test_fl_project.py#L52-L76); [`migration_guardrails.py:76-143`](../migration_guardrails.py#L76-L143)).
2. **Strict raw-source preflight** — `inspect_source()` parses the selected FLP, validates the FL header/PPQ/channel count, profiles Playlist notes and media, and applies capability gates ([`migration_guardrails.py:145-257`](../migration_guardrails.py#L145-L257)).
3. **Sampler planning only** — after preflight, `build_sampler_plan(..., import_mode="optimized")` writes `runs/<id>/sampler-plan.json`. Its report explicitly says this is **not** native loading ([`test_fl_project.py:73-85`](../test_fl_project.py#L73-L85)).
4. **Baseline import** — `import_fl_for_test.py` produces `imported.dawproject`; the archive is validated before and after repair ([`test_fl_project.py:86-103`](../test_fl_project.py#L86-L103)).
5. **Raw-source geometry repair** — `guarded_source_adapter.repair_intermediate()` regenerates eligible MIDI and audio placements in a new DAWproject, with a source-geometry proof ([`guarded_source_adapter.py:751-1052`](../guarded_source_adapter.py#L751-L1052)).
6. **Native Logic serialization** — `python -m daw2logic.cli` converts the repaired DAWproject into `.logicx` ([`test_fl_project.py:103-105`](../test_fl_project.py#L103-L105)).
7. **Structural native validation and packaging** — `validate_and_patch_native()` compares ProjectData structure, MIDI, placements, audio frame/rate data, and tempo to the proof; the runner preserves the entire staged tree and verifies final ZIP contents/CRC ([`migration_guardrails.py:273-355`](../migration_guardrails.py#L273-L355); [`test_fl_project.py:105-158`](../test_fl_project.py#L105-L158)).

A blocked run removes any final-named `logic-test.zip`; a passed structural package is still runtime-pending ([`test_fl_project.py:159-166`](../test_fl_project.py#L159-L166)).

### Flags are deliberately strict

- Default: strict; `allow_partial=False`, `allow_audio_approximation=False`.
- `--allow-partial` permits an explicitly labeled partial export only. It does **not** permit missing active media.
- `--allow-audio-approximation` requires `--allow-partial`; it is not an implicit quality fallback.
- `--check-only` stops after preflight/planning and returns `preflight_checked_only`.

See [`test_fl_project.py:52-55`](../test_fl_project.py#L52-L55), [`test_fl_project.py:174-189`](../test_fl_project.py#L174-L189), and the binding policy in [`conversion-policy.json:2-23`](../conversion-policy.json#L2-L23). The policy marks third-party AU instantiation and Logic sampler assignment as `not_implemented`.

## Module responsibilities

| Area | Current responsibility | Important boundary |
|---|---|---|
| [`migration_guardrails.py`](../migration_guardrails.py) | Safe stage/inventory, FL source preflight, capability gates, intermediate/native structural validation, source preservation. | It is a gate/report layer, not a native plug-in writer. |
| [`guarded_source_adapter.py`](../guarded_source_adapter.py) | Reconstruct eligible source Playlist MIDI/audio geometry into a new DAWproject. It owns source media resolution, audio cut/stretch checks, working PCM, and proof events. | It deliberately fails on unknown/ambiguous semantics rather than inventing a conversion. |
| [`sampler_plan.py`](../sampler_plan.py) | Deterministic, JSON-serializable Quick Sampler **plan** from copied FLP + copied media tree. | It never writes to source, creates Logic state, loads a sample, or executes Optimized analysis. |
| [`quick_sampler_mock.py`](../quick_sampler_mock.py) | Produces hash-checked application-contract JSON and copied assets; optional MIDI shell stays byte-identical in ProjectData. | `NativeQuickSamplerBackend.apply()` fails closed: it is the unimplemented native insertion seam. |
| [`build_quick_sampler_mock.py`](../build_quick_sampler_mock.py) | Builds/validates a MIDI-only native shell from an already repaired DAWproject, binds planned sampler channels to shell ordinals, then invokes the mock packager. | Validates MIDI, placements, tempo, and structural round trips—not audible instruments. |
| [`inspect_logic_reference.py`](../inspect_logic_reference.py) | Read-only comparison of an authentic empty/loaded Logic donor pair: record hashes/order and selected assets. | It does not identify plugin slot semantics or apply/generate a graft. |
| [`plugin_identity.py`](../plugin_identity.py) | Recovers descriptive Fruity Wrapper/VST identity from source bytes. | Identity/state recovery is not AU counterpart lookup, AU insertion, or settings restoration. |
| [`verify_native_tests.py`](../verify_native_tests.py) | Standalone historical structural verifier for existing result folders and ZIPs. | It explicitly does not validate Logic/macOS runtime. |

## Native writer and pinned local dependencies

The native `.logicx` writer is the sibling [`daw2logic`](../daw2logic) checkout. `daw2logic.convert` imports `logicx.projectdata.ProjectData` and `synthesize_av_region_bundle` ([`daw2logic/daw2logic/convert.py:11`](../daw2logic/daw2logic/convert.py#L11), [`daw2logic/daw2logic/convert.py:159-267`](../daw2logic/daw2logic/convert.py#L159-L267)). Instrument/environment channel lookup used by the mock builder is [`daw2logic/daw2logic/logicx_channels.py:29-52`](../daw2logic/daw2logic/logicx_channels.py#L29-L52).

Local checkout pins observed for this handoff:

- `daw2logic` HEAD: `490aaa7`.
- `third_party/LogicProFormatWriter`: `9e1e52a79f7c4c558020c1fa64cd4685a937babe` (provides the local `logicx` package/native ProjectData writer).
- `third_party/LogicFiles`: `3234062e16f8b5dc10d9ddcc68454013d97c44c0`.
- `third_party/dawproject`: `ee4dcdde75940f30e14e55401a26955a58b8322b`.

The root scripts also require the adjacent patched FL parser checkout via runtime imports in [`migration_guardrails.py:145-152`](../migration_guardrails.py#L145-L152), [`guarded_source_adapter.py:268-283`](../guarded_source_adapter.py#L268-L283), and [`sampler_plan.py:225-242`](../sampler_plan.py#L225-L242). Treat that checkout plus the `daw2logic` working tree as source dependencies of this workspace, not interchangeable released packages. `daw2logic` has local modifications in this workspace; avoid rebasing/updating pins while debugging migration behavior.

`daw2logic` currently exports AU presets/plug-in information as sidecars for manual loading, not native slot assignments ([`daw2logic/daw2logic/plugins.py:33-48`](../daw2logic/daw2logic/plugins.py#L33-L48), [`daw2logic/daw2logic/plugins.py:90-140`](../daw2logic/daw2logic/plugins.py#L90-L140)).

## Source-root and media safety rules

The source folder is evidence and must remain immutable.

- Intake rejects unsafe archive paths, collisions, symlinks, and resource-limit violations before extraction; an inventory hashes every staged file ([`migration_guardrails.py:76-128`](../migration_guardrails.py#L76-L128)).
- Repair requires the FLP to be inside `source_root`, and refuses both output and private working cache paths inside that root ([`guarded_source_adapter.py:141-164`](../guarded_source_adapter.py#L141-L164), [`guarded_source_adapter.py:751-789`](../guarded_source_adapter.py#L751-L789)).
- `resolve_media_path()` searches only under the root. It prefers the longest normalized suffix; a basename-only match with non-identical candidates is a hard error, while byte-identical duplicates select the lexical first reproducibly ([`guarded_source_adapter.py:167-235`](../guarded_source_adapter.py#L167-L235)).
- The sampler planner separately rejects a symlinked root or FLP and records unresolved media as null portable fields plus warnings—never as an arbitrary absolute fallback ([`sampler_plan.py:203-242`](../sampler_plan.py#L203-L242), [`sampler_plan.py:431-491`](../sampler_plan.py#L431-L491)).
- The mock packager also rejects traversal, symlink sample components, output-in-source, and overwrites ([`quick_sampler_mock.py:40-54`](../quick_sampler_mock.py#L40-L54), [`quick_sampler_mock.py:77-107`](../quick_sampler_mock.py#L77-L107)).

Do not weaken these checks to make a project "pass." Supply/copy the missing file or report the project blocked.

## Sampler-plan contract: what is present and what it means

`build_sampler_plan()` accepts only `import_mode="optimized"` today ([`sampler_plan.py:46-79`](../sampler_plan.py#L46-L79)). **“Optimized” is a requested future Quick Sampler import mode, not executed Apple analysis.**

For each channel whose FL type is sampler (`type == 0`), the plan captures:

- **Identity/activity:** raw `channel_id`, source name, active flag, and normal MIDI trigger count.
- **Intermediate hints:** `intermediate_instrument_id_hint` (`FLInst<ordinal>`) and `intermediate_track_id_prefix_hint`, separate from raw ID.
- **Portable sample evidence:** root-relative path, SHA-256, decoded sample rate/channels/frame count/probe method; unresolved media remains `null` ([`sampler_plan.py:345-491`](../sampler_plan.py#L345-L491)).
- **Requested target settings:** `instrument: "Quick Sampler"`, requested `import_mode`, `playback_mode` (`classic` only when FL volume envelope slot 1 is enabled, otherwise `one_shot`), MIDI root, pitch cents, and channel volume.
- **Preserved-but-unmapped source controls:** raw volume envelope fields, loop eligibility/raw loop type, polyphony, and cut/choke group. Loop behavior, choke/cut groups, and FL slide behavior are expressly not mapped.

Activity is computed only from normal notes inside unmuted Playlist pattern cuts; FL slide-control notes, cropped notes, missing patterns, and muted placements are separately accounted for ([`sampler_plan.py:260-342`](../sampler_plan.py#L260-L342)). Active non-sampler instruments are listed in `excluded_active_instruments`; the planner does not substitute a synth ([`sampler_plan.py:595-639`](../sampler_plan.py#L595-L639)).

Every plan sets `midi_unchanged: true`, `audio_rendered: false`, `optimization_executed: false`, `native_instrument_instantiated: false`, `sample_loaded_in_logic: false`, and `logic_runtime_verified: false` ([`sampler_plan.py:175-200`](../sampler_plan.py#L175-L200)). Keep those semantics intact until a validated backend changes them with evidence.

## The native insertion seam is still unimplemented

There is no hidden native sampler writer to activate:

- [`NativeQuickSamplerBackend.apply()`](../quick_sampler_mock.py#L22-L30) always raises `NativeSamplerUnavailable`.
- `create_mock_reference()` copies verified source assets and emits `empty.mock.json` / `loaded.mock.json`, but keeps `ProjectData` unchanged and writes false status claims ([`quick_sampler_mock.py:77-206`](../quick_sampler_mock.py#L77-L206)).
- [`build_mock()`](../build_quick_sampler_mock.py#L77-L139) serializes only selected MIDI tracks, validates their native representation, and attaches mock requests. It intentionally strips audio/plugins/equalizers/automation from that MIDI shell ([`build_quick_sampler_mock.py:112-120`](../build_quick_sampler_mock.py#L112-L120)).
- [`compare_references()`](../inspect_logic_reference.py#L43-L69) provides evidence for a future authentic donor backend but returns `automatic_graft_allowed: false` and `quick_sampler_identity_confirmed: false`.

The next real implementation needs version-aware, authenticated Logic donor evidence: native instrument slot records, Quick Sampler component identity, sample-reference/state semantics, and save/reopen/runtime tests. It must flip each status only after verifying it. Copying WAVs, naming a track, or diffing a record occurrence is not a substitute.

### AU counterpart principle

The AU requirement is **same product counterpart**, not “some instrument that makes sound.” Source VST2/VST3 identity may help report a target, but it is not an AU component ID and cannot prove availability or loading. `plugin_identity.wrapper_identity()` explicitly returns `native_au_instantiated: false` and `settings_restored: false` ([`plugin_identity.py:7-34`](../plugin_identity.py#L7-L34)).

A future AU route therefore needs, separately: source vendor/product/format identity; a validated installed compatible AU component for the same product; correct instrument versus effect slot; native slot insertion; and, only then, optional state restoration. Do not replace unmatched third-party instruments with Quick Sampler.

## Known technical risks and gaps (not fixed)

1. **Raw channel ID versus `FLInst` ordinal is an unresolved binding risk.** `sampler_plan` correctly treats FL rack `channel_id` as stable and documents `FLInst<ordinal>` as insertion-order-only ([`sampler_plan.py:95-108`](../sampler_plan.py#L95-L108)). The mock builder matches its hints back to raw IDs ([`build_quick_sampler_mock.py:93-114`](../build_quick_sampler_mock.py#L93-L114)). In contrast, `guarded_source_adapter._midi_track_map()` parses `FLInstN` and uses `N` as the dictionary key subsequently looked up with raw note rack IDs ([`guarded_source_adapter.py:360-372`](../guarded_source_adapter.py#L360-L372), [`guarded_source_adapter.py:863-876`](../guarded_source_adapter.py#L863-L876)). For sparse/non-contiguous raw FL IDs, that assumes importer naming equals raw IDs even though the planner’s test explicitly demonstrates ordinal naming differs. Do **not** claim this is fixed; add an end-to-end sparse-ID repair regression before relying on it.
2. **Only a narrow source semantic envelope is supported.** Source preflight/repair is FL24/FL25, one arrangement, fixed tempo, valid source framing, and known Playlist/audio geometry ([`migration_guardrails.py:155-171`](../migration_guardrails.py#L155-L171); [`guarded_source_adapter.py:286-337`](../guarded_source_adapter.py#L286-L337), [`guarded_source_adapter.py:791-812`](../guarded_source_adapter.py#L791-L812)). Other versions, multiple arrangements, variable tempo, muted clips, layer child duplication, missing channels/media, and ambiguous media stop rather than generalize.
3. **Audio approximation is not FL-equivalent rendering.** Stretch/pitch uses FFmpeg Rubber Band only with the explicit partial opt-in. Bounded frame alignment can use PCM interpolation and records an added pitch offset; larger drift fails ([`guarded_source_adapter.py:583-698`](../guarded_source_adapter.py#L583-L698)). Fades produce warnings and are not reconstructed ([`guarded_source_adapter.py:945-951`](../guarded_source_adapter.py#L945-L951)).
4. **Sampler behavior is descriptive, not audible.** Loop markers/active loop state, cut/choke groups, slides, polyphony translation, and full envelope translation are not mapped. “Classic”/“One Shot” is a request derived from one envelope signal, not a runtime-verified behavioral match.
5. **Structural ProjectData validity is not Logic runtime validity.** Parse/serialize round trips and note/placement/frame checks cannot prove macOS will open, route, instantiate, relink, or sound correctly. No macOS Logic execution is in this environment.
6. **Source-root safety relies on using the guarded path.** Direct consumers must preserve the `source_root` and output/cache containment contract. Bypassing stage/intake or using ad hoc absolute media fallbacks invalidates the evidence model.
7. **The mock shell is intentionally incomplete.** It is not a replacement for the full arranged-audio conversion: its selected project is MIDI-only before conversion. It exists to test binding and native MIDI geometry.

## Tests, evidence, and how to interpret counts

Current focused root suite result in this workspace: **44 passed** with:

```bash
cd /home/ubuntu/fl-logic-tests
PYTHONPATH=. .venv/bin/pytest -q tests
```

The unqualified command `.venv/bin/pytest -q tests` currently fails collection because root modules such as `migration_guardrails` are not importable without the root on `PYTHONPATH`; this is a test invocation/environment issue, not evidence of test failure.

Coverage is useful but bounded:

- [`tests/test_guardrails.py`](../tests/test_guardrails.py) covers intake, source preservation, selection, report claims, and wrapper identity.
- [`tests/test_source_adapter.py`](../tests/test_source_adapter.py) covers decoding, resolver ambiguity, tempo rejection, cuts, cache geometry, and bounded alignment; it does not execute full real FL→Logic conversion.
- [`tests/test_sampler_plan.py`](../tests/test_sampler_plan.py) uses synthetic parser objects for most assertions. It verifies the non-contiguous-ID/ordinal distinction in planning, but not the adapter’s full binding path.
- [`tests/test_quick_sampler_mock.py`](../tests/test_quick_sampler_mock.py) proves the mock refuses unsafe paths and false native claims; it does not prove Quick Sampler.
- [`tests/test_logic_reference_inspector.py`](../tests/test_logic_reference_inspector.py) proves inspection-only semantics.
- [`tests/test_real_project_regressions.py`](../tests/test_real_project_regressions.py) contains private-upload cases that skip when fixtures are absent.
- [`daw2logic/tests/test_fl_migration.py`](../daw2logic/tests/test_fl_migration.py) has four focused parsing/audio/MIDI-loop regressions, not a Quick Sampler native-loading test.

The parent handoff run refreshed both suites on 2026-10-28: `.venv/bin/python -m pytest -q tests` from the project root yielded **44 passed**, and the same Python running `-m pytest -q` from `daw2logic/` yielded **57 passed, 4 skipped**. Fresh output is included under the handoff's `test-evidence/`. The old README's “new safeguards **27 passed**” is stale relative to the current root suite. Runtime acceptance remains separate from all of these Python tests.

## Documentation freshness and operating rule

[`docs/guarded-pipeline.md`](../docs/guarded-pipeline.md) and [`docs/quick-sampler-without-mac.md`](../docs/quick-sampler-without-mac.md) are directionally aligned with the current false-native-claim safeguards. The README kits and fixture-count sections are historical snapshots: they include old test totals, project-specific Bigglockz counts, and references to prior kit layouts. Treat current code plus `conversion-checks.json`, `source-geometry-proof.json`, `sampler-plan.json`, and test output as authoritative for a new run.

Do not expand requirements while addressing a bug. Preserve these existing invariants:

- automatic native Logic output is the goal; manual stems/manual sample insertion are not the completion criterion;
- active media must resolve inside the supplied tree;
- no plugin substitution;
- partial/approximate transformations stay explicit;
- Quick Sampler “Optimized” remains planned, not executed;
- AU matching means the same product counterpart and must be separately proven;
- no “complete migration” or runtime-success wording until native loading and a Logic runtime acceptance path exist.
