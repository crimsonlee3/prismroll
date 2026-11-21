# Fix round 2 — Traven's report, sorted

From his voice note, 2026-11-21 18:40. I have separated what is unambiguous from what the
transcript garbled, so nothing gets built on a guess. **P0 blocks work; P1 is next; P2 is polish.**
Ticket ids continue: **H** (this round), with sub-items H1…H12.

## P0 — recording from the microphone is not picking up input again

**H1.** This is a regression: recording worked after the timestamp-lag fix, and now the mic is not
being captured. Reproduce first, then fix; do not change anything else in the same commit.
**Known so far:** Traven was using a **mono input** ("for the mic i was using mono input"). Reproduce
on the mono path first — `InputSource::Mono(0)`, the strip's input ring on Mono, a mono-capable
device — and A/B it against stereo, which is the fastest way to tell whether the break is in the mono
capture path (capture → disk → arm) or in the device/arm path.
Still asked of Traven: does monitoring work while recording doesn't, does the strip meter move while
he speaks, and which input on the interface.

## P1 — unambiguous, build now

**H2. Loop and cycle selection is hard; add arrows and simplify it.** Selecting/looping in the
tracks area needs: left/right arrow buttons (and keys) that walk the cycle region by bar, a
one-drag way to set a loop, and a visible highlight that is easier to see. Acceptance: setting a
loop takes one drag or two arrow presses; the loop region is clearly visible at 1024 px; keyboard
cycle-left/right works.

**H3. Typing a BPM must clear the old value.** Today the existing tempo stays visible while typing,
so you type into "120.00". On focus the field should select all (so typing replaces), and Escape
restores. Same for any other numeric field that behaves this way — audit them all.

**H4. Oversampling is a selector, not a knob.** Every stock plug-in that supports oversampling gets
**Off / 2× / 4× / 8× / 16×** as a segmented control or dropdown in one obvious place (the bottom
bar), and the parameter knob disappears. 8× and 16× have to be real: the existing half-band
cascade scales by adding stages, with latency reported so PDC compensates.

**H5. Tape Delay needs tempo sync.** Straight/synced with note divisions (1/1 … 1/32, dotted and
triplet), following project tempo and tempo changes.

**H6. Delay feedback visualisation.** The delay display must show the taps/feedback moving across
the stereo field — nodes at their pan positions with animated echoes (the FabFilter-style picture he
described), not a static curve. This is the design-system display for the delay family.

**H7. Compressor display: only the red lines go.** Traven's clarification (2026-11-21): *"I'm not
saying for the comp that everything needs to go away — it's just the bunch of red lines that appear
when you're doing the gain reduction. Everything else looks fine, it's just some things need to be
slightly simple."*

So **do not redesign the compressor**. Keep the transfer curve, the knee, the IN/GR/OUT block and
the controls exactly as they are. The one change: while gain reduction is happening the display
draws a **bunch of red lines**; replace that with a single, quiet indication — one GR line or one
filled area following the reduction — so the compression reads at a glance instead of looking like a
fault. Everything else stays, only simplified where it is noisy.

**H8. Compressor range cap.** Cap the amount of compression on the face (not the DSP) at **30 dB**,
defaulting to a sensible 25 dB, so the control can be read at a glance.

**H9. Meter ballistics are too fast.** Gain-reduction meters (plug-in and strip) must move slowly
enough to read: attack fast enough to catch a transient, release deliberately slow, with the peak
held briefly. State the ballistics (attack/release/hold) in the report and test them.

## P2 — layout and controls

**H10. The three meter boxes do not line up.** In the plug-in/strip meter area the boxes must align,
and **GR belongs on or beside the GR needle**, not in a separate box. Redraw the meter block as one
aligned group.

**H11. Filter type as a dropdown.** The Filter plug-in's type (LP/HP/BP and any others) is a knob
today; make it a dropdown like the other type selectors.

**H12. Interactive effect result on the display.** (Interpretation, confirm before building: he
wants the display to show what the effect is doing *to the sound* — a result curve/waveform that
reacts — rather than a static diagram.) If that is right, it belongs to the same display work as H6
and H7.

## Garbled in the transcript — do not build until confirmed

These came through unclear; I am asking rather than guessing:
- "switch over to the end version of the play"
- "the amate / I think that is clean"
- "fab filter da bacterial tones and all they plug into it"
- "Project4, but just this to the correct team"
- "the effect result would be recorded"

## Sequencing

**H1 and H3 first** (both are quick and one of them blocks all recording work), then H4/H5 (delay
and oversampling are one engine pass), then H2 (loop), then H7/H8/H9/H10 (compressor + meters),
then H6/H12 (display animation), then H11.

Ticket **D** (GUI audit) and **H** overlap: H10/H11 are audit findings, so fold them into D's
findings document and fix them there if D starts first.
