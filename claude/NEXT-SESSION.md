# Handoff — Pro Wave, state at 2026-11-23 ~14:00Z

Everything is committed and pushed. **Build 44 is installed** (`7b868e1cd4767110`, built from the QC-passed
commit `01ee8ca`). Nothing below is installed.

## Landed in `delivery/main` (HEAD `bb7b029`, 1010 app tests green)
- the seven analog units (`team/analog`), the 1176 kit skin for FET 76 (`team/kit1176`), the analog Advanced
  drawers + Opto METER fix + knob/window-drag/EQ-audibility fixes (`team/analog2`, merged with the kit by
  `integrate4` — rule: kit wins for FET 76, analog2 wholesale for the other six, one shared `turn_knob`)
- multi-select with grouped edits + Logic-style marquee + documented hotkeys (`team/multiselect`)
- the "cut audio still plays" cause and fix, non-squeezing trim, Option+drag Flex stretch (`team/editaudio`)
- the Compressor slot caption, five single-band compressors merged behind one model menu (Multi-Band stays
  its own plug-in), resizable mixer, tempo sync for Chorus/Phaser/Space Designer (`team/mixerui`)
- non-destructive trim + real MIDI region gain (`team/regiongain`), live-track buffer (`team/perf-live`),
  stock plug-in state decoding (`team/stockstate`)

## The one branch left to merge
`team/round3` (`ba55dc8`) — **based on `pro-wave`, not `delivery/main`**, because it needs the round-3
design/DSP commits that live only on `pro-wave`. It adds: Colour Verb, Silk Verb, Flanger (as `FxKind`s), the
Arpeggiator as a **MIDI effect** (`midi_fx`), and the proven import indices (ChromaVerb 6 = decay s,
SilverVerb 4 = size %, Flanger 3 = rate Hz) plus the `.logicx` name map.
Decide first: either merge the round-3 design/DSP commits from `pro-wave` down into `delivery/main` and then
merge `team/round3` normally, or rebase `team/round3` onto `delivery/main` and resolve the design-commit
dependency. Check for conflicts in `fx_ui.rs` and `logic_project.rs` (mixerui and stockstate both touched them).

## Then
1. `cargo test -p prowave-app --offline` and `-p prowave-engine --offline --lib` green.
2. A **QC pass** over the merged line (last one: `claude/QC-AUDIT.md`, "Final pass"; 0 A findings at `01ee8ca`).
   QC must cover at least: analog drawers and knobs, the kit skin, multi-select + marquee, cut-audio silence,
   non-squeezing trim, Option stretch, the compressor model menu, the resizable mixer, tempo sync, and Logic
   import on a **copy** of `~/Music/Logic/test 3.logicx` (0 missing samples, AUs with settings).
3. **Build 45 from the QC-tested commit, not the branch tip** (another session pushes to `pro-wave`).
   Package like CI: `cargo build --release -p prowave-app`, then the `.app` bundle recipe in
   `.github/workflows/our-daw-prowave-mac.yml`, `codesign --force --deep --sign -`, ditto to a zip.
   Install only if QC says SHIP; verify the binary hash differs from `7b868e1cd4767110`.

## Open defects (do not lose these)
- **Import report is one unwrapped line, clipped at 1024×700** (`menus.rs:1263`) — you cannot read what failed.
- `analysis::tests::the_work_is_bounded` is wall-clock bounded and fails under load; convert it like the flex test.
- Analog: Tube MEQ not built; compressor drawer controls with no engine (auto gain, limiter, distortion, mix,
  variable side-chain) disabled with reasons; Console/Graphic/Tube output stages not implemented.
- Round 3 gaps: A3 transport-restart reset, A4 Keyboard/Controller params, X3 listen test vs Logic,
  further X2 index captures (Traven: one change per save, values nothing else uses).
- Opto 2A METER and the cross-oscillator knob faults are fixed **in branch code, unverified in a build**.
- Normalize Region Gain still acts on the clicked region only (async file job).
- Perf: live-track buffer landed (p99 303.8 % → 43.4 %, live latency 21.3 → 2.7 ms, bit-identical output);
  multi-core graph is step 2, specified in `docs/PERF-STEP1.md`.
- **Traven still owes one capture**: a project with one control changed per track/save for the four round-3
  units, to map the remaining state-blob indices.

---

## Prompt to paste into the new session

```
You are the new build/merge session for Traven's Pro Wave DAW. Read these first, in this order:
1. claude/NEXT-SESSION.md  (the handoff: what is merged, the one branch left, the QC gate, the build recipe)
2. claude/GOVERNANCE.md    (the QC gate and the install hold — no build is installed without a QC pass)
3. claude/QA-ROUND-4.md and claude/DECISIONS-2026-11-23.md (what Traven asked for and what he approved)

Repo: crimsonlee3/prismroll, branch pro-wave; the delivery line is delivery/main in worktree pw-delivery.
Auth for git: AUTH=$(cat ~/.config/prismroll/auth-header), use `git -c http.extraheader="$AUTH"`.
Env for every cargo command:
  export PATH="$HOME/.cargo/bin:$PATH"
  CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home
  CARGO_TARGET_DIR=<worktree>/target   CARGO_INCREMENTAL=0   (always --offline)

Your job, in order:
1. Merge team/round3 into delivery/main (see the handoff for the base problem) and make both suites green.
2. Run the QC pass described in the handoff; write it into claude/QC-AUDIT.md and commit on pro-wave.
3. If QC says SHIP, cut build 45 from the QC-tested commit, install it, and report the binary hash plus what
   changed since build 44. If it says DO NOT SHIP, fix the A findings and re-run QC — do not install.

Rules: PMO owns claude/**; never touch Traven's projects or soulrise (copies only); no dead controls; every
claim needs a commit, a test or a measurement; report honestly what is unverified.
```
