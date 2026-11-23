"""Design round 2, screen 8: TrueMIDI dock in the piano roll (strings and controls from piano_roll.rs).
Usage: python3 gen4_truemidi.py <out_dir>"""
import os
import random
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
import gen4_main as M
from gen3 import page, MONO, SANS, OK, RED, WARN
from icons2 import ic

OUT = sys.argv[1]
T = M.PAL["Dark"]
DOCK_W = 260


def lab(t):
    return f'<span style="font: 600 9px {SANS}; letter-spacing: 0.14em; color: {T["dim"]}; text-transform: uppercase">{t}</span>'


def field(k, v, w=None):
    return (f'<div style="display: flex; flex-direction: column; gap: 3px; {"width: %dpx;" % w if w else "flex: 1;"}">{lab(k)}'
            f'<span style="height: 24px; border-radius: 6px; background: {T["well"]}; box-shadow: inset 0 0 0 1px {T["hair2"]}; display: flex; align-items: center; justify-content: space-between; padding: 0 8px; '
            f'font: 500 11.5px {MONO}; color: {T["text"]}">{v}{ic("chev", 10, T["dim"])}</span></div>')


def check(t, on):
    return (f'<label style="display: flex; align-items: center; gap: 8px; font: 500 11.5px {SANS}; color: {T["text"]}">'
            f'<span style="width: 14px; height: 14px; border-radius: 4px; flex: none; background: {T["acc"] if on else "transparent"}; box-shadow: inset 0 0 0 1px {T["acc"] if on else T["hair2"]}; '
            f'display: flex; align-items: center; justify-content: center; font: 700 10px {SANS}; color: #fff">{"✓" if on else ""}</span>{t}</label>')


def btn(t, primary=False, icon=None, col=None):
    c = col or T["acc"]
    return (f'<button type="button" style="height: 28px; padding: 0 12px; border: 0; border-radius: 7px; display: inline-flex; align-items: center; justify-content: center; gap: 6px; '
            f'background: {c if primary else T["ctrl"]}; color: {"#fff" if primary else T["text"]}; font: 600 11.5px {SANS}; box-shadow: {"0 4px 14px " + M.hexa(c, 0.35) if primary else T["shadow"]}; cursor: pointer">'
            f'{ic(icon, 13, "#fff" if primary else T["text"]) if icon else ""}{t}</button>')


def health(ok_):
    c = OK if ok_ else WARN
    t = "engine ready · MuScriptor" if ok_ else "engine not running · start it in Settings › TrueMIDI"
    return (f'<div style="display: flex; align-items: center; gap: 7px; font: 500 11px {SANS}; color: {T["label"]}">'
            f'<span style="width: 7px; height: 7px; border-radius: 4px; background: {c}; box-shadow: 0 0 8px {c}"></span>{t}</div>')


