# Analog unit conformance checklist (house rules)

Every analog plug-in (and every new unit) must keep these true. The check column is the
automation that enforces it — run the engine suite and the two scripts on every unit build.

| # | Rule | Automated check |
|---|---|---|
| 1 | **0 VU sweet spot**: at the unit's defaults, a −18 dBFS RMS signal already engages gain reduction (the threshold/drive defaults sit at 0 VU). | `cargo test -p prowave-engine --lib every_analog_compressor_engages_at_zero_vu_with_its_defaults` |
| 2 | Finite, bounded at every control extreme, silent at rest. | `…::tests::the_analog_units_are_finite_bounded_and_silent_at_rest` |
| 3 | Program-dependent release: a sustained hold releases slower than a short hit. | `…fet_release_stretches_after_a_sustained_hold`, `…opto_…`, `…bus_…` |
| 4 | Quality modes render the same gain (Eco 2× / Normal 4× / HQ 8×), latency scales. | `…::tests::the_quality_modes_render_the_same_gain_at_lower_cost` |
| 5 | Aliasing < −80 dBc on the capture's alias tones (do not copy the references' −23…−38 dBc). | `python3 tools/analog_fit/metrics.py capture_v2.json capture_v2.wav <render.f32>` — read the "alias" lines |
| 6 | Release/attack fit the brief's targets per burst hold. | `python3 tools/analog_fit/analyze.py capture_v2.json capture_v2.wav <render.f32>` |
| 7 | **Saved projects keep their stored values** — appended parameters fill with defaults only when absent (`FxKind::migrate_params`), so old sessions never re-default. | `…::tests::…migrate…` (the param-migration tests); review every new param as appended-only |
| 8 | Every parameter is reachable: on a faceplate, in the Advanced drawer, or via the common I/O bottom bar. | `cargo test -p prowave-app --bin prowave every_parameter_is_either_on_the_faceplate_or_known_to_be_in_the_advanced_drawer` |
| 9 | i18n: every `tr("…")` has a line in all 16 locale files. | `cargo test -p prowave-app --bin prowave every_language_translates_every_text` |
| 10 | CPU: per-instance share of one core at Normal quality ≤ ~10 % (Eco ≤ ~5 %). | the `cpu share` line from `cargo run -p prowave-engine --release --example analog_render -- <unit> <in.f32> <out.f32>` |
| 11 | AU wrapper: auval completes without crashing; Cocoa face opens; the five-component bundle re-signs. | `auval -v aufx pwF1 PWAV` (expect `AU VALIDATION FAILED` only on the two preset notes — the real AUPreset format is open work) |

New-unit gate (when a capture exists): run 1, 2, 3, 5, 6, 10 against the unit before Traven
hears it; only then wire the faceplate (printed scales must match the DSP ranges exactly).
| 12 | **Auto Gain** on every analog compressor: default **off** (and off while measuring captures); when on, reads for a moment then level-matches the output to the input, leaving the manual make-up to the user. | `cargo test -p prowave-engine --lib auto_gain_level_matches_the_input` |
