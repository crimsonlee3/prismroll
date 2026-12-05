# TrueMIDI engine inside Pro Wave (offline, model built in)

Traven wants audio-to-MIDI to ship **inside Pro Wave**: install Pro Wave on any Mac and the TrueMIDI
Dock works with no separate TrueMIDI install and no internet. The engine side is ready; this note says
how to add it to the Pro Wave build.

## What's ready
- **Engine package:** `TrueMIDI-Engine-macOS-arm64.tar.gz` (+ `.sha256`), attached to the newest
  `truemidi-v*` release of this repo (built by the `truemidi` branch). About 1.1 GB: bundled Python 3.12,
  the `truemidi_engine` server, MuScriptor, Demucs, Basic Pitch, and the models (`models/muscriptor-medium`,
  `models/torch`). Apple Silicon only.
  Fetch: `gh release download <newest truemidi-v tag> -p 'TrueMIDI-Engine-macOS-arm64.tar.gz*'`
- **Offline by design:** `run.sh` sets `HF_HUB_OFFLINE=1` and `TORCH_HOME=models/torch` when the models
  are present; the engine loads the model from `models/` and never contacts Hugging Face. A model size
  that isn't built in (small/large) falls back to the built-in medium.
- **Idle sleep:** the engine exits after 10 minutes without work (`/health` polling does not count) and
  has `POST /shutdown`. The Dock's existing down → Start engine path covers both; restarting is just
  `run.sh` again. `/health` now also reports `engine_dir`, `builtin_model`, `idle_shutdown_minutes`.
- **Rust change (this branch):** `truemidi_engine::default_dir()` now looks, in order:
  1. `TRUEMIDI_ENGINE_DIR` (unchanged)
  2. **inside Pro Wave**: `Pro Wave.app/Contents/Resources/TrueMIDI/engine` (macOS), or a
     `TrueMIDI/engine` folder next to the program elsewhere — new `bundled_dir_for_exe()`, with a test
  3. the TrueMIDI installer's `/Library/Application Support/TrueMIDI/engine` (needs `models/`)
  4. the old per-user `~/Library/Application Support/TrueMIDI/engine`
  Not compiled here (prowave-plugin-host only builds on macOS); the new function was compiled and its
  test run on its own. Run `cargo test -p prowave-app truemidi_engine` on the Mac.

## Add it to the build (macOS)
After `Pro Wave.app` is assembled and before signing:
```
mkdir -p "Pro Wave.app/Contents/Resources/TrueMIDI"
tar -xzf TrueMIDI-Engine-macOS-arm64.tar.gz -C "Pro Wave.app/Contents/Resources/TrueMIDI"
test -x "Pro Wave.app/Contents/Resources/TrueMIDI/engine/run.sh"
codesign --force --deep --sign - "Pro Wave.app"
```
**Ship it as a .pkg, not a zip.** Files from a downloaded zip carry the quarantine flag, and macOS then
refuses to run the bundled Python. Files a .pkg installs are not quarantined. The TrueMIDI installer
workflow (`truemidi` branch, `.github/workflows/build-mac.yml`, "Build .pkg") is a working recipe:
`pkgbuild --analyze` → set `BundleIsRelocatable` to NO → `pkgbuild` → `productbuild`. A postinstall of
`pkill -f truemidi_engine.server` makes an older running engine restart with the new one.

Size: the app grows by about 1.1 GB. GitHub release files max out at 2 GB, so a .pkg fits.

## Checks
- Dock shows "ready" with Wi-Fi off; a transcription returns parts with `separation: muscriptor-medium`.
- `curl 127.0.0.1:8765/health` → `engine_dir` points inside Pro Wave.app.
- After 10 idle minutes the engine is gone and the Dock offers Start engine; starting works again.

## Not yet
- **Windows:** needs its own engine build (Windows Python, PyTorch, a `run.cmd`, and `default_dir()`
  allowing Windows). Planned after the Mac bundle is confirmed.
- **License:** MuScriptor weights are CC BY-NC 4.0 — fine for Traven's own use; a public or paid
  Pro Wave release needs permission from Kyutai/Mirelo or a different model.
