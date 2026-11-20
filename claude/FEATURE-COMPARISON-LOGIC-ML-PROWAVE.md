# Logic Pro vs ML Studio vs Pro Wave — Full Feature Comparison

> Exported from the Claude doc https://claude.ai/artifact/D7fhZjRf3SWxJPY9CdeMYw (rev 7). The doc is dated
> 2026-11-20, written for Traven Lee. **Status as of that morning (Pro Wave builds 1–2).** Several 🟡 and ❌ marks have
> changed since; for example AU instruments, automation lanes and plug-in slots. `HANDOFF.md` and
> `claude/LOGIC-SPEC.md` have the current status.

## Summary

Pro Wave already has the core of Logic (tracks, regions, Piano Roll, mixer, automation, plugin effects) but is roughly
a third of the way to full Logic Pro 13. Its own count is 104 of 181 menu commands working and 25 of 77 roadmap items
done. ML Studio fills different holes, mostly FL-style ones.

- **Pro Wave is strongest at:** Logic's layout and workflow, a smooth GPU-drawn screen, Logic-style automation modes,
  delay compensation, and plugins that run in their own process (a crash can't take the DAW down).
- **ML Studio adds what Pro Wave lacks:** FL project open/save, VST3/CLAP/VST2 instruments, sidechain, offline export
  to MP3/FLAC/OGG with stems, an audio editor (Tesla), about 45 stock effects, a mastering assistant, MIDI-controller
  linking and remote collab.
- **Biggest gaps against Logic, neither has them:** Session Players, Live Loops, Stem Splitter, Smart Controls,
  Dolby Atmos and surround, control surfaces, track freeze, multi-output instruments, Logic's 40+ stock instruments and
  80+ effects, and Logic 13's AI Assistant and unified Browser.
- **You run Logic 11.0.1.** Apple's guide is now at Logic Pro 13, so this list covers 11, 12 and 13.

## How this was built

Each column comes from that product's own documentation, checked against code where it mattered.

- **Logic Pro:** Apple's [Logic Pro User Guide for Mac](https://support.apple.com/guide/logicpro/welcome/mac) (every
  chapter), [What's new in Logic Pro 13](https://support.apple.com/guide/logicpro/whats-new-in-logic-pro-13-lgcp4a62a494/mac),
  [What's new in Logic Pro 12](https://support.apple.com/en-md/guide/logicpro/lgcp4a62a494/mac) and the
  [release notes](https://support.apple.com/en-us/109503).
- **Pro Wave:** its README, ROADMAP ("Controls that do nothing yet") and source on our `pro-wave` branch, including
  instrument plug-ins added in our build 2.
- **ML Studio:** its feature table (Lemon Studio README, 2026-11-11) plus its code (release v2026.11.19.1).
- **Status marks:** ✅ works · 🟡 partly · ❌ missing.
- **REA and Craft Anything** were not used for this list: Apple's guide already names every feature. They come in for
  matching how Logic behaves and reading its files (see the last section). Both need your Mac, and Craft Anything
  isn't installed yet.

## Feature table

Pro Wave is complete or nearly complete in about a third of Logic's areas; the table runs in the order of Apple's guide.

| Logic Pro area | What Logic Pro 13 has | Pro Wave | ML Studio |
| --- | --- | --- | --- |
| Projects | Tempo, key, signature, sample rate; alternatives, backups, templates, consolidate, clean up | 🟡 Projects, tempo and signature map; no alternatives, templates or Close | 🟡 FL projects (FL 24.2+); several arrangements |
| Track types | Audio, software instrument, Drummer and Session Player, Pattern, aux, VCA, folder, external MIDI, track stacks | ✅ All of these types; summing stacks partly | 🟡 FL channels and mixer tracks |
| Track tools | Freeze, alternatives, protect, hide, groove track, articulations | ❌ Freeze is a label only; no alternatives | 🟡 FL equivalents |
| Instrument plug-ins | AU instruments, multi-output | 🟡 AU instruments (our build 2); no VST3, CLAP or multi-out | ✅ CLAP, VST3, VST2 (and AU in ML) |
| Effect plug-ins | AU effects, plug-in manager | ✅ AU, VST3, CLAP, LADSPA, each in its own process | ✅ CLAP, VST3, VST2, AU; presets, favourites |
| Sidechain | Side chain from any track or bus in the plug-in header | ❌ | ✅ CLAP and VST3 effects |
| Audio recording | Takes, take folders, comping, punch, Flashback Capture | 🟡 Recording, cycle takes, Capture Recording; comping partly | 🟡 One-click recording, take lanes, comping |
| MIDI recording | Overdub, merge, Note Repeat, step input, MIDI capture | 🟡 Recording, count-in, cycle; no Note Repeat | 🟡 Loop record, step edit, controllers |
| Piano Roll | Tools, quantize, scale quantize, MIDI draw, Note Repeat, colours | ✅ Tools, time and scale quantize, velocity lane | ✅ Full FL tool set (chop, strum, arpeggiate, randomize…) |
| Step Sequencer and Pattern regions | Patterns, chords, per-step repeats | 🟡 Step Editor and Pattern tracks; view partly greyed | ✅ FL channel rack |
| Session Players | Drummer, Bass Player, Keyboard Player (AI) | 🟡 Drummer track type, no AI player | ❌ |
| Live Loops | Cells, scenes, Remix FX | ❌ | ❌ |
| Score | Notation, parts, lyrics, chord grids | 🟡 Score view, MusicXML export | ❌ |
| List editors and Transform | Event, Marker, Tempo, Signature lists; MIDI Transform | ✅ Event List, MIDI Transform | 🟡 Event lanes |
| Audio editing | Audio Track Editor, Audio File Editor | 🟡 Gain, fades, crossfades, reverse, normalize | ✅ Tesla (Edison-style editor) |
| Flex Time and Pitch | Monophonic, polyphonic, slicing, Flex Pitch editing | 🟡 Flex Time and Pitch | 🟡 12 stretch modes, vocal tune |
| Smart Tempo | Tempo detection, beat mapping, follow | 🟡 Detect tempo, follow a recording | ❌ |
| Stem Splitter | Vocals, bass, drums, other; Logic 13 splits drum pieces | ❌ Menu greyed | ❌ |
| Mixer | Channel strips, sends, aux, buses, VCA, groups | ✅ | ✅ Analog and compact mixers |
| Multi-output instruments | Aux channels per output | ❌ | 🟡 To check |
| Automation | Read, Touch, Latch, Write; region automation; ramps | ✅ Every mode; no master-strip lanes | 🟡 Clips; no movement recording into clips |
| Smart Controls and MIDI learn | Macro screens, hardware mapping | ❌ | ✅ Link any knob to a controller |
| Delay compensation | All plug-ins | ✅ | 🟡 Playback and export |
| Stock instruments | 40+: Alchemy, Sampler, Quick Sampler, ES2, Retro Synth, Drum Machine Designer, Studio Piano/Bass/Strings/Horns, Vintage keys | 🟡 Synth, Sampler, Drum Machine, Electric Piano, SoundFont, Hydrogen kits | 🟡 Sampler, 3xOsc, Citrus FM, ML Plasma |
| Stock effects | 80+: EQs, dynamics, ChromaVerb, Space Designer, Amp Designer, Pedalboard, Beat Breaker, ChromaGlow | 🟡 14: Channel EQ, Multi EQ, Pult EQ, Compressor, Multiband, Gate, Limiter, Space Designer, Delay, Chorus, Phaser, Overdrive, Filter, Amp | 🟡 About 45 Lemon and ML effects |
| Mastering | Mastering Assistant | 🟡 Master-bus effects and presets | ✅ Master Assistant |
| Browser and Library | Unified Browser, Apple Loops, Sound Library, AI sound search (13) | 🟡 Library patches; loop browser partly | 🟡 Browser and sound library |
| Bounce and export | Offline bounce, stems, WAV/AIFF/MP3/M4A, Bounce in Place | 🟡 Real-time WAV only; Bounce in Place | ✅ WAV, FLAC, MP3, OGG; stems; offline |
| Project import | Logic, GarageBand, AAF, Final Cut XML, MIDI, MusicXML | 🟡 MIDI, MusicXML, GarageBand audio, Logic metadata, Hydrogen, Guitar Pro | 🟡 FL projects, MIDI |
| Surround and Atmos | Dolby Atmos, binaural, 3D panner | ❌ | ❌ |
| Video and sync | Movies, MTC, MMC, Ableton Link, MIDI clock | 🟡 MIDI clock and MTC in/out | 🟡 Clock and MTC out, clock in |
| Control surfaces | Mackie, Logic Remote, controller assignments | ❌ | 🟡 MIDI controller links |
| Environment | Objects, transformers, layers | ❌ | ❌ |
| AI Assistant (Logic 13, beta) | Commands in plain language | ❌ | ❌ |
| Remote collaboration | Not in Logic | ❌ | 🟡 os-collab crate |

## Worth keeping from ML Studio

These go beyond Logic and are already built, so we port them instead of writing them again.

- **FL project reading and writing** (`os-flp`), with the FL gain laws we measured for FL2Logic.
- **FL-style beat making:** channel rack, Piano Roll tools (chop, strum, arpeggiate, randomize, claw machine), FL's
  quantize templates.
- **Tesla audio editor**, after FL's Edison.
- **Twelve time-stretch modes** and vocal tune.
- **Export:** WAV, FLAC, MP3 and OGG at once, stems, offline.
- **Controller links:** any knob to any MIDI control, Multilink.
- **Master Assistant** and the analog-style mixer view.
- **Channel-strip view** of plug-ins (Waves-only in ML; you want it for Evertone, noshigeSound and FabFilter).
- **Remote collab** (`os-collab`).

## Build order

What you need to make and mix a beat every day comes first; Logic's deeper and rarer features come later.

**Phase A: make and mix beats in it**

1. VST3 and CLAP instruments, multi-output instruments (drum machines to separate channels).
2. Sidechain in the plug-in header, Logic-style.
3. Offline bounce, MP3/FLAC/AIFF, stems (port ML Studio's export).
4. Track freeze (needed on a 16 GB M1 with heavy sessions).
5. MIDI learn and Smart Controls.
6. Finish Sampler, Quick Sampler and Drum Machine Designer.

**Phase B: bring your projects in**

7. FL projects (port `os-flp` + FL2Logic gain and routing rules).
8. Logic projects (the ProjectData decoding from our CAP-L captures).
9. Studio One 5.5 `.song`, then DAWproject.

**Phase C: Logic's depth**

10. Take folders and comping, Flashback Capture, Note Repeat.
11. Flex Time and Pitch editing, Smart Tempo and beat mapping.
12. Step Sequencer and Pattern regions in full; FL channel rack as an option.
13. Audio File Editor (port Tesla), Stem Splitter.
14. Track and project alternatives, templates, Close.
15. Browser, Apple Loops and loop audition.
16. Live Loops, Session Players, Score in full.

**Phase D: the long tail**

17. Logic's 40+ instruments and 80+ effects, by category, each tested against Logic by ear.
18. Mastering Assistant, Atmos and surround, video, control surfaces, Environment, an AI assistant.

Alongside every phase: speed on the M1 (all cores, audio workgroups), the interface styles (Logic / Studio One / FL /
Pro Tools / your own) and remote collab.

## Where REA and Craft Anything come in

The user guide says what each feature does; reverse engineering is for how Logic does it exactly, and for its files.

| Job | Why the guide isn't enough | Tool |
| --- | --- | --- |
| Logic project files (ProjectData) | Undocumented binary format; we have decoded tracks, buses, sends and automation from captures | REA (with Ghidra) + more CAP-L captures on your Mac |
| How Logic sounds | Pan law, fader curve, Channel EQ and compressor curves must null against Logic | Test renders in Logic vs Pro Wave, compared by measurement |
| How Logic feels | Exact tool behaviour, snapping, key commands, editor layouts | Craft Anything: study Logic's screens, then compare our build with Logic |
| Studio One 5.5 `.song` | Partly documented; needs captures | REA + captures |
| Plug-in channel-strip views | How each plug-in exposes its parameters | Read each plug-in's parameter list (no binary work) |

To start: install Craft Anything on your Mac (ArtCraft Launcher) and connect its MCP server to me, and keep the Mac
connected when you want me to run REA there. *(Since done: Craft Anything 0.6.1 is installed and connected.)*

## Sources

- [Logic Pro User Guide for Mac](https://support.apple.com/guide/logicpro/welcome/mac)
- [What's new in Logic Pro 13](https://support.apple.com/guide/logicpro/whats-new-in-logic-pro-13-lgcp4a62a494/mac)
- [What's new in Logic Pro 12](https://support.apple.com/en-md/guide/logicpro/lgcp4a62a494/mac)
- [Logic Pro for Mac release notes](https://support.apple.com/en-us/109503)
- [Apple Newsroom: Logic Pro assistant and Stem Splitter, October 2026](https://www.apple.com/newsroom/2026/10/apple-creator-studio-adds-powerful-new-ai-features-and-even-more-creative-tools/)
- Pro Wave README and ROADMAP (branch `pro-wave`); ML Studio / Lemon Studio README and code (`our-daw`, release v2026.11.19.1)