def dock(state="done"):
    head = (f'<div style="display: flex; align-items: center; justify-content: space-between">'
            f'<span style="display: flex; align-items: center; gap: 8px">{ic("t_wave", 16, T["acc"])}<span style="font: 600 14px {SANS}; color: {T["text"]}">TrueMIDI</span></span>'
            f'{ic("close" if False else "chevr", 14, T["dim"])}</div>')
    drop = (f'<div style="height: 64px; border-radius: 10px; border: 1.5px dashed {M.hexa(T["acc"], 0.45)}; background: {M.hexa(T["acc"], 0.06)}; '
            f'display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px">'
            f'<span style="font: 600 12px {SANS}; color: {T["text"]}">Choose audio…</span><span style="font: 400 11px {SANS}; color: {T["label"]}">(or drop it here)</span></div>')
    rec = (btn("Stop recording · 12 s", True, "stop", RED) if state == "recording" else btn("Record", False, "rec"))
    prog = ""
    if state == "progress":
        prog = (f'<div style="display: flex; flex-direction: column; gap: 6px"><div style="display: flex; justify-content: space-between; font: 500 11px {SANS}; color: {T["text"]}">'
                f'<span>transcribing piano · 64 %</span>{ic("close", 12, T["dim"])}</div>'
                f'<div style="height: 6px; border-radius: 3px; background: {T["hair"]}; overflow: hidden"><div style="width: 64%; height: 100%; background: linear-gradient(90deg, {T["acc"]}, #9cc2ff)"></div></div></div>')
    elif state == "done":
        prog = (f'<div style="display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-radius: 8px; background: {M.hexa(OK, 0.10)}; box-shadow: inset 0 0 0 1px {M.hexa(OK, 0.35)}; '
                f'font: 500 11px {SANS}; color: {T["text"]}"><span style="color: {OK}; font-weight: 700">✓</span>done · 92 BPM · E♭ major</div>')
    elif state == "failed":
        prog = (f'<div style="display: flex; flex-direction: column; gap: 4px; padding: 8px 10px; border-radius: 8px; background: {M.hexa(RED, 0.10)}; box-shadow: inset 0 0 0 1px {M.hexa(RED, 0.4)}">'
                f'<span style="font: 600 11px {SANS}; color: {RED}">failed · audio is silent</span><span style="font: 400 10.5px {SANS}; color: {T["label"]}">Check the file or record again.</span></div>')
    elif state == "queued":
        prog = f'<div style="font: 500 11px {SANS}; color: {T["label"]}">queued</div>'
    settings = (f'<div style="display: flex; gap: 6px">{field("Key", "E♭ maj")}{field("Tempo", "92")}{field("Meter", "4/4", 62)}</div>'
                f'<div style="display: flex; flex-direction: column; gap: 4px">{lab("Quantize")}<div style="display: flex; align-items: center; gap: 8px">'
                f'<span style="flex: 1; height: 4px; border-radius: 2px; background: {T["hair2"]}; position: relative"><span style="position: absolute; left: 0; width: 60%; height: 100%; border-radius: 2px; background: {T["acc"]}"></span>'
                f'<span style="position: absolute; left: calc(60% - 7px); top: -5px; width: 14px; height: 14px; border-radius: 7px; background: #f4f6fa; box-shadow: 0 1px 3px rgba(0,0,0,0.4)"></span></span>'
                f'<span style="font: 500 11px {MONO}; color: {T["text"]}; width: 34px; text-align: right">60 %</span></div></div>'
                f'{check("Line up with project tempo", True)}{check("Velocity from audio", True)}')
    parts = ""
    if state == "done":
        rows = [("Piano · right hand", "412 notes · C4–E6", "#4fd17f"), ("Piano · left hand", "287 notes · E1–B3", "#3fc8e8"), ("Bass", "96 notes · E♭1–B♭2", "#4f8dff"), ("Drums", "530 notes · kit", "#f2c14e")]
        parts = (f'<div style="display: flex; flex-direction: column; gap: 6px">{lab("Parts")}'
                 + "".join(f'<div style="display: flex; align-items: center; gap: 8px; padding: 7px 8px; border-radius: 8px; background: {T["raise_"]}; box-shadow: inset 0 0 0 1px {T["hair"]}">'
                           f'<span style="width: 4px; align-self: stretch; border-radius: 2px; background: {c}"></span>'
                           f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px"><span style="font: 600 11.5px {SANS}; color: {T["text"]}">{n}</span>'
                           f'<span style="font: 500 10px {MONO}; color: {T["label"]}; white-space: nowrap">{d}</span></div>'
                           f'<button type="button" style="height: 22px; padding: 0 8px; border: 0; border-radius: 5px; background: {T["sel"]}; color: {T["acc_t"]}; font: 600 10.5px {SANS}">Open</button>'
                           f'<button type="button" style="height: 22px; padding: 0 8px; border: 0; border-radius: 5px; background: {T["ctrl"]}; color: {T["text"]}; font: 500 10.5px {SANS}">Split</button></div>'
                           for n, d, c in rows) + '</div>')
    return (f'<div style="width: {DOCK_W}px; height: 100%; box-sizing: border-box; padding: 14px; display: flex; flex-direction: column; gap: 14px; '
            f'background: linear-gradient(180deg, {T["raise_"]}, {T["panel"]}); border-left: 1px solid {T["hair2"]}">'
            f'{head}{health(state != "offline")}{drop}<div style="display: flex; gap: 6px">{rec}</div>{prog}'
            f'<div style="height: 1px; background: {T["hair"]}"></div>{settings}{parts}</div>')


def piano_roll(w, h):
    key_w = 54
    rows = 36
    rh = (h - 26) / rows
    s = [f'<rect x="0" y="0" width="{w}" height="26" fill="{T["panel"]}"/>']
    top_note = 84
    for i in range(rows):
        n = top_note - i
        black = n % 12 in (1, 3, 6, 8, 10)
        y = 26 + i * rh
        s.append(f'<rect x="{key_w}" y="{y:.1f}" width="{w - key_w}" height="{rh:.1f}" fill="{T["lane_alt"] if black else T["lane"]}"/>')
        s.append(f'<rect x="0" y="{y:.1f}" width="{key_w - (18 if black else 0)}" height="{rh - 0.5:.1f}" fill="{"#11161f" if black else "#e9edf4"}"/>')
        if n % 12 == 0:
            s.append(f'<text x="{key_w - 6}" y="{y + rh - 3:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="8.5" fill="#4b5568">C{n // 12 - 1}</text>')
            s.append(f'<line x1="{key_w}" y1="{y + rh:.1f}" x2="{w}" y2="{y + rh:.1f}" stroke="{T["hair2"]}"/>')
    bars = 4
    bw = (w - key_w) / bars
    for b in range(bars * 4 + 1):
        x = key_w + b * bw / 4
        s.append(f'<line x1="{x:.1f}" y1="26" x2="{x:.1f}" y2="{h}" stroke="{T["hair2"] if b % 4 == 0 else T["hair"]}"/>')
        if b % 4 == 0 and b < bars * 4:
            s.append(f'<text x="{x + 4:.1f}" y="17" font-family="JetBrains Mono, monospace" font-size="10" fill="{T["label"]}">{b // 4 + 9}</text>')
    rnd = random.Random(9)
    for k in range(70):
        n = rnd.choice([60, 63, 65, 67, 70, 72, 74, 75, 77, 79]) - rnd.choice([0, 0, 12])
        i = top_note - n
        if not 0 <= i < rows:
            continue
        st = rnd.randint(0, bars * 8 - 1) / 8
        ln = rnd.choice([0.125, 0.25, 0.25, 0.5])
        x = key_w + st * bw
        y = 26 + i * rh
        vel = rnd.uniform(0.45, 1)
        sel = k < 6
        s.append(f'<rect x="{x + 0.5:.1f}" y="{y + 1:.1f}" width="{ln * bw - 1:.1f}" height="{rh - 2:.1f}" rx="2.5" fill="{M.mix_over("#4fd17f", 0.45 + 0.55 * vel, T["lane"])}" '
                 f'stroke="{"#ffffff" if sel else "rgba(0,0,0,0.35)"}" stroke-width="{1.4 if sel else 0.8}"/>')
    s.append(f'<line x1="0" y1="25.5" x2="{w}" y2="25.5" stroke="{T["hair"]}"/>')
    ph = key_w + 1.4 * bw
    s.append(f'<line x1="{ph:.1f}" y1="0" x2="{ph:.1f}" y2="{h}" stroke="#fff" stroke-opacity="0.9"/>')
    return f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" aria-label="Piano roll" style="display: block">{"".join(s)}</svg>'


