# Common rules for every team (read first)

**Traven's own work is untouchable.** Never open, edit, move, rename, copy or "clean up" his Logic
projects, FL projects, samples, plugins' presets or any file outside this repository and its
worktrees. `soulrise` especially. If a task seems to need one of his files, stop and ask the PMO.
 for every team (read first)

- Work ONLY in your worktree `/Users/travenlee/Documents/deepseek-harness/default-workspace/pw-<team>` on branch `team/<team>`. It may already contain partial work from a previous attempt that stopped: inspect `git status`/`git diff`, keep what is good, continue from there.
- ENV (shared build cache; never delete it):
  `export PATH="$HOME/.cargo/bin:$PATH" CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home CARGO_TARGET_DIR=/Users/travenlee/Documents/deepseek-harness/default-workspace/pw-delivery/target CARGO_INCREMENTAL=0`
  Always `--offline`. Other teams share the target dir; "Blocking waiting for file lock" is normal. Binary: `$CARGO_TARGET_DIR/debug/prowave`.
- Tests: `cargo test -p prowave-app --offline`; `cargo test -p prowave-engine --offline` (run sequentially; `flex::tests::huge_edits_are_cut_to_a_size_that_finishes` is a known wall-clock flake).
- Read `claude/PLUGINS-HANDOFF.md` Part 1 traps and `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md`; mockups in `claude/plugin-design/png/`.
- FabFilter — TAKE: everything functional, one-to-one — layout and arrangement of controls, the big-display workflow, node and band-panel interaction, what each control does, parameter ranges, curves, timing, meter behaviour, analyzer style, colour-coding where it carries meaning (public manuals at fabfilter.com/help + black-box measurement through our own AU host). DON'T TAKE: their code (no disassembling/decompiling/unpacking bundles), their names/logos/icons, and their actual artwork — do not trace or pixel-copy their knob renderings, icon set or graphics; draw our own in the design system. Reason (verified 2026-11-22): functional elements are free (CJEU C-393/09 §48–49; Lotus v. Borland), but an original GUI's expression can be copyrighted (C-393/09 §46) and EU design rights now explicitly cover GUIs and icons (EU design reform, May 2025; unregistered right 3 years from disclosure — Pro-Q 4, Dec 2024, is inside it).
- Audio thread: no allocation, locks, I/O or logging (`assert_no_alloc` tests). Old projects must load and sound identical (null/checksum tests); append parameters, never renumber; format changes get a migration test.
- No dead controls: a control works or is disabled with a hover reason. Every new user-facing string via `tr()` in all 16 `crates/prowave-app/locales/*.txt` (i18n test enforces it).
- Visual claims need a picture: `PROWAVE_SHOT_SCENE=<scene> $CARGO_TARGET_DIR/debug/prowave --layout-shots <dir>` (grep main.rs for scenes), crop with `/Users/travenlee/.dsh/dsh-runtimes/dsh-primary-runtime/dependencies/python/bin/python3` + Pillow, INSPECT.
- Commit small steps to your branch and push: `git -c http.extraheader="$(/Users/travenlee/.config/prismroll/auth-header)" push origin team/<team>`. Never merge into other branches. If you run out of time, stop at a green commit and report what remains.
- Report: what changed (commit hashes), evidence (tests, numbers, screenshots inspected), what is left and why.
