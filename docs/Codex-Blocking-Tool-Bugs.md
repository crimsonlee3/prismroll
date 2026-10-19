# Blocking tool bugs — user report 2026-10-19 11:26 JST

These are live Logic observations on installed development builds, not claims that the source has already been fixed. The handoff agent must investigate and repair functionality before considering tool UI complete. Existing `ToolIconTests.cpp` and custom-cursor equality tests do not establish correct note gestures inside Logic.

| Tool/path | User observation | Required behavior and acceptance |
| --- | --- | --- |
| Note-length reuse | User explicitly needs clicking an existing note to set the next drawn note's length | Ordinary left-click on a template note updates the insertion length; next notes use that exact duration, including below-snap lengths. Preserve snap, pitch and other properties. Test click, resize-then-click, cross-row behavior, and ensure slice/mute/delete do not accidentally become drawing. |
| Paint | Does not behave like a paint brush | Left-drag paints a sequence of snapped notes at the intended note length/pitches without unintended drag/resize modes or duplicate notes. Test sustained slow/fast sweeps, empty space and existing notes against the official FL tool behavior. |
| Slice | Draws new notes instead of slicing; no cut line | Show a visible start-to-end cutting line while dragging; split only notes intersected by that line at their intersections, preserving unaffected notes, velocity, native slide flags and note properties. Cancel does not edit; commit is one undoable action. Slice in empty space must never create notes. Validate snap/modifier behavior from FL references. |
| Cursor lifecycle | Returns to normal pointer after doing something else and coming back | Tool cursor follows active mode on entry, hover, focus regain and dialog dismissal. Edge-resize/stretch cursors remain context-specific, then restore active tool cursor. Test actual window exit/reentry, not only cursor objects on stationary icon selection. |
| Mute / on-off | Does not mute notes | Toggle only intended notes and visibly mark them; playback scheduler excludes muted notes. Repeated drag over the same note cannot flicker/toggle it repeatedly in one gesture. Undo restores all gesture changes. Never create or resize a note in mute mode. |
| Audition / playback tool | User cannot verify it works | Holding/dragging over notes/keys auditions the selected row's real sound at appropriate pitch/velocity. Release, leave, focus loss and cancel deliver matching note-offs/pedal cleanup. Do not record GUI audition or start DAW playback by accident. |
| Zoom | Partially works | Preserve and test zoom/pan, anchor behavior, snap readability and return to the selected tool. |
| Select/grabber | Appears to work | Preserve selection and reverse-direction rectangle gestures while fixing the other tools. |

## Entry points to investigate

`Source/PluginEditor.cpp`: nested `PrismEditor::PianoRoll`, `mouseDown`, `mouseDrag`, `mouseUp`, `mouseMove`, tool-specific hit testing, note creation fallback, `paint`, `refreshToolCursor`, root focus/visibility handlers, and tool command dispatch. `Source/PluginEditor.h`: tool enum/state and selection/transaction state. `Source/engine/Engine.cpp`: muted-note compilation and audition event/voice handling where relevant.

Tests to add: realistic `juce::MouseEvent` sequences for every tool with positive AND negative invariants. Assert the tool does not fall through into pencil creation, plus shape/timing of resulting notes and one-step undo. Add a real Logic smoke checklist because JUCE headless mouse fixtures cannot prove host focus behavior. Use independently drawn preview lines/icons, not copied FL assets.

The explicit FL Studio target is authoritative. Ignore an unrelated Acustica aesthetic memory; the user rejected it for this project.

Latest note-length requirement added 2026-10-19 11:30 JST. Count-in phase is separately tracked in `Codex-Count-In-Sync-Bug.md`.
