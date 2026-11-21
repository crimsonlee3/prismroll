# Names and UI decisions — APPROVED (placeholders, pinned)

> **APPROVED 2026-11-21 by Traven, as placeholders.** Every name in this sheet is **pinned**: use
> them as they are to fill out the stock menus, and they may be renamed later. Until a rename
> happens, these are the stable identifiers — UI text, `ParamInfo` names, preset folders, ticket
> titles and test names all use them, so a later rename is a deliberate, single change with the
> register updated in the same commit, not a churn.
>
> Traven's words: "we can use the names you have so far, pin it, I'll change them later."



For Traven, 2026-11-21. You speak to **two roles only**:

- **Project manager:** the lead agent (me) — plan, order, scope, schedules, merges, builds.
- **QC manager:** the `qc` agent — verification, reproductions, pass/fail, regressions.

Everyone else (design, blocks, DSP, instruments, import) reports through those two. If another
agent speaks to you, it is out of protocol.

**Naming rule:** Apple's names are never shipped. Working names below say which Logic plug-in we
match; the right column is what would appear in the UI. All are our own words.

---

## 1. Names to sign off (tick or rename)

### Instruments
| Matches | Proposed name | Notes |
|---|---|---|
| Sampler (EXS24) | **Sampler** | generic word, safe |
| Quick Sampler | **Quick Sampler** | generic; already in the UI |
| Drum Machine Designer | **Drum Machine** | already in the UI |
| Drum Kit Designer | **Drum Kit** | |
| Ultrabeat | **Beat Synth** | |
| Alchemy | **Alloy** | |
| Sculpture | **Sculpt** | |
| Retro Synth | **Retro** | |
| ES2 | **Synth 2** | |
| ES1 | **Synth 1** | |
| ES E / ES M / ES P | **Ensemble / Mono / Poly** | |
| EFM1 | **FM 1** | |
| EVOC 20 PolySynth | **Vocoder Synth** | |
| Vintage B3 | **Tonewheel Organ** | |
| Vintage Electric Piano | **Electric Piano** | |
| Vintage Clav | **Clav** | |
| Vintage Mellotron | **Tape Keys** | |
| Studio Piano / Bass / Strings / Horns | **Studio Piano / Bass / Strings / Horns** | |
| Klopfgeist | **Click** | |
| External Instrument | **External Instrument** | |

### Effects
| Matches | Proposed name |
|---|---|
| Pult EQ / Vintage Tube EQ | **Tube EQ** |
| Vintage Console EQ | **Console EQ** |
| Vintage Graphic EQ | **Graphic EQ** |
| Linear Phase EQ | *(no plug-in — Channel EQ mode)* |
| Match EQ | **Match EQ** |
| Adaptive Limiter | **Loud Limiter** |
| Enveloper | **Transient Shaper** |
| Stereo Delay | **Stereo Delay** |
| Echo | **Echo** |
| Sample Delay | **Sample Delay** |
| Delay Designer | **Tap Designer** |
| ChromaVerb | **Prism Verb** |
| SilverVerb | **Simple Verb** |
| EnVerb | **Shape Verb** |
| Space Designer | **Convolution Room** |
| ChromaGlow | **Glow** |
| Clip Distortion | **Clipper** |
| Phase Distortion | **Phase Dist** |
| Bitcrusher | **Crusher** |
| Distortion II | **Classic Dist** |
| Exciter | **Exciter** |
| SubBass | **Sub Gen** |
| Flanger / Ensemble / Microphaser | **Flanger / Ensemble / Micro Phaser** |
| Modulation Delay | **Mod Delay** |
| Ringshifter | **Ring Shift** |
| Rotor Cabinet | **Rotary** |
| Scanner Vibrato | **Scan Vibrato** |
| Spreader / Tremolo | **Spreader / Tremolo** |
| Fuzz-Wah | **Wah Fuzz** |
| Spectral Gate | **Spectral Gate** |
| EVOC 20 Filterbank | **Formant Bank** |
| EVOC 20 TrackOscillator | **Track Vocoder** |
| Pitch Shifter / Pitch Correction / Vocal Transformer | **Pitch Shifter / Pitch Fix / Voice Shaper** |
| Phat FX / Step FX / Remix FX | **Fat FX / Step FX / Remix FX** |
| Stereo Spread / Direction Mixer | **Stereo Spread / Stereo Tool** |
| Gain / Test Oscillator / I/O | **Gain / Test Tone / I/O** |
| Loudness Meter / MultiMeter / Level Meter / Correlation Meter / Tuner / BPM Counter | **Loudness / Analyzer / Level Meter / Correlation / Tuner / BPM Counter** |
| Bass Amp Designer | **Bass Room** |
| Pedalboard | **Pedal Rack** |
| Amp Designer | **Amp Room** |
| Auto Sampler | *(later, no name needed yet)* |

