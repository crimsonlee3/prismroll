# Team dynamics — compressor display and meters
Traven: "by default it's showing -88.5 gain reduction"; "it's just the bunch of red lines when doing gain reduction — everything else looks fine"; "capped at 25–30 dB at most"; "GR meters need to slow down, moving too fast"; "the three boxes don't line up — the GR number needs to be on or near the GR needle". Feel like Pro-C (https://www.fabfilter.com/help/pro-c/); research will message Pro-C 2 numbers.
Code: `crates/prowave-app/src/fx_ui.rs` dynamics display (~4130: peak_db, gr_now, push_history; meter block ~4382), `fx_look.rs` meters, `crates/prowave-engine/src/analyzer.rs` History, compressor in `crates/prowave-engine/src/fx.rs`.
Each its own commit with a test:
1. -88.5 dB with no audio → fix the cause; silence reads 0 GR in number, needle and trace.
2. Replace the bunch of red lines with ONE quiet GR trace/area; change nothing else.
3. GR meter/display scale capped at 30 dB.
4. Ballistics: fast attack, slow release, short hold — numbers in a doc comment, tested with a synthetic step; apply to the mixer strip's hosted GR column if it shares code (minimal edit).
5. IN/GR/OUT boxes aligned as one group; GR number at its needle.
6. `docs/dynamics-gap.md`: what we lack vs Pro-C; implement cheap DSP-safe ones (knee, range, dry/wet, auto-gain) by appending params, with a null test for old projects.
Screenshots via scene `mixfx`.
