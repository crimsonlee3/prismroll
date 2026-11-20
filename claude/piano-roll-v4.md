# Piano roll — design v4 (FL / ML Studio layout, our look, TrueMIDI built in)

The design Traven reviewed on 2026-11-20 for Pro Wave's piano roll. The artifact is
https://claude.ai/artifact/Q9VbaFHbtMzm2ZXDZ8ShQa ("Our DAW — FL-style Piano Roll with TrueMIDI").
Its source files are in `claude/piano-roll-design/`:
- `Main.dc.html`: the piano roll, 1440×900.
- `StrumTool.dc.html`: an FL tool window, 560×520.
- `canvas.json`: the board layout.

They are HTML mock-ups, not app code. They need the artifact runtime to draw, so the
rendered images are in `claude/piano-roll-design/screenshots/`:
- `1-main-all-panels.png`: everything shown, Draw tool selected.
- `2-main-events-and-truemidi-hidden.png`: Events and TrueMIDI toggled off, Ruler still on.
- `3-strum-tool-window.png`: the FL tool window design.

Read the `.dc.html` files for exact colours, sizes and the tools' SVG icon paths (`toolDefs`).

![Piano roll, all panels](piano-roll-design/screenshots/1-main-all-panels.png)
![Events and TrueMIDI hidden](piano-roll-design/screenshots/2-main-events-and-truemidi-hidden.png)
![Strum tool window](piano-roll-design/screenshots/3-strum-tool-window.png)

## What Traven asked for (his words, 2026-11-20)
- "I want the piano roll from ML Studio / FL Studio."
- "I want almost an exact replica of FL / ML Studio piano roll with a more aesthetic [look] and my
  TrueMIDI plugin integrated."
- "The tools need to be pictures / icons like FL / Logic or ML Studio."
- "We need to be able to hide the excess windows like TrueMIDI as well; Logic has the toggle function."
- "For the most part the piano roll needs to function like FL Studio or ML" … "with the Logic smoothness."
- Overall split: **the piano roll is FL / ML Studio. Mixing and almost everything else is Logic, plus
  ML Studio's extras.** Later: "merge the FL Studio workflow into Logic", meaning patterns as named,
  reusable objects placed as clips in Logic's arrangement (see `HANDOFF.md`, Direction).

## Version history
| Version | Change |
|---|---|
| v1–v3 | First layout: toolbar tools as letters (P B D T C E X Z Y), TrueMIDI dock always shown. |
| **v4** (current) | Tools drawn as **icons**. **Show/hide buttons** for Ruler, Events and TrueMIDI, like the buttons along the top of Logic's main window. A **×** closes TrueMIDI. The note grid grows when panels are hidden. |

## Look
| What | Value |
|---|---|
| Background, panels | graphite `#0d0f12` / `#121418` / `#15181d`; controls `#1a1d23`, borders `#2b3038` / `#23272e` |
| Text | `#d9dee6` main, `#b9c1cc` controls, `#8a93a0` dim |
| Accent (notes, selected tool, toggles on) | mint `#5fe3b4`; notes are a gradient `#6ff0c1` → `#4fd3a3` with a `#2fa77e` border, 4 px radius; selected notes `#9af2d2` with a white border and a soft mint glow; dark ink on mint `#0c2a20` |
| Ghost notes (other channels) | `#2a2f37` with a `#353b45` border, 85% opacity |
| Fonts | Inter (UI), JetBrains Mono (numbers: BPM, positions) |
| Feel | rounded (7–10 px radius), softly lit, cleaner than FL; no FL artwork copied (icons are our own) |

