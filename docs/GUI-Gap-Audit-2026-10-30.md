# PrismRoll GUI gap audit — 2026-10-30 (Team GUI)

Branch: `claude/gui-audit` (from `claude/main` @ `7d97264`). Read-only audit; no source changed.

## Scope and method

- **Goal:** make PrismRoll's Piano Roll and Channel Rack look and behave as close to FL Studio's as practical.
- **PrismRoll sources read:** `Source/PluginEditor.cpp` (5,167 lines; `PianoRoll` and `ChannelRack` are nested classes in this one file), `Source/PluginEditor.h`, `docs/Core-Requirements.md`, `docs/User-Feedback-Original.txt`, `docs/Feature-Status.json`, and the newest preview `docs/previews/Loop-Rack-8bar-Preview.png`.
- **Reference:** Lemon Studio (`ItsAlphaNeon/Lemon-Studio`, GPL-3.0): `crates/os-app/src/views/piano.rs`, `views/rack.rs`, `piano_tools.rs`, `crates/os-theme/src/fl.rs`, plus its piano-roll screenshot. PrismRoll is private, so **nothing below is copied code**. Lemon Studio is used only as a description of FL layout and behavior, written in our own words. Measurements we adopt should be re-checked against an FL reference build.
- **Not used:** Image-Line source, icons, branding or extracted assets.
- **`Feature-Status.json` is stale.** It says build 0.1.0, every feature title is empty, and it lists many items as "planned" that now exist in source (musical-rate sliders, -12/+12 controls, any-direction marquee, 4-bar fit zoom, FL/Logic shortcut profiles, paint/slice/mute/audition tools, swept velocity painting). Treat source as authoritative and refresh that file separately.

## Already in place (verify in Logic before changing)

| User priority | Status in source | Where |
|---|---|---|
| Paint / slice / mute / audition / delete tools with single-key shortcuts (B, C, T, Y, D) | Implemented as tools. Right-drag erase sweep. Shift/Alt clone. Alt snap bypass. | `PianoRoll::mouseDown/Drag` ~L587–980, tool table ~L1170–1330 |
| Note-length reuse | `lastEditedLength` updated by click, resize and paint template. Used for new notes, paste offset and Quick Chop. | L660, L741, L778, L939 |
| Velocity painting | Swept stem painting across notes, plus single-stem drag | `paintVelocitySwept` L1696 |
| 4×16 step grouping with gaps | Beat groups with alternating fills, a wider gap at 16-step bar boundaries, 1/2/4/8-bar pages | `ChannelRack::paintRow` L2577–2660 |
| -12 / +12 octave buttons | Present in the piano-roll header | L498–524, L1110–1138 |
| Musical (not decimal) chop/quantize divisions | Straight/triplet family and exact-division slider | `MusicalGridControls` L256 |
| Marquee in any direction | Normalized min/max rectangle | L862 |
| First four bars visible on open | `horizontalZoomBars = 4`, fit mode | `PluginEditor.h` |

These match items from `User-Feedback-Original.txt`. The gaps below are about **FL fidelity**, not missing basics.

## Prioritized gaps

Effort: S < ½ day, M ≈ 1–3 days, L > 3 days. Unless stated otherwise, all touch `Source/PluginEditor.cpp`.

