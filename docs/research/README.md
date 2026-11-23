# FabFilter black-box measurement (team research)

Target: the §9 "FabFilter bundle → Pro Wave stock" build. We own the plug-ins, so this is
black-box measurement of audio we are licensed to run: parameters and their text through the
public AU API, audio in/out, and the public manuals. Nothing is read from inside the bundles, no
code is disassembled, and no names/logos/artwork are copied into the product. Our UI draws its
own controls in the Pro Wave design system.

## The harness

`crates/prowave-plugin-host/examples/measure_au.rs` — finds an installed AU by name through
`prowave_plugin_host::scan_audio_units`, opens it for real audio through
`prowave_plugin_host::load(...)` (48 kHz, 1024-frame blocks, exactly how the engine plays a
plug-in slot), and opens a second, un-rendered instance with AudioToolbox only to read the
unit's own parameter metadata/value text (`ParameterInfo`, `ParameterStringFromValue`,
`ParameterValueFromString`, value strings). Every `--set` is read back from the audio instance,
so a silently refused write is visible instead of faked.

```text
measure_au list [filter]
measure_au params   <name> <out.csv>
measure_au response <name> <out.csv> [--amp 1] [--set NAME=VALUE]...
measure_au static   <name> <out.csv> [--freq HZ] [--hold S] [--from DB --to DB --step DB] [...]
measure_au timing   <name> <out.csv> [--lo DB --hi DB] [--hold S] [--hop N] [...]
measure_au delay    <name> <out.csv> [--seconds S] [...]
measure_au ir       <name> <out.csv> [--samples N] [...]
measure_au multitone <name> <out.csv> [--tone-level DB] [...]
```

`--set NAME=VALUE` accepts the unit's own text (`1000 Hz`, `Bell`, `-6 dB`), an indexed name
(`Used`), `n:0.25` (position along the raw range) or `r:123` (raw AU value). Unknown texts are
rejected instead of guessed; an indexed parameter is looked up from the text the unit itself
returns for each raw step. Every CSV starts with `#` lines naming the AU, the block size, the
latency and every setting that was sent.

Build/run from `pw-research`:

```sh
export PATH="$HOME/.cargo/bin:$PATH" \
       CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home \
       CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=$PWD/target
cargo build --offline --release -p prowave-plugin-host --example measure_au
./target/release/examples/measure_au list fabfilter
./target/release/examples/measure_au params "Pro-Q 4" docs/research/data/proq4-params.csv
```

`response` is an impulse response → 1/24-octave magnitude/phase table 20 Hz–20 kHz with the
reported latency removed from the phase (use `ir` when the latency itself matters). `static`
holds a sine at each level long enough for the dynamics to settle and reports out/in gain and
sample peaks. `timing` is a step (lo → hi → lo) whose envelope is RMS over one period, with
latency removed and peaks included. `delay` finds impulse peaks ≥ 1 ms apart with the latency
removed. `multitone` plays one tone per 1/3 octave and reports each tone's output level, which
shows band-limited dynamics (multiband compressor, dynamic EQ band, de-esser).

## What loaded (all nine installed units load headless — no licence dialog, no main-thread refusal)

| AU | AU id | AU params | writable through our host | reported latency @48 k | spec / data |
|---|---|---|---|---|---|
| Pro-Q 4 | `61756d66:46513470:46616246` | 600 | 512 | 0 | [spec](fabfilter-pro-q4.md), `data/q4-*` |
| Pro-C 2 | `61756d66:46433270:46616246` | 46 | 41 | 0 (even with 20 ms look-ahead) | [spec](fabfilter-pro-c2.md), `data/proc2-*` |
| Timeless 3 | `61756d66:46335473:46616246` | 1007 | 1007 | 0 | [spec](fabfilter-timeless3.md), `data/timeless3-*` |
| Pro-L 2 | `61756d66:464c3270:46616246` | 32 | 15 | **3115 samples (64.90 ms)** fixed | [spec](fabfilter-pro-l2.md), `data/prol2-*` |
| Pro-G | `61756d66:46504772:46616246` | 34 | 31 | 0 (zero-latency look-ahead) | [spec](fabfilter-pro-g.md), `data/prog-*` |
| Pro-MB | `61756d66:46504d62:46616246` | 151 | 148 | **960 samples (20.00 ms)** fixed | [spec](fabfilter-pro-mb.md), `data/promb-*` |
| Pro-DS | `61756d66:46505372:46616246` | 20 | 17 | 720 samples (15 ms) | `data/preds-params.csv` (not specified this round) |
| Pro-R 2 | `61756d66:46523270:46616246` | 136 | 136 | 0 | `data/pror2-params.csv` (not specified this round) |
| Saturn 2 | `61756d66:46533261:46616246` | 951 | 948 | 0 | `data/saturn2-params.csv` (not specified this round) |

