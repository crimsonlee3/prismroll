# Guarded FL-to-Logic conversion pipeline

The default entry point is now `test_fl_project.py`. It uses `migration_guardrails.py`, `guarded_source_adapter.py`, and the versioned `conversion-policy.json` instead of invoking the old baseline importer/exporter without source validation. Historical fixture recipes remain available for reference, but this entry point does not call `build_bigglockz_test.py` or reuse any project's fixed BPM/counts.

## Automatic processing and checks

**Intake:** Stage an independent copy, hash every supplied file, reject unsafe ZIP paths/symlinks, normalized name collisions and resource-limit violations. Select the unique main FLP outside Backup/Autosave directories if possible; otherwise request an explicit project selection. Preserve every supplied source file and directory, including empty folders and backups.

**Source preflight:** Validate source framing, channel count and PPQ against the FLP header. The patched parser handles the observed FL25 event-172 header occurrence and version-dependent Playlist stride. Count ordinary MIDI triggers separately from slide controls and notes outside actual clip cuts. Resolve active sample/audio dependencies inside the supplied upload tree. Missing active media is a hard stop, including in partial mode. Missing unused references remain visible in the report.

**Raw-source repair:** Rebuild individual pattern/audio placements from source Playlist records rather than trusting merged intermediate loops. Split MIDI into the correct source channels, apply pattern cuts, exclude slide-control events from ordinary note triggers and bound note tails. Decode supported audio float-time/cut metadata, replace fixed-120-BPM-derived warp geometry with source BPM/duration, and validate cuts against real media. Produce private PCM working assets when required. Plugin substitutions are disabled; source plugin identities/representations are not replaced with another product.

**Audio duration guard:** Every generated/cache WAV must have the required sample rate, channel count and exact target frame count. A 1–2-frame encoder quantization difference may be aligned and is reported. When approximate-audio mode is explicitly enabled, a larger but very small renderer discrepancy may be corrected by uniform PCM interpolation only when it is both at most 0.01 seconds and at most 0.001 relative duration error. This does not insert silence or hide substantial missing audio. It introduces a small pitch offset, which is recorded in cents. Larger errors stop export. This is an approximation, not FL Auto/elastique equivalence.

**Native verification:** Repair native MIDI region rectangles to the source durations. Compare repaired intermediate note vectors with raw-source proof, then compare decoded native notes and native audio/MIDI track/start positions with those expectations. Verify the native tempo, MIDI region coverage and WAV frame/rate multiset. ProjectData must parse/serialize without structural changes, including after the MIDI-length repair.

**Packaging:** Retain the entire supplied tree under `Media/Original Source Project` and original FLP under recovery data. Verify source/retained hashes, final ZIP CRC, file contents and folders. Add the final checked report without duplicate archive entries. Publish a final-named download only after these gates pass. A blocked run retains its diagnostic report but does not return a downloadable conversion as successful.

## Reports and explicit opt-ins

Each run writes `conversion-checks.json` with stable check codes, phase, outcome, details, source profile and partial reasons. Outcomes distinguish checks that passed from repairs, warnings and blocks. `source-inventory.json`, `source-geometry-proof.json`, importer/exporter logs and the native writer report provide recovery evidence.

A strict attempt is:

```bash
.venv/bin/python test_fl_project.py INPUT
```

For preflight only:

```bash
.venv/bin/python test_fl_project.py INPUT --check-only
```

An explicitly partial test that permits approximate audio is:

```bash
.venv/bin/python test_fl_project.py INPUT --allow-partial --allow-audio-approximation
```

If multiple possible main FLPs remain, add `--project relative/path/to/project.flp`.

## Boundaries that still stop or limit conversion

The raw-source repair stage currently validates **FL24/FL25, one arrangement, fixed tempo**. Other source versions, variable-tempo repair, per-region mute, complex layer-channel behavior and conflicting/uninterpretable media geometry stop rather than guessing. The older parser's ability to read another version is not proof that this repair stage supports it.

Native third-party AU insertion and Logic sampler assignment are still unimplemented. Strict mode blocks when those required capabilities are needed. Partial mode explicitly reports them; plugin identity/raw-state recovery is never labeled as plugin loading. FL slides, unsupported fades, routing, master effects and nonessential automation remain disclosed losses where applicable.

No automated Sandbox check proves that Logic on macOS will open, route, instantiate plugins or play correctly. Reports keep `complete_migration: false` and `logic_runtime_verified: false`. Follow the Mac acceptance checklist before changing that status.

## Maintaining checks

For a new incident, add a named code and source-derived invariant, decide whether it is safely repairable, add a synthetic regression and a copied real-fixture test where possible, and run the suite before enabling it. Corpus expectations such as Bigglockz's 143 BPM/48 audio placements/2,368 triggers belong only in its regression fixture—not in production checks.

See `conversion-incident-register.md` for the historical issue inventory and `acceptance-checklist.md` for sign-off. `sidebar-fl-plugin-organizer.md` is a separately parked project and does not alter this converter.