## Layout, top to bottom (Main.dc.html)
1. **Title bar:** "Piano roll" · instrument name (placeholder "Serum 2 · Lead") · "140.000 BPM · 4/4 · F minor".
2. **Toolbar (one row):**
   - A **Tools** menu button at the far left: the FL Tools menu (Quantize, Arpeggiate, Chop, Strum and the others).
   - **9 tools as icons, in FL's order, with FL's shortcut keys.** The selected tool is filled mint. Each is 34×30 px; a tooltip gives name + key.

     | Tool | Key | Icon |
     |---|---|---|
     | Draw | P | pencil |
     | Paint | B | brush |
     | Delete | D | eraser |
     | Mute | T | crossed-out note |
     | Slice | C | split line with arrows |
     | Select | E | dashed box |
     | Stretch | X | arrows pushing outward between two bars |
     | Zoom | Z | magnifier with + |
     | Playback | Y | speaker |
   - **Snap** menu: Line, 1/4 step, 1/2 step, Step, Beat, Bar, None.
   - **Key and scale:** "F" + "Natural minor". Rows in the scale are shaded in the grid.
   - **Stamp** (chord stamp, FL) and **Ghost notes** toggles.
   - **Channel** picker pill.
   - **Show/hide group (v4)**, right side, a segmented control:

     | Button | Shows / hides | Shortcut |
     |---|---|---|
     | Ruler | overview strip + bar ruler | ⌥O |
     | Events | the event panel | ⌥E |
     | TrueMIDI | the TrueMIDI dock | ⌥T |

     A button is mint when its panel is shown. Shortcuts use ⌥ because the plain letters are tool keys.
3. **Overview + ruler** (52 px): a mini map of the whole pattern on top of a bar ruler (bars 1–4 in the mock-up).
4. **Keyboard + grid** (448 px at full size; grows to fill when panels are hidden):
   - Keyboard 84 px wide, white keys `#eef1f5`, black keys 54 px `#20242b`, C labels ("C5"); "Key C5 = 60".
   - Rows 16 px. In the mock-up, 28 rows from key 77 (F5) down.
   - Grid: beat lines `#24282f`, bar lines `#3a404a`, in-scale rows lighter, black-key rows darker `#13161a`.
   - Notes show their name inside (e.g. "F5").
   - Ghost notes from other channels sit behind in grey.
   - A playhead line.
5. **Event panel** (170 px):
   - **Control** menu on the left: Velocity, Pan, Release, Fine pitch, Mod X, Mod Y. These are FL's per-note properties.
   - Velocity shows as thin mint stems with a dot, one per note, height = velocity.
6. **TrueMIDI dock** (right side, 380 px wide):
   - **Header:** "TrueMIDI · Engine ready · MuScriptor Medium" and the **×** close button (v4).
   - **Drop zone:** "Drop audio or a region here". Accepts WAV, AIFF, MP3, FLAC, M4A or MIDI, or an audio region dragged from the Tracks area.
   - **Choose file…** and **Record** buttons.
   - **Progress:** e.g. "Done — <file name>".
   - **Three cards:** KEY (F minor), TEMPO (140.0), METER (4/4).
   - **Settings:** Quantize slider (50%), and the checkboxes "Line up with project tempo" and "Velocity from audio".
   - **Parts list:** "PARTS — click to open in this piano roll, drag to a track". Each part has an **Open** button that loads its notes into this piano roll; dragging a part to a track puts it there. The mock-up's parts, each with a colour bar:
     - All parts: 3 instruments, one track each (white)
     - Lead vocal → melody: 42 notes, C4 to G5 (mint)
     - Bass: 11 notes, F1 to C2 (blue `#5b8cff`)
     - Drums: 29 hits (orange `#ff9b5b`)
   - Names such as "Serum 2 · Lead" and "Sad boi_3" are placeholders.

## FL tool windows (StrumTool.dc.html, the pattern for all FL Tools dialogs)
- **Title:** "Strum", with "Live preview on 4 selected notes".
- **8 SVG knobs**, each with its value:
  - Time +35%, Tension −20%, Velocity +15%, Vel. tension 0%
  - End time 0%, End tension 0%, Range 60%, Mix 100%
- **On/off pills:** Start (on), Preserve end (on), Ahead, Chop, Alternate.
- **Preview strip** showing the result on the selected notes.
- **Reset / Cancel / OK.** Changes preview live; Cancel restores; OK is one undo step.
- Same treatment for the other FL tools: Quantize, Arpeggiate, Chop, Flip, Claw Machine, LFO, Limit, Randomize.

