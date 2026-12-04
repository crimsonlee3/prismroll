# Slint port — feature tracker

Every module of `crates/prowave-app/src` (egui app), who owns its Slint port, and where it
stands. **Update the Status column in the same commit as the work.** "Reused unchanged" means
the module is logic the Slint window already calls (model, engine bridge, file formats) or
needs no screen; check it is really UI-free before skipping it.

| Module | Lines | Team | Status |
|---|---:|---|---|
| `analog_ui.rs` | 5334 | D · Plug-in windows | Not started |
| `apple_loops.rs` | 461 | — (logic, reused as is) | Reused unchanged |
| `arp_ui.rs` | 1099 | D · Plug-in windows | Not started |
| `audio_prefs.rs` | 204 | F · Dialogs & settings | Works: Settings > Audio reads and saves device/buffer; a change reopens the engine |
| `audio_rec.rs` | 838 | F · Dialogs & settings | Not started |
| `auto_sampler.rs` | 4494 | — (logic, reused as is) | Reused unchanged |
| `automation.rs` | 1534 | B · Arrange | Not started |
| `bench.rs` | 975 | A · Shell | Not started |
| `bounce.rs` | 702 | — (logic, reused as is) | Reused unchanged |
| `channel_format.rs` | 551 | B · Arrange | Not started |
| `clock_follow.rs` | 233 | — (logic, reused as is) | Reused unchanged |
| `clock_in.rs` | 192 | — (logic, reused as is) | Reused unchanged |
| `drag_drop.rs` | 191 | — (logic, reused as is) | Reused unchanged |
| `drop_import.rs` | 1117 | — (logic, reused as is) | Reused unchanged |
| `drum_kit.rs` | 239 | — (logic, reused as is) | Reused unchanged |
| `drum_machine_ui.rs` | 367 | D · Plug-in windows | Not started |
| `engine_sync.rs` | 3820 | — (logic, reused as is) | Reused unchanged |
| `event_list.rs` | 701 | E · Editors | Placeholder tab |
| `file_browser.rs` | 1343 | A · Shell | Not started |
| `file_commands.rs` | 833 | A · Shell | Not started |
| `fl_tools_ui.rs` | 642 | E · Editors | Not started |
| `flex_edit.rs` | 1573 | B · Arrange | Not started |
| `fonts.rs` | 190 | A · Shell | Not started |
| `freeze.rs` | 960 | — (logic, reused as is) | Reused unchanged |
| `fx_blocks.rs` | 2104 | — (logic, reused as is) | Reused unchanged |
| `fx_look.rs` | 3407 | D · Plug-in windows | Not started |
| `fx_presets.rs` | 2237 | D · Plug-in windows | Not started |
| `fx_ui.rs` | 12420 | D · Plug-in windows | Partial: Channel EQ (graph, band nodes, and FREQ/GAIN/Q sliders for the selected band), Compressor, FET 76 (five faceplate controls on the unit's plate) Opto 2A (Peak Reduction / Gain / Input on a cream plate with the COMP-LIMIT switch) Console EQ (Input, Low/Mid/High gain and frequencies, Output, EQ IN, PHASE, HIGH PASS) and Tube EQ (Input, low boost/atten, high boost with bandwidth/atten and their frequency selectors, drive, mode, output) have bespoke faces. Every other stock unit opens the shared plate (`fx/plate.slint`): its name and a subtitle on the plate, one knob per engine parameter in the engine's order with names, ranges and units, in a scrolling grid (Space D's 34 parameters need it). The old slider window is only the fallback; the first knob grid (`fx/knob_face.slint`) is deleted |
| `garageband.rs` | 124 | — (logic, reused as is) | Reused unchanged |
| `graphics.rs` | 302 | A · Shell | Not started |
| `groove.rs` | 342 | B · Arrange | Not started |
| `group_editor.rs` | 80 | D/E/F (check) | Not started |
| `groups.rs` | 153 | — (logic, reused as is) | Reused unchanged |
| `hosted_plugins.rs` | 2476 | D · Plug-in windows | Works: third-party editors open from the insert picture |
| `i18n.rs` | 550 | A · Shell | Not started |
| `import.rs` | 177 | — (logic, reused as is) | Reused unchanged |
| `import_convert.rs` | 249 | — (logic, reused as is) | Reused unchanged |
| `import_report.rs` | 236 | F · Dialogs & settings | Not started |
| `inspector.rs` | 1628 | B · Arrange | Not started |
| `ir_files.rs` | 250 | — (logic, reused as is) | Reused unchanged |
| `library.rs` | 724 | A · Shell | Not started |
| `logic_project.rs` | 2968 | F · Dialogs & settings | Works: import + colour-coded Import Report window (levels guessed from words; give lines a status) |
| `main.rs` | 4287 | A · Shell | Partial: transport, frame loop, Open, Save / Save As (Cmd-S, Shift-Cmd-S, Save pill), undo/redo (Cmd-Z, Shift-Cmd-Z), a Menu button with File/Edit/View/Look entries, Bounce Project (Cmd-B: asks where, runs bounce::Bounce, writes WAV/FLAC through the same code as the egui window, status line reports the file), Open Recent (recent_files::Recent, opening a project resets the editor state and restarts the engine's song), `--slint-shot`. Missing: a native macOS menu bar, recording, MIDI in/out, updater |
| `marker_track.rs` | 225 | — (logic, reused as is) | Reused unchanged |
| `menus.rs` | 1974 | A · Shell | Not started |
| `midi_file.rs` | 1518 | — (logic, reused as is) | Reused unchanged |
| `midi_fx.rs` | 1534 | D · Plug-in windows | Not started |
| `midi_fx_ui.rs` | 424 | D/E/F (check) | Not started |
| `midi_in.rs` | 314 | — (logic, reused as is) | Reused unchanged |
| `midi_learn.rs` | 436 | — (logic, reused as is) | Reused unchanged |
| `midi_out.rs` | 997 | — (logic, reused as is) | Reused unchanged |
| `mixer.rs` | 8358 | C · Mixer | Partial: strips, meters, readouts, pan, M/S, all-buttons, third-party GR, insert menu (bypass, disable, remove, move left/right), OUTPUT and SENDS rows (output picker, add-a-send, right-click removes, level drag, pre/post, dB read-out, vertical drag on a send row swaps it with its neighbour), automation mode pill. The GRP row under a strip's sends cycles None and the project's mix groups (making Group 1 the first time it is asked for, MixGroup::new with every attribute on). A vertical drag on an insert's faceplate swaps it with its neighbour (a drag past 22 px), and a plain click still opens the face because the plate now opens on pointer-up only when the pointer did not drag. Missing: the group editor and its attribute toggles |
| `model.rs` | 4646 | — (logic, reused as is) | Reused unchanged |
| `mtc_in.rs` | 324 | — (logic, reused as is) | Reused unchanged |
| `musical_typing.rs` | 1020 | — (logic, reused as is) | Reused unchanged |
| `native_menu.rs` | 433 | A · Shell | Not started |
| `new_track_dialog.rs` | 152 | B · Arrange | Not started |
| `note_edit.rs` | 272 | E · Editors | Not started |
| `palette.rs` | 996 | A · Shell | Works: all five palettes drive the Slint Theme; the choice is saved and shared with the egui window |
| `patches.rs` | 513 | — (logic, reused as is) | Reused unchanged |
| `pattern.rs` | 1426 | — (logic, reused as is) | Reused unchanged |
| `piano_roll.rs` | 5201 | E · Editors | Placeholder tab in the dock |
| `plugin_manager.rs` | 794 | F · Dialogs & settings | Not started |
| `plugin_picker.rs` | 1494 | F · Dialogs & settings | Partial: the empty insert slot's + opens a picker of the engine's stock effects (choosing adds it and opens its face). Third-party plug-ins still come from the egui window |
| `plugin_products.rs` | 961 | D · Plug-in windows | Not started |
| `plugin_status.rs` | 79 | — (logic, reused as is) | Reused unchanged |
| `plugins.rs` | 1602 | D · Plug-in windows | Not started |
| `project_io.rs` | 4193 | — (logic, reused as is) | Reused unchanged |
| `project_settings.rs` | 689 | F · Dialogs & settings | Appearance (five look cards) and Audio (device, buffer, rate, latency) work; other pages are placeholders |
| `quick_sampler_ui.rs` | 1793 | D/E/F (check) | Not started |
| `recent_files.rs` | 164 | A · Shell | Not started |
| `recorder.rs` | 886 | — (logic, reused as is) | Reused unchanged |
| `recovery.rs` | 309 | A · Shell | Not started |
| `region_edit.rs` | 1270 | — (logic, reused as is) | Reused unchanged |
| `region_params.rs` | 386 | — (logic, reused as is) | Reused unchanged |
| `round3_ui.rs` | 1612 | D/E/F (check) | Not started |
| `sampler_load.rs` | 938 | — (logic, reused as is) | Reused unchanged |
| `sampler_view.rs` | 1252 | — (logic, reused as is) | Reused unchanged |
| `score.rs` | 1409 | E · Editors | Placeholder tab |
| `score_export.rs` | 378 | — (logic, reused as is) | Reused unchanged |
| `scripter.rs` | 322 | — (logic, reused as is) | Reused unchanged |
| `side_panes.rs` | 81 | A · Shell | Not started |
| `signature_track.rs` | 251 | — (logic, reused as is) | Reused unchanged |
| `slint_fx.rs` | — | D · Plug-in windows | New: the Channel EQ face (curve from `eq_response_db`, nodes from `eq::index`, drag = frequency/gain, click = pick or add a band) and the Compressor face (knobs = COMP_PARAMS, threshold line, live GR/IN/OUT). The Compressor's Character / Knee / Mix controls are not drawn: the engine's compressor has no such parameters |
| `slint_ui.rs` | 1100 | D/E/F (check) | Partial: five looks, Settings Appearance + Audio, Channel EQ windows, `--slint-shot` pictures. Missing: the other faces (D), dock screens (E/C) |
| `smart_tempo.rs` | 873 | B · Arrange | Not started |
| `soundfonts.rs` | 166 | — (logic, reused as is) | Reused unchanged |
| `space_designer_ui.rs` | 2118 | D/E/F (check) | Not started |
| `stack_dialog.rs` | 177 | B · Arrange | Not started |
| `start_screen.rs` | 438 | A · Shell | Not started |
| `stem_import.rs` | 1190 | F · Dialogs & settings | Not started |
| `step_editor.rs` | 1384 | E · Editors | Placeholder tab |
| `stock_plugin_map.rs` | 827 | — (logic, reused as is) | Reused unchanged |
| `stock_plugin_state.rs` | 811 | — (logic, reused as is) | Reused unchanged |
| `sync_menu.rs` | 160 | — (logic, reused as is) | Reused unchanged |
| `sysex.rs` | 177 | — (logic, reused as is) | Reused unchanged |
| `takes.rs` | 325 | B · Arrange | Not started |
| `tempo_track.rs` | 277 | — (logic, reused as is) | Reused unchanged |
| `theme.rs` | 99 | A · Shell | Not started |
| `tooltips.rs` | 99 | — (logic, reused as is) | Reused unchanged |
| `track_dialogs.rs` | 539 | B · Arrange | Not started |
| `track_icons.rs` | 1021 | — (logic, reused as is) | Reused unchanged |
| `track_tools.rs` | 1836 | — (logic, reused as is) | Reused unchanged |
| `tracks_area.rs` | 8451 | B · Arrange | Partial: lanes, regions, playhead; clicking a region selects it, dragging moves it, the edges trim it (quarter-bar snap, undo step); Split at Playhead (Cmd-T) and Delete Region (menu) work through region_edit::split_at and the model. R button arms a track; -/+ zoom the bar width; clicking an empty lane sets the playhead. Audio regions draw a real waveform from the file's peak overview (the Slint front end computes the overview for Logic imports, which the reader leaves empty); the amplitude bars get coarse when zoomed far out. The track headers and the lanes now scroll together (either flick moves both). A region dragged up or down lands on another track when let go. Fades: a selected region shows corner handles that drag its fade in/out (beats, clamped to the region's length) and draws a translucent ramp where it fades. Missing: a Delete key (this Slint build's KeyEvent has no key code), multi-select, the fade-curve handle |
| `transform.rs` | 458 | E · Editors | Not started |
| `transform_ui.rs` | 444 | D/E/F (check) | Not started |
| `transport.rs` | 1319 | A · Shell | Not started |
| `truemidi.rs` | 426 | E · Editors | Not started |
| `truemidi_engine.rs` | 1305 | — (logic, reused as is) | Reused unchanged |
| `truemidi_split.rs` | 292 | — (logic, reused as is) | Reused unchanged |
| `ui_scale.rs` | 152 | A · Shell | Not started |
| `ui_test.rs` | 185 | D/E/F (check) | Not started |
| `undo.rs` | 228 | A · Shell | Works: the shared `History` records fader/pan releases, insert actions and picker adds; Cmd-Z / Shift-Cmd-Z step through it |
| `undo_history.rs` | 53 | — (logic, reused as is) | Reused unchanged |
| `updater.rs` | 2058 | A · Shell | Not started |
| `view_prefs.rs` | 422 | — (logic, reused as is) | Reused unchanged |
| `widgets.rs` | 215 | A · Shell | Not started |
| `window_chrome.rs` | 219 | A · Shell | Not started |
