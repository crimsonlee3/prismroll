# DeepSeek: how to keep the new Black Mode UI (read before every push)

Written by Claude, 2026-12-14, after Traven saw the old UI come back following DeepSeek's pushes.

## What happened

- DeepSeek's commits on `team/blackmode-v3` (a336b45 … ec64fa9) sit correctly on top of the Black Mode work (07b2d37). **The UI code was not lost.** The QC script still passes 34/34 on ec64fa9.
- **The push broke the Mac build.** `Cargo.lock` said `prowave-app 0.5.30` while `Cargo.toml` says `0.5.29`. CI builds with `--locked`, failed after 2 minutes ("cannot update the lock file"), and made **no new Black Mode app**.
- The same commits went to **`team/slint`** as well. Any app built from there, from `pro-wave`, or **without `--features slint-ui`**, is the **old egui UI**. Pro Wave only opens the new UI when it was built with that feature. Without it, a plain launch opens the egui window.
- Fixed 2026-12-14: Claude corrected `Cargo.lock` on `team/blackmode-v3`, so CI builds again.

## Rules (every push, every build)

1. **One branch:** all UI and engine work for this UI goes to **`team/blackmode-v3`**.
   - Don't push the same work to `team/slint` or `pro-wave`.
   - Never merge into `pro-wave` without Traven's OK.
2. **Build with the feature:**
   ```sh
   cargo build --release --locked -p prowave-app --features slint-ui
   ```
   - Without `--features slint-ui` you get the old UI.
   - Never launch with `--egui`.
3. **Keep `Cargo.lock` in step:**
   - After changing any `Cargo.toml` (versions, new crates such as `prowave-au`), run `cargo build -p prowave-app --features slint-ui` once **without** `--locked`, then commit the updated `Cargo.lock` in the same commit.
   - Then check that `cargo build --locked …` passes.
4. **Traven only gets the CI build.**
   - After your push, wait for the workflow "Pro Wave Black Mode v3 (Slint test build)" to pass.
   - The app is `ProWave-BlackMode-v3-macOS-arm64.zip` on branch `builds/blackmode-v3`. Its commit message names the source commit; check it matches yours.
   - If the workflow fails, fix it before telling Traven anything.
5. **Run the QC checks before you report:**
   ```sh
   python3 tools/qc/blackmode_qc.py
   python3 tools/qc/blackmode_qc.py --ui
   ```
   - The first is the code checks, a few seconds. The second adds the driven checks (Linux + Xvfb).
   - Every check must pass. A failure means a Black Mode fix came undone.
   - The list is in `claude/BLACKMODE-QC-CHECKLIST.md`.
6. **How to tell which UI you have:**
   - New: the 54 px Black Mode top bar with pods, blue Play, red Rec and purple Cycle. Mixer strips have COMP | EQ, picture faceplates, the goniometer and the INST/OUT slots.
   - Old: the egui control bar and egui mixer.
   - The start log (`~/Library/Logs/ProWave/slint-start.log`) is written only by the new UI.
7. **Don't commit built binaries.** `crates/prowave-au/.../ProWaveAnalog` (16 MB) was committed in d932a49.
   - Build it in CI or locally, and put the path in `.gitignore`.
   - Removing the existing copy needs Traven's OK.
8. **The UI files belong to the Black Mode work.** Change them only for a reason on the checklist, and keep the QC script passing:
   - `crates/prowave-app/ui/slint/*`
   - `crates/prowave-app/src/slint_ui.rs`
   - `crates/prowave-app/src/embed.rs`
   - the palette and theme files
9. Report with 🟢 (Traven confirmed), 🟡 (built, not confirmed), 🔴 (blocked) and 🙋 (waiting on Traven). Never claim Traven has seen or heard something he hasn't.
