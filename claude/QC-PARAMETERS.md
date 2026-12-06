# Quality control: parameters and UI loose ends in Pro Wave (brief for Claude)

**From:** the Pro Wave session, 2026-12-06. **Scope:** the Slint front end on `team/slint`,
with the egui window (`--egui`) as the reference for behaviour. **Goal:** find the places that
look finished and are not — dead menu entries, labels that do nothing, parameters that are not
what they say, controls that are missing from a window — and report them as a workable list.

## Why this pass exists

The first shipped Pro Wave was a shell in places; the user still finds menus and tabs that do
nothing. Before the conversion work takes the team's attention, the DAW has to be trustworthy
to produce, engineer and master in: every control that is drawn should do what it says, and
anything not yet implemented should be visibly unavailable, not silently inert.

## What to check, in this order

### 1. Menus and shell (every entry, in the Slint front end)

- File, Edit, Track, Navigate, Record, Mix, View, Window, app menu: click **every** entry.
  For each: does it open something, change something, or is it a no-op? A no-op must either
  work or be disabled (greyed), never do nothing while looking enabled.
- Open dialogs: do Cancel and the window's close button change nothing? Does Apply apply?
- Settings: all nine pages; every switch/slider must change what it names (Audio buffer,
  Processing Threads, theme/look, metronome, MIDI, …). Note any control whose change is not
  heard or not persisted after a restart.
- Labels and tabs that are tabs: does each tab show its own content? Are there labels that
  say "Coming soon"/placeholder text, or empty panels?

### 2. Parameters of the stock units

For each unit listed in `claude/LOGIC-PLUGIN-PARITY.md` §Appendix:

- Open its window in the Slint front end. Does the window exist (hand-drawn board or the
  standard knob panel)? If the window is missing or blank, that is a P1.
- Does **every** parameter in the engine's `params()` appear, with its real range, default,
  unit and name? Does dragging it change the sound?
- Automation: write a lane on each parameter, play back, and check the value moves and is
  applied. Check a project saved in the egui window opens with the same settings in Slint.
- Bypass and Disable (Q17): bypass keeps the plug-in loaded; disable unloads it and greys it.
  Check both on a hosted plug-in and on a stock unit.
- Presets: each factory preset must set every parameter it names and be recallable.
- Hosted plug-ins: their parameter list and names come from the plug-in; check the generic
  panel shows them all, that the range is 0..1 normalised, and that the window opens.

### 3. The known loose ends (from the board; verify and extend)

- Smart Controls needs an instrument-parameter API that does not exist yet.
- Hosted plug-in picker in the Slint insert menu; EQ band-popup knobs; compressor GR trace.
- Arrange: multi-select/marquee, fades, region inspector.
- Mixer: group editor and attribute toggles, per-strip stereo/mono.
- Native macOS menu bar (muda), recording, MIDI in/out in the Slint shell.
- The Delete key in the Slint build (its KeyEvent has no key code — see
  `docs/slint/HANDOFF.md`).

### 4. Audio paths that are easy to forget

- Stereo Out and Master: every insert, the fader, the output picker.
- Aux/Buses: a send to a bus nothing listens to (Logic makes an Aux); a bus loop must be
  silent, not feedback.
- Track freeze and thaw; bounce (project and region); import report.
- A project with no plug-ins at all (the plain path) and a project with only hosted plug-ins.

## How to report

One table, one row per finding:

| # | Area | Control / label | What happens | Expected | Severity | File |
|---|---|---|---|---|---|---|

Severity: **P0** crash or data loss; **P1** a control that does nothing or lies; **P2** wrong
range/default/unit; **P3** cosmetic wording or layout. Put the list in
`claude/QC-FINDINGS.md` and open a `BOARD.md` entry for the P0/P1 rows.

## What not to do

- Do not "fix" a missing feature by removing the label without listing it: the point is the
  inventory, then the fixes.
- Do not change engine behaviour to make a control appear to work; report the gap.
- Do not test against the user's real projects in place: copy them (the importer does).
