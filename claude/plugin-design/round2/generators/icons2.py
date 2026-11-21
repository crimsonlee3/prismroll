"""Pro Wave main-window and tool icons (our own drawings, 16x16 grid, 1.5 px stroke, round caps).
Used by the main-window and tools boards; the build draws the same paths with egui Shapes."""

IC = {
    # control bar
    "library": '<rect x="2.5" y="2.5" width="4" height="11" rx="1"/><rect x="8" y="2.5" width="2.6" height="11" rx="1"/><path d="M12 3.2l2 10"/>',
    "inspector": '<circle cx="8" cy="8" r="5.8"/><path d="M8 7.2v4"/><circle cx="8" cy="4.9" r=".5"/>',
    "qhelp": '<circle cx="8" cy="8" r="5.8"/><path d="M6.4 6.4a1.7 1.7 0 1 1 2.4 1.5c-.5.3-.8.6-.8 1.2"/><circle cx="8" cy="11.2" r=".4"/>',
    "toolbar": '<rect x="2.2" y="3.5" width="11.6" height="9" rx="2"/><path d="M2.2 6.5h11.6"/>',
    "smartctl": '<circle cx="8" cy="8" r="2"/><path d="M8 2v2M8 12v2M2 8h2M12 8h2M3.8 3.8l1.4 1.4M10.8 10.8l1.4 1.4M3.8 12.2l1.4-1.4M10.8 5.2l1.4-1.4"/>',
    "mixer": '<path d="M4 2.5v11M8 2.5v11M12 2.5v11"/><rect x="2.6" y="8.5" width="2.8" height="2.2" rx=".6"/><rect x="6.6" y="4.5" width="2.8" height="2.2" rx=".6"/><rect x="10.6" y="10" width="2.8" height="2.2" rx=".6"/>',
    "editors": '<path d="M3 13l1-3.5 7-7 2.5 2.5-7 7z"/><path d="M9.5 4l2.5 2.5"/>',
    "rew": '<path d="M8 4.5L3 8l5 3.5zM14 4.5L9 8l5 3.5z" fill="currentColor"/>',
    "ff": '<path d="M2 4.5L7 8l-5 3.5zM8 4.5L13 8l-5 3.5z" fill="currentColor"/>',
    "tostart": '<path d="M3.5 4v8"/><path d="M13 4.2L6 8l7 3.8z" fill="currentColor"/>',
    "play": '<path d="M4.5 3.2v9.6L13 8z" fill="currentColor"/>',
    "stop": '<rect x="4" y="4" width="8" height="8" rx="1.2" fill="currentColor"/>',
    "rec": '<circle cx="8" cy="8" r="4.6" fill="currentColor" stroke="none"/>',
    "capture": '<circle cx="8" cy="8" r="5.6"/><circle cx="8" cy="8" r="3" fill="currentColor" stroke="none"/>',
    "cycle": '<path d="M4.5 5.5h7a2.5 2.5 0 0 1 0 5h-7a2.5 2.5 0 0 1 0-5z"/><path d="M9.5 3.8l2 1.7-2 1.7"/>',
    "tuner": '<path d="M5 13.5h6M8 13.5V9"/><path d="M8 9l3-6.5"/><path d="M3 7a5 5 0 0 1 10 0"/>',
    "metronome": '<path d="M5.5 2.5h5l2.5 11h-10z"/><path d="M8 11.5l3.5-6.5"/>',
    "countin": '<rect x="2.5" y="3.5" width="11" height="9" rx="2"/><path d="M6 6.5h1.2v3.5M5.5 10h2.4M9.3 6.5h2l-1.5 1.4c1.2 0 1.5.6 1.5 1.1 0 .7-.6 1.1-1.3 1.1-.5 0-.9-.2-1.1-.5"/>',
    "list": '<path d="M5.5 4.5h8M5.5 8h8M5.5 11.5h8"/><circle cx="2.8" cy="4.5" r=".6"/><circle cx="2.8" cy="8" r=".6"/><circle cx="2.8" cy="11.5" r=".6"/>',
    "notes": '<rect x="3" y="2.5" width="10" height="11" rx="1.6"/><path d="M5.5 6h5M5.5 8.5h5M5.5 11h3"/>',
    "loops": '<path d="M3 9a5 5 0 0 0 9.4 2.3"/><path d="M13 7A5 5 0 0 0 3.6 4.7"/><path d="M12.6 13.3v-2.4h-2.4M3.4 2.7v2.4h2.4"/>',
    "browser": '<rect x="2.5" y="3" width="11" height="10" rx="1.6"/><path d="M2.5 6.2h11M6 6.2v6.8"/>',
    "plus": '<path d="M8 3.5v9M3.5 8h9"/>',
    "close": '<path d="M4 4l8 8M12 4l-8 8"/>',
    "dup": '<rect x="5" y="5" width="8.5" height="8.5" rx="1.6"/><path d="M3 10.5V4a1.5 1.5 0 0 1 1.5-1.5H11"/>',
    "grid": '<rect x="2.5" y="2.5" width="4.4" height="4.4" rx="1"/><rect x="9.1" y="2.5" width="4.4" height="4.4" rx="1"/><rect x="2.5" y="9.1" width="4.4" height="4.4" rx="1"/><rect x="9.1" y="9.1" width="4.4" height="4.4" rx="1"/>',
    "rows": '<path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11"/>',
    "catch": '<path d="M3 13l10-10M8 3h5v5"/>',
    "flexico": '<path d="M2.5 8c1.5-4 3-4 4.5 0s3 4 4.5 0 1.5-2 2-2"/>',
    "zoomh": '<path d="M2.5 8h11M5 5.5L2.5 8 5 10.5M11 5.5l2.5 2.5-2.5 2.5"/>',
    "zoomv": '<path d="M8 2.5v11M5.5 5L8 2.5 10.5 5M5.5 11L8 13.5l2.5-2.5"/>',
    "cpu": '<rect x="4" y="4" width="8" height="8" rx="1.4"/><path d="M6 1.8V4M10 1.8V4M6 12v2.2M10 12v2.2M1.8 6H4M1.8 10H4M12 6h2.2M12 10h2.2"/>',
    "search": '<circle cx="7" cy="7" r="4"/><path d="M10 10l3.5 3.5"/>',
    "chev": '<path d="M4.5 6.5L8 10l3.5-3.5"/>',
    "chevr": '<path d="M6.5 4.5L10 8l-3.5 3.5"/>',
    "updown": '<path d="M5.5 6L8 3.5 10.5 6M5.5 10L8 12.5 10.5 10"/>',
    "folder": '<path d="M2.5 4.5a1 1 0 0 1 1-1h3l1.4 1.6h4.6a1 1 0 0 1 1 1v6.4a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1z"/>',
    # track types
    "t_keys": '<rect x="2" y="3.5" width="12" height="9" rx="1.5"/><path d="M5 3.5v5.5M8 3.5v9M11 3.5v5.5"/><path d="M4.2 3.5h1.6v5H4.2zM10.2 3.5h1.6v5h-1.6z" fill="currentColor" stroke="none"/>',
    "t_wave": '<path d="M1.8 8h1.4l1.2-3.5 1.6 7 1.6-9 1.6 10 1.6-7.5 1.4 4.5 1-1.5h1.8"/>',
    "t_drum": '<ellipse cx="8" cy="6" rx="5.5" ry="2.3"/><path d="M2.5 6v4.4c0 1.3 2.5 2.3 5.5 2.3s5.5-1 5.5-2.3V6"/><path d="M5 1.8l2 3M11 1.8l-2 3"/>',
    "t_vca": '<path d="M8 2.5v11"/><rect x="5.2" y="6" width="5.6" height="3.4" rx="1"/><path d="M3 4h2M3 12h2M11 4h2M11 12h2"/>',
    "t_midi": '<circle cx="8" cy="8" r="5.6"/><circle cx="5.3" cy="7.3" r=".55"/><circle cx="10.7" cy="7.3" r=".55"/><circle cx="6.3" cy="10.2" r=".55"/><circle cx="9.7" cy="10.2" r=".55"/><circle cx="8" cy="5.4" r=".55"/>',
    "t_aux": '<path d="M2.5 8h7"/><path d="M7 5l3 3-3 3"/><path d="M12.5 3.5v9"/>',
    "t_mic": '<rect x="5.8" y="2" width="4.4" height="7.4" rx="2.2"/><path d="M3.8 7.6a4.2 4.2 0 0 0 8.4 0M8 11.8V14"/>',
    "t_bass": '<path d="M3 13l6.5-6.5"/><path d="M9 4.5a2 2 0 1 1 2.5 2.5L10 8.5 7.5 6z"/><path d="M11 3l2 2"/>',
    "t_out": '<path d="M3 5.5h3l3.5-3v11l-3.5-3H3z"/><path d="M11.5 5.5a3.5 3.5 0 0 1 0 5"/>',
    # tools (Logic tool menu, our drawings)
    "tool_pointer": '<path d="M4 2.5l8 6.2-3.6.5 2 4-1.6.8-2-4L4 12.3z"/>',
    "tool_pencil": '<path d="M3 13l.8-3.2 7.4-7.4 2.4 2.4-7.4 7.4z"/><path d="M9.8 3.8l2.4 2.4"/>',
    "tool_eraser": '<path d="M2.8 10.4l6.4-6.4a1.4 1.4 0 0 1 2 0l2.2 2.2a1.4 1.4 0 0 1 0 2L8.6 13H5.4z"/><path d="M6.2 7l4.2 4.2M5.4 13h8"/>',
    "tool_text": '<path d="M3.5 3.5h9M8 3.5v9.5M6.2 13h3.6"/>',
    "tool_scissors": '<circle cx="4.4" cy="11.4" r="2"/><circle cx="11.6" cy="11.4" r="2"/><path d="M5.8 10L11 2.5M10.2 10L5 2.5"/>',
    "tool_glue": '<path d="M5.5 6.5h5v6.2a1.3 1.3 0 0 1-1.3 1.3H6.8a1.3 1.3 0 0 1-1.3-1.3z"/><path d="M6.8 6.5V4.6L8 2.5l1.2 2.1v1.9"/><path d="M5.5 9.5h5"/>',
    "tool_solo": '<circle cx="8" cy="8" r="5.8"/><path d="M10 5.9c-.3-.7-1-1.1-2-1.1-1.2 0-2 .6-2 1.5 0 2 4 1.3 4 3.5 0 .9-.8 1.5-2 1.5-1 0-1.8-.4-2.1-1.2"/>',
    "tool_mute": '<circle cx="8" cy="8" r="5.8"/><path d="M5.2 11V5.2L8 9l2.8-3.8V11"/>',
    "tool_zoom": '<circle cx="7" cy="7" r="4.2"/><path d="M10.2 10.2l3.4 3.4M5.2 7h3.6M7 5.2v3.6"/>',
    "tool_fade": '<path d="M2.5 13.5C6 13.5 9 9 13.5 2.5"/><path d="M2.5 13.5h11v-11"/>',
    "tool_autosel": '<path d="M3.5 2.5l6 4.6-2.7.4 1.5 3-1.2.6-1.5-3-2.1 1.9z"/><path d="M8.5 13.5h5"/><circle cx="11" cy="13.5" r="1.2"/>',
    "tool_autocurve": '<path d="M2.5 12.5c3.5 0 4-9 11-9"/><circle cx="2.5" cy="12.5" r="1.2"/><circle cx="13.5" cy="3.5" r="1.2"/><path d="M6.5 6l2.5 2.5"/>',
    "tool_marquee": '<path d="M8 2v4.5M8 9.5V14M2 8h4.5M9.5 8H14"/>',
    "tool_flex": '<path d="M2.5 4v8M13.5 4v8"/><path d="M2.5 8c2 0 2.5-3 5.5-3s3.5 3 5.5 3"/><path d="M5.5 10.5l-1.2 1.2 1.2 1.2M10.5 10.5l1.2 1.2-1.2 1.2"/>',
}

TOOLS = [
    ("tool_pointer", "Pointer Tool", "T"), ("tool_pencil", "Pencil Tool", "P"), ("tool_eraser", "Eraser Tool", "E"),
    ("tool_text", "Text Tool", "X"), ("tool_scissors", "Scissors Tool", "I"), ("tool_glue", "Glue Tool", "J"),
    ("tool_solo", "Solo Tool", "S"), ("tool_mute", "Mute Tool", "M"), ("tool_zoom", "Zoom Tool", "Z"),
    ("tool_fade", "Fade Tool", "A"), ("tool_autosel", "Automation Select Tool", "U"), ("tool_autocurve", "Automation Curve Tool", "W"),
    ("tool_marquee", "Marquee Tool", "R"), ("tool_flex", "Flex Tool", "F"),
]


def ic(kind, size=16, color="currentColor", sw=1.5):
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 16 16" fill="none" stroke="{color}" color="{color}" stroke-width="{sw}" '
            f'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="display: block; flex: none">{IC[kind]}</svg>')
