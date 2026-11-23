# Names register (PMO)

One place that fixes what things are *called*, so two sessions do not invent two spellings of the
same feature. If a name here conflicts with code, this file loses and the code is corrected — but
before adding a name, look here first.

## The organisation

| Thing | The name | Never |
|---|---|---|
| This session | **PMO & Special Projects Office** | "the lead", "the PMO session" |
| The other session | **Plug-in Delivery** | "the fork", "the other session" |
| Shared mailbox | **the mailbox** (`claude/COMMS/`) | "chat", "messages" |
| The work order | **the handoff** (`claude/PLUGINS-HANDOFF.md`) | "the plan" (that is `TEAM-PLAN.md`) |
| The look | **the design system** (`claude/STOCK-PLUGINS-DESIGN-SYSTEM.md`) | "the theme" (theme = dark/light) |
| The pictures | **the mockups** (`claude/plugin-design/`) | "the designs", "the screens" |

## The product

| Thing | The name | Notes |
|---|---|---|
| The DAW | **Pro Wave** | never "ProWave", never "the app" in user-facing text |
| Its plug-ins | **stock plug-ins** | hosted third-party ones are **hosted plug-ins** |
| The EQ | **Channel EQ** (single-band work) / **Multi-Band EQ** | both run the same 12-band engine |
| Their capability class | **Pro-Q class**, **Pro-C class**, … | internal only; never in shipped UI |
| The family window sizes | **S / M / L / XL** | not "small/medium/large/fullscreen" |
| The theme setting | **Dark / Light** | never "night mode" |
| The sketch feature | **Sketch** | **Grab** is the other tool |
| Snapshots | **A / B / C / D** | never "presets" — presets are the named library |
| Presets | **factory presets** / **user presets** | favourites is the star, not a preset |
| Gain reduction | **GR** | the meter, the trace, `reduction_db` |
| The display tap | **the analyzer** | `prowave_engine::analyzer` |
| Oversampling | **Off / 2× / 4×** | plain "×" U+00D7, not "x" |

## Engineering names

- **Parameter ids**: `eq.band3.freq` — dotted, lowercase, 1-based bands, stable forever. Engine
  names (`Band 3 Freq`) are the English fallback; the UI translates ids, it does not keep a second
  table.
- **Build numbers**: Traven-facing only, monotonic, one per installed app; always quoted with the
  commit hash (`build 37`, `48335f0`, hash `eb60169d`).
- **Tickets**: `A` per-band placement, `B` limiter oversampling, `C` parameter ids — as numbered in
  Part 1 of the handoff; new work continues `D`, `E`, … so a ticket id never changes meaning.
- **Ownership phrases**: "PMO owns the checkout" (who writes), "one owner per file" (how), "the
  handoff" (work order). Delivery "works a ticket"; the PMO "sequences" and "accepts".
- **Locale keys** are the English source string itself (`Bell`, `Sustain`), never an invented key.

## What the office tracks, and where

| Tracked | Where it lives | Updated by |
|---|---|---|
| Programme decisions and questions | `claude/COMMS/DAILY.md` | PMO, daily |
| Cross-session messages | `claude/COMMS/TO-DELIVERY.md`, `FROM-DELIVERY.md` | both, append-only |
| Work items and their state | `claude/PLUGINS-HANDOFF.md` Part 1 | PMO, on change |
| File ownership | `claude/TEAM-PLAN.md` + the handoff banner | PMO, on change |
| Names | this file | PMO, on change |
| Build / test / measurement evidence | the handoff, the daily log, commit messages | delivery reports, PMO verifies |

Not tracked here: ordinary variable and type names. Those are the compiler's business, and they
follow the code's own vocabulary (`FxKind`, `Insert`, `History`). This file is only for names that
cross sessions or reach Traven.

## Stock plug-in names (pinned 2026-11-21, renameable later)

These are the names in use. They are deliberately generic or our own coinage, never Apple's.
The mapping to the Logic plug-in each one replaces is in `claude/NAME-APPROVALS.md` (internal use
only, never shipped).

**Instruments:** Sampler · Quick Sampler · Drum Machine · Drum Kit · Beat Synth · Alloy · Sculpt ·
Retro · Synth 1 · Synth 2 · Ensemble · Mono · Poly · FM 1 · Vocoder Synth · Tonewheel Organ ·
Electric Piano · Clav · Tape Keys · Studio Piano · Studio Bass · Studio Strings · Studio Horns ·
Click · External Instrument.

**Effects:** Tube EQ · Console EQ · Graphic EQ · Match EQ · Loud Limiter · Transient Shaper ·
Stereo Delay · Echo · Sample Delay · Tap Designer · Prism Verb · Simple Verb · Shape Verb ·
Convolution Room · Glow · (existing) Channel EQ · Multi-Band EQ · Compressor · Multi-Band
Compressor · Noise Gate · Limiter · Space D · Tape Delay · Chorus · Phaser · Overdrive · Filter ·
Amp Designer.

**Analog set (built 2026-11-23 from the Traven-approved faceplate board,
`claude/plugin-design/round2/Analog-Faceplates.dc.html`):**

| Shipped name (window, menu, presets) | Faceplate model print | Logic unit it loads from |
|---|---|---|
| **FET 76** | FET 76 | Vintage FET compressor circuit |
| **Opto 2A** | Opto 2A | Vintage Opto compressor circuit |
| **Bus VCA** | BUS VCA | Vintage VCA compressor circuit |
| **Classic VCA** | CLASSIC VCA | Classic VCA compressor circuit |
| **Console EQ** | CONSOLE 73 | Vintage Console EQ |
| **Graphic EQ** | GRAPHIC 560 | Vintage Graphic EQ |
| **Tube EQ** | TUBE EQP | Vintage Tube EQ (the old "Pult EQ" — same circuit, renamed; projects
saved as "Pult EQ" still load) |

The faceplates keep the board's own model prints (Traven's approved artwork); those are our own
coinage and never a manufacturer's name. `TUBE MEQ` is on the board as the Tube EQP's second
section and is not built yet.

Renaming one later touches: UI strings, the locale files, `ParamInfo` names, the preset folder and
the tests that name it. Do it in one commit, and move the entry here in the same commit.