def board():
    Wb, Hb = 1440, 820
    ed_w, ed_h = 900, 660
    tb = (f'<div style="height: 34px; display: flex; align-items: center; gap: 12px; padding: 0 12px; background: {T["bar"]}; border-bottom: 1px solid {T["hair"]}">'
          f'{M.menu_txt(T, "Edit")}{M.menu_txt(T, "Functions")}{M.menu_txt(T, "View")}<div style="flex: 1"></div>'
          f'<span style="font: 500 11px {SANS}; color: {T["label"]}">Steinway Grand Piano · Verse</span><div style="flex: 1"></div>'
          f'{M.pill(T, ic("t_wave", 13, T["acc_t"]) + "TrueMIDI", True)}</div>')
    editor = (f'<div style="position: absolute; left: 30px; top: 70px; width: {ed_w}px; height: {ed_h}px; border-radius: 12px; overflow: hidden; '
              f'box-shadow: 0 0 0 1px {T["hair2"]}, 0 30px 70px rgba(0,0,0,0.5); background: {T["panel"]}; display: flex; flex-direction: column">{tb}'
              f'<div style="flex: 1; display: flex; min-height: 0"><div style="flex: 1; min-width: 0">{piano_roll(ed_w - DOCK_W, ed_h - 34)}</div>{dock("done")}</div></div>')
    # states column
    states = [("Idle · engine not running", "offline"), ("Recording", "recording"), ("Transcribing", "progress"), ("Failed", "failed")]
    cards = "".join(
        f'<div style="display: flex; flex-direction: column; gap: 6px"><span style="font: 600 10px {SANS}; letter-spacing: .12em; text-transform: uppercase; color: {T["label"]}">{t}</span>'
        f'<div style="height: 300px; width: {DOCK_W}px; overflow: hidden; border-radius: 10px; box-shadow: 0 0 0 1px {T["hair2"]}">{dock(st)}</div></div>' for t, st in states)
    side = f'<div style="position: absolute; left: 960px; top: 70px; display: grid; grid-template-columns: repeat(2, {DOCK_W}px); gap: 22px 18px; transform: scale(0.88); transform-origin: 0 0">{cards}</div>'
    notes = (f'<div style="position: absolute; left: 30px; top: 748px; right: 30px; display: flex; gap: 36px; font: 400 11.5px {SANS}; color: {T["label"]}; line-height: 1.5">'
             f'<div style="flex: 1"><b style="color: {T["text"]}">Dock.</b> 260 px, right side of the piano roll, opened by the TrueMIDI pill (accent when open). 14 px padding, 14 px gaps, sections split by one hairline. Top-to-bottom order is the code order: title, health, drop zone, Record, progress, Key/Tempo/Meter, Quantize, two checkboxes, Parts.</div>'
             f'<div style="flex: 1"><b style="color: {T["text"]}">Health dot</b> 7 px, OK green with 8 px glow / amber when the engine is down; text from <code style="font-family: {MONO}">piano_roll.rs</code>. Progress bar 6 px; done = green tint card with BPM and key; failed = red tint card with the reason.</div>'
             f'<div style="flex: 1"><b style="color: {T["text"]}">Parts</b> rows: 4 px colour bar = the track colour the part will get, name, "N notes · lo–hi" in mono, Open (accent) and Split. Dropping audio on the roll also works; the drop zone lights at 12 % accent while dragging.</div></div>')
    body = f'<div style="position: absolute; inset: 0; background: {T["app"]}"></div><div style="position: absolute; left: 30px; top: 24px">{M.txt("TrueMIDI dock · piano roll", 20, 600, T["text"])}</div>' + editor + side + notes
    return page("TrueMIDI dock", Wb, Hb, body, bg=False)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    open(os.path.join(OUT, "TrueMIDI-Dock.dc.html"), "w").write(board())
    print("ok")