### MIDI FX
| Matches | Proposed name |
|---|---|
| Modifier | **CC Remap** |
| Arpeggiator, Chord Trigger, Modulator, Note Repeater, Randomizer, Scripter, Transposer, Velocity Processor | keep the plain descriptive names |
| (ours) Scale | **Scale** |

---

## 2. UI decisions I need from you

| # | Decision | Options | What it affects |
|---|---|---|---|
| U1 | **Amp Room / Bass Room faceplates** | (a) our own drawn amp + cabinet art, (b) family style (knobs on a panel, no amp art) | Amp Room, Bass Room, and whether Pedal Rack looks like a wooden board |
| U2 | **Pedal Rack chassis** | (a) our own drawn pedals on a board, (b) family-style modules in a rack | Pedal Rack, ~35 pedal faces |
| U3 | **Convolution Room (ours)** | (a) family style, (b) keep its current custom two-panel look and only re-token the colours | the one plug-in that already has a full custom window |
| U4 | **Vintage EQs** | (a) vintage-style faceplate drawn by us, (b) family style with vintage colours | Tube EQ, Console EQ |
| U5 | **Instruments: keyboard strip** | (a) always visible at the bottom of every instrument window, (b) on hover / on demand | every instrument window's height |
| U6 | **Meters in plug-ins** | (a) live meters in every dynamics window, (b) only in the meters' own plug-ins | CPU and window size |
| U7 | **Window sizing** | (a) fixed S/M/L/XL like the design doc, (b) free resize with the display scaling | every window; affects the mockups |
| U8 | **Help mode** | (a) hover-to-explain every control, (b) a "?" button that turns it on | all windows |

Defaults if you say nothing: **U1(a) our own art**, **U2(a) drawn pedals**, **U3(b) keep + retoken**,
**U4(b) family**, **U5(a) always visible**, **U6(a) live meters**, **U7(a) S/M/L/XL**, **U8(b) "?" toggles**.

---

## 3. Purchases and content (not names, but needed)

| # | Decision | Blocks |
|---|---|---|
| C1 | Studio Piano / Bass / Strings / Horns / Drum Kit: **record ourselves or license**? | **only for shipped content.** RESOLVED for Traven's own use (2026-11-21): his purchased Kontakt libraries are for personal, non-redistributed use, so nothing is blocked for him — see §4. |
| C2 | If licensing: budget and vendor preference | same |
| C3 | Klopfgeist-class click and tape-key content: sample or synthesize? | Click, Tape Keys |

---

## 4. Traven's own libraries (resolved 2026-11-21)

His purchased libraries are **for his own use, not redistribution**. Consequences, agreed:

- **Kontakt 8 is installed** (AU + VST3), so every library he owns already plays inside Pro Wave
  through Kontakt — no purchase, no conversion, no licence question.
- We may also let him **map his own sample folders into our Sampler** for personal use (plain WAV /
  FLAC folders). Not a redistribution path; a convenience for his own sessions.
- Only *shipped* instruments (Studio family, Drum Kit, Tape Keys) still need content we own or may
  redistribute. That decision is deferred until the instrument wave starts, not now.
- Kontakt in Pro Wave becomes a **QC regression test**: load AU and VST3, open the window, play a
  multi-voice library, automate a parameter, close and reopen the window, no dropouts.
