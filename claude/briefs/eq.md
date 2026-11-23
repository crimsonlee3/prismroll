# Team eq — one EQ that feels like Pro-Q
Traven: "I don't know what the multi-band EQ is for — the regular EQ should be it. Dynamic bands are off and too hard to use, not simple like FabFilter. I should feel like I'm using the FabFilter EQ." "Boost and cut are capped at ±18 dB — should be 30–40, even 50." Top priority: dynamic bands.
Code: engine `crates/prowave-engine/src/eq.rs` (12 bands, index = band*10+field), window in `crates/prowave-app/src/fx_ui.rs` (band_specs, EQ display, band panel, Sketch). Manual: https://www.fabfilter.com/help/pro-q/ ; research team will message Pro-Q 4 numbers.
Steps, each its own commit with tests:
1. One EQ: remove Multi-Band EQ from every insert menu; old MultiEq projects still load, open as the same EQ window, null-test identical.
2. Starts empty like Pro-Q (fresh instance = flat, no bands; click/double-click per the manual creates a band with a type chosen by position). Existing projects keep their bands.
3. Dynamic EQ the Pro-Q way: one drag on the node ring (or the gain knob's outer ring) sets dynamic range; threshold Auto by default (add auto threshold in eq.rs if missing); the range drawn as a shaded band on the curve moving with audio. Off by default, one gesture turns it on.
4. Gain range ±30 dB (Pro-Q 4's; confirm), display scale reaches it; migrate normalized Gain automation lanes + MIDI-learn mappings (format version bump, old norm → old dB → new norm) with a test that an old lane drives the same dB.
5. Compact Pro-Q band panel under the selected node (shape, slope, freq/gain/Q with dyn ring on gain, bypass/solo/delete, prev/next); Shift fine, Option-click reset, wheel = Q; analyzer pre/post on by default.
Screenshots: empty EQ, one band, a dynamic band with its shaded range (scene `mixeq`).
