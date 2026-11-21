"""Bundle round: two instruments in the Twin / One workflow, our drawing. Working names: Poly Synth, Simple Synth.
Usage: python3 gen4_synths.py <out_dir>"""
import math
import os
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403
from gen4_bundle2 import panel_box

OUT = sys.argv[1]
TOP, BOT = 44, 34


def wave_svg(kind, w, h, col):
    pts = []
    for i in range(121):
        t = i / 120 * 2
        ph = t % 1
        v = {"saw": 1 - 2 * ph, "square": 1 if ph < 0.5 else -1, "sine": math.sin(2 * math.pi * ph), "tri": 1 - 4 * abs(ph - 0.5)}[kind]
        pts.append((4 + (w - 8) * i / 120, h / 2 - v * (h / 2 - 6)))
    return (f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" aria-hidden="true" style="display: block"><rect width="{w}" height="{h}" rx="8" fill="rgba(0,0,0,0.4)"/>'
            f'<line x1="0" y1="{h / 2}" x2="{w}" y2="{h / 2}" stroke="rgba(255,255,255,0.06)"/><path d="{P(pts)}" fill="none" stroke="{col}" stroke-width="2"/></svg>')


def keyboard(w, h, lit=(), octaves=5):
    whites = octaves * 7
    ww = w / whites
    s = []
    k = 0
    for o in range(octaves):
        for n, wn in enumerate((0, 2, 4, 5, 7, 9, 11)):
            x = k * ww
            on = (o * 12 + wn) in lit
            s.append(f'<rect x="{x:.1f}" y="0" width="{ww - 1:.1f}" height="{h}" rx="3" fill="{"#9cc2ff" if on else "#e9edf4"}"/>')
            k += 1
    k = 0
    for o in range(octaves):
        for n, wn in enumerate((0, 2, 4, 5, 7, 9, 11)):
            if wn in (0, 2, 5, 7, 9):
                x = (k + 1) * ww - ww * 0.3
                on = (o * 12 + wn + 1) in lit
                s.append(f'<rect x="{x:.1f}" y="0" width="{ww * 0.6:.1f}" height="{h * 0.6:.1f}" rx="2" fill="{ACC if on else "#10141c"}"/>')
            k += 1
    return f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" aria-label="Keyboard" style="display: block">{"".join(s)}</svg>'


