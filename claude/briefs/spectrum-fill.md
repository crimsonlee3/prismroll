# Team spectrum-fill — the EQ analyzer sits too low and vanishes; make it fill the display like FabFilter

Traven: "the analyzer for the EQ is too low in the plug-in — on FabFilter the whole frequency analyser of the
vocal is pretty much centred inside the GUI. On ours it pops up when the vocal plays, then goes away; it's
super low and you can't see it; then it comes back up and it's still low and disappears again. Why is it going
away so fast? You should see the whole spectrum of the vocal pretty much the whole time."

Two separate faults, and both are display-side:

1. **It sits too low.** The spectrum's dB window maps the curve near the bottom of the display. On FabFilter the
   curve occupies the middle/upper area. Fix: choose a sensible window (top ≈ 0 dBFS and the floor around
   −90/−100 dBFS so normal programme material lands mid-display), or **normalise** the curve so the loudest
   stable content sits at a fixed vertical position (this is what FabFilter's "Analyzer" effectively does for
   its range, and what makes it readable). The axis labels must match whatever mapping is used.
2. **It vanishes on quiet passages.** Ours drops to the floor the instant the level dips. FabFilter holds: the
   curve **rises instantly and falls slowly** (per-bin peak decay — e.g. 3–6 dB/s), so a voice stays visible
   through gaps between words/phrases, and a short silence does not blank the display. Implement that as the
   decay, separate from the Speed control that is already there (Speed = how fast it follows new values; Decay =
   how slowly bins sink).
3. Keep Freeze; both should be visible in the settings menu.
Tests: a −6 dB step change in a bin reaches the new level fast and then decays at the stated rate (measure the
fall over 1 s); a 300 ms gap of silence in a tone does not drop the bin below a stated fraction of its peak;
the computed vertical position of a mid-level signal is in the middle third of the display.
Screenshots: the EQ open with a vocal playing, taken at a loud moment and after a gap, Dark and Light.
