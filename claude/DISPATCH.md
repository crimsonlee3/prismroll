# Dispatch — every approved design screen to the team that builds it

Source: `claude/DESIGN-HANDOFF-2.md` (and `~/Downloads/handoff/design-round-2/`). Order = the handoff's
own "Start here": §1–§8 approved screens → §8a/§8c → §9 FabFilter bundle → §10 analog set, with engine
tickets **E0 then E1** in front.

| Design | Section / board | Team | State |
|---|---|---|---|
| Analyzer 20 Hz–20 kHz (bug) | §8b **E0** | `analyzer` | 🔵 building |
| Main window + palettes (Dark/Light/Black with coloured mixer) | §1, §2, E8, E9 | `mainui` | 🔵 building |
| EQ spectral dynamics | §8b **E1**, `EQ-4-Spectral` | `spectral` | 🔵 building (dedicated) |
| EQ dynamic band finish (auto threshold, attack/release, sidechain source), empty start, ±30 dB | `EQ-1-Empty`, `EQ-2-Band`, `EQ-3-Dynamic`, E2 | `eq` (done to date; remaining items in its report) | ✅ core shipped |
| Compressor: waveform view + single GR band + meters; Pro-C layout | `Compressor-2`, E3 | `dynamics` | ⚪ queued |
| Limiter, Noise Gate, Multipressor | §9 (`Limiter-2`, `NoiseGate-2`, `Multipressor-2`) | `dynamics` (second pass) | ⚪ queued |
| Delay (FabFilter/Logic layout) + delay motion | `Delay-2`, `Delay-Motion`, E4 | `motion` | ⚪ queued |
| Chorus/Phaser motion | `ChorusPhaser-Motion`, E5 | `motion` | ⚪ queued |
| Filter, MicroFilter, De-esser | `Filter-2`, `MicroFilter-2`, `DeEsser-2` | `gui` (windows) | ⚪ queued |
| Track tools, Smart Tool | `tools` (done), Smart Tool polish | `tools` | ✅ shipped |
| GUI audit + polish + fonts | `GUI-AUDIT.md`, handoff §2/§8a tactile | `gui` | ⚪ queued |
| Quick Sampler | `QuickSampler-2`, E6 | `autosampler` (with Auto Sampler E7) | ⚪ queued |
| Auto Sampler | `AutoSampler-Run/Result`, E7 | `autosampler` | ⚪ queued |
| Tactile passes, pan stereo-field popover, Settings | §8a, §8c, E10, E11 | `mainui` (second pass) | ⚪ queued |
| Analog faceplates + Logic mapping | §10, `ANALOG-LOGIC-CONVERSION.md` | `analog` | ⚪ queued |
| FabFilter measurement evidence | §9 references | `research` | ⚪ queued |

**Concurrency rule:** two teams building at once, a third only if the first two are steady on the Flash
route (the Opus route died twice on us). Merge path: `team/*` → `delivery/main` → `pro-wave`, PMO
reviews and installs.
