# Logic behaviour checklist (Our DAW)

The spec Pro Wave is built against. Source: Apple's Logic Pro User Guide for Mac (help.apple.com /
support.apple.com). Each line: Logic's behaviour → status in Pro Wave.
Status: ✅ done · 🟡 built, not confirmed by Traven · 🔵 in progress · ❌ missing.

**Direction (Traven, 2026-11-20):** piano roll = FL Studio / ML Studio. Mixing and almost
everything else = Logic, plus ML Studio's extras, with Logic's smoothness. Every small detail counts.

## 1. Channel strip — plug-in (Audio Effect) slots
| Logic | Pro Wave |
|---|---|
| Click an empty slot → plug-in menu | ✅ |
| The last empty slot under the plug-ins is drawn at half height | 🟡 |
| Option-click an empty slot → menu incl. legacy plug-ins | n/a (no legacy list) |
| Hover a filled slot: **Bypass (power) button on the left**, **arrows on the right** | 🟡 |
| Click the centre of a filled slot → opens the plug-in window | 🟡 |
| Arrows (or right-click) → menu: **No Plug-in** removes, Replace With, Open, Bypass | 🟡 |
| **Drag a plug-in up/down** in the strip, or **to another strip** = move; a **coloured line** shows where it lands | 🟡 (blue line; plug-in follows the pointer) |
| **Option-drag** = copy (to an unused slot, same or other strip) | 🟡 (green line; hosted plug-ins get their own instance with the same settings) |
| Option-click a filled slot = bypass on/off | 🟡 |
| Click-hold a slot and **swipe up/down** = all swept slots take the same bypass state | 🟡 (swipe from the Bypass button) |
| Bypass button also in the plug-in window header | check |
| Bypassed plug-in: greyed slot, uses no CPU | ✅ (grey) |
| Automation lanes and the open plug-in window **follow the plug-in** when it moves | 🟡 (within a strip; across strips the lanes stay behind — check Logic) |
| Undo for every plug-in change | check |

## 2. Channel strip — other controls
| Logic | Pro Wave |
|---|---|
| Option-click fader → 0 dB; Shift-drag fader = fine | 🟡 (double-click also) |
| Option-click pan → centre | 🟡 (Shift-drag fine too) |
| Setting button, EQ display (double-click inserts/opens Channel EQ), Input/Instrument, MIDI FX, Audio FX, Sends + level knob, Output, Group, Automation mode, Pan, VCA, peak display (red on clip), volume display, fader, meter, Mute, Solo, Format, Dim, Input Monitoring, Record, Bounce (output strip) | audit each |
| Solo: button yellow, Mute buttons of the others flash blue | audit |
| Gain Reduction meter from first compressor/limiter | ✅ |

## 3. Automation — showing it (Tracks area)
| Logic | Pro Wave |
|---|---|
| **A** / Mix > Show Automation / toolbar button toggles automation view on all tracks | 🟡 |
| Curves drawn as coloured lines + points **over the regions**, project-long | 🟡 |
| Track header shows **Automation button** (track ↔ region based), **Parameter pop-up**, **Mode pop-up** | 🟡 mode + parameter (Automation button ❌) |
| Parameter menu: Volume, Pan, **Solo, Mute**, a submenu per plug-in "1 ChannelEQ" (by slot), Sends; MIDI section for region automation | 🟡 Volume, Pan, plug-in submenus, sends (Solo/Mute ❌) |
| Control-click the lane → parameter shortcut menu | ❌ |
| Mode pop-up colours: Off grey · Read green (white on green when data exists) · Touch mustard · Latch orange · Write purple | 🟡 |
| Mute a parameter curve: hover the parameter pop-up → On/Off button; muted curve grey | ❌ |
| **Subtracks**: disclosure triangle (lower left of header) shows lanes under the track; "+" adds a lane (next recorded parameter), "x" hides it; drag to reorder | 🟡 (drag to reorder ❌; not saved yet) |
| Collapsed Track Stack shows automation of all its tracks | ❌ |
| Empty lane: grey horizontal line at the current value, project-long | 🟡 |
| Auto-Select Automation Parameter in Read Mode (click a control → its lane shows) | ❌ |
| Value shown next to points while dragging | 🔵 (hover tooltip) |

## 4. Automation — editing points
| Logic | Pro Wave |
|---|---|
| Empty curve: click anywhere → one point at project start with the current value | 🟡 |
| Existing curve: click **on the curve** adds a point; **double-click empty area** adds a point | 🟡 |
| Pencil: click on/outside the curve adds; drag draws a series (Option = stepped) | ❌ |
| Drag a point up/down = value, left/right = position | ✅ |
| **Control-drag** = fine adjustment | 🟡 |
| Click selects a point; **Shift-click** adds/removes; **drag on the background** selects a range | 🟡 |
| Drag a selection (points + curves); dragging a **line** between points moves both points | 🟡 |
| **Option-drag** selection = copy (overwrites what's there) | ❌ |
| Copy / Paste automation (Cmd-C / Cmd-V) to the selected track at the playhead | ❌ |
| Delete: **double-click a point**, or select + Delete, or Eraser drag | 🟡 (double-click, right-click, Delete; Eraser ❌) |
| Mix > Delete Automation: visible on selected track / all on selected track / orphaned / all | 🟡 (visible only) |
| Bend a line: **Control-Shift-drag** with Pointer, or Automation Curve tool | 🟡 (Control-Shift-drag + diamond handle) |
| Create 1 / 2 points at region borders; points at marquee-selection borders | ❌ |
| Move automation with regions: Never / Always / Ask (lane shortcut menu) | ❌ |

## 5. Automation — modes
| Logic | Pro Wave |
|---|---|
| Off, Read, Touch, Latch, Write with Logic's behaviour | ✅ |
| **Trim** (with Touch/Latch): fader goes to centre, transparent; moves offset existing Volume/Pan/Send data; shows T-Touch / T-Latch | 🟡 fader + pan (sends ❌; fader not drawn transparent) |
| **Relative** (with Touch/Latch/Write): secondary curve offsetting the primary; R-Touch etc. | ❌ |
| Setting a mode on several selected tracks at once | ❌ |
| Key commands: Toggle Current Track Off/Read, Set Read, Toggle Touch/Read, Latch/Read, Write/Read; Set All Tracks to Off/Read/Touch/Latch/Write | ❌ |
| Modes only write while playing or recording | ✅ |

## 6. Region automation (MIDI Draw) — in our FL piano roll's event panel
| Logic | Pro Wave |
|---|---|
| Automation button in the header switches to region-based | ❌ |
| MIDI CC / pitch bend / aftertouch lanes inside the region, MIDI data created where the drawn line crosses notes | 🟡 FL-style in the piano roll's event panel: lane picker (Velocity, Modulation, Pitch Bend, Expression, Sustain, Volume, Pan, Breath, Channel Pressure), drag draws at the snap step, right-drag erases |
| Region split adds points at the split on both sides | ❌ |

## Still to study (next passes)
Tracks area (regions, tools, headers, key commands), Mixer window (views, filters, groups,
VCA, sends on faders), Smart Controls, Step/Score editors, recording, track stacks, Flex,
Smart Tempo, Library/Browsers, Bounce/Export, Key Commands list.
