# Phase: his Logic projects open and actually work (starts after build 45)

Build 45 is installed (`05502d3015d5e09d`, QC-tested commit `0c512ce`, SHIP with 0 A findings). The editing/mixing
queue that came before this is done and merged. This phase is now the main programme.

## Where the importer stands today (measured on a COPY of `~/Music/Logic/test 3.logicx`, build 45)
`11 tracks, 19 regions, 138 notes, 11 matched, 0 unmatched, 0 samples missing, 0 overlapping regions`,
4 hosted AUs restored **with their saved state**, Quick Sampler tracks loading their samples. Three native
instruments still fall back to the default synth and are **named with the reason**.

Working because of these commits: strip identity by 1-based channel number (`b8a9d68`), four-way sample path
resolution (`bbd154a` — TBOS name, bare name, absolute path, percent-encoded `gfile://`), AU state handed to the
host through ClassInfo (`3b897fb`), the `.pst` stock-state decoder (`8ef97b7`), and the four Logic-stock units
wired with their proven indices (`ba55dc8`).

## What is still missing, in the order it matters to him
1. **Settings for everything that is not yet proven.** Only four indices are proven (ChromaVerb 6 = decay s,
   SilverVerb 4 = size %, Flanger 3 = rate Hz). Every other control of those units, and every control of Logic's
   other stock plug-ins, still arrives at defaults.
   **Needs Traven**: one project, one control changed per track/save, values nothing else would use (17.3 %,
   333 ms, 1234 Hz). The recipe is in `claude/round3-dsp/tools/STOCK-STATE-FINDINGS.md`; the decoder is
   `decode_stock_state.py`. This is the single highest-value thing and only he can produce it.
2. **Plug-in automation lanes are not imported at all** — only the whole state blob (`PLUGINS-HANDOFF` §X2/automation).
3. **More Logic stock units need mapping**: Channel EQ, Compressor, Space Designer, Tape Delay, Chorus, Phaser,
   Limiter, Noise Gate, the vintage EQs/compressors. The analog set and the four round-3 units exist now, so this is
   a mapping table job plus the state indices from (1). Reference: `claude/ANALOG-LOGIC-CONVERSION.md`, and his own
   converter's `fl-logic-tests/au_loader.py` + `plugin_matcher.py` for how it matches products.
4. **Arrangement fidelity**: take folders/comping, markers, tempo *curves*, mid-song signature changes (partly done),
   cycle/locators, and region colours.
5. **Routing**: Logic's aux/bus/sends → our buses, and the side-chain references.
6. **Flex/time-stretch regions** in a converted project.
7. **Usability of the import itself**: the report is one unwrapped clipped line (`menus.rs:1271`) — the "what did
   not load and why" is unreadable; hosted AU loading blocks the window ~20 s with no progress.

## Resources already in the repo
- `~/Downloads/handoff/design-round-3-final/DESIGN-HANDOFF-3.md` + `claude/DESIGN-HANDOFF-3.md`
- **His FL→Logic converter, read-only reference**: `/Users/travenlee/Documents/deepseek-harness/default-workspace/fl2logic-ref`
  (branch `fl2logic`, HEAD `aeed31d`): `au_loader.py`, `settings_rules.py`, `plugin_matcher.py`,
  `flpack/flpack.py`, `guarded_source_adapter.py`, `daw2logic/tools/projectdata_re.py`, `docs/KNOWN-BUGS.md`,
  `docs/LESSONS-LEARNED.md`. It has already solved AU matching, state blobs and sample resolution for his projects.
- `claude/round3-dsp/tools/{decode_stock_state.py,STOCK-STATE-FINDINGS.md}`, `crates/prowave-app/src/stock_plugin_state.rs`
- `claude/QA-ROUND-3.md`, `claude/QA-ROUND-4.md`, `claude/QC-AUDIT.md` (last pass, build 45)

## Rules that stay
Copies only — never his originals, never `soulrise`, delete copies when done. QC gate before any install
(`claude/GOVERNANCE.md`). No dead controls. Every claim needs a commit, a test or a measurement.

---

## Prompt for the new session

```
You are the Logic-import session for Traven's Pro Wave DAW. Build 45 is installed and the editing/mixing
queue is done; this phase is making his Logic projects open and actually work.

Read, in this order:
1. claude/LOGIC-IMPORT-PHASE.md      (where the importer stands, what is missing, the reference resources)
2. claude/GOVERNANCE.md              (the QC gate and install hold)
3. claude/DESIGN-HANDOFF-3.md and claude/ANALOG-LOGIC-CONVERSION.md (the mapping contract)
4. ~/Downloads/handoff/design-round-3-final/ if anything there is newer

Repo: crimsonlee3/prismroll, branch pro-wave; delivery line is delivery/main in worktree pw-delivery.
  AUTH=$(cat ~/.config/prismroll/auth-header)   →  git -c http.extraheader="$AUTH" …
Env for cargo:  export PATH="$HOME/.cargo/bin:$PATH"
  CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home
  CARGO_TARGET_DIR=<worktree>/target  CARGO_INCREMENTAL=0  (always --offline)

Start by asking Traven for the capture described in the phase file (one project, one control changed per
track/save, distinct values) — it unlocks every stock-plug-in setting. While waiting, do the parts that do
not need it: the mapping tables for the remaining Logic stock units, importing plug-in automation lanes,
arrangement fidelity (markers, tempo curves, take folders), routing, and making the import report readable.

Rules: copies only, never soulrise; no dead controls; QC before any install; every claim backed by a commit,
a test or a measurement.
```
