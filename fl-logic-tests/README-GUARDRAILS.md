# FL-to-Logic conversion safeguards kit

This is source code, policy, incident documentation and regression coverage for an experimental backend. It is not a finished website, an FL Studio plugin, or proof of opening/playback in Logic on macOS.

## Included

- `test_fl_project.py`: guarded default entry point; strict unless explicitly allowed partial.
- `migration_guardrails.py`: safe intake, dependency/capability gates, native validation and source preservation.
- `guarded_source_adapter.py`: reusable raw-source MIDI/audio geometry repair for validated FL24/FL25 fixed-tempo cases.
- `plugin_identity.py`: source VST/Waves child-identity recovery, separate from AU instantiation.
- `conversion-policy.json`: current policy/resource limits and capability status.
- `import_fl_for_test.py`: source-preserving intermediate import with product substitution disabled.
- `patches/`: changes against pinned DawVert/native-writer commits; generated ZIP fixture timestamp changes are deliberately excluded.
- `added-files/`: new native-writer compatibility module and FL migration regressions.
- `tests/`, `docs/`, `requirements.md`: safeguards tests, incident register, acceptance checklist and separately parked organizer brief.
- `evidence/`: latest test summaries and the guarded Bigglockz report. No uploaded FLP/audio content is included in this kit.

## Reproduce the backend workspace

Use Python 3.11+ with FFmpeg/FFprobe and the FFmpeg Rubber Band filter available. These commands target a Unix-like development environment. The Mac running Logic still needs separate acceptance testing.

Run from this kit's root, keeping the checkout names shown below:

```bash
gh repo clone DawVert/DawVert DawVert
git -C DawVert checkout c6c8be9e0660d9e75a3acecce43a13b0dbe0029c
gh repo clone audiohacking/daw2logic daw2logic
git -C daw2logic checkout 490aaa7baddffc94c26a35fdfcf76840d377bb96
git -C daw2logic submodule update --init --recursive
git -C DawVert apply ../patches/dawvert.patch
git -C daw2logic apply ../patches/daw2logic.patch
cp -R added-files/daw2logic/. daw2logic/
python3 -m venv .venv
.venv/bin/python -m pip install -r DawVert/requirements.txt -e daw2logic pytest
.venv/bin/python -m pytest -q tests
```

Third-party components retain their own upstream licenses. The patches depend on the listed commits and should not be blindly applied to different versions. Private real-upload regression tests skip when those files are unavailable; synthetic safeguards remain runnable.

## Run

```bash
# Strict preflight: report unmet requirements; never claims conversion/runtime pass.
.venv/bin/python test_fl_project.py /path/to/upload.zip --check-only

# Strict conversion attempt; missing media/mandatory unsupported capabilities block.
.venv/bin/python test_fl_project.py /path/to/upload.zip

# Explicit experimental partial test with approximate audio processing permitted.
.venv/bin/python test_fl_project.py /path/to/upload.zip --allow-partial --allow-audio-approximation
```

If more than one non-backup FLP remains, add `--project relative/path/project.flp`. Outputs are isolated under `runs/<unique-id>/`. Read `conversion-checks.json`; a blocked result has no returned final download. Source originals remain untouched and successful partial packages retain the entire supplied tree.

## Current evidence and limits

Latest new safeguards suite: **27 passed**. Existing native-writer suite: **57 passed, 4 skipped**. The new reusable guarded path completed Bigglockz as an explicitly partial, structurally verified test with native note/placement/frame/tempo and final ZIP/source-preservation checks. It did not call the project-specific Bigglockz builder.

Automatic third-party AU loading, Logic sampler assignment and actual macOS Logic opening/playback are not implemented/verified. Strict capability gates prevent those omissions from being presented as a complete migration. Source geometry beyond validated versions/fixed-tempo/one-arrangement cases stops instead of guessing. Approximate stretching and bounded encoder-duration alignment are disclosed and require an explicit option.

The separately parked `.fst`/`.nfo` manufacturer-folder organizer has not been implemented or run. Its reference implementation and requirements are in `docs/sidebar-fl-plugin-organizer.md`.