All nine instantiated and processed audio at 48 kHz in this configuration. The latency figures
are the AU's `kAudioUnitProperty_Latency` and were verified against the raw impulse onset
(`ir`); Pro-L 2 and Pro-MB keep them fixed when their look-ahead controls move.

### Read-only parameters (a real constraint of the AU parameter API)
The AU marks some controls read-only, so they cannot be automated or measured through
parameters — only changed in the plug-in window (or via a saved state): Pro-Q 4's Processing
Mode/Resolution, Character, Solo, Spectral Enabled and all analyzer/display settings (88
parameters); Pro-L 2's Style, Oversampling, True Peak Limiting, Lock Output, Unity Gain,
Audition and all meter/loudness settings (17); Pro-MB's Processing Mode and Oversampling (3);
Pro-G's Lookahead Enabled, Oversampling and display toggle (3); Pro-C 2's Oversampling,
Lookahead Enabled, Meter Scale and display toggles (5); Pro-DS's Band Processing, Lookahead
Enabled and Oversampling (3). Each spec lists which controls that affects and what could not be
measured because of it.

### Other limits worth knowing
- The harness supplies no transport tempo. Timeless 3 in sync mode falls back to **80 BPM**
  (measured: 1/2 = 1500 ms), while Pro-Wave's engine default is 120 BPM — a host-tempo
  difference to be aware of.
- A one-sample impulse cannot measure a delay's wet gain through interpolation; the `delay`
  CSVs are for tap times/pan, and the specs say so. Steady multitone (`multitone`) is the tool
  for gain.
- The metering/LUFS/analyzer content of Pro-L 2, Pro-MB, Pro-Q 4 and Pro-C 2 is GUI state, not
  AU parameters: the specs give the meter scales the read-only parameters expose and recommend
  the display data our engine must publish for the §9 boards.

## Data inventory

- `data/<plugin>-params.csv` — every AU parameter: index, AU id, host-writable index, name,
  unit, raw min/max/default, default text, flags, writable, the unit's text at 0/25/50/75/100 %
  of the range, the `ParameterValueStrings` array (when the unit has one) and the *authoritative*
  per-step text (`steps`, read back with `ParameterStringFromValue`; a unit may return the
  value-strings array in an order that does not follow the raw values — FabFilter's
  `Dynamics Auto` does).
- `data/<plugin>-<test>.csv` — measured behaviour: `response-*` (1/24-oct impulse magnitudes +
  phase), `static-*` (transfer/GR vs input with peaks), `timing-*` (step envelope), `delay-*`
  (tap times/levels/pans), `ir-*` (raw impulse, latency not removed; header has the onset and
  reported latency), `multitone-*` (per-1/3-oct gain under a steady field).
- `timing-*` CSVs are decimated for the repository: every row up to 30 ms, then at most one row
  per 1.5 ms. Regenerate full resolution with one harness call (the header of each CSV contains
  the exact command's settings).

## Specs
`fabfilter-pro-q4.md`, `fabfilter-pro-c2.md`, `fabfilter-timeless3.md`, `fabfilter-pro-l2.md`,
`fabfilter-pro-g.md`, `fabfilter-pro-mb.md` — each with the full parameter list, the measured
behaviour, the GAP LIST against our equivalent in `crates/prowave-engine/src/{eq,fx}.rs`, and the
top behaviours for a one-to-one feel. `fabfilter-extras.md` records Pro-DS / Pro-R 2 / Saturn 2
for the next round.
