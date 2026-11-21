"""Design round 2, screen 7: Quick Sampler window, Auto Sampler (plan + run, result). Plug-in family look.
Usage: python3 gen4_sampler.py <out_dir>"""
import math
import os
import random
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403

OUT = sys.argv[1]
W, H = 950, 548
TOP, BOT = 44, 34


def wave_pts(n, seed, w, y0, h, decay=True):
    rnd = random.Random(seed)
    top, bot = [], []
    env = 1.0
    for i in range(n + 1):
        t = i / n
        a = (min(1, t * 40) * (math.exp(-2.2 * t) if decay else 0.8) + 0.05) * (0.55 + 0.45 * rnd.random())
        x = w * t
        top.append((x, y0 + h / 2 - a * h / 2))
        bot.append((x, y0 + h / 2 + a * h / 2))
    return top, bot


def handle(x, y0, y1, col, lab, val, side="r", low=False):
    bub = (f'<div style="position: absolute; left: {x + (6 if side == "r" else -96)}px; top: {(y1 - 48) if low else (y0 + 6)}px; width: 90px; '
           f'display: flex; flex-direction: column; align-items: {"flex-start" if side == "r" else "flex-end"}; gap: 1px; z-index: 3">'
           f'<span style="font: 600 9px {SANS}; letter-spacing: 0.12em; color: {col}">{lab}</span>'
           f'<span style="font: 500 11px {MONO}; color: {TEXT}">{val}</span></div>')
    line = (f'<div style="position: absolute; left: {x - 1}px; top: {y0}px; width: 2px; height: {y1 - y0}px; background: {col}; z-index: 2"></div>'
            f'<div style="position: absolute; left: {x - 6}px; top: {y1 - 14}px; width: 12px; height: 14px; border-radius: 3px 3px 6px 6px; background: {col}; z-index: 2; box-shadow: 0 2px 6px rgba(0,0,0,0.5)"></div>')
    return line + bub


