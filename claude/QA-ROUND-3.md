# Traven's build-43 test round — what each report means and who fixes it

Reported 2026-11-23. Six items, ordered by what blocks his work.

## 1. "I don't see the analog compressors and EQs we did the faceplates for"
**True, and it is my scheduling error.** The faceplates were *designed* (board + `ANALOG-LOGIC-CONVERSION.md`)
and never *built*; I took "don't worry about analog faceplates" as "don't design them" and parked the
build. Nothing was lost, but he expected plug-ins and got none. **Action: build them** (ticket L1) —
1176, LA-2A, VCA/SSL bus, dbx, Neve 73 EQ, API 560 graphic, Pultec EQP, mapped onto the engine's existing
compressor/EQ circuit modes per the conversion table.

## 2. "Sweeping the EQ frequency — what I hear catches up slowly"
The audible filter is lagging the control. Most likely the EQ's parameter smoothing (coefficient glide) is
far too slow, or automation is being written/read at a coarse rate. This is a *sound* bug, not a display
one. **Action (Q1):** measure the step response of a frequency change (a sweep and a hard jump), find the
smoothing constant, make a jump settle in ~10–20 ms instead of 100 ms+, and test it.

## 3. "Some multi-band compressor buttons don't work, like the solo/mute"
Band S/M are drawn but not wired (the engine has no per-band solo/mute). **Action (Q2):** either implement
per-band solo (solo = unity gain on that band, mute the others) and mute, or disable them with a hover
reason — no drawn-but-dead controls.

## 4. "One vocal chain maxed out my CPU — look at how it uses the cores"
Known and measured in `claude/PERF-STEP0.md`: **the DSP graph runs on one thread.** One heavy chain can
peg a core. The fixes are structural: a **live-track buffer** (process the armed/selected track at the I/O
buffer, everything else in larger blocks) and then a **dependency-ordered multi-core graph**. **Action
(TICKET PERF-1/PERF-2):** the single biggest quality-of-life item left.

## 5. "Where are the on/off buttons for the stock plug-ins / any plug-in?"
Every plug-in window must have a **power/bypass** control, and the insert slot must show bypass state.
**Action (Q3):** audit every stock window and the hosted plug-in window; add the switch where missing
(most have it in the top bar; the analog set will need one from the start).

## 6. "Get the settings from the Logic plug-ins and third-party plug-ins when opening a project"
This is the import work in flight (`team/importsamples`): match the AU triple, load through the host,
restore saved state where the reader can expose it, and name what could not be restored. The FL2Logic
converter's `au_loader.py`/`projectdata_re.py` is the reference for how Logic stores those blobs.