def env_svg(w, h, a, d, sus, r, col):
    x1, x2, x3 = w * a, w * (a + d), w * (1 - r)
    pts = [(4, h - 4), (x1, 6), (x2, h - 4 - sus * (h - 10)), (x3, h - 4 - sus * (h - 10)), (w - 4, h - 4)]
    return (f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" aria-hidden="true" style="display: block"><rect width="{w}" height="{h}" rx="8" fill="rgba(0,0,0,0.4)"/>'
            f'<path d="{P(pts)}L{w - 4} {h - 4}Z" fill="{col}" fill-opacity="0.14"/><path d="{P(pts)}" fill="none" stroke="{col}" stroke-width="2"/>'
            + "".join(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="3.5" fill="#fff"/>' for x, y in pts[1:4]) + '</svg>')


def sec_card(title, inner, col=LABEL, w=None):
    return (f'<div style="{"width: %dpx;" % w if w else "flex: 1;"} display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; border-radius: 14px; background: {GLASS}; border: 1px solid {GLASS_BD}; box-sizing: border-box">'
            f'<div style="display: flex; align-items: center; justify-content: space-between"><span style="font: 600 9px {SANS}; letter-spacing: 0.16em; color: {col}">{title}</span>{icon("power", 12, col)}</div>{inner}</div>')


def board_poly():
    W, H = 1040, 790
    oscs = ""
    for i, (kind, col, oct_, lvl) in enumerate((("saw", BANDS[4], "8′", 0.8), ("square", BANDS[5], "16′", 0.5), ("sine", BANDS[3], "4′", 0.3))):
        oscs += sec_card(f"OSC {i + 1}", f'{wave_svg(kind, 150, 46, col)}<div style="display: flex; align-items: flex-end; justify-content: space-between">'
                         f'{dd(kind.title(), 70)}{knob("OCT", oct_, 0.5, col, 26)}{knob("DETUNE", "+7 ct", 0.55, col, 26, bipolar=True)}{knob("LEVEL", f"{int(lvl * 100)} %", lvl, col, 26)}</div>', col)
    # filter graph with ADSR-ish nodes
    fw, fh = 300, 128
    pts = []
    for i in range(121):
        f = 20 * 10 ** (3 * i / 120)
        r = f / 1500
        db = -10 * 2 * math.log10(1 + r ** 4) + 9 * math.exp(-(math.log2(r) ** 2) / 0.06)
        pts.append((fw * i / 120, fh * 0.45 - db / 30 * fh * 0.5))
    fil = (f'<svg width="{fw}" height="{fh}" viewBox="0 0 {fw} {fh}" aria-label="Filter response" style="display: block"><rect width="{fw}" height="{fh}" rx="10" fill="rgba(0,0,0,0.4)"/>'
           f'<path d="{P(pts)}L{fw} {fh}L0 {fh}Z" fill="{ACC}" fill-opacity="0.1"/><path d="{P(pts)}" fill="none" stroke="#f4f7ff" stroke-width="2"/>'
           f'<circle cx="{fw * (math.log10(1500 / 20) / 3):.1f}" cy="{fh * 0.45 - 9 / 30 * fh * 0.5:.1f}" r="7" fill="{ACC}" stroke="#fff" stroke-width="1.5"/></svg>')
    filt = sec_card("FILTER", f'{fil}<div style="display: flex; justify-content: space-between; align-items: flex-end">{dd("Low pass 24", 96)}{knob("CUTOFF", "1.5 kHz", 0.6, ACC, 34)}{knob("RESO", "45 %", 0.45, ACC, 28)}{knob("ENV", "+40 %", 0.7, ACC, 28, bipolar=True)}{knob("KEY", "50 %", 0.5, ACC, 28)}</div>', ACC, 330)
    xy = (f'<div style="position: relative; width: 150px; height: 150px; border-radius: 12px; background: rgba(0,0,0,0.4); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.07); overflow: hidden">'
          + "".join(f'<div style="position: absolute; left: {p}%; top: 0; bottom: 0; width: 1px; background: rgba(255,255,255,0.05)"></div><div style="position: absolute; top: {p}%; left: 0; right: 0; height: 1px; background: rgba(255,255,255,0.05)"></div>' for p in (25, 50, 75))
          + f'<div style="position: absolute; left: 62%; top: 34%; width: 18px; height: 18px; margin: -9px; border-radius: 9px; background: {BANDS[0]}; box-shadow: 0 0 14px {BANDS[0]}"></div>'
          f'<span style="position: absolute; left: 8px; bottom: 6px; font: 600 8px {SANS}; letter-spacing: .1em; color: {LABEL}">X CUTOFF</span><span style="position: absolute; right: 6px; top: 8px; writing-mode: vertical-rl; font: 600 8px {SANS}; letter-spacing: .1em; color: {LABEL}">Y RESONANCE</span></div>')
    xyc = sec_card("XY PAD", xy, BANDS[0], 180)
    envs = sec_card("AMP ENV", env_svg(180, 70, 0.08, 0.2, 0.65, 0.3, OK) + f'<div style="display: flex; justify-content: space-between; font: 500 9.5px {MONO}; color: {LABEL}"><span>A 8ms</span><span>D 220</span><span>S 65%</span><span>R 600</span></div>', OK, 210)
    env2 = sec_card("FILTER ENV", env_svg(180, 70, 0.02, 0.35, 0.3, 0.25, ACC) + f'<div style="display: flex; justify-content: space-between; font: 500 9.5px {MONO}; color: {LABEL}"><span>A 2ms</span><span>D 480</span><span>S 30%</span><span>R 400</span></div>', ACC, 210)
    lfo = sec_card("LFO 1", wave_svg("tri", 150, 40, BANDS[5]) + f'<div style="display: flex; justify-content: space-between">{knob("RATE", "1/4", 0.4, BANDS[5], 26)}{knob("AMOUNT", "20 %", 0.2, BANDS[5], 26)}{dd("→ Cutoff", 86)}</div>', BANDS[5], 200)
    fx = sec_card("EFFECTS", '<div style="display: flex; gap: 2px; flex-wrap: wrap">' + "".join(knob(t, v, f, c, 26, dim=d) for t, v, f, c, d in (("DRIVE", "20%", 0.2, BANDS[1], False), ("CHORUS", "35%", 0.35, BANDS[4], False), ("PHASER", "0%", 0, ACC, True), ("DELAY", "25%", 0.25, ACC, False), ("REVERB", "30%", 0.3, BANDS[5], False), ("COMP", "0%", 0, ACC, True))) + '</div>', LABEL, 230)
    row1 = f'<div style="position: absolute; left: 14px; right: 14px; top: {TOP + 12}px; display: flex; gap: 12px">{oscs}</div>'
    row2 = f'<div style="position: absolute; left: 14px; right: 14px; top: {TOP + 190}px; display: flex; gap: 12px">{filt}{xyc}{envs}{env2}</div>'
    row3 = f'<div style="position: absolute; left: 14px; right: 14px; top: {TOP + 450}px; display: flex; gap: 12px">{lfo}{fx}' \
           f'{sec_card("VOICE", "<div style=\"display: flex; gap: 6px; align-items: flex-end\">" + seg(["Poly", "Mono", "Legato"], 0, small=True) + knob("GLIDE", "0 ms", 0, ACC, 26) + knob("UNISON", "4", 0.4, ACC, 26) + "</div>", LABEL, 260)}' \
           f'{sec_card("ARP", "<div style=\"display: flex; gap: 6px; align-items: center\">" + toggle("On", False) + dd("Up", 60) + dd("1/16", 60) + "</div>", LABEL)}</div>'
    kb = f'<div style="position: absolute; left: 14px; right: 14px; top: {H - BOT - 62}px; height: 54px; border-radius: 8px; overflow: hidden">{keyboard(W - 28, 54, lit=(24, 28, 31))}</div>'
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Voices", "16"), "|", bb("Quality", "High"), "|", bb("Pitch bend", "±2"), '<div style="flex: 1"></div>', bb("Out", "−3.0 dB")])
    return page("Poly Synth · Twin workflow", W, H, row1 + row2 + row3 + kb + top_bar("Poly Synth", "Wide pad") + bbar)


def board_simple():
    W, H = 900, 580
    cards = (sec_card("OSCILLATOR", wave_svg("saw", 160, 50, BANDS[4]) + f'<div style="display: flex; justify-content: space-between; align-items: flex-end">{dd("Saw", 64)}{knob("OCT", "8′", 0.5, BANDS[4], 28)}{knob("SUB", "30 %", 0.3, BANDS[4], 28)}{knob("NOISE", "0 %", 0, BANDS[4], 28, dim=True)}</div>', BANDS[4], 240)
             + sec_card("FILTER", f'<div style="display: flex; justify-content: space-between; align-items: flex-end">{knob("CUTOFF", "2.2 kHz", 0.62, ACC, 50, hover=True)}{knob("RESO", "30 %", 0.3, ACC, 32)}{knob("ENV", "+35 %", 0.68, ACC, 32, bipolar=True)}</div>', ACC, 240)
             + sec_card("AMP", env_svg(170, 60, 0.05, 0.25, 0.7, 0.3, OK) + f'<div style="display: flex; justify-content: space-between">{knob("A", "5ms", 0.1, OK, 24)}{knob("D", "300", 0.3, OK, 24)}{knob("S", "70%", 0.7, OK, 24)}{knob("R", "500", 0.4, OK, 24)}</div>', OK, 0))
    row = f'<div style="position: absolute; left: 14px; right: 14px; top: {TOP + 12}px; display: flex; gap: 12px">{cards}</div>'
    row2 = (f'<div style="position: absolute; left: 14px; right: 14px; top: {TOP + 250}px; display: flex; gap: 12px">'
            f'{sec_card("LFO", "<div style=\"display: flex; gap: 8px; align-items: flex-end\">" + dd("Sine", 64) + knob("RATE", "4 Hz", 0.4, BANDS[5], 26) + knob("→ PITCH", "0", 0, BANDS[5], 26, dim=True) + knob("→ CUTOFF", "15%", 0.15, BANDS[5], 26) + "</div>", BANDS[5], 360)}'
            f'{sec_card("OUTPUT", "<div style=\"display: flex; gap: 8px; align-items: flex-end\">" + seg(["Poly", "Mono"], 1, small=True) + knob("GLIDE", "40 ms", 0.2, ACC, 26) + knob("VOLUME", "−6 dB", 0.6, ACC, 30) + "</div>", LABEL)}</div>')
    kb = f'<div style="position: absolute; left: 14px; right: 14px; top: {H - BOT - 64}px; height: 56px; border-radius: 8px; overflow: hidden">{keyboard(W - 28, 56, lit=(12,), octaves=4)}</div>'
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Voices", "1"), '<div style="flex: 1"></div>', bb("Out", "−6.0 dB")])
    return page("Simple Synth · One workflow", W, H, row + row2 + kb + top_bar("Simple Synth", "Fat mono bass") + bbar)


BOARDS = {"PolySynth-2.dc.html": board_poly, "SimpleSynth-2.dc.html": board_simple}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS.items():
        open(os.path.join(OUT, n), "w").write(fn())
        print(n)
