"""Design round 2, screens 1-2: Pro Wave main window (Logic layout kept), polished, in three palettes:
Dark (today), Light, Black with the coloured mixer. Usage: python3 gen4_main.py <out_dir>"""
import math
import os
import random
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
import gen3
from gen3 import page, uid, MONO, SANS
from icons2 import ic

OUT = sys.argv[1]

# ---------------------------------------------------------------- palettes
PAL = {
    "Dark": dict(app="#0a0d13", bar="#0d1118", panel="#0f141c", raise_="#151b25", ctrl="#1b2230", ctrl_hi="#242e3e",
                 well="#070a0f", hair="rgba(255,255,255,0.07)", hair2="rgba(255,255,255,0.12)",
                 text="#eef2f8", label="#97a3b8", dim="#64708a", acc="#5b9bff", acc_t="#cfe0ff",
                 sel="rgba(91,155,255,0.14)", hover="rgba(255,255,255,0.035)", lane="#0b0f15", lane_alt="#0d1219",
                 lcd="linear-gradient(180deg, #06090e, #0a0f16)", region_a=0.30, region_h=0.62, region_txt="#0b0f15",
                 slot="rgba(91,155,255,0.18)", slot_bd="rgba(91,155,255,0.38)", slot_e="rgba(255,255,255,0.035)",
                 shadow="0 1px 0 rgba(255,255,255,0.04) inset"),
    "Light": dict(app="#e4e8ee", bar="#eef1f5", panel="#f6f8fb", raise_="#ffffff", ctrl="#e7ebf1", ctrl_hi="#dce2ea",
                  well="#ffffff", hair="rgba(15,23,42,0.09)", hair2="rgba(15,23,42,0.16)",
                  text="#111827", label="#4b5568", dim="#8a93a3", acc="#2f6fd8", acc_t="#1d4fa8",
                  sel="rgba(47,111,216,0.12)", hover="rgba(15,23,42,0.035)", lane="#f3f5f8", lane_alt="#eef1f5",
                  lcd="linear-gradient(180deg, #ffffff, #f2f5f9)", region_a=0.26, region_h=0.78, region_txt="#0b1220",
                  slot="rgba(47,111,216,0.14)", slot_bd="rgba(47,111,216,0.40)", slot_e="rgba(15,23,42,0.045)", read_t="#16804a", mon_t="#a35f00",
                  shadow="0 1px 0 rgba(255,255,255,0.8) inset"),
    "Black": dict(app="#000000", bar="#040405", panel="#060607", raise_="#0a0a0b", ctrl="#141416", ctrl_hi="#1c1c20",
                  well="#000000", hair="rgba(255,255,255,0.06)", hair2="rgba(255,255,255,0.10)",
                  text="#f2f4f8", label="#9aa2ae", dim="#5c6470", acc="#5b9bff", acc_t="#cfe0ff",
                  sel="rgba(91,155,255,0.13)", hover="rgba(255,255,255,0.035)", lane="#030304", lane_alt="#060607",
                  lcd="linear-gradient(180deg, #000, #050506)", region_a=0.28, region_h=0.66, region_txt="#000000",
                  slot="rgba(91,155,255,0.16)", slot_bd="rgba(91,155,255,0.34)", slot_e="rgba(255,255,255,0.035)",
                  shadow="0 1px 0 rgba(255,255,255,0.03) inset"),
}
# fixed colours: transport + strip states (same in every palette; dominant over any tint)
PLAY, RECC, CYCLE = "#5ee39a", "#ff5468", "#f5c84a"
MUTE_C, SOLO_C, ARM_C, MON_C = "#5b9bff", "#f5d94a", "#ff5468", "#ffb547"
AUX_C, OUT_C, MASTER_C, VCA_C = "#2fc7b0", "#8f7bff", "#ff6fae", "#b48cff"

# ---------------------------------------------------------------- the song
TRACKS = [
    # name, type icon, colour, regions [(start bar, end bar, kind)], states
    ("Classic Electric Piano", "t_keys", "#4fd17f", [(1, 13, "midi")], {}),
    ("VCA 1", "t_vca", VCA_C, [], {"vca": True}),
    ("External MIDI 1", "t_midi", "#ff9f43", [(5, 9, "midi")], {"mute": True}),
    ("Steinway Grand Piano", "t_keys", "#4fd17f", [(1, 13, "midi")], {"sel": True}),
    ("Analog Pad", "t_keys", "#3fc8e8", [(1, 7, "midi"), (9, 15, "midi")], {}),
    ("Drummer", "t_drum", "#f2c14e", [(1, 15, "drum")], {}),
    ("Electric Bass", "t_bass", "#4f8dff", [(1, 5, "audio"), (5, 13, "audio")], {}),
    ("Lead Vocal", "t_mic", "#ff6b8a", [(5, 9, "audio"), (9, 13, "audio")], {"arm": True, "solo": True}),
]
STRIPS = [  # (name, kind, colour, fx, sends, vol, peak, pan, states)
    ("Classic Electric Piano", "inst", "#4fd17f", ["Tape Delay", "Channel EQ"], ["Bus 1"], "−3.2", "−12.4", -0.2, {}),
    ("VCA 1", "vca", VCA_C, [], [], "−4.0", "", 0, {"vca": True}),
    ("External MIDI 1", "inst", "#ff9f43", [], [], "0.0", "", 0, {"mute": True}),
    ("Steinway Grand Piano", "inst", "#4fd17f", ["Channel EQ", "Compressor"], ["Bus 1"], "−2.7", "−9.8", 0.1, {"sel": True}),
    ("Analog Pad", "inst", "#3fc8e8", ["Chorus", "Space D"], ["Bus 2"], "−5.6", "−18.0", -0.35, {}),
    ("Drummer", "inst", "#f2c14e", ["Compressor"], ["Bus 1"], "−4.0", "−6.1", 0, {}),
    ("Electric Bass", "audio", "#4f8dff", ["Channel EQ"], [], "−8.2", "−11.7", 0, {}),
    ("Lead Vocal", "audio", "#ff6b8a", ["Channel EQ", "Compressor", "De-esser"], ["Bus 1", "Bus 2"], "−7.8", "−4.2", 0, {"arm": True, "solo": True, "mon": True}),
    ("Hall Reverb", "aux", AUX_C, ["Space D"], [], "−4.0", "−21.3", 0, {}),
    ("Echo", "aux", AUX_C, ["Tape Delay"], [], "−4.0", "−29.8", 0, {}),
    ("Stereo Out", "out", OUT_C, [], [], "−1.9", "−3.1", 0, {}),
    ("Master", "master", MASTER_C, [], [], "0.0", "", 0, {}),
]

W, H = 1470, 1040
MENU_H, CTRL_H = 26, 54
LIB_W, INS_W = 232, 188
X_MAIN = LIB_W + INS_W
TB_H, RUL_H = 34, 26
HDR_W = 264
GLOBAL = [("Marker", 24), ("Signature", 24), ("Tempo", 34)]
ROW_H = 46
TR_TOP = MENU_H + CTRL_H
MIX_TOP = 500
BAR0, BARS = 1, 16


def hexa(c, a):
    c = c.lstrip("#")
    r, g, b = int(c[0:2], 16), int(c[2:4], 16), int(c[4:6], 16)
    return f"rgba({r},{g},{b},{a})"


