"""Design round 2b: Settings window, laid out like Logic's Settings (General, Audio, Recording ...).
Usage: python3 gen4_settings.py <out_dir>"""
import os
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
import gen4_main as M
from gen3 import page, MONO, SANS
from icons2 import ic

OUT = sys.argv[1]
T = M.PAL["Dark"]
TABS = [("General", "smartctl"), ("Audio", "t_wave"), ("Recording", "rec"), ("MIDI", "t_midi"), ("Display", "browser"), ("Score", "notes"),
        ("Movie", "toolbar"), ("Automation", "flexico"), ("Control Surfaces", "mixer"), ("My Info", "inspector"), ("Advanced", "cpu")]


def popup(v, w=200):
    return (f'<span style="width: {w}px; height: 24px; border-radius: 6px; background: {T["ctrl"]}; box-shadow: {T["shadow"]}, 0 1px 2px rgba(0,0,0,0.35); display: inline-flex; align-items: center; '
            f'justify-content: space-between; padding: 0 8px; box-sizing: border-box; font: 500 12px {SANS}; color: {T["text"]}">{v}{ic("updown", 11, T["label"])}</span>')


def cb(t, on, sub=None):
    return (f'<div style="display: flex; flex-direction: column; gap: 2px"><label style="display: flex; align-items: center; gap: 8px; font: 500 12px {SANS}; color: {T["text"]}">'
            f'<span style="width: 14px; height: 14px; border-radius: 4px; flex: none; background: {T["acc"] if on else T["ctrl"]}; box-shadow: inset 0 0 0 1px {T["acc"] if on else T["hair2"]}; '
            f'display: flex; align-items: center; justify-content: center; color: #fff; font: 700 10px {SANS}">{"✓" if on else ""}</span>{t}</label>'
            + (f'<span style="margin-left: 22px; font: 400 11px {SANS}; color: {T["dim"]}">{sub}</span>' if sub else "") + '</div>')


def row(k, v):
    return (f'<div style="display: flex; align-items: center; gap: 12px; min-height: 28px"><span style="width: 210px; text-align: right; font: 500 12px {SANS}; color: {T["label"]}; flex: none">{k}</span>'
            f'<div style="display: flex; align-items: center; gap: 10px; flex-wrap: wrap">{v}</div></div>')


def sec(t):
    return f'<div style="margin: 10px 0 4px 222px; font: 600 10px {SANS}; letter-spacing: 0.12em; text-transform: uppercase; color: {T["dim"]}">{t}</div>'


def slider(lo, hi, frac, w=200, val=""):
    return (f'<span style="display: inline-flex; align-items: center; gap: 8px"><span style="font: 500 10.5px {SANS}; color: {T["dim"]}">{lo}</span>'
            f'<span style="width: {w}px; height: 4px; border-radius: 2px; background: {T["hair2"]}; position: relative; display: inline-block"><span style="position: absolute; left: 0; width: {frac * 100:.0f}%; height: 100%; border-radius: 2px; background: {T["acc"]}"></span>'
            f'<span style="position: absolute; left: calc({frac * 100:.0f}% - 7px); top: -5px; width: 14px; height: 14px; border-radius: 7px; background: #f4f6fa; box-shadow: 0 1px 3px rgba(0,0,0,0.45)"></span></span>'
            f'<span style="font: 500 10.5px {SANS}; color: {T["dim"]}">{hi}</span>{("<span style=\"font: 500 11px " + MONO + "; color: " + T["text"] + "\">" + val + "</span>") if val else ""}</span>')


