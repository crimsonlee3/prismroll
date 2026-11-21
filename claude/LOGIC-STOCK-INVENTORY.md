# Logic stock plug-ins — Step 0 inventory and plan

For Traven, 2026-11-21. **Nothing built yet — this is the report to approve.**

## What I checked, rather than remembered

| Check | Result |
|---|---|
| Installed Logic | **Logic Pro 11.0.1** at `/Applications/Logic Pro X.app` (build 6029) |
| Logic's own plug-in bundles | 20 in `Contents/PlugIns`: `anvil`, `common`, `efx`, `emx`, `es1`, `es2`, `esp`, `evb3`, `evd6`, `evoc`, `evp88`, `looper`, `mutapdel`, `pedalboard`, `player`, `revolver`, `guitarcontrols`, + 3 extensions |
| Third-party AUs on this Mac | 1586 components in the system folders (not ours to copy; listed only) |
| Our stock effects today | `FxKind`: Channel EQ, Compressor, Multi-Band Compressor, Reverb, Delay, Chorus, Phaser, Overdrive, Filter, Noise Gate, Limiter, Multi-Band EQ, Amp Designer, Pult EQ, + hosted plug-ins |
| Our instruments today | Synth (subtractive + drawbar organ), Sampler (SFZ/EXS/audio), Quick Sampler (window built), Drum Machine, Electric Piano, SoundFont/SF2 |

**Honest limit of that check:** Logic's individual plug-in *names* live inside those opaque
bundles, and reading resources out of them is off-limits under our own clean-room rule (and
yours). So the per-plug-in list below comes from the **Logic Pro 11 manual and the plug-in menus**
— which is the public documentation route we agreed to. The version and the bundle set above are
the machine facts; nothing here is "from memory".

## Legend

🟢 **exists in Pro Wave** · 🟡 **merge into ours (becomes a mode/model)** · 🔴 **to build** · ⚪ **phase 2 (not a plug-in)**

---

## Instruments

| Logic | Ours today | Status | Gap list | Effort |
|---|---|---|---|---|
| **Sampler (EXS24)** | SFZ/EXS/audio sampler | 🟡 | zones→groups, velocity layers UI, loop crossfade, mod matrix, round-robin UI; window | 8 d |
| **Quick Sampler** | built (window + 4 play modes + ADSR) | 🟢 | filter stage, drag-slice mode, "slice from region" | 3 d |
| **Drum Machine Designer** | Drum Machine (16 pads) | 🟡 | per-pad sampler pages, kit browser, choke groups UI, pad FX | 10 d |
| **Drum Kit Designer** | — | 🔴 | producer kits, kit piece swap, room/overhead mics | 12 d |
| **Ultrabeat** | — | 🔴 | step sequencer, 4 oscillators per voice, per-voice filter, 27 synthesis modes | 20 d |
| **Alchemy** | — | 🔴 | additive/spectral/pitch/granular engines, 4 sources, morphing, perform page | 40 d+ |
| **Sculpture** | — | 🔴 | physical string model, 3 exciters, 2 objects, body EQ, morph pad | 35 d |
| **Retro Synth** | Synth (subtractive) | 🟡 | analog/wavetable/FM/sync modes, unison, filter drive | 12 d |
| **ES2** | Synth | 🟡 | 3 oscillators + FM/wavetable, vector filter, mod matrix, macros | 15 d |
| **ES1** | Synth | 🟢 (mode) | LFO/envelope per destination; add as a preset family | 3 d |
| **ES E / ES M / ES P** | Synth / EPiano / — | 🟡/🟡/🔴 | ES E: 2-op FM; ES M: string ensemble; ES P: classic piano | 6 / 8 / 12 d |
| **EFM1** | — | 🔴 | 2-operator FM with 8 algorithms | 8 d |
| **EVOC 20 PolySynth** | — | 🔴 | formant synthesis + vocoder | 18 d |
| **Vintage B3** | drawbar organ in Synth | 🟡 | percussion, key click, chorus/vibrato, rotary cabinet, drive | 12 d |
| **Vintage Electric Piano** | EPiano | 🟡 | tine/wire models, tremolo, phaser, amp | 6 d |
| **Vintage Clav** | — | 🔴 | pickup switching, wah, compressor | 8 d |
| **Vintage Mellotron** | — | 🔴 | tape-based, per-key tape start/stop | 8 d |
| **Studio Piano / Strings / Horns** | — | 🔴 | sampled orchestral libraries we must record or license | 20 / 14 / 14 d |
| **Klopfgeist** | — | 🔴 | metronome instrument | 1 d |
| **External Instrument** | External MIDI track + MIDI out | 🟢 | instrument plug-in wrapper (latency comp, audio return) | 2 d |