## How TrueMIDI connects (no plug-in window involved)
TrueMIDI is Traven's own audio-to-MIDI tool: a JUCE plug-in plus a local Python engine. The engine
uses MuScriptor, beat-this and Demucs. Its code is on branch `truemidi`, v0.1.6, of crimsonlee3/prismroll.

The piano roll talks to the engine directly at `http://127.0.0.1:8765`:
- `GET /health`: engine ready?
- `POST /hf_login`, `GET /instruments`
- `POST /jobs {input_path, …options}` → `{job_id}`
- `GET /jobs/{id}` → `{status, progress, message, result:{bpm, key, parts:[…], all_parts_midi, output_dir, tempo:{…}}}`

Flow:
1. Send the audio.
2. Poll the job and show its progress.
3. Fill the Key, Tempo and Meter cards from `result`.
4. List `result.parts`. **Open** imports that part's MIDI file into the open region; "All parts" makes one track per part.

The options map to the dock's settings: quantize amount, line up with project tempo, velocity from audio.

## What is built in Pro Wave vs what is still to build (as of 2026-11-20, 21:45)
Code: `crates/prowave-app/src/piano_roll.rs`, `note_edit.rs`, `fl_tools_ui.rs`, `crates/prowave-fl-tools`.

**Built (🟡 built, not confirmed by Traven unless marked):**
- **Build 3:** FL Tools menu: Quantize (FL templates), Arpeggiate, Chop, Strum, Flip, Claw Machine,
  LFO (velocity), Limit, Randomize, Glue, Chop from Start. These are plain egui windows with live
  preview, not the knob design yet.
- **Build 4: the 9 tools as icons with FL keys, and FL mouse behaviour.**
  - Mute is greyed out until notes have a muted flag.
  - New notes take the length and velocity of the last note touched.
  - A drawn note follows the mouse until it is let go.
  - Right-click deletes; right-drag deletes everything swept over.
  - Cmd/Ctrl-drag selects; Shift-drag copies; Option turns snap off.
  - Zoom tool: click zooms in around the pointer, right-click zooms out.
  - Over the piano roll, Y and X are tool keys and do not open the Library or Mixer.
- **Build 6: controller lanes in the event panel.** Click the lane label to pick Velocity, Modulation, Pitch Bend, Expression, Sustain, Volume, Pan, Breath or Channel Pressure. Drag draws at the snap step; right-drag erases.

**Not built yet: stage 2.** This is the next work, also listed in `HANDOFF.md` (Next, item 1):
1. **Show/hide buttons** Ruler ⌥O / Events ⌥E / TrueMIDI ⌥T, with the grid filling the space.
   `PianoView` needs `show_ruler` / `show_events` / `show_truemidi` flags.
2. **Per-note properties** like FL: muted, pan, release, fine pitch, Mod X, Mod Y, colour.
   This extends `model::Note` and the saved `NoteDoc`; about 97 `Note { … }` literals need updating.
   It unlocks the **Mute tool** and the event panel's Pan / Release / Fine pitch / Mod X / Mod Y lanes.
3. **Ghost notes** from other tracks or channels, and the **Ghost notes** toggle.
4. **Stamp:** FL's chord stamp. Pick a chord or scale shape, and each click puts down the whole shape.
5. **Key / scale boxes** in the toolbar and in-scale row shading. Pro Wave has scale quantize; the boxes and shading are new.
6. **Channel picker** pill and **overview** mini map.
7. **Knob-style FL Tools windows** to the StrumTool design (knobs, pills, preview strip, Reset/Cancel/OK).
8. **Translations:** the FL Tools texts are plain English today. Every on-screen `tr()` text needs all 16 locale files.
9. **TrueMIDI dock**, as described above.
10. The **look:** graphite and mint palette, rounded notes with names, Inter / JetBrains Mono.

**Rules that apply:**
- Logic smoothness: nothing slow per frame, and no plug-in calls on the UI thread.
- Every fix gets a test and a LESSONS line.
- Never claim it works until Traven has tried it.
