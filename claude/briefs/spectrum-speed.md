# Team spectrum-speed — the EQ analyzer is too fast to read; make it readable and adjustable

Traven: "in the EQ the frequency spectrum analyzer moves way too fast to even figure out what to cut or
boost. Make sure it's at a user-friendly speed, and we should be able to slow it down if needed."

Scope: the EQ analyzer display (and any other stock plug-in analyzer that shares it). This is the
spectrum's **ballistics/smoothing**, not the FFT. FabFilter's analyzer has a Speed setting and a Freeze.

1. **Default speed**: average/smooth the spectrum so it moves at a readable rate — a typical "Medium"
   feel: slow enough to read peaks, fast enough to respond to a transient. State the time constant(s).
2. **A control to slow it further**: a Speed selector (Slow / Medium / Fast) in the EQ's analyzer
   settings, persisted. Optionally **Freeze** (hold the current curve) if cheap.
3. Keep the time-based, frame-rate-independent rule; no allocation on the audio thread (the smoothing
   lives in the GUI-side `Spectrum`, which already holds a copy of the bins — smooth there, not in the
   engine tap).
4. Tests: a step in the spectrum reaches 63 % of its new level in the advertised time at each speed; the
   default is between Fast and Slow; Freeze holds the curve until cleared.
Read `claude/briefs/COMMON.md` for env/rules. Worktree `../pw-spectrum-speed`, branch `team/spectrum-speed`,
private `CARGO_TARGET_DIR=$PWD/target`. Screenshots at two speeds + freeze, inspected.
