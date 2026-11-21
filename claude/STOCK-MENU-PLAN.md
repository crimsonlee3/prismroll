# Filling out the stock menus (PMO ticket E)

Traven, 2026-11-21: "the other plugins need to be built to fill out the stock menus — we can use
the names you have so far, pin it, I'll change them later." Names are **pinned as placeholders**
(`claude/NAME-APPROVALS.md` banner, registered in `claude/NAMES.md`).

Source of truth for what is missing: `claude/LOGIC-STOCK-INVENTORY.md` (written from the Logic Pro
11 manual and the installed Logic's menu set, not from memory). This ticket is about **shipping
working plug-ins that fill those menus**, in an order that keeps the product usable at every step.

## The rule for every new plug-in

A plug-in is only "built" when all six exist:

1. **DSP** in the engine with `ParamInfo` for every control (real ranges, units, defaults, log
   where it matters), zero allocation and no locks on the audio thread.
2. **A window** on the design system (`fx_look`): one display, the main controls, Advanced for the
   rest — no wall of knobs, no dead controls.
3. **Presets**: factory presets as data, user presets automatically available, A/B/C/D working.
4. **i18n**: every user-facing string in all 16 locales (the i18n test is the gate).
5. **Tests**: parameter layout, a response/behaviour test that proves the DSP, a window test, and
   `assert_no_alloc` where it processes audio.
6. **Null test**: any existing plug-in it shares code with must be unchanged (checksum pin), and a
   new plug-in must not change the sound of a project that does not use it.

That is deliberately the same bar the EQ, compressor and oversampling met, so the menus fill with
plug-ins that behave like the ones already there.

## Order (each is one batch, each ends green)

**Batch 1 — the gaps the current menus already advertise** (fast, high value):
1. **De-esser** (new DSP + window): split-band or wideband detection, frequency, threshold, range;
   the mockup family panel.
2. **Synth 1 / Synth 2 windows** on the existing subtractive DSP (the engine already has the voice;
   it has **no editor at all** today).
3. **Loud Limiter extras**: styles, true-peak, dither, loudness meters — on top of the limiter,
   including the oversampling restructure that is already ticketed (B).

**Batch 2 — the vintage family, reusing existing DSP where possible:**
4. **Tube EQ** (Pult EQ DSP exists — window + family naming).
5. **Console EQ / Graphic EQ** (new DSP, small).
6. **Transient Shaper** (new, small DSP).
7. **Match EQ** (analysis + curve fit; reuses the EQ engine and the analyzer tap).

**Batch 3 — instruments that require new DSP:**
8. **Beat Synth** (drum synth, per-pad voice) and **Drum Kit** (kit mapping over Quick Sampler zones).
9. **Alloy** (additive/wavetable-lite), **Sculpt** (physical-model string/bore), **Retro**,
   **FM 1**, **Ensemble/Mono/Poly**, **Vocoder Synth**.
10. **Tonewheel Organ** (the drawbar organ DSP exists — needs the window and the rotary/percussion
    controls), **Clav**, **Tape Keys**, **Studio Piano/Bass/Strings/Horns**, **Click**.

**Batch 4 — the reverb family re-skin:** **Prism Verb**, **Simple Verb**, **Shape Verb**,
**Convolution Room** (Space Designer), **Glow**.

## Acceptance for the ticket

- Every name in the pinned list has either a shipped plug-in or an explicit "not doing" with a
  reason, listed in the findings.
- Menus: Instruments and Effects menus show the full shipped set, grouped by maker ("Pro Wave"),
  and every entry opens a window.
- No plug-in ships with a disabled control that says "not implemented".
- The six-point rule above holds per plug-in, and the suite is green.

## PMO notes

- This is **E**, after **D** (GUI audit) unless delivery argues otherwise; the two overlap on
  windows, so do **D** first and let its checklist apply to every new window by default.
- Names are pinned: do not spend time on naming. Use them, and they get renamed once, later, in a
  single commit.