def window(tab, subtabs, sub_lit, content, w=760, h=640):
    tb = "".join(
        f'<div style="width: 62px; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 6px 0; border-radius: 8px; '
        f'background: {T["sel"] if n == tab else "transparent"}">{ic(i, 20, T["acc"] if n == tab else T["label"])}'
        f'<span style="font: 500 10px {SANS}; color: {T["text"] if n == tab else T["label"]}; white-space: nowrap">{n if len(n) < 11 else n.split()[0]}</span></div>' for n, i in TABS)
    st = ""
    if subtabs:
        st = (f'<div style="display: flex; justify-content: center; margin: 14px 0 6px"><div style="display: inline-flex; gap: 2px; padding: 2px; border-radius: 8px; background: {T["well"]}; box-shadow: inset 0 0 0 1px {T["hair"]}">'
              + "".join(f'<span style="padding: 4px 12px; border-radius: 6px; font: {600 if k == sub_lit else 500} 11.5px {SANS}; color: {T["text"] if k == sub_lit else T["label"]}; '
                        f'background: {T["ctrl_hi"] if k == sub_lit else "transparent"}">{s}</span>' for k, s in enumerate(subtabs)) + '</div></div>')
    return (f'<div style="width: {w}px; height: {h}px; border-radius: 12px; overflow: hidden; background: {T["panel"]}; box-shadow: 0 0 0 1px {T["hair2"]}, 0 30px 70px rgba(0,0,0,0.55); display: flex; flex-direction: column">'
            f'<div style="height: 28px; display: flex; align-items: center; justify-content: center; position: relative; background: {T["bar"]}">'
            f'<span style="position: absolute; left: 12px; display: flex; gap: 7px">' + "".join(f'<span style="width: 11px; height: 11px; border-radius: 6px; background: {c}"></span>' for c in ("#ff5f57", "#febc2e", "#28c840")) + '</span>'
            f'<span style="font: 600 12px {SANS}; color: {T["text"]}">{tab}</span></div>'
            f'<div style="display: flex; gap: 2px; padding: 4px 10px 8px; background: {T["bar"]}; border-bottom: 1px solid {T["hair"]}; justify-content: center">{tb}</div>'
            f'{st}<div style="padding: 6px 22px 18px; display: flex; flex-direction: column; gap: 3px">{content}</div></div>')


def audio_devices():
    c = (row("Core Audio", cb("Enabled", True))
         + row("Output device", popup("MacBook Pro Speakers", 240))
         + row("Input device", popup("Scarlett 2i2 4th Gen", 240))
         + row("I/O buffer size", popup("128 samples", 140) + f'<span style="font: 500 11px {SANS}; color: {T["dim"]}">Resulting latency: 6.5 ms round trip (3.6 ms output)</span>')
         + row("Recording delay", slider("−1000", "+1000", 0.5, 180, "0 samples"))
         + row("", cb("24-bit recording", True) + cb("Software monitoring", True))
         + row("", cb("Input monitoring only for focused track and record-enabled tracks", True))
         + row("", cb("Independent monitoring level for record-enabled channel strips", False))
         + sec("Processing")
         + row("Processing threads", popup("Automatic", 140))
         + row("Process buffer range", popup("Medium", 140))
         + row("Multithreading", popup("Playback & live tracks", 200))
         + row("Summing", popup("64-bit floating point", 200))
         + row("", cb("Low latency mode", False, "Plug-ins with more latency than the limit below are bypassed while playing live")))
    return window("Audio", ["Devices", "General", "Editing", "I/O Assignments", "Sample Editor", "MP3", "Reset"], 0, c)


def audio_general():
    c = (row("Track mute/solo", popup("Fast (Remote mute/solo)", 220))
         + row("Sample accurate automation", popup("Volume, pan, sends, plug-in params", 260))
         + row("Plug-in latency compensation", popup("All", 140))
         + row("Low latency mode limit", slider("0", "30 ms", 0.25, 160, "7.5 ms"))
         + row("Plug-in latency limit", popup("Unlimited", 140))
         + sec("Crossfades and scrubbing")
         + row("Crossfades for merge and take comping", slider("0", "100 ms", 0.2, 160, "20 ms"))
         + row("Crossfade curve", slider("−", "+", 0.5, 160, "0"))
         + row("Scrub response", popup("Normal", 140))
         + row("", cb("Scrub with audio in Tracks area", True))
         + sec("Analysis")
         + row("", cb("Audio file analysis on import (Flex, tempo, key)", True))
         + row("", cb("Smart Tempo: analyze new recordings and imports", True))
         + row("Analyzer FFT resolution", popup("Auto (sample-rate aware)", 220) + f'<span style="font: 500 11px {SANS}; color: {T["dim"]}">20 Hz – 20 kHz on every display</span>'))
    return window("Audio", ["Devices", "General", "Editing", "I/O Assignments", "Sample Editor", "MP3", "Reset"], 1, c)