def board_quick():
    DH = 250
    y0, y1 = TOP + 32, TOP + 32 + DH
    top, bot = wave_pts(420, 3, W, y0 + 26, DH - 52)
    st, en = 0.06, 0.86
    lp0, lp1 = 0.34, 0.78
    gid = uid("wq")
    s = [defs_common(),
         f'<defs><linearGradient id="{gid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{ACC}" stop-opacity="0.9"/><stop offset="0.5" stop-color="#a9c6ff"/><stop offset="1" stop-color="{ACC}" stop-opacity="0.9"/></linearGradient></defs>']
    for i in range(0, 11):
        x = W * i / 10
        s.append(f'<line x1="{x:.1f}" y1="{y0}" x2="{x:.1f}" y2="{y1}" stroke="{GRID}"/>')
        s.append(f'<text x="{x + 4:.1f}" y="{y1 - 6}" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{i * 0.284:.2f}s</text>')
    s.append(f'<line x1="0" y1="{(y0 + y1) / 2}" x2="{W}" y2="{(y0 + y1) / 2}" stroke="{GRID2}"/>')
    s.append(f'<rect x="{W * lp0:.1f}" y="{y0}" width="{W * (lp1 - lp0):.1f}" height="{DH}" fill="{BANDS[3]}" fill-opacity="0.07"/>')
    # crossfade ramp inside the loop start
    s.append(f'<path d="M{W * lp0:.1f} {y1 - 30} L{W * (lp0 + 0.04):.1f} {y0 + 30}" stroke="{BANDS[3]}" stroke-opacity="0.6" stroke-dasharray="3 3"/>')
    path = f'M{P(top)[1:]}L{P(list(reversed(bot)))[1:]}Z'
    s.append(f'<clipPath id="cl{gid}"><rect x="{W * st:.1f}" y="{y0}" width="{W * (en - st):.1f}" height="{DH}"/></clipPath>')
    s.append(f'<path d="{path}" fill="#6f86ad" fill-opacity="0.35"/>')
    s.append(f'<path d="{path}" fill="url(#{gid})" clip-path="url(#cl{gid})"/>')
    s.append(f'<rect x="0" y="{y0}" width="{W * st:.1f}" height="{DH}" fill="#000" fill-opacity="0.45"/><rect x="{W * en:.1f}" y="{y0}" width="{W * (1 - en):.1f}" height="{DH}" fill="#000" fill-opacity="0.45"/>')
    ph = W * 0.52
    s.append(f'<line x1="{ph}" y1="{y0}" x2="{ph}" y2="{y1}" stroke="#fff" stroke-width="1.2"/><circle cx="{ph}" cy="{y0 + 8}" r="3.5" fill="#fff"/>')
    s.append(f'<rect width="{W}" height="{H}" fill="url(#vign)"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Sample waveform" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    hs = (handle(W * st, y0, y1, TEXT, "START", "0.170 s", low=True) + handle(W * en, y0, y1, TEXT, "END", "2.442 s", "l", low=True)
          + handle(W * lp0, y0 + 14, y1, BANDS[3], "LOOP START", "0.966 s") + handle(W * lp1, y0 + 14, y1, BANDS[3], "LOOP END", "2.215 s", "l"))
    info = (f'<div style="position: absolute; left: 0; right: 0; top: {TOP}px; height: 32px; background: rgba(0,0,0,0.35); border-bottom: 1px solid rgba(255,255,255,0.06); z-index: 2"></div>'
            f'<div style="position: absolute; left: 12px; top: {TOP + 4}px; display: flex; align-items: center; gap: 8px; z-index: 3">'
            f'<span style="padding: 4px 9px; border-radius: 8px; background: rgba(0,0,0,0.45); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.08); font: 500 11px {SANS}; color: {TEXT}">Juno Pad C3.wav</span>'
            f'<span style="font: 500 10.5px {MONO}; color: {LABEL}">2.84 s · 44.1 kHz · stereo</span>'
            f'<span style="padding: 3px 8px; border-radius: 999px; background: rgba(95,227,154,0.16); box-shadow: inset 0 0 0 1px rgba(95,227,154,0.5); font: 600 10px {SANS}; color: {OK}">Loop</span></div>'
            f'<div style="position: absolute; right: 12px; top: {TOP + 4}px; display: flex; gap: 6px; z-index: 3">'
            f'{tbtn("Reverse")}{tbtn("Snap to zero", True)}{tbtn("Optimise…")}</div>')
    drop = (f'<div style="position: absolute; right: 290px; top: {TOP + 10}px; font: 400 10.5px {SANS}; color: {SCALE}; z-index: 3">drop a file to replace · click to audition</div>')
    # panel
    py = TOP + 32 + DH + 10
    sec = lambda t, inner, w: (  # noqa: E731
        f'<div style="width: {w}px; display: flex; flex-direction: column; gap: 6px; padding: 0 10px; box-sizing: border-box; border-right: 1px solid rgba(255,255,255,0.06)">'
        f'<span style="font: 600 9px {SANS}; letter-spacing: 0.16em; color: {LABEL}">{t}</span><div style="display: flex; align-items: flex-end; gap: 2px">{inner}</div></div>')
    adsr = (f'<svg width="120" height="46" viewBox="0 0 120 46" aria-label="Amp envelope"><path d="M2 44 L14 4 L40 16 L92 16 L118 44" fill="{ACC}" fill-opacity="0.12" stroke="{ACC}" stroke-width="1.6"/>'
            + "".join(f'<circle cx="{x}" cy="{y}" r="3" fill="#fff"/>' for x, y in ((14, 4), (40, 16), (92, 16))) + '</svg>')
    root = (f'<div style="display: flex; flex-direction: column; gap: 6px; align-items: flex-start; margin-right: 4px">{dd("C3", 64, None)}'
            f'<span style="font: 400 10px {SANS}; color: {SCALE}; white-space: nowrap">detected C3 −12 ct</span>{tbtn("Apply", h=20, pad=7)}</div>')
    panel = (f'<div style="position: absolute; left: 12px; right: 12px; top: {py}px; height: {H - BOT - py - 10}px; display: flex; align-items: center; padding: 10px 2px; box-sizing: border-box; '
             f'background: {GLASS}; border: 1px solid {GLASS_BD}; border-radius: 16px; box-shadow: inset 0 1px 0 rgba(255,255,255,0.06); z-index: 2">'
             + sec("PITCH", root + knob("TUNE", "−12 ct", 0.45, ACC, 40, bipolar=True), 176)
             + sec("FILTER", f'<div style="display: flex; flex-direction: column; gap: 6px; align-items: center">{seg(["LP", "HP", "BP"], 0, small=True)}{toggle("On", True)}</div>'
                   + knob("CUTOFF", "4.2 kHz", 0.66, BANDS[1], 44) + knob("RESO", "18 %", 0.18, BANDS[1], 34) + knob("ENV", "+32 %", 0.66, BANDS[1], 34, bipolar=True), 284)
             + sec("AMP", knob("GAIN", "−1.5 dB", 0.47, ACC, 40, bipolar=True) + knob("VEL", "60 %", 0.6, ACC, 34), 124)
             + sec("ENVELOPE", f'<div style="display: flex; flex-direction: column; gap: 2px">{adsr}<div style="display: flex; gap: 8px; font: 500 9.5px {MONO}; color: {LABEL}"><span>A 12ms</span><span>D 380</span><span>S −6</span><span>R 1.2s</span></div></div>', 150)
             + sec("LOOP · FADES", knob("XFADE", "40 ms", 0.3, BANDS[3], 34) + knob("IN", "0 ms", 0, ACC, 26) + knob("OUT", "20 ms", 0.15, ACC, 26), 196)
             + '</div>')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Mode", "Loop"), "|", bb("Pitch tracking", "On", True), "|", bb("Voices", "16"),
                       '<div style="flex: 1"></div>', bb("Bypass", ic="power")])
    body = svg + hs + info + drop + panel + top_bar("Quick Sampler", "Juno Pad") + bbar
    return page("Quick Sampler", W, H, body)


