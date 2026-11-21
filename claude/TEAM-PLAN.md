# Stock plug-ins: how the work is split (team plan)

> **Checkout ownership: the PMO & Special Projects Office owns this checkout.** One owner per file,
> no two sessions writing the same file at once, and the PMO decides build/install/announce. See
> `claude/COMMS/README.md` for the full standing rule.

Traven's bar, verbatim: **"I want those plugins to be exactly the way Claude drew them and had the
functionality of like the FF or the bugs"** — i.e. the mockups in `claude/plugin-design/` *to the
pixel*, with FabFilter-class functionality, not a lookalike shell.

Two rules make big parallel work safe here:

1. **Ownership is by file, never by feature.** Two agents editing one file is how a good design gets
   destroyed; every file below has exactly one owner at any time.
2. **Consumers code against an interface, never against another agent's internals.** Every seam is
   named below with its exact signature, so integration is one line, not a merge.

## Ownership map

| Area | Files | Owner | Status |
|---|---|---|---|
| Analysis path | `crates/prowave-engine/**` (new `analyzer.rs`) | **engine-tap** | in progress |
| Preset + MIDI state | `crates/prowave-project/**`, `prowave-app/src/project_io.rs`, new `fx_presets.rs`, `midi_learn.rs` | **fx-presets** | in progress |
| Plug-in windows | `prowave-app/src/fx_look.rs`, `fx_ui.rs` | **fx-live** | in progress |
| EQ depth (DSP) | `prowave-engine/src/fx.rs`, `pult_eq.rs` | *unassigned — starts only after engine-tap releases the engine crate* | phase B |
| Fidelity review | read-only; writes only `claude/FIDELITY-REPORT.md` | *unassigned — phase C* | phase C |

Nobody else touches another row's files. Adding a field to the project file is **fx-presets only**.
Adding an engine command is **engine-tap only** until it hands over.

## The seams (exact signatures to code against)

```rust
// engine-tap, in prowave_engine::analyzer
impl Spectrum {
    pub fn bins(&self) -> &[f32];      // dB, 512 bins, 20 Hz..20 kHz
    pub fn sample_rate(&self) -> f32;
}
impl History {
    pub fn peak(&self) -> f32;
    pub fn rms(&self) -> f32;
    pub fn reduction_db(&self) -> f32;
    pub fn trace(&self) -> &[(f32, f32)];  // (seconds ago, reduction dB)
}

// fx-presets, in crate::fx_presets
pub fn list(kind: FxKind) -> Vec<String>;                 // factory first, then user, A-Z
pub fn load(kind: FxKind, name: &str) -> Option<[f32; MAX_FX_PARAMS]>;
pub fn save(kind: FxKind, name: &str, params: [f32; MAX_FX_PARAMS]);
pub fn delete(kind: FxKind, name: &str);
pub fn next(kind: FxKind, current: &str) -> Option<String>;
pub fn previous(kind: FxKind, current: &str) -> Option<String>;
pub fn snapshots(insert: &Insert) -> [Snapshot; 4];       // A/B/C/D
```
If a symbol is missing when a consumer is written, the consumer adds a **local adapter with the same
signature** and says so in its report — never a second implementation of the same idea.

## Phases

**A (running).** engine-tap: analyzer, wait-free. fx-presets: presets, A/B/C/D, MIDI Learn, project
fields. fx-live: analyzer drawing, EQ nodes and click-to-add bands, preset UI, undo/redo/help,
dark + light theme, oversampling switch (gated off where unsupported, never faked).

**B.** EQ to Pro-Q class in the engine, once the engine crate is free: more bands (and the
`MAX_FX_PARAMS` raise + project migration that implies), per-band type/slope, dynamic EQ, phase
modes, oversampling that reports latency. Owner: one agent, `fx.rs`/`pult_eq.rs` only.

**C.** Fidelity review, independent of all writers: an agent that has never seen the code compares
our rendered windows against the mockups element by element (heights, radii, colours, type sizes,
positions), and writes `claude/FIDELITY-REPORT.md` listing every difference with its number. No
edits. The report drives the next commit.

## Definition of done (per window)

1. Every element in the mockup exists in our window at the mockup's measurement, or is listed in the
   fidelity report with the reason it cannot be.
2. Every control that is drawn **does something**. An inert control is a bug, not a placeholder.
3. The display is **alive**: spectrum, level history and GR trace move while audio plays.
4. `cargo test -p prowave-app --offline` green, with a test per new behaviour (format changes get a
   migration test).
5. A screenshot of the window is rendered and inspected, side by side with its mockup, before the
   work is called finished.

## What "exactly like the mockup" means in practice

- Numbers come from the mockups' own CSS/SVG (they already do in `fx_look.rs`), not from the prose
  doc when the two disagree.
- Fonts: the mockups use Inter and JetBrains Mono. Bundling them (OFL) is required for true
  fidelity; until then the shape/measurements match and the typeface does not — a listed gap.
- Backdrop blur is not available in egui; the glass panel reproduces the tint, border and highlight,
  and the missing blur is listed as a gap rather than approximated silently.