def recording():
    c = (sec("Audio")
         + row("Recording file type", popup("WAVE", 140))
         + row("Audio recording path", popup("Project folder", 200) + f'<span style="font: 500 11px {MONO}; color: {T["dim"]}">Audio Files/</span>')
         + row("Overlapping recordings, cycle off", popup("Create take folders", 220))
         + row("Overlapping recordings, cycle on", popup("Create take folders", 220))
         + row("", cb("Auto colorize takes", True) + cb("Quick Swipe Comping", True))
         + row("Track name for new takes", popup("Track name + take number", 240))
         + sec("MIDI")
         + row("Overlapping recordings, cycle off", popup("Merge with selected regions", 240))
         + row("Overlapping recordings, cycle on", popup("Create take folders", 220))
         + row("", cb("Auto demix by note position (cycle)", False) + cb("Capture recording", True))
         + sec("General")
         + row("Count-in", popup("1 bar", 100) + popup("Pre-roll: 0 s", 140))
         + row("", cb("Allow recording on tracks that are not record-enabled", False))
         + row("Click while recording", cb("On", True) + cb("Only during count-in", False)))
    return window("Recording", None, 0, c)


def general():
    c = (sec("Project handling")
         + row("Startup action", popup("Open most recent project", 240))
         + row("When opening a project", popup("Ask", 140))
         + row("Autosave", popup("Every 2 minutes", 180) + cb("Keep 10 backups", True))
         + sec("Editing")
         + row("Right mouse button", popup("Opens tool menu and shortcut menu", 280))
         + row("Pointer tool in Tracks area provides", cb("Fade tool click zones", True) + cb("Marquee tool click zones", True))
         + row("", cb("Limit dragging to one direction (piano roll, score)", False))
         + row("Undo history", popup("200 steps", 140))
         + sec("Appearance (Display › General in Logic)")
         + row("Theme", popup("Night (Black)", 160) + f'<span style="font: 500 11px {SANS}; color: {T["dim"]}">Dark · Light · Night</span>')
         + row("", cb("Colour mixer strips by track colour", True, "Default on in Night; strips 13 % tint, plate 25 %"))
         + row("Language", popup("English", 140)))
    return window("General", ["Project Handling", "Editing", "Cycle", "Catch", "Notifications", "Interface"], 0, c)


def board():
    Wb, Hb = 1600, 1420
    body = (f'<div style="position: absolute; inset: 0; background: {T["app"]}"></div>'
            f'<div style="position: absolute; left: 30px; top: 22px; display: flex; align-items: baseline; gap: 14px">{M.txt("Settings · one-to-one with Logic", 20, 600, T["text"])}'
            f'{M.txt("Tabs, sub-tabs and option names follow Logic\'s Settings window; Pro Wave-only items are marked in the handoff.", 12, 400, T["label"])}</div>'
            f'<div style="position: absolute; left: 30px; top: 70px">{audio_devices()}</div>'
            f'<div style="position: absolute; left: 810px; top: 70px">{audio_general()}</div>'
            f'<div style="position: absolute; left: 30px; top: 740px">{recording()}</div>'
            f'<div style="position: absolute; left: 810px; top: 740px">{general()}</div>')
    return page("Settings", Wb, Hb, body, bg=False)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    open(os.path.join(OUT, "Settings.dc.html"), "w").write(board())
    print("ok")
