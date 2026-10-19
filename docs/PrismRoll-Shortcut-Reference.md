# Current default transposition shortcuts

Confirmed from `Source/PluginEditor.cpp`, shortcut-profile setup, 2026-10-19.

| Action | FL Studio profile | Logic-style profile |
| --- | --- | --- |
| Octave up/down | Ctrl + Up/Down; also Cmd + Up/Down on Mac | Shift + Option + Up/Down |
| Semitone up/down | Shift + Up/Down | Option + Up/Down |
| Shift left/right by snap | Shift + Left/Right | Shift + Left/Right |

Click inside PrismRoll and select the intended notes before applying a shortcut. With no notes selected, the current implementation transposes all active-channel notes. Customized saved mappings can override defaults. Keep edit commands local to the piano-roll editor and do not capture text-field typing or inadvertently invoke Logic's global key commands.

FL tool defaults: P pencil, B paint, C slice, D delete, E select, T mute, Y audition, Z zoom, S slide, O portamento. Alt/Option+U opens Chopper; Ctrl/Cmd+U is Quick Chop. Tool-icon presence does not prove functional gestures; see `Codex-Blocking-Tool-Bugs.md`.