def mix_over(c, a, base="#000000"):
    c, base = c.lstrip("#"), base.lstrip("#")
    out = []
    for i in (0, 2, 4):
        v = int(c[i:i + 2], 16) * a + int(base[i:i + 2], 16) * (1 - a)
        out.append(int(round(v)))
    return "#%02x%02x%02x" % tuple(out)


def lum(c):
    c = c.lstrip("#")
    vals = []
    for i in (0, 2, 4):
        v = int(c[i:i + 2], 16) / 255
        vals.append(v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4)
    return 0.2126 * vals[0] + 0.7152 * vals[1] + 0.0722 * vals[2]


def contrast(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


# ---------------------------------------------------------------- primitives
def box(x, y, w, h, style="", inner=""):
    return f'<div style="position: absolute; left: {x}px; top: {y}px; width: {w}px; height: {h}px; box-sizing: border-box; {style}">{inner}</div>'


def txt(s, size=11, w=500, col=None, mono=False, extra=""):
    fam = MONO if mono else SANS
    return f'<span style="font: {w} {size}px {fam}; color: {col}; white-space: nowrap; {extra}">{s}</span>'


def cbtn(T, kind, active=False, size=26, col=None, label=""):
    bg = T["sel"] if active else "transparent"
    c = col or (T["text"] if active else T["label"])
    ring = f"box-shadow: inset 0 0 0 1px {hexa(T['acc'], 0.45)};" if active else ""
    return (f'<button type="button" aria-label="{label or kind}" style="width: {size}px; height: {size}px; padding: 0; border: 0; border-radius: 7px; background: {bg}; {ring} '
            f'display: flex; align-items: center; justify-content: center; color: {c}; cursor: pointer">{ic(kind, 15, c)}</button>')


def pill(T, text, active=False, col=None, h=22, pad=9, mono=False, solid=None):
    if solid:
        bg, c, ring = solid, col or "#fff", ""
    else:
        bg = T["sel"] if active else T["ctrl"]
        c = col or (T["text"] if active else T["label"])
        ring = f"box-shadow: inset 0 0 0 1px {hexa(T['acc'], 0.45)};" if active else f"box-shadow: {T['shadow']};"
    return (f'<button type="button" style="height: {h}px; padding: 0 {pad}px; border: 0; border-radius: 6px; background: {bg}; {ring} color: {c}; '
            f'font: 500 11px {MONO if mono else SANS}; display: inline-flex; align-items: center; gap: 4px; white-space: nowrap; cursor: pointer">{text}</button>')


def menu_txt(T, s):
    return f'<span style="display: inline-flex; align-items: center; gap: 2px; font: 500 12px {SANS}; color: {T["text"]}">{s}{ic("chev", 12, T["label"])}</span>'


# ---------------------------------------------------------------- bars
def menu_bar(T):
    items = ["File", "Edit", "Track", "Navigate", "Record", "Mix", "View", "Window", "Help"]
    inner = (f'<div style="display: flex; align-items: center; gap: 18px; height: 100%; padding: 0 14px">'
             f'<span style="display: flex; align-items: center; gap: 7px">{gen3.logo(16)}{txt("Pro Wave", 12, 600, T["text"])}</span>'
             + "".join(txt(i, 12, 500, T["label"]) for i in items)
             + f'<div style="flex: 1"></div>{txt("Untitled 4 — Tracks", 12, 500, T["dim"])}<div style="flex: 1"></div>'
             + f'{txt("Sun 01:44", 11, 500, T["dim"], mono=True)}</div>')
    return box(0, 0, W, MENU_H, f"background: {T['bar']}; border-bottom: 1px solid {T['hair']}", inner)


def control_bar(T):
    left = "".join(cbtn(T, k, a, label=l) for k, a, l in [("library", True, "Library"), ("inspector", True, "Inspector"), ("qhelp", False, "Quick Help"),
                                                         ("toolbar", False, "Toolbar"), ("smartctl", False, "Smart Controls"), ("mixer", True, "Mixer"), ("editors", False, "Editors")])
    tr_b = lambda k, col=None, act=False, lab="": (  # noqa: E731
        f'<button type="button" aria-label="{lab}" style="width: 34px; height: 30px; border: 0; border-radius: 8px; padding: 0; display: flex; align-items: center; justify-content: center; '
        f'background: {hexa(col, 0.16) if act else T["ctrl"]}; box-shadow: {("inset 0 0 0 1px " + hexa(col, 0.55)) if act else T["shadow"]}; color: {col or T["text"]}; cursor: pointer">{ic(k, 14, col or T["text"])}</button>')
    transport = (f'<div style="display: flex; gap: 4px">{tr_b("rew", lab="Rewind")}{tr_b("ff", lab="Forward")}{tr_b("tostart", lab="Go to beginning")}'
                 f'{tr_b("play", PLAY, True, "Play")}{tr_b("rec", RECC, False, "Record")}{tr_b("capture", T["label"], False, "Capture recording")}{tr_b("cycle", CYCLE, True, "Cycle")}</div>')
    cell = lambda top, bot, w=None, big=False: (  # noqa: E731
        f'<div style="display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 1px; padding: 0 12px; {"width: %dpx;" % w if w else ""} border-left: 1px solid {T["hair"]}">'
        f'{txt(top, 20 if big else 15, 500, T["text"], True, "letter-spacing: -0.02em")}{txt(bot, 9.5, 600, T["dim"], False, "letter-spacing: 0.08em; text-transform: uppercase")}</div>')
    lcd = (f'<div style="height: 42px; display: flex; align-items: stretch; border-radius: 10px; background: {T["lcd"]}; '
           f'box-shadow: inset 0 0 0 1px {T["hair2"]}, inset 0 2px 6px rgba(0,0,0,0.25); overflow: hidden">'
           f'<div style="display: flex; flex-direction: column; justify-content: center; padding: 0 14px; gap: 0">'
           f'{txt("5 . 1 . 1 . 001", 20, 500, T["text"], True, "letter-spacing: -0.02em")}{txt("00:00:08:00", 10.5, 500, T["label"], True)}</div>'
           f'{cell("120.00", "Keep tempo")}{cell("3/4", "/16")}{cell("C maj", "Key")}'
           f'<div style="display: flex; flex-direction: column; justify-content: center; gap: 3px; padding: 0 12px; border-left: 1px solid {T["hair"]}">'
           f'<span style="display: flex; align-items: center; gap: 6px">{txt("CPU", 9, 600, T["dim"])}<span style="width: 46px; height: 4px; border-radius: 2px; background: {T["hair"]}; overflow: hidden"><span style="display: block; width: 34%; height: 100%; background: {PLAY}"></span></span></span>'
           f'<span style="display: flex; align-items: center; gap: 6px">{txt("DSK", 9, 600, T["dim"])}<span style="width: 46px; height: 4px; border-radius: 2px; background: {T["hair"]}; overflow: hidden"><span style="display: block; width: 12%; height: 100%; background: {PLAY}"></span></span></span></div></div>')
    mid = (f'<div style="display: flex; gap: 4px">{cbtn(T, "tuner", label="Tuner")}{cbtn(T, "metronome", True, label="Metronome")}{cbtn(T, "countin", label="Count-in")}</div>')
    vol = (f'<div style="position: relative; width: 112px; height: 18px" aria-label="Master volume">'
           f'<div style="position: absolute; left: 0; right: 0; top: 7px; height: 4px; border-radius: 2px; background: {T["hair2"]}"></div>'
           f'<div style="position: absolute; left: 0; width: 72%; top: 7px; height: 4px; border-radius: 2px; background: linear-gradient(90deg, {hexa(T["acc"], 0.5)}, {T["acc"]})"></div>'
           f'<div style="position: absolute; left: calc(72% - 8px); top: 1px; width: 16px; height: 16px; border-radius: 8px; background: #f4f6fa; box-shadow: 0 1px 3px rgba(0,0,0,0.4)"></div></div>')
    right = "".join(cbtn(T, k, a, label=l) for k, a, l in [("list", False, "List editors"), ("notes", False, "Notes"), ("loops", False, "Loops"), ("browser", False, "Browsers")])
    inner = (f'<div style="display: flex; align-items: center; height: 100%; padding: 0 12px; gap: 10px">'
             f'<div style="display: flex; gap: 2px">{left}</div><div style="flex: 1"></div>{transport}{lcd}{mid}<div style="flex: 1"></div>{vol}'
             f'<div style="display: flex; gap: 2px; margin-left: 8px">{right}</div></div>')
    return box(0, MENU_H, W, CTRL_H, f"background: {T['bar']}; border-bottom: 1px solid {T['hair']}", inner)


# ---------------------------------------------------------------- library + inspector
def library(T):
    cats = ["User Patches", "Bass", "Drum Kit", "Electronic Drum Kit", "Guitar", "Keyboards", "Mallet", "Orchestral", "Percussion",
            "Piano", "Quick Sampler", "Studio Horns", "Studio Strings", "Synthesizer", "Vintage B3 Organ", "Vintage Electric Piano", "World", "Arpeggiator", "Legacy"]
    rows = "".join(
        f'<div style="height: 24px; display: flex; align-items: center; justify-content: space-between; padding: 0 10px 0 12px; margin: 0 6px; border-radius: 6px; '
        f'{"background: " + T["sel"] + ";" if c == "Piano" else ""}">'
        f'{txt(c, 12, 500 if c != "Piano" else 600, T["text"] if c == "Piano" else T["label"])}{ic("chevr", 12, T["dim"])}</div>' for c in cats)
    top = (f'<div style="display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 14px 12px 10px">'
           f'<div style="display: flex; align-items: center; gap: 4px">{txt("Library", 11, 600, T["dim"], extra="letter-spacing: 0.08em; text-transform: uppercase")}{txt("· All sounds", 11, 500, T["label"])}{ic("updown", 11, T["dim"])}</div>'
           f'<div style="width: 76px; height: 76px; border-radius: 18px; background: linear-gradient(160deg, {hexa("#4fd17f", 0.35)}, {hexa("#4fd17f", 0.12)}); '
           f'box-shadow: inset 0 0 0 1px {hexa("#4fd17f", 0.4)}; display: flex; align-items: center; justify-content: center; color: #4fd17f">{ic("t_keys", 36, "#4fd17f", 1.3)}</div>'
           f'{txt("Steinway Grand Piano", 13, 600, T["text"])}</div>'
           f'<div style="margin: 0 12px 8px; height: 28px; border-radius: 8px; background: {T["well"]}; box-shadow: inset 0 0 0 1px {T["hair2"]}; display: flex; align-items: center; gap: 6px; padding: 0 9px">'
           f'{ic("search", 13, T["dim"])}{txt("Search sounds", 12, 400, T["dim"])}</div>')
    foot = (f'<div style="position: absolute; left: 0; right: 0; bottom: 0; height: 40px; border-top: 1px solid {T["hair"]}; display: flex; gap: 6px; align-items: center; padding: 0 10px">'
            + "".join(f'<button type="button" style="flex: 1; height: 24px; border: 0; border-radius: 6px; background: {T["ctrl"]}; color: {T["dim"] if i < 2 else T["text"]}; font: 500 11px {SANS}">{t}</button>'
                      for i, t in enumerate(["Revert", "Delete", "Save…"])) + "</div>")
    return box(0, TR_TOP, LIB_W, H - TR_TOP, f"background: {T['panel']}; border-right: 1px solid {T['hair']}", top + rows + foot)


def strip_html(T, s, w, full_h, coloured=False, labels=False, show_fx=4):
    """One channel strip. Returns HTML for a strip w px wide, full_h tall."""
    name, kind, col, fxs, sends, vol, peak, pan, st = s
    body_bg = T["raise_"]
    hdr_bg = T["ctrl"]
    tick = T["dim"]
    knob_c = T["acc"]
    if coloured:
        body_bg = mix_over(col, 0.13, T["app"])
        hdr_bg = mix_over(col, 0.25, T["app"])
        tick = col
        knob_c = col
    dimmed = st.get("mute")
    sel = st.get("sel")
    slot = lambda t, on=True: (  # noqa: E731
        f'<div style="height: 17px; margin: 0 5px 2px; border-radius: 4px; display: flex; align-items: center; justify-content: center; '
        f'background: {(hexa(col, 0.30) if coloured else T["slot"]) if on else T["slot_e"]}; box-shadow: inset 0 0 0 1px {(hexa(col, 0.55) if coloured else T["slot_bd"]) if on else "transparent"}; '
        f'font: 500 10px {SANS}; color: {T["text"] if on else T["dim"]}; white-space: nowrap; overflow: hidden">{t}</div>')
    parts = []
    parts.append(f'<div style="height: 18px; margin: 6px 5px 3px; border-radius: 4px; background: {T["ctrl"] if not coloured else hexa(col, 0.18)}; display: flex; align-items: center; justify-content: center; font: 500 10px {SANS}; color: {T["label"]}">Setting</div>')
    # GR mini meter
    gr = 0.32 if "Compressor" in fxs else 0
    parts.append(f'<div style="height: 4px; margin: 0 5px 4px; border-radius: 2px; background: {T["hair"]}; position: relative; overflow: hidden">'
                 f'<div style="position: absolute; right: 0; width: {gr * 100:.0f}%; height: 100%; background: {MON_C}"></div></div>')
    # EQ thumbnail
    eq = "M0 14 C10 14 12 9 20 9 S 32 14 40 13 S 56 6 66 12" if fxs and "Channel EQ" in fxs else "M0 11 L66 11"
    parts.append(f'<div style="height: 22px; margin: 0 5px 5px; border-radius: 4px; background: {T["well"] if not coloured else "rgba(0,0,0,0.45)"}; box-shadow: inset 0 0 0 1px {T["hair"]}; overflow: hidden">'
                 f'<svg width="100%" height="22" viewBox="0 0 66 22" preserveAspectRatio="none" aria-hidden="true"><path d="{eq}" fill="none" stroke="{T["acc"] if not coloured else col}" stroke-width="1.3"/></svg></div>')
    # input
    inp = {"inst": "Sampler" if "Piano" in name or "Pad" in name else ("Drum Kit" if name == "Drummer" else ("E-Piano" if "Electric" in name else "USB MIDI")),
           "audio": "Input 1", "aux": "Bus " + ("1" if "Hall" in name else "2"), "vca": "", "out": "", "master": ""}[kind]
    parts.append(slot(inp, bool(inp)) if kind not in ("vca", "out", "master") else '<div style="height: 19px"></div>')
    for i in range(show_fx):
        parts.append(slot(fxs[i], True) if i < len(fxs) else slot("", False))
    parts.append('<div style="height: 4px"></div>')
    for i in range(2):
        if i < len(sends):
            parts.append(f'<div style="display: flex; gap: 3px; margin: 0 5px 2px; align-items: center">{slot(sends[i]).replace("margin: 0 5px 2px", "margin: 0; flex: 1")}'
                         f'<svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6" fill="none" stroke="{T["hair2"]}" stroke-width="2"/>'
                         f'<path d="{gen3.arc(8, 8, 6, -135, 30)}" fill="none" stroke="{knob_c}" stroke-width="2" stroke-linecap="round"/></svg></div>')
        else:
            parts.append(slot("", False))
    parts.append('<div style="height: 4px"></div>')
    outp = {"out": "", "master": ""}.get(kind, "St Out")
    parts.append(slot(outp, False).replace(f'color: {T["dim"]}', f'color: {T["label"]}') if outp else '<div style="height: 19px"></div>')
    parts.append(slot("Keys" if name in ("Classic Electric Piano", "Steinway Grand Piano") else "", False).replace(f'color: {T["dim"]}', f'color: {T["label"]}'))
    auto = "Touch" if name == "Analog Pad" else ("Latch" if name == "Drummer" else "Read")
    parts.append(f'<div style="height: 17px; margin: 0 5px 6px; border-radius: 4px; display: flex; align-items: center; justify-content: center; '
                 f'background: {hexa(PLAY, 0.16) if auto == "Read" else hexa(MON_C, 0.18)}; font: 500 10px {SANS}; color: {T.get("read_t", PLAY) if auto == "Read" else T.get("mon_t", MON_C)}">{auto}</div>')
    # pan knob
    a1 = -90 + pan * 135
    parts.append(f'<div style="display: flex; justify-content: center; margin-bottom: 2px"><svg width="28" height="28" viewBox="0 0 28 28" aria-label="Pan">'
                 f'<circle cx="14" cy="14" r="11" fill="none" stroke="{T["hair2"]}" stroke-width="2.4"/>'
                 f'<path d="{gen3.arc(14, 14, 11, min(-90, a1), max(-90, a1) + (0.1 if a1 == -90 else 0))}" fill="none" stroke="{knob_c}" stroke-width="2.4" stroke-linecap="round"/>'
                 f'<circle cx="14" cy="14" r="7.5" fill="{T["ctrl_hi"] if not coloured else mix_over(col, 0.22, "#000000")}"/>'
                 f'<path d="M14 14 L{14 + 7 * math.cos(math.radians(a1)):.1f} {14 + 7 * math.sin(math.radians(a1)):.1f}" stroke="{T["text"]}" stroke-width="1.6" stroke-linecap="round"/></svg></div>')
    # readouts
    pk_red = peak and float(peak.replace("−", "-")) > -6
    parts.append(f'<div style="display: flex; gap: 3px; margin: 0 5px 5px">'
                 f'<span style="flex: 1; height: 16px; border-radius: 4px; background: {T["well"] if not coloured else "rgba(0,0,0,0.5)"}; font: 500 10px {MONO}; color: {T["text"]}; display: flex; align-items: center; justify-content: center">{vol}</span>'
                 f'<span style="flex: 1; height: 16px; border-radius: 4px; background: {hexa(RECC, 0.85) if pk_red else (T["well"] if not coloured else "rgba(0,0,0,0.5)")}; font: 500 10px {MONO}; color: {"#fff" if pk_red else T["label"]}; display: flex; align-items: center; justify-content: center">{peak}</span></div>')
    used = 6 + 18 + 3 + 8 + 27 + 19 + show_fx * 19 + 4 + 2 * 19 + 4 + 19 + 19 + 23 + 30 + 21
    fh = full_h - used - 24 - 22
    # fader + meter
    vdb = float(vol.replace("−", "-")) if vol else 0
    pos = lambda db: 6 + (fh - 12) * (1 - (min(6, max(-60, db)) + 60) / 66) ** 1.6 if False else 6 + (fh - 12) * ((6 - max(-60, min(6, db))) / 66) ** 0.62  # noqa: E731
    capy = pos(vdb)
    pkv = float(peak.replace("−", "-")) if peak else -90
    my = pos(pkv)
    gm = uid("m")
    ticks = "".join(f'<line x1="22" y1="{pos(d):.1f}" x2="26" y2="{pos(d):.1f}" stroke="{tick}" stroke-opacity="{0.9 if coloured else 0.7}"/>'
                    f'<text x="20" y="{pos(d) + 3:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="7.5" fill="{tick if coloured else T["dim"]}">{abs(d)}</text>'
                    for d in (6, 0, -6, -12, -24, -40, -60))
    meter = ""
    if peak:
        meter = (f'<defs><linearGradient id="{gm}" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="{PLAY}"/><stop offset="0.72" stop-color="{PLAY}"/>'
                 f'<stop offset="0.86" stop-color="{MON_C}"/><stop offset="1" stop-color="{RECC}"/></linearGradient></defs>'
                 f'<rect x="50" y="{my:.1f}" width="4" height="{fh - 6 - my:.1f}" rx="1" fill="url(#{gm})" opacity="{0.45 if dimmed else 1}"/>'
                 f'<rect x="56" y="{my + 4:.1f}" width="4" height="{fh - 10 - my:.1f}" rx="1" fill="url(#{gm})" opacity="{0.45 if dimmed else 1}"/>')
    fader = (f'<svg width="66" height="{fh}" viewBox="0 0 66 {fh}" aria-label="{name} volume fader" style="display: block; margin: 0 auto">{ticks}'
             f'<rect x="31" y="6" width="5" height="{fh - 12}" rx="2.5" fill="{T["well"] if not coloured else "rgba(0,0,0,0.6)"}" stroke="{T["hair"]}"/>'
             f'<rect x="50" y="6" width="4" height="{fh - 12}" rx="1" fill="{T["hair"]}"/><rect x="56" y="6" width="4" height="{fh - 12}" rx="1" fill="{T["hair"]}"/>{meter}'
             f'<rect x="24" y="{capy - 8:.1f}" width="19" height="16" rx="4" fill="{"#e9edf4" if T is not PAL["Light"] else "#ffffff"}" stroke="{"rgba(0,0,0,0.25)"}"/>'
             f'<rect x="26" y="{capy - 1:.1f}" width="15" height="2" rx="1" fill="{col if coloured else T["acc"]}"/></svg>')
    parts.append(fader)
    # M S R I
    def ms(lbl, on, c, dark_txt=False):
        return (f'<button type="button" style="width: 20px; height: 17px; padding: 0; border: 0; border-radius: 4px; background: {c if on else (T["ctrl"] if not coloured else "rgba(0,0,0,0.45)")}; '
                f'color: {("#1a1400" if dark_txt else "#fff") if on else T["label"]}; font: 700 9.5px {SANS}; cursor: pointer">{lbl}</button>')
    btns = ms("M", dimmed, MUTE_C) + ms("S", st.get("solo"), SOLO_C, True)
    if kind == "audio":
        btns += ms("R", st.get("arm"), ARM_C) + ms("I", st.get("mon"), MON_C, True)
    elif kind in ("out", "master"):
        btns = ms("M", False, MUTE_C) + (ms("D", False, MUTE_C) if kind == "out" else "")
    parts.append(f'<div style="display: flex; gap: 3px; justify-content: center; margin: 2px 0 4px">{btns}</div>')
    # name plate
    plate_bg = hdr_bg if coloured else hexa(col, 0.85)
    plate_txt = T["text"] if coloured else ("#06090d" if lum(col) > 0.25 else "#fff")
    parts.append(f'<div style="position: absolute; left: 0; right: 0; bottom: 0; height: 22px; background: {plate_bg}; {"border-top: 2px solid " + col + ";" if coloured else ""} '
                 f'display: block; text-align: center; line-height: 22px; padding: 0 5px; font: 600 10.5px {SANS}; color: {plate_txt}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{name}</div>')
    ring = f"box-shadow: inset 0 0 0 1.5px {T['acc']};" if sel else (f"box-shadow: inset 0 0 0 1px {T['hair']};")
    return (f'<div style="position: relative; width: {w}px; height: {full_h}px; flex: none; border-radius: 8px; overflow: hidden; background: {body_bg}; {ring} '
            f'{"opacity: 0.62;" if dimmed else ""}">{"".join(parts)}</div>')


def inspector(T, coloured=False):
    rows = [("Mute", "box"), ("Loop", "box"), ("Quantize", "Off"), ("Q-Swing", ""), ("Transpose", ""), ("Velocity", ""), ("Gain", "0 dB")]
    rr = "".join(f'<div style="height: 21px; display: flex; align-items: center; gap: 8px">'
                 f'<span style="width: 64px; text-align: right; font: 500 11px {SANS}; color: {T["dim"]}">{k}</span>'
                 + (f'<span style="width: 12px; height: 12px; border-radius: 3px; box-shadow: inset 0 0 0 1px {T["hair2"]}"></span>' if v == "box"
                    else f'<span style="flex: 1; height: 17px; border-radius: 4px; background: {T["ctrl"]}; font: 500 10.5px {MONO}; color: {T["label"]}; display: flex; align-items: center; padding: 0 6px">{v}</span>')
                 + '</div>' for k, v in rows)
    head = lambda t, open_: (  # noqa: E731
        f'<div style="height: 26px; display: flex; align-items: center; gap: 6px; padding: 0 10px; border-bottom: 1px solid {T["hair"]}">'
        f'<span style="transform: rotate({0 if open_ else -90}deg); display: inline-flex">{ic("chev", 11, T["label"])}</span>{t}</div>')
    reg = head(txt("Region:", 11, 600, T["label"]) + txt("Steinway Grand Piano", 11, 500, T["text"], extra="overflow: hidden; text-overflow: ellipsis"), True)
    trk = head(txt("Track:", 11, 600, T["label"]) + txt("Steinway Grand Piano", 11, 500, T["text"]), False)
    sh = H - (TR_TOP + 26 + 156 + 26) - 12
    s1 = strip_html(T, STRIPS[3], 84, sh, coloured, show_fx=3)
    s2 = strip_html(T, STRIPS[10], 84, sh, coloured, show_fx=3)
    inner = (reg + f'<div style="padding: 6px 8px 6px">{rr}</div>' + trk
             + f'<div style="display: flex; gap: 6px; padding: 6px 7px 0">{s1}{s2}</div>')
    return box(LIB_W, TR_TOP, INS_W, H - TR_TOP, f"background: {T['panel']}; border-right: 1px solid {T['hair']}", inner)


# ---------------------------------------------------------------- tracks area
def bar_x(b, x0, w):
    return x0 + (b - BAR0) * w / BARS


def region_svg(T, x, y, w, h, col, kind, name, sel, seed):
    rnd = random.Random(seed)
    fill = hexa(col, T["region_a"])
    hdr = hexa(col, T["region_h"])
    s = [f'<rect x="{x + 0.5:.1f}" y="{y + 0.5:.1f}" width="{w - 1:.1f}" height="{h - 1:.1f}" rx="5" fill="{fill}" stroke="{col}" stroke-opacity="{1 if sel else 0.55}" stroke-width="{1.6 if sel else 1}"/>',
         f'<path d="M{x + 5:.1f} {y + 0.5:.1f}h{w - 10:.1f}a4.5 4.5 0 0 1 4.5 4.5v8.5h{-(w - 1):.1f}v-8.5a4.5 4.5 0 0 1 4.5-4.5z" fill="{hdr}"/>',
         f'<text x="{x + 6:.1f}" y="{y + 10.5:.1f}" font-family="Inter, sans-serif" font-size="9.5" font-weight="600" fill="{T["region_txt"]}">{name}</text>']
    body_y, body_h = y + 15, h - 18
    ink = T["text"] if T is not PAL["Light"] else mix_over(col, 0.9, "#000000")
    if kind == "midi":
        n = int(w / 6)
        for i in range(n):
            nx = x + 4 + i * (w - 8) / n
            for _ in range(rnd.choice([1, 1, 2])):
                ny = body_y + rnd.uniform(0.1, 0.9) * body_h
                s.append(f'<rect x="{nx:.1f}" y="{ny:.1f}" width="{rnd.uniform(3, 9):.1f}" height="1.6" rx="0.8" fill="{ink}" fill-opacity="0.75"/>')
    elif kind == "drum":
        steps = int(w / 5)
        for i in range(steps):
            nx = x + 4 + i * (w - 8) / steps
            for lane, p in ((0.25, 0.5 if i % 2 == 0 else 0.15), (0.55, 0.9 if i % 4 == 2 else 0.05), (0.85, 0.95 if i % 4 == 0 else 0.1)):
                if rnd.random() < p:
                    s.append(f'<rect x="{nx:.1f}" y="{body_y + lane * body_h - 1.5:.1f}" width="2.4" height="3" rx="0.8" fill="{ink}" fill-opacity="0.8"/>')
    else:
        mid = body_y + body_h / 2
        pts_t, pts_b = [], []
        n = int(w / 1.6)
        env = 0.4
        for i in range(n + 1):
            env += (rnd.uniform(0.15, 1.0) - env) * 0.25
            a = env * (0.5 + 0.5 * rnd.random()) * body_h / 2
            px = x + 2 + i * (w - 4) / n
            pts_t.append(f"{px:.1f} {mid - a:.1f}")
            pts_b.append(f"{px:.1f} {mid + a:.1f}")
        s.append(f'<path d="M{" L".join(pts_t)} L{" L".join(reversed(pts_b))}Z" fill="{ink}" fill-opacity="0.62"/>')
    return "".join(s)


def tracks_area(T):
    x0 = X_MAIN
    w = W - X_MAIN
    lane_x = x0 + HDR_W
    lane_w = w - HDR_W
    y_tb = TR_TOP
    tools = (f'<div style="display: flex; align-items: center; gap: 2px; padding: 2px; border-radius: 8px; background: {T["ctrl"]}">'
             f'<span style="display: flex; align-items: center; gap: 1px; padding: 0 4px; height: 22px; border-radius: 6px; background: {T["sel"]}; color: {T["text"]}">{ic("tool_pointer", 14, T["text"])}{ic("chev", 10, T["label"])}</span>'
             f'<span style="display: flex; align-items: center; gap: 1px; padding: 0 4px; height: 22px; color: {T["label"]}">{ic("tool_pencil", 14, T["label"])}{ic("chev", 10, T["label"])}</span></div>')
    tb = (f'<div style="display: flex; align-items: center; gap: 12px; height: 100%; padding: 0 10px">'
          f'{ic("left", 14, T["label"]) if False else ""}{menu_txt(T, "Edit")}{menu_txt(T, "Functions")}{menu_txt(T, "View")}'
          f'<div style="display: flex; gap: 2px">{cbtn(T, "grid", False, 24)}{cbtn(T, "rows", True, 24)}</div>'
          f'{cbtn(T, "catch", True, 24, label="Catch playhead")}{cbtn(T, "flexico", False, 24, label="Flex")}'
          f'<div style="flex: 1"></div>{tools}'
          f'<span style="display: flex; align-items: center; gap: 6px">{txt("Snap", 11, 500, T["dim"])}{pill(T, "Smart " + ic("updown", 10, T["label"]), h=22)}</span>'
          f'<span style="display: flex; align-items: center; gap: 6px">{txt("Drag", 11, 500, T["dim"])}{pill(T, "No overlap " + ic("updown", 10, T["label"]), h=22)}</span>'
          f'<span style="display: flex; align-items: center; gap: 4px">{ic("zoomv", 13, T["label"])}<span style="width: 50px; height: 3px; border-radius: 2px; background: {T["hair2"]}; position: relative"><span style="position: absolute; left: 20px; top: -4px; width: 11px; height: 11px; border-radius: 6px; background: {T["text"]}"></span></span>'
          f'{ic("zoomh", 13, T["label"])}<span style="width: 50px; height: 3px; border-radius: 2px; background: {T["hair2"]}; position: relative"><span style="position: absolute; left: 32px; top: -4px; width: 11px; height: 11px; border-radius: 6px; background: {T["text"]}"></span></span></span></div>')
    out = [box(x0, y_tb, w, TB_H, f"background: {T['bar']}; border-bottom: 1px solid {T['hair']}", tb)]
    # header column top: add/duplicate
    y_r = y_tb + TB_H
    out.append(box(x0, y_r, HDR_W, RUL_H, f"background: {T['panel']}; border-bottom: 1px solid {T['hair']}; border-right: 1px solid {T['hair']}",
                   f'<div style="display: flex; gap: 4px; padding: 2px 8px">{cbtn(T, "plus", False, 22, label="New tracks")}{cbtn(T, "dup", False, 22, label="Duplicate track")}</div>'))
    # ruler
    s = []
    for b in range(BARS + 1):
        bx = bar_x(b + BAR0, 0, lane_w)
        s.append(f'<line x1="{bx:.1f}" y1="{RUL_H - (10 if True else 0)}" x2="{bx:.1f}" y2="{RUL_H}" stroke="{T["label"]}" stroke-opacity="0.6"/>')
        for q in (1, 2):
            qx = bx + q * lane_w / BARS / 3
            s.append(f'<line x1="{qx:.1f}" y1="{RUL_H - 4}" x2="{qx:.1f}" y2="{RUL_H}" stroke="{T["dim"]}" stroke-opacity="0.6"/>')
        s.append(f'<text x="{bx + 4:.1f}" y="{RUL_H - 9}" font-family="JetBrains Mono, monospace" font-size="10" fill="{T["label"]}">{b + BAR0}</text>')
    cx0, cx1 = bar_x(5, 0, lane_w), bar_x(9, 0, lane_w)
    s.insert(0, f'<rect x="{cx0:.1f}" y="2" width="{cx1 - cx0:.1f}" height="9" rx="3" fill="{CYCLE}" fill-opacity="{0.85 if T is not PAL["Light"] else 0.9}"/>')
    ruler = f'<svg width="{lane_w}" height="{RUL_H}" viewBox="0 0 {lane_w} {RUL_H}" aria-label="Ruler" style="display: block">{"".join(s)}</svg>'
    out.append(box(lane_x, y_r, lane_w, RUL_H, f"background: {T['panel']}; border-bottom: 1px solid {T['hair']}", ruler))
    # global tracks
    gy = y_r + RUL_H
    gsv = []
    for name, gh in GLOBAL:
        out.append(box(x0, gy, HDR_W, gh, f"background: {T['panel']}; border-bottom: 1px solid {T['hair']}; border-right: 1px solid {T['hair']}; display: flex; align-items: center; justify-content: space-between; padding: 0 12px",
                       txt(name, 11, 600, T["label"]) + txt({"Marker": "", "Signature": "3/4", "Tempo": "120.0 bpm"}[name], 10.5, 500, T["dim"], True)))
        gy += gh
    gy0 = y_r + RUL_H
    total_g = sum(g for _, g in GLOBAL)
    # markers
    marks = [(1, 5, "Intro", "#4f8dff"), (5, 13, "Verse", "#4fd17f"), (13, 17, "Chorus", "#f2c14e")]
    for b0, b1, n, c in marks:
        mx0, mx1 = bar_x(b0, 0, lane_w), bar_x(b1, 0, lane_w)
        gsv.append(f'<rect x="{mx0 + 1:.1f}" y="3" width="{mx1 - mx0 - 2:.1f}" height="18" rx="4" fill="{hexa(c, 0.28)}" stroke="{hexa(c, 0.6)}"/>'
                   f'<text x="{mx0 + 8:.1f}" y="16" font-family="Inter, sans-serif" font-size="10.5" font-weight="600" fill="{T["text"]}">{n}</text>')
    for b, sig in ((1, "4/4"), (5, "3/4"), (8, "6/8")):
        sx = bar_x(b, 0, lane_w)
        gsv.append(f'<line x1="{sx:.1f}" y1="27" x2="{sx:.1f}" y2="45" stroke="{T["label"]}" stroke-opacity="0.5"/><text x="{sx + 5:.1f}" y="40" font-family="JetBrains Mono, monospace" font-size="10" fill="{T["label"]}">{sig}</text>')
    ty0 = 48 + 26
    tp = [(0, ty0), (bar_x(9, 0, lane_w), ty0), (bar_x(10, 0, lane_w), ty0 - 16), (lane_w, ty0 - 16)]
    gsv.append(f'<path d="M{" L".join(f"{a:.1f} {b:.1f}" for a, b in tp)}L{lane_w} {48 + 33}L0 {48 + 33}Z" fill="{hexa(T["acc"], 0.10)}"/>'
               f'<path d="M{" L".join(f"{a:.1f} {b:.1f}" for a, b in tp)}" fill="none" stroke="{T["acc"]}" stroke-width="1.5"/>'
               + "".join(f'<circle cx="{a:.1f}" cy="{b:.1f}" r="3" fill="{T["acc"]}"/>' for a, b in tp[1:3]))
    gsv.append(f'<line x1="0" y1="24.5" x2="{lane_w}" y2="24.5" stroke="{T["hair"]}"/><line x1="0" y1="48.5" x2="{lane_w}" y2="48.5" stroke="{T["hair"]}"/>')
    out.append(box(lane_x, gy0, lane_w, total_g, f"background: {T['lane']}; border-bottom: 1px solid {T['hair2']}",
                   f'<svg width="{lane_w}" height="{total_g}" viewBox="0 0 {lane_w} {total_g}" aria-label="Global tracks" style="display: block">{"".join(gsv)}</svg>'))
    # tracks
    ty = gy0 + total_g
    avail = MIX_TOP - ty
    n_rows = min(len(TRACKS), max(1, avail // ROW_H + 1))
    lanes = []
    for i, (name, tic, col, regs, st) in enumerate(TRACKS[:n_rows]):
        ry = i * ROW_H
        sel = st.get("sel")
        hov = i == 1
        bg = T["sel"] if sel else (T["hover"] if hov else "transparent")
        # header
        msr = (f'<button type="button" style="width: 20px; height: 16px; border: 0; padding: 0; border-radius: 4px; background: {MUTE_C if st.get("mute") else T["ctrl"]}; color: {"#fff" if st.get("mute") else T["label"]}; font: 700 9px {SANS}">M</button>'
               f'<button type="button" style="width: 20px; height: 16px; border: 0; padding: 0; border-radius: 4px; background: {SOLO_C if st.get("solo") else T["ctrl"]}; color: {"#1a1400" if st.get("solo") else T["label"]}; font: 700 9px {SANS}">S</button>'
               + (f'<button type="button" style="width: 20px; height: 16px; border: 0; padding: 0; border-radius: 4px; background: {ARM_C if st.get("arm") else T["ctrl"]}; color: {"#fff" if st.get("arm") else T["label"]}; font: 700 9px {SANS}">R</button>' if tic in ("t_mic", "t_bass", "t_keys") else ""))
        vol_sl = (f'<span style="width: 60px; height: 4px; border-radius: 2px; background: {T["hair2"]}; position: relative; display: inline-block">'
                  f'<span style="position: absolute; left: 0; width: 72%; height: 100%; border-radius: 2px; background: {hexa(T["acc"], 0.55)}"></span>'
                  f'<span style="position: absolute; left: calc(72% - 6px); top: -4px; width: 12px; height: 12px; border-radius: 6px; background: {T["text"]}; box-shadow: 0 1px 2px rgba(0,0,0,0.4)"></span></span>')
        pan_k = (f'<svg width="20" height="20" viewBox="0 0 20 20" aria-label="Pan"><circle cx="10" cy="10" r="8" fill="none" stroke="{T["hair2"]}" stroke-width="2"/>'
                 f'<circle cx="10" cy="10" r="5" fill="{T["ctrl_hi"]}"/><path d="M10 10V4.5" stroke="{T["text"]}" stroke-width="1.5" stroke-linecap="round"/></svg>')
        hdr = (f'<div style="position: absolute; left: 0; top: 0; bottom: 0; width: 3px; background: {col if sel else "transparent"}"></div>'
               f'<div style="display: flex; align-items: center; gap: 9px; height: 100%; padding: 0 10px 0 8px">'
               f'{txt(str(i + 1), 10, 500, T["dim"], True, "width: 14px; text-align: right")}'
               f'<span style="width: 30px; height: 30px; border-radius: 8px; flex: none; background: {hexa(col, 0.22)}; box-shadow: inset 0 0 0 1px {hexa(col, 0.45)}; display: flex; align-items: center; justify-content: center">{ic(tic, 17, col, 1.4)}</span>'
               f'<div style="display: flex; flex-direction: column; gap: 4px; min-width: 0; flex: 1">'
               f'{txt(name, 12, 600 if sel else 500, T["text"], extra="overflow: hidden; text-overflow: ellipsis")}<div style="display: flex; gap: 3px">{msr}</div></div>'
               f'{vol_sl}{pan_k}</div>')
        out.append(box(x0, ty + ry, HDR_W, ROW_H, f"background: {T['panel']}; border-bottom: 1px solid {T['hair']}; border-right: 1px solid {T['hair']}; position: absolute; overflow: hidden",
                       f'<div style="position: absolute; inset: 0; background: {bg}"></div><div style="position: relative; height: 100%">{hdr}</div>'))
        lanes.append(f'<rect x="0" y="{ry}" width="{lane_w}" height="{ROW_H}" fill="{T["sel"] if sel else (T["lane"] if i % 2 == 0 else T["lane_alt"])}"/>'
                     f'<line x1="0" y1="{ry + ROW_H - 0.5}" x2="{lane_w}" y2="{ry + ROW_H - 0.5}" stroke="{T["hair"]}"/>')
        for k, (b0, b1, kind) in enumerate(regs):
            rx0, rx1 = bar_x(b0, 0, lane_w), bar_x(b1, 0, lane_w)
            lanes.append(region_svg(T, rx0 + 1, ry + 3, rx1 - rx0 - 2, ROW_H - 6, col, kind, name if k == 0 else name + ".2", sel, i * 7 + k))
    lh = MIX_TOP - ty
    grid = "".join(f'<line x1="{bar_x(b, 0, lane_w):.1f}" y1="0" x2="{bar_x(b, 0, lane_w):.1f}" y2="{lh}" stroke="{T["hair"]}"/>' for b in range(BAR0, BAR0 + BARS + 1))
    ph = bar_x(5, 0, lane_w)
    playhead = (f'<line x1="{ph:.1f}" y1="0" x2="{ph:.1f}" y2="{lh}" stroke="{T["text"]}" stroke-opacity="0.9" stroke-width="1"/>')
    cyc = f'<rect x="{cx0:.1f}" y="0" width="{cx1 - cx0:.1f}" height="{lh}" fill="{CYCLE}" fill-opacity="0.035"/>'
    out.append(box(lane_x, ty, lane_w, lh, f"overflow: hidden; background: {T['lane']}",
                   f'<svg width="{lane_w}" height="{lh}" viewBox="0 0 {lane_w} {lh}" aria-label="Tracks" style="display: block">{"".join(lanes[:])}{grid}{cyc}{playhead}</svg>'))
    # playhead head on the ruler
    out.append(box(lane_x + ph - 6, y_r + 12, 12, 14, "", f'<svg width="12" height="14" viewBox="0 0 12 14" aria-hidden="true"><path d="M1 1h10v6l-5 6-5-6z" fill="{T["text"]}"/></svg>'))
    out.append(box(lane_x + ph - 0.5, y_r + RUL_H, 1, total_g, f"background: {T['text']}; opacity: 0.9"))
    return "".join(out)


# ---------------------------------------------------------------- mixer
def mixer(T, coloured=False):
    x0 = X_MAIN
    w = W - X_MAIN
    tb_h = 32
    filt = ["Audio", "Inst", "Aux", "Bus", "Input", "Output", "Master/VCA", "MIDI"]
    tb = (f'<div style="display: flex; align-items: center; gap: 12px; height: 100%; padding: 0 10px">'
          f'{menu_txt(T, "Edit")}{menu_txt(T, "Options")}{menu_txt(T, "View")}<div style="flex: 1"></div>'
          f'{gen3.seg(["Single", "Tracks", "All"], 1, small=True) if T is not PAL["Light"] else seg_light(T, ["Single", "Tracks", "All"], 1)}'
          f'<div style="display: flex; gap: 3px">{"".join(pill(T, f, True, h=20, pad=7) if f not in ("Input", "MIDI") else pill(T, f, False, h=20, pad=7) for f in filt)}</div></div>')
    out = [box(x0, MIX_TOP, w, tb_h, f"background: {T['bar']}; border-top: 1px solid {T['hair2']}; border-bottom: 1px solid {T['hair']}", tb)]
    sh = H - MIX_TOP - tb_h - 10
    lab_w = 64
    labs = [("Setting", 27), ("", 8), ("EQ", 27), ("Input", 19), ("Audio FX", 76), ("", 4), ("Sends", 38), ("", 4), ("Output", 19), ("Group", 19), ("Automation", 23), ("Pan", 30), ("dB", 21)]
    yy = 6
    lc = []
    for t, hh in labs:
        if t:
            lc.append(f'<div style="position: absolute; right: 8px; top: {yy + 3}px; font: 500 10px {SANS}; color: {T["dim"]}; white-space: nowrap">{t}</div>')
        yy += hh
    strips = "".join(strip_html(T, s, 72, sh, coloured) for s in STRIPS)
    out.append(box(x0, MIX_TOP + tb_h, w, H - MIX_TOP - tb_h, f"background: {T['app']}",
                   f'<div style="position: absolute; left: 0; top: 4px; width: {lab_w}px; height: {sh}px">{"".join(lc)}</div>'
                   f'<div style="position: absolute; left: {lab_w}px; top: 4px; right: 6px; display: flex; gap: 4px">{strips}</div>'))
    return "".join(out)


def seg_light(T, items, lit):
    cells = "".join(f'<button type="button" style="height: 18px; padding: 0 9px; border: 0; border-radius: 5px; background: {"#ffffff" if i == lit else "transparent"}; '
                    f'box-shadow: {"0 1px 2px rgba(15,23,42,0.18)" if i == lit else "none"}; color: {T["text"] if i == lit else T["label"]}; font: {600 if i == lit else 500} 10px {SANS}">{t}</button>' for i, t in enumerate(items))
    return f'<div style="display: inline-flex; gap: 2px; padding: 2px; border-radius: 7px; background: {T["ctrl"]}">{cells}</div>'


def main_board(pal, coloured=False):
    T = PAL[pal]
    body = (box(0, 0, W, H, f"background: {T['app']}")
            + tracks_area(T) + mixer(T, coloured) + library(T) + inspector(T, coloured) + menu_bar(T) + control_bar(T))
    title = f"Main window · {pal}" + (" · coloured mixer" if coloured else "")
    return page(title, W, H, body, bg=False)


# ---------------------------------------------------------------- coloured mixer close-up with contrast
def mixer_closeup():
    T = PAL["Black"]
    Wc, Hc = 1180, 640
    sh = 470
    cards = []
    for s in STRIPS:
        cards.append(strip_html(T, s, 80, sh, True))
    rows = []
    for name, kind, col, *_ in STRIPS:
        body = mix_over(col, 0.13, "#000000")
        hdr = mix_over(col, 0.25, "#000000")
        c1 = contrast(T["text"], body)
        c2 = contrast(T["label"], body)
        c3 = contrast(T["text"], hdr)
        rows.append((name, col, body, hdr, c1, c2, c3))
    table = "".join(
        f'<tr><td style="padding: 3px 10px 3px 0"><span style="display: inline-block; width: 9px; height: 9px; border-radius: 3px; background: {c}; margin-right: 6px"></span>{n}</td>'
        f'<td style="font-family: {MONO}">{c}</td><td style="font-family: {MONO}">{b}</td><td style="font-family: {MONO}">{h}</td>'
        f'<td style="font-family: {MONO}; color: {"#5ee39a" if a >= 7 else "#ffb547"}">{a:.1f}</td><td style="font-family: {MONO}; color: {"#5ee39a" if l >= 4.5 else "#ffb547"}">{l:.1f}</td>'
        f'<td style="font-family: {MONO}; color: {"#5ee39a" if t >= 7 else "#ffb547"}">{t:.1f}</td></tr>'
        for n, c, b, h, a, l, t in rows)
    body = (f'<div style="position: absolute; inset: 0; background: #000"></div>'
            f'<div style="position: absolute; left: 24px; top: 18px; display: flex; align-items: baseline; gap: 12px">{txt("Black palette · coloured mixer", 20, 600, T["text"])}'
            f'{txt("strip body = track colour 13 % over #000 · name plate 25 % + 2 px full-strength edge · fader line, pan/send arcs, scale at 100 %", 12, 400, T["label"])}</div>'
            f'<div style="position: absolute; left: 24px; top: 58px; display: flex; gap: 6px">{"".join(cards)}</div>'
            f'<div style="position: absolute; left: 24px; top: 540px; right: 24px; display: flex; gap: 40px; font: 400 11.5px {SANS}; color: {T["label"]}; line-height: 1.5">'
            f'<div style="flex: 1"><b style="color: {T["text"]}">States win over tint.</b> M {MUTE_C}, S {SOLO_C}, R {ARM_C}, I {MON_C} are solid fills at full strength in every palette. A muted strip drops to 62 % opacity as a whole. The selected strip gets a 1.5 px accent ring. Aux {AUX_C}, Output {OUT_C}, Master {MASTER_C}, VCA {VCA_C} are fixed so buses never look like tracks.</div>'
            f'<div style="flex: 1"><b style="color: {T["text"]}">Readability.</b> Values sit in black wells (rgba 0,0,0,.5) so the tint never sits behind numbers. Body text #f2f4f8 on the 13 % body and the 25 % plate is ≥ 7:1 for every track colour (table, right); secondary #9aa2ae ≥ 4.5:1.</div></div>')
    tbl = (f'<div style="position: absolute; right: 24px; top: 600px; display: none"></div>')
    page1 = page("Mixer · Black · coloured", Wc, Hc, body + tbl, bg=False)
    # contrast table as its own small board
    Wt, Ht = 760, 420
    tb = (f'<div style="position: absolute; inset: 0; background: #000"></div>'
          f'<div style="position: absolute; left: 24px; top: 18px">{txt("Coloured strips · measured contrast (WCAG)", 16, 600, T["text"])}</div>'
          f'<table style="position: absolute; left: 24px; top: 54px; border-collapse: collapse; font: 400 11.5px {SANS}; color: {T["text"]}">'
          f'<tr style="color: {T["label"]}; text-align: left"><th style="padding-bottom: 6px">Strip</th><th>Colour</th><th>Body 13 %</th><th>Plate 25 %</th><th>Text/body</th><th>Label/body</th><th>Text/plate</th></tr>{table}</table>')
    return page1, page("Mixer · contrast table", Wt, Ht, tb, bg=False)


BOARDS = {
    "Main-Dark.dc.html": lambda: main_board("Dark"),
    "Main-Light.dc.html": lambda: main_board("Light"),
    "Main-Black-Coloured.dc.html": lambda: main_board("Black", True),
}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS.items():
        html = fn()
        open(os.path.join(OUT, n), "w").write(html)
        print(n, len(html))
    a, b = mixer_closeup()
    open(os.path.join(OUT, "Mixer-Black-Coloured.dc.html"), "w").write(a)
    open(os.path.join(OUT, "Mixer-Contrast.dc.html"), "w").write(b)
    print("mixer boards ok")