| # | Gap (user-priority items first) | PrismRoll now | Lemon Studio (FL-style reference) | Proposed change | Effort |
|---|---|---|---|---|---|
| 1 | **-12/+12 octave buttons can disappear** | `octaveControlsBounds()` returns empty, hiding the buttons, when the header is narrower than the title + tool strip + loop button. This is common in a docked Logic plugin window. | — | Give octave controls layout priority: shrink or icon-ify the tool strip and the "LOOP RANGE" label first, and never hide -12/+12. Add a layout regression at 900 px width. | S |
| 2 | **Grid rows don't follow the keyboard** | Rows alternate by row index (`row & 1`). Black-key pitches are not shaded, so the grid stripes don't line up with the keys, and the C row is the only pitch cue. | Each row is filled by key colour: darker for black-key pitches, lighter for white. Row separators are the fill minus a small constant. Beat lines are slightly stronger than step lines, and bar lines are distinct. | Fill rows by `blackKey(pitch)`. Derive line colours from the row fill. Use three column weights (step / beat / bar). Hide step lines when below ~5 px. | S |
| 3 | **Velocity lane doesn't show note length; lane can't be resized or switched** | Fixed 106 px. A 3 px stem + dot at the note start. The horizontal scroll bar overlays the lane. Only velocity is editable. | Lollipop at the note start **plus a 1 px line running the note's length**. Dimmed style for muted notes. A splitter between grid and lane (drag to resize, double-click to hide). A "Control ▸" label menu picks the property (velocity, pan, release, fine pitch, Mod X/Y). Faint horizontal guide every ~22 px. | (a) Add the length line and muted styling — S. (b) Make the splitter and lane height persistent — M. (c) Add a lane selector over the existing note fields (pan exists in the note model; release, fine pitch and Mod X/Y need model checks) — M/L. | S → L |
| 4 | **Note drawing is flat** | Square rectangles, a 2 px dark top band, a label only when width > 30 px, orange 2 px outline when selected. | Rounded corners, a rim colour plus a soft top-to-bottom gradient body, the key label clipped/abbreviated to fit (`"C.."`), distinct selected and muted palettes, a slide triangle at the right end, and repeat ticks. | Rewrite `paintNotes` with a rim + gradient body, a separate selected/muted palette, and a label that abbreviates instead of vanishing. Keep the existing slide triangle and mute "M". | S |
| 5 | **Keyboard looks generic** | 58 px wide, flat light grey, black keys at 2/3 width, a note name on **every** white key. | ~71 px wide. Only C keys labelled (octave names). The C key drawn darker with a separator under C and F. Black keys with a horizontal shade gradient. Lit-key highlight while auditioning or playing. | Widen to ~70 px (check that `keyboardWidth` uses don't break drag geometry). Label C only. Add separators and a lit-key state from `previewKeys` plus playing notes. | S/M |
| 6 | **No ruler/overview band; toolbar is text buttons** | Bar numbers are drawn inside the grid's top row. The top bar is a row of text buttons (PLAY, REC, COUNT 0, HOST, TOOLS, EXPORT, QUANT…). | Above the grid: an overview strip (a minimap of the whole pattern that doubles as the horizontal scroll bar, ~22 px), then a ruler with bar numbers. Right-drag on the ruler makes a time selection (red tint over the grid). An icon toolbar with a magnet/snap menu (that menu also sets the default length for new notes). The title shows "Piano roll – <channel>"; the mouse wheel over the channel name switches channels. | (a) Add a dedicated ruler band and move bar numbers there — S. (b) Add the overview strip replacing the overlay scroll bar — M. (c) Ruler time selection — M. (d) Icon toolbar with tooltips (our own glyphs; some already exist in `drawToolGlyph`) — M. | S → M |
| 7 | **Rack is docked above the roll and wastes space** | Fixed 106–150 px band. With one channel the rest of the band is empty (see preview). Only one 16-step page is visible at a time. | A floating, resizable child window. ~30 px rows. Width snaps to whole steps (more steps visible as it widens). Step buttons have a lighter top, a dark dash under the top edge (red at the playing step), and odd/even beat-group colours. | Short term: size the rack band to its rows (clamp min/max) and let it widen to show more steps without paging. Longer term: a detachable rack panel. A floating rack inside an AU editor must stay a child component, never a separate OS window. | M / L |
| 8 | **Rack rows hide melodic content** | A step lights only when a note starts exactly on it (`abs(n.start - beat) < 0.02`). Melodic or off-grid patterns look empty. | When a channel has non-step notes, the row shows a **mini piano roll** (note dashes scaled to the channel's own pitch range) instead of steps. | Add a `paintMiniRoll` path in `paintRow` when any note is off-step or isn't a plain step. | S/M |
| 9 | **Missing FL rack controls** | LED (mute), name, pan/vol knobs, output, S, I. | Also a swing knob in the title, a graph editor under the focused row (per-step velocity/pan/etc.), a channel filter ("All"), a "+" add-channel under the names, and width-to-fit for names. | Add a swing knob (engine support needed), "+" add channel (an `+ ADD` button exists in the header — move it under the rows), and a graph editor later. | M / L |
| 10 | **Missing piano-roll tools** | Chop, quantise, strum, arpeggiate, legato, stretch, duplicate. Alt-R is reserved as "Randomizer unavailable". | Also: Flam, Claw machine, Flip, Level scaling, Limit, LFO, Randomize, Glue, Discard lengths, and channel cycling. | Implement in order of use: Randomize (Alt-R already reserved), Flip, Glue, Limit, Level scaling, Flam, LFO, Claw. Each is an engine transform plus a dialog using `MusicalGridControls`. | M each |
| 11 | **Ghost notes** | Ghost notes are drawn as filled grey rectangles at 25 % opacity. | Ghost notes are outline-only, rounded, faint, toggled by Alt+V, and double-click switches channel. | Draw outline-only. Confirm the Alt+V mapping in the FL profile. | S |
| 12 | **Colour palette** | A hand-picked graphite + lime palette. | A palette measured from FL's stock dark theme, with `.flstheme` import (hue/saturation/lightness/contrast surface mapping). | Measure our own palette from an FL reference screenshot. Centralize colours in one `Theme` struct (today they are scattered literals in `PluginEditor.cpp`). Theme import is optional and later. | S (struct) / M (re-measure) |
| 13 | **Editor code structure blocks parallel work** | `PianoRoll`, `ChannelRack`, the toolbar and dialogs all live in one 5,167-line file. | Separate modules per view, tools, snap and dialogs. | Before large GUI work, split into `Source/ui/PianoRollView.*`, `ChannelRackView.*`, `Theme.h`, `Toolbar.*` with no behavior change. This lets Team GUI and Team PrismRoll (transfer) avoid editing the same file. | M |

## Suggested first batch (low risk, high visibility)

#1 octave priority, #2 key-aligned grid rows, #3a velocity length line, #4 note drawing, #5 C-only key labels, #11 outline ghosts. All are paint/layout changes in `PluginEditor.cpp` with no engine or state changes. Do #13 (file split) first if the transfer team is also editing `PluginEditor.cpp`.

## Build / screenshot status

The Linux standalone build was **not possible in this workspace**. JUCE's `juceaide` configure step needs `X11/extensions/Xrandr.h` (and the ALSA, Xinerama and Xcursor dev headers). apt and PyPI are blocked by the network policy, and the xorg header repos aren't reachable on GitHub from here. The visual comparison used the existing build preview `docs/previews/Loop-Rack-8bar-Preview.png` (2026-10-19) and the current source. Any visual change needs a fresh screenshot from macOS CI or the user's Mac.