## Effects — amps & pedals

| Logic | Ours | Status | Gap | Effort |
|---|---|---|---|---|
| **Amp Designer** | Amp | 🟡 | 8 amps × 8 cabs, 2 mics + placement, room, mic pre | 10 d |
| **Bass Amp Designer** | Amp | 🟡 | same engine, bass models | 6 d |
| **Pedalboard** | Overdrive | 🔴 | 35 pedal models, drag board, 4 parallel boards | 30 d |

## Effects — delay & reverb

| Logic | Ours | Status | Gap | Effort |
|---|---|---|---|---|
| **Space Designer** | Reverb (convolution, own window) | 🟢 | re-skin only (UI agent), decay EQ display | 2 d |
| **ChromaVerb** | Reverb | 🟡 | algorithmic engine + room/decay/colour model | 14 d |
| **SilverVerb / EnVerb** | Reverb | 🟡 | two small algorithms as modes | 4 d |
| **Delay Designer** | Delay | 🔴 | up to 26 taps, per-tap pitch/filter/pan, editing display | 18 d |
| **Tape Delay** | Delay | 🟡 | wow/flutter, tape saturation, sync | 5 d |
| **Stereo Delay** | Delay | 🟡 | independent L/R time, crossfeed | 3 d |
| **Echo** | Delay | 🟡 | simple echo mode | 1 d |
| **Sample Delay** | — | 🔴 | sample-accurate delays (utility) | 1 d |

## Effects — modulation

| Logic | Ours | Status | Gap | Effort |
|---|---|---|---|---|
| **Chorus / Ensemble** | Chorus | 🟡 | ensemble voices, sync | 4 d |
| **Flanger** | Chorus | 🟡 | through-zero, feedback, sync | 3 d |
| **Phaser / Microphaser** | Phaser | 🟡 | stages/order, envelope follow | 4 d |
| **Tremolo** | — | 🔴 | sync, shape, stereo phase | 2 d |
| **Rotor Cabinet** | — | 🔴 | rotary speaker (B3) | 8 d |
| **Scanner Vibrato** | — | 🔴 | B3 scanner | 4 d |
| **Ringshifter** | — | 🔴 | ring mod + frequency shifter | 6 d |
| **Spreader** | — | 🔴 | stereo spread | 1 d |

## Effects — distortion

| Logic | Ours | Status | Gap | Effort |
|---|---|---|---|---|
| **ChromaGlow** | — | 🔴 | 5 saturation models, drive/colour/bias | 10 d |
| **Phat FX** | — | 🔴 | multi-effect (filter+dist+mod+comp) | 20 d |
| **Bitcrusher** | — | 🔴 | bit/downsample, drive, mix | 1 d |
| **Clip Distortion / Distortion II / Overdrive** | Overdrive | 🟡 | three character modes | 4 d |
| **AutoFilter / Fuzz-Wah** | Filter | 🟡 | envelope/LFO filter + wah models | 6 d |

## Effects — dynamics, EQ extras, pitch, metering, utility