NOTES = ["C1", "D#1", "F#1", "A1", "C2", "D#2", "F#2", "A2", "C3", "D#3", "F#3", "A3", "C4", "D#4", "F#4", "A4", "C5", "D#5", "F#5", "A5", "C6"]
VELS = [127, 96, 64, 32]


def plan_grid(done_upto, cur, gw, gh, x0, y0, hover=None):
    cw = gw / len(NOTES)
    rh = (gh - 64) / len(VELS)
    s = [defs_common()]
    for r, v in enumerate(VELS):
        y = y0 + r * rh
        s.append(f'<text x="{x0 - 8}" y="{y + rh / 2 + 3:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9.5" fill="{SCALE}">{v}</text>')
        for c, n in enumerate(NOTES):
            x = x0 + c * cw
            idx = c * len(VELS) + r
            done = idx < done_upto
            is_cur = idx == cur
            rnd = random.Random(idx)
            if done:
                amp = (0.35 + 0.65 * (1 - r / len(VELS))) * (0.85 + 0.15 * rnd.random())
                s.append(f'<rect x="{x + 2:.1f}" y="{y + 2:.1f}" width="{cw - 4:.1f}" height="{rh - 4:.1f}" rx="5" fill="{ACC}" fill-opacity="{0.16 + 0.22 * amp:.2f}" stroke="{ACC}" stroke-opacity="0.45"/>')
                mid = y + rh / 2
                pts = "".join(f'L{x + 5 + k * (cw - 10) / 14:.1f} {mid - amp * (rh / 2 - 7) * math.exp(-k / 8) * (0.6 + 0.4 * rnd.random()):.1f}' for k in range(15))
                s.append(f'<path d="M{x + 5:.1f} {mid}{pts}" fill="none" stroke="#cfe0ff" stroke-width="1" stroke-opacity="0.9"/>')
            elif is_cur:
                s.append(f'<rect x="{x + 2:.1f}" y="{y + 2:.1f}" width="{cw - 4:.1f}" height="{rh - 4:.1f}" rx="5" fill="{BANDS[1]}" fill-opacity="0.28" stroke="{BANDS[1]}" stroke-width="1.6"/>'
                         f'<rect x="{x - 2:.1f}" y="{y - 2:.1f}" width="{cw + 4:.1f}" height="{rh + 4:.1f}" rx="8" fill="none" stroke="{BANDS[1]}" stroke-opacity="0.35" stroke-width="3"/>'
                         f'<circle cx="{x + cw / 2:.1f}" cy="{y + rh / 2:.1f}" r="4" fill="{RED}"/>')
            else:
                s.append(f'<rect x="{x + 2.5:.1f}" y="{y + 2.5:.1f}" width="{cw - 5:.1f}" height="{rh - 5:.1f}" rx="5" fill="rgba(255,255,255,0.025)" stroke="rgba(255,255,255,0.10)" stroke-dasharray="3 3"/>')
            if hover == idx:
                s.append(f'<rect x="{x + 1:.1f}" y="{y + 1:.1f}" width="{cw - 2:.1f}" height="{rh - 2:.1f}" rx="6" fill="none" stroke="#fff" stroke-width="1.6"/>')
    # keyboard
    ky = y0 + len(VELS) * rh + 10
    kh = 40
    whites = []
    first = 24  # C1 midi
    span = 61
    wk = [m for m in range(first, first + span) if m % 12 in (0, 2, 4, 5, 7, 9, 11)]
    ww = gw / len(wk)
    sampled = set(range(first, first + span, 3))
    for i, m in enumerate(wk):
        x = x0 + i * ww
        whites.append(f'<rect x="{x:.1f}" y="{ky}" width="{ww - 1:.1f}" height="{kh}" rx="2" fill="{"#dbe6ff" if m in sampled else "#e9edf4"}"/>')
        if m in sampled:
            whites.append(f'<rect x="{x + 1:.1f}" y="{ky + kh - 6}" width="{ww - 3:.1f}" height="4" rx="1" fill="{ACC}"/>')
        if m % 12 == 0:
            whites.append(f'<text x="{x + 2:.1f}" y="{ky + kh + 12}" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">C{m // 12 - 1}</text>')
    for i, m in enumerate(wk):
        if m % 12 in (0, 2, 5, 7, 9) and m + 1 < first + span:
            x = x0 + (i + 1) * ww - ww * 0.3
            whites.append(f'<rect x="{x:.1f}" y="{ky}" width="{ww * 0.6:.1f}" height="{kh * 0.6:.1f}" rx="1.5" fill="{"#2f6fd8" if (m + 1) in sampled else "#0d1118"}"/>')
    s.extend(whites)
    s.append("")
    return "".join(s), cw, rh


