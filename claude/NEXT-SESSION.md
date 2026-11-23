# Next session: the merge queue, then QC, then build 45

Everything below is written, tested and **pushed on its own branch**. None of it is merged or installed.

## Branches waiting to merge into `delivery/main`, in this order
1. `team/analog2` — Advanced drawers (all seven units), Opto 2A METER = VU switch (was writing PEAK REDUCTION),
   knob hit-area + window-drag + EQ-audibility fixes (Console MID +13 dB @1.6 kHz measured). **Merge conflicts
   with `team/kit1176` in `analog_ui.rs` (6 hunks, ~1300 lines)** — rule: the kit wins for FET 76 and analog2's
   FET-side additions are ported onto the kit path; the other six units take analog2 wholesale. Integrator
   (`integrate4`) was mid-resolve in `pw-delivery`; if it did not finish, `git merge --abort` and redo.
2. `team/kit1176` — FET 76 drawn from Claude's kit (assets in `crates/prowave-app/assets/1176/`, manifest parsed
   at build time, faceplate within 2.2/255 of the reference composite). **Already merged into delivery/main**
   (`6cdd49f`) together with the TrueMIDI launcher test fix.
3. `team/multiselect` — grouped edits through one path (`RegionParams` destructured without `..`), Logic-style
   rubber band from empty space, hotkeys in Quick Help and the hint line, one undo restores the whole group.
4. `team/editaudio` — **the "cut audio still plays" cause**: end trim changed bars only, so the streamed span was
   unchanged and the engine kept the old clip; waveform no longer squeezes; Option+drag = Flex stretch.
5. `team/mixerui` — "Compressor" slot caption, five single-band compressors merged behind a model menu
   (Multi-Band stays separate), resizable mixer panel, tempo sync for Chorus/Phaser/Space Designer.
6. `team/round3` — **based on `pro-wave`, not `delivery/main`** (it carries the round-3 design/DSP commits).
   Four units wired: Colour Verb, Silk Verb, Flanger (FxKind) and the Arpeggiator as a **MIDI effect**
   (`midi_fx`), plus the proven import indices (ChromaVerb 6 = decay s, SilverVerb 4 = size %, Flanger 3 = rate Hz)
   and the `.logicx` name map. Needs a rebase onto delivery or a deliberate decision to merge pro-wave's design
   commits down first.
7. `team/analog` — already merged (`6ff7090`).
8. `team/stockstate` — already merged.

## Then
- `qc4`-style pass on the merged line (the gate; the last pass on the batch was SHIP with 0 A findings at
  `01ee8ca`), then build 45 from the **QC-tested commit**, not the branch tip (a session was pushing to
  `pro-wave` during the last pass; that is why build 44 came from `01ee8ca`).
- Install, verify the hash differs from build 44 (`7b868e1cd4767110`).

## Known defects still open
- Import report is one unwrapped line, clipped at 1024×700 (`menus.rs:1263`) — you cannot read what failed.
- `analysis::tests::the_work_is_bounded` is wall-clock bounded and fails under load; convert it like the flex test.
- Analog: Tube MEQ not built; compressor drawer controls with no engine (auto gain, limiter, distortion, mix,
  variable side-chain) are disabled with reasons; Console/Graphic/Tube output stages not implemented.
- Round 3 gaps: A3 transport-restart reset, A4 Keyboard/Controller parameters, X3 listen test vs Logic, and the
  further X2 index captures (Traven: one change per save, distinct values).
- Perf: live-track buffer landed (p99 303.8 % → 43.4 %, latency 21.3 → 2.7 ms); multi-core graph is step 2 and
  is specified in `docs/PERF-STEP1.md`.