| Logic | Ours | Status | Gap | Effort |
|---|---|---|---|---|
| **Vintage EQ collection** (Pult EQ, Vintage Console/Graphic/Tube) | Pult EQ | 🟡 + 🔴 | keep Pult; add console/graphic/tube models | 10 d |
| **Match EQ / Linear Phase EQ** | Channel EQ | 🟡 | match capture, linear-phase mode | 12 d |
| **Multipressor** | Multi-Comp | 🟡 | 4-band + lookahead, per-band modes | 8 d |
| **Adaptive Limiter** | Limiter | 🟡 | lookahead mode, true peak | 4 d |
| **Enveloper / Exciter / SubBass** | — | 🔴 | 3 small dynamics/shaping units | 6 d |
| **Pitch Correction / Pitch Shifter / Vocal Transformer** | — | 🔴 | scale-based correction, formant shift | 20 d |
| **MultiMeter / Loudness Meter / Level Meter / Tuner / Test Oscillator / Gain / I-O** | — | 🔴 | metering + utility suite (analyzer needed anyway) | 8 d |

## MIDI FX

| Logic | Ours | Status | Effort |
|---|---|---|---|
| **Arpeggiator** | FL-tools arp exists (note surgery) | 🟡 | 3 d |
| **Chord Trigger** | — | 🔴 | 2 d |
| **Modifier / Transposer / Velocity Processor** | part-transform menu | 🟡 | 3 d |
| **Modulator** | — | 🔴 | 2 d |
| **Note Repeater** | — | 🔴 | 2 d |
| **Randomizer** | — | 🔴 | 1 d |
| **Scripter** | Rhai-based planned | 🔴 | 8 d |

## Built-in features that behave like plug-ins — **phase 2**

⚪ **Drummer / Session Players** (needs a player engine, not a plug-in) · ⚪ **Mastering Assistant**
· ⚪ **Stem Splitter** · ⚪ **Live Loops** · ⚪ **Smart Tempo** (already partly in).

---

## Deliberately not duplicated

- **EQ, Compressor, Limiter, Gate, Multi-Band, multi-band compressor, the main reverb / delay /
  saturation / filter**: the UI agent is reskinning these and they are being extended as *modes*
  (e.g. Logic's compressor circuit types become models inside our compressor), not new plug-ins.
- **De-esser**: listed by the UI agent as ours to build; I will not duplicate it.

## Proposed build order (each its own PR)

1. **Quick Sampler finish** (3 d) — cheapest, already half built, unblocks DMD.
2. **Sampler to EXS class** (8 d) → **Drum Machine Designer** (10 d).
3. **MIDI FX suite** (21 d total, one PR each) — cheap, high perceived value, no DSP risk.
4. **Utility/metering suite** (8 d) — also gives the analyzer/meters every other plug-in needs.
5. **Retro Synth + ES family** (39 d) — merges into our Synth as modes.
6. **Vintage keys** (B3, Clav, Mellotron, EPiano polish) (34 d).
7. **Modulation FX** (32 d).
8. **Amp Designer / Bass / Pedalboard** (46 d).
9. **ChromaVerb / delays** (45 d).
10. **Alchemy-class** (40 d+), **Sculpture** (35 d), **EVOC** (18 d), **pitch suite** (20 d).
11. Sampled instruments (Studio Piano/Strings/Horns, Drum Kit Designer) — content work, not DSP.

**Rough total:** ~500 agent-days of work; the first four steps (~50 d) deliver the most user-visible
value per day and carry the least risk.

## What I need from you

1. **Go-ahead** on this order, or your reordering.
2. **Naming**: we cannot use Apple's names. My proposal: neutral descriptive names in our own
   family (e.g. *Convolution Room* for Space Designer, *Tape Echo* for Tape Delay, *Rotary* for
   Rotor Cabinet). Any name you want to reserve, say now.
3. **Sample content**: Studio Strings/Horns/Piano need real recordings or licensed libraries —
   that is a purchase/licensing decision, not a coding one. Tell me which way you want to go.
4. Confirmation of the **clean-room split**: I write the spec from measuring/running Logic; a
   different pass implements from the spec alone. I will keep those two passes separate in the
   branch history so it is auditable.