def auto_controls(running):
    row = lambda k, v: (  # noqa: E731
        f'<div style="display: flex; align-items: center; justify-content: space-between; height: 24px; gap: 8px">'
        f'<span style="font: 500 11px {SANS}; color: {LABEL}">{k}</span>{v}</div>')
    val = lambda t, w=110: f'<span style="width: {w}px; height: 22px; border-radius: 6px; background: rgba(0,0,0,0.4); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.08); display: flex; align-items: center; justify-content: space-between; padding: 0 8px; box-sizing: border-box; font: 500 11px {MONO}; color: {TEXT}">{t}{icon("chev", 10)}</span>'  # noqa: E731
    col1 = (row("Source", val("Inst 1 · Juno", 130)) + row("Range", val("C1 – C6", 130)) + row("Interval", val("3 semitones", 130)) + row("Velocity layers", val("4", 130)) + row("Round robins", val("1", 130)))
    col2 = (row("Note length", val("2.0 s", 96)) + row("Sustain", val("1.6 s", 96)) + row("Release tail", val("1.5 s", 96)) + row("Loop detection", toggle("", True)) + row("Loop crossfade", val("40 ms", 96)))
    col3 = (row("Auto-trim", toggle("", True)) + row("Normalise", toggle("", True)) + row("Name", val("Juno Pad", 120)) + row("Folder", val("~/Music/Samples", 120)))
    return (f'<div style="display: flex; gap: 22px; opacity: {0.55 if running else 1}">'
            f'<div style="width: 250px">{col1}</div><div style="width: 210px">{col2}</div><div style="width: 220px">{col3}</div></div>')


