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

---

## How FabFilter actually does it (from their Pro-Q 4 manual, fetched 2026-11-23)

Source: https://www.fabfilter.com/help/pro-q/using/analyzer — authoritative, and it answers the
"normalisation?" question: **there is no normalisation.** It is four explicit settings:

| Setting | FabFilter's behaviour | Ours today |
|---|---|---|
| **Range** | vertical range **60, 90 (default) or 120 dB** | we map ~60 dB — **too small, and too low** |
| **Resolution** | 1024 / 2048 / 4096 / 8192 points; higher = better bass, slower attack | fixed 512 bins |
| **Speed** | "selects the **release speed** of the spectrum: a fast release shows dynamic changes more clearly, a slow release gives more time to examine it **before it disappears**" | we smooth **symmetrically** (attack+release) — that is the bug: it fades as fast as it rises |
| **Tilt** | tilts the spectrum **around 1 kHz**, default **4.5 dB/oct**, "resembling how loudness is perceived" | we have 4.5 dB/oct; confirm it is applied at 1 kHz |
| **Freeze** | stops the falling and **builds up a maximum over time**; hold the button for a temporary freeze | we have Freeze (checks only) |

So the fix is to copy these five, not to invent a behaviour:
1. **Range 90 dB by default** (offering 60/90/120), which lifts the curve into the middle of the display and
   is why theirs never looks "too low".
2. **Speed = release only**: instant attack, release per the Speed setting (Slow default).
3. **Tilt 4.5 dB/oct around 1 kHz**, default on.
4. **Freeze accumulates the maximum** over time rather than just holding the last frame.
5. Resolution setting (1024–8192) — optional if the engine tap's 512-bin axis is fixed; report if so.


---

## Addition (Traven, 2026-11-23): the Multi-Band Compressor needs the analyzer too

Pro-MB draws its bands over a live spectrum. Our Multi-Band Compressor must do the same: the same mapping,
tilt, range and release behaviour as the EQ, with the band regions and per-band GR bars over it. Check whether
the analyzer snapshot reaches that window at all (the tap publishes per open insert slot — it may simply not be
wired for this effect); wire it if not. Acceptance: with a vocal playing the display shows a curve filling the
middle that holds through gaps, band regions on top; screenshot Dark and Light.