def board_auto(state):
    Wa, Ha = 1080, 660
    gx0, gy0, gw, gh = 54, TOP + 34, Wa - 54 - 24, 300
    done = {"run": 47, "result": 84}[state]
    cur = 47 if state == "run" else -1
    hover = 29 if state == "result" else None
    g, cw, rh = plan_grid(done, cur, gw, gh, gx0, gy0, hover)
    svg = f'<svg width="{Wa}" height="{Ha}" viewBox="0 0 {Wa} {Ha}" role="img" aria-label="Sampling plan, notes by velocity layers" style="position: absolute; left: 0; top: 0">{g}</svg>'
    head = (f'<div style="position: absolute; left: {gx0}px; top: {TOP + 8}px; right: 24px; display: flex; align-items: center; gap: 12px; z-index: 2">'
            f'<span style="font: 600 9px {SANS}; letter-spacing: 0.16em; color: {LABEL}">PLAN</span>'
            f'<span style="font: 500 11px {MONO}; color: {TEXT}">21 notes × 4 layers × 1 = 84 samples · ≈ 5 min 15 s</span><div style="flex: 1"></div>'
            f'<span style="display: flex; gap: 12px; font: 500 10.5px {SANS}; color: {LABEL}"><span><span style="display: inline-block; width: 9px; height: 9px; border-radius: 3px; background: rgba(91,155,255,0.45); margin-right: 5px"></span>captured</span>'
            f'<span><span style="display: inline-block; width: 9px; height: 9px; border-radius: 3px; background: {BANDS[1]}; margin-right: 5px"></span>recording</span>'
            f'<span><span style="display: inline-block; width: 9px; height: 9px; border-radius: 3px; border: 1px dashed rgba(255,255,255,0.3); margin-right: 5px"></span>to do</span></span></div>')
    py = gy0 + gh + 26
    if state == "run":
        prog = 47 / 84
        side = (f'<div style="width: 300px; display: flex; flex-direction: column; gap: 10px">'
                f'<div style="display: flex; align-items: baseline; justify-content: space-between"><span style="font: 600 13px {SANS}; color: {TEXT}">Recording A3 · vel 32</span>'
                f'<span style="font: 500 11px {MONO}; color: {LABEL}">48 / 84</span></div>'
                f'<div style="height: 8px; border-radius: 4px; background: rgba(255,255,255,0.07); overflow: hidden"><div style="width: {prog * 100:.0f}%; height: 100%; border-radius: 4px; background: linear-gradient(90deg, {ACC_D}, {ACC})"></div></div>'
                f'<div style="display: flex; justify-content: space-between; font: 500 11px {MONO}; color: {LABEL}"><span>elapsed 2:58</span><span>about 2:17 left</span></div>'
                f'<div style="display: flex; align-items: center; gap: 8px; font: 500 11px {SANS}; color: {LABEL}"><span style="font: 600 9px {SANS}; letter-spacing: .12em">IN</span><span style="flex: 1; height: 6px; border-radius: 3px; background: rgba(255,255,255,0.07); overflow: hidden"><span style="display: block; width: 72%; height: 100%; background: linear-gradient(90deg, {OK} 80%, {WARN})"></span></span><span style="font: 500 10.5px {MONO}">−9.1 dB</span></div>'
                f'<div style="display: flex; gap: 8px">{tbtn("Stop and keep 47", True, h=28, pad=12)}{tbtn("Cancel", h=28, pad=12)}</div></div>')
    else:
        side = (f'<div style="width: 330px; display: flex; flex-direction: column; gap: 9px">'
                f'<div style="display: flex; align-items: center; gap: 8px"><span style="width: 22px; height: 22px; border-radius: 11px; background: rgba(94,227,154,0.18); display: flex; align-items: center; justify-content: center; color: {OK}; font: 700 12px {SANS}">✓</span>'
                f'<span style="font: 600 13px {SANS}; color: {TEXT}">Juno Pad built</span></div>'
                f'<span style="font: 500 11px {MONO}; color: {LABEL}">84 zones · 79 looped · 312 MB · 5 min 09 s</span>'
                f'<span style="font: 400 11px {SANS}; color: {SCALE}">5 zones had no clean loop and play one-shot (shown with a dot).</span>'
                f'<div style="display: flex; gap: 8px">{tbtn("Open in Sampler", True, h=28, pad=12)}{tbtn("Show in Finder", h=28, pad=12)}{tbtn("Sample again", h=28, pad=12)}</div></div>')
    panel = (f'<div style="position: absolute; left: 24px; right: 24px; top: {py}px; height: {Ha - BOT - py - 12}px; display: flex; align-items: center; justify-content: space-between; padding: 0 18px; box-sizing: border-box; '
             f'background: {GLASS}; border: 1px solid {GLASS_BD}; border-radius: 16px; box-shadow: inset 0 1px 0 rgba(255,255,255,0.06); z-index: 2">'
             f'{auto_controls(state == "run")}<div style="width: 1px; align-self: stretch; margin: 14px 0; background: rgba(255,255,255,0.07)"></div>{side}</div>')
    tip = ""
    if hover is not None:
        c, r = hover // 4, hover % 4
        tx = gx0 + c * cw + cw + 6
        ty = gy0 + r * rh - 6
        tip = (f'<div style="position: absolute; left: {tx:.0f}px; top: {ty:.0f}px; width: 190px; padding: 9px 11px; border-radius: 10px; background: rgba(20,26,36,0.96); '
               f'box-shadow: 0 0 0 1px rgba(255,255,255,0.1), 0 14px 30px rgba(0,0,0,0.5); z-index: 4; display: flex; flex-direction: column; gap: 4px">'
               f'<span style="font: 600 12px {SANS}; color: {TEXT}">{NOTES[c]} · vel {VELS[r]}</span>'
               f'<span style="font: 500 10.5px {MONO}; color: {LABEL}">2.1 s · loop 0.82–1.94 s</span>'
               f'<span style="font: 400 10.5px {SANS}; color: {SCALE}">Playing while hovered · click to pin</span></div>')
    bbar = bottom_bar([bb("Input", "Inst 1 → In 1–2"), "|", bb("Latency comp.", "On", True), "|", bb("Format", "24-bit WAV · SFZ"),
                       '<div style="flex: 1"></div>'])
    title = {"run": "Auto Sampler · run", "result": "Auto Sampler · result"}[state]
    body = svg + head + tip + panel + top_bar("Auto Sampler", "Juno Pad") + bbar
    return page(title, Wa, Ha, body)


BOARDS = {"QuickSampler-2.dc.html": board_quick, "AutoSampler-Run.dc.html": lambda: board_auto("run"), "AutoSampler-Result.dc.html": lambda: board_auto("result")}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS.items():
        open(os.path.join(OUT, n), "w").write(fn())
        print(n)
