"""Design round 2b: tactile (3D) knobs, faders and buttons; the pan knob's stereo-field popover.
Usage: python3 gen4_tactile.py <out_dir>"""
import math
import os
import random
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
import gen3
import gen4_main as M
from gen3 import page, uid, MONO, SANS

OUT = sys.argv[1]
T = M.PAL["Dark"]
ACC = T["acc"]


def knob3d(size, frac, col=ACC, label="", value="", state="rest", bipolar=False, mod=None):
    """3D knob: track ring + value arc (with glow), machined body (radial light from top-left),
    knurled skirt, pointer with a lit tip, contact shadow."""
    r_ring = size / 2 - 3
    r_body = r_ring - size * 0.13
    cx = cy = size / 2
    a0, a1 = -135, 135
    av = a0 + (a1 - a0) * frac
    i = uid("k")
    s = [f'<defs>'
         f'<radialGradient id="b{i}" cx="35%" cy="28%" r="80%"><stop offset="0" stop-color="#4a5467"/><stop offset="0.45" stop-color="#262d3a"/><stop offset="1" stop-color="#11151d"/></radialGradient>'
         f'<linearGradient id="e{i}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff" stop-opacity="0.35"/><stop offset="0.5" stop-color="#ffffff" stop-opacity="0.04"/><stop offset="1" stop-color="#000" stop-opacity="0.5"/></linearGradient>'
         f'<radialGradient id="s{i}" cx="50%" cy="58%" r="50%"><stop offset="0.6" stop-color="#000" stop-opacity="0.55"/><stop offset="1" stop-color="#000" stop-opacity="0"/></radialGradient>'
         f'<filter id="g{i}" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="{max(1.5, size * 0.035):.1f}"/></filter></defs>']
    # recessed track
    s.append(f'<path d="{gen3.arc(cx, cy, r_ring, a0, a1)}" fill="none" stroke="#05070b" stroke-width="{size * 0.075:.1f}" stroke-linecap="round"/>')
    s.append(f'<path d="{gen3.arc(cx, cy, r_ring, a0, a1)}" fill="none" stroke="rgba(255,255,255,0.06)" stroke-width="{size * 0.075 - 2:.1f}" stroke-linecap="round"/>')
    st = (a0 + a1) / 2 if bipolar else a0
    lo, hi = min(st, av), max(st, av)
    if hi - lo > 0.5:
        s.append(f'<path d="{gen3.arc(cx, cy, r_ring, lo, hi)}" fill="none" stroke="{col}" stroke-width="{size * 0.075:.1f}" stroke-linecap="round" filter="url(#g{i})" opacity="{0.9 if state != "rest" else 0.6}"/>')
        s.append(f'<path d="{gen3.arc(cx, cy, r_ring, lo, hi)}" fill="none" stroke="{col}" stroke-width="{size * 0.055:.1f}" stroke-linecap="round"/>')
    if mod:
        m0, m1 = av, min(a1, av + (a1 - a0) * mod)
        s.append(f'<path d="{gen3.arc(cx, cy, r_ring + size * 0.075, m0, m1)}" fill="none" stroke="#a88bff" stroke-width="2" stroke-linecap="round" stroke-dasharray="2 2"/>')
    # contact shadow + body
    s.append(f'<circle cx="{cx}" cy="{cy + size * 0.05:.1f}" r="{r_body + size * 0.05:.1f}" fill="url(#s{i})"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{r_body:.1f}" fill="url(#b{i})"/>')
    # knurl
    for k in range(36):
        a = math.radians(k * 10)
        x0, y0 = cx + math.cos(a) * (r_body - 1), cy + math.sin(a) * (r_body - 1)
        x1, y1 = cx + math.cos(a) * (r_body - size * 0.05), cy + math.sin(a) * (r_body - size * 0.05)
        s.append(f'<line x1="{x0:.1f}" y1="{y0:.1f}" x2="{x1:.1f}" y2="{y1:.1f}" stroke="#000" stroke-opacity="0.35" stroke-width="1"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{r_body - size * 0.06:.1f}" fill="url(#b{i})"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{r_body - 0.5:.1f}" fill="none" stroke="url(#e{i})" stroke-width="1.2"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{r_body - size * 0.06:.1f}" fill="none" stroke="url(#e{i})" stroke-width="0.8"/>')
    # pointer
    ar = math.radians(av)
    px0, py0 = cx + math.sin(ar) * r_body * 0.25, cy - math.cos(ar) * r_body * 0.25
    px1, py1 = cx + math.sin(ar) * (r_body - size * 0.09), cy - math.cos(ar) * (r_body - size * 0.09)
    s.append(f'<line x1="{px0:.1f}" y1="{py0:.1f}" x2="{px1:.1f}" y2="{py1:.1f}" stroke="#000" stroke-opacity="0.5" stroke-width="{size * 0.06 + 1.5:.1f}" stroke-linecap="round"/>')
    s.append(f'<line x1="{px0:.1f}" y1="{py0:.1f}" x2="{px1:.1f}" y2="{py1:.1f}" stroke="#f4f7ff" stroke-width="{size * 0.05:.1f}" stroke-linecap="round"/>')
    s.append(f'<circle cx="{px1:.1f}" cy="{py1:.1f}" r="{size * 0.035:.1f}" fill="{col}"/>')
    if state == "hover":
        s.append(f'<circle cx="{cx}" cy="{cy}" r="{r_body + 1:.1f}" fill="none" stroke="{col}" stroke-opacity="0.35" stroke-width="2"/>')
    svg = f'<svg width="{size}" height="{size}" viewBox="0 0 {size} {size}" aria-label="{label} knob" style="display: block; overflow: visible">{"".join(s)}</svg>'
    bub = ""
    if state == "drag":
        bub = (f'<div style="position: absolute; left: 50%; top: -26px; transform: translateX(-50%); padding: 3px 8px; border-radius: 6px; background: {col}; color: #fff; '
               f'font: 600 11px {MONO}; white-space: nowrap; box-shadow: 0 6px 16px rgba(0,0,0,0.5)">{value}</div>')
    return (f'<div style="position: relative; display: flex; flex-direction: column; align-items: center; gap: 4px">{bub}{svg}'
            + (f'<span style="font: 600 9px {SANS}; letter-spacing: 0.14em; color: {T["label"]}">{label}</span>' if label else "")
            + (f'<span style="font: 500 11px {MONO}; color: {T["text"]}">{value}</span>' if value and state != "drag" else "") + '</div>')


def fader3d(h=220, frac=0.68, col=ACC, coloured=False):
    i = uid("f")
    capy = 10 + (h - 40) * (1 - frac)
    ticks = "".join(f'<line x1="6" y1="{10 + (h - 20) * k / 10:.1f}" x2="{12 if k % 5 else 15}" y2="{10 + (h - 20) * k / 10:.1f}" stroke="{col if coloured else T["dim"]}"/>' for k in range(11))
    s = (f'<defs><linearGradient id="c{i}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f7f9fd"/><stop offset="0.48" stop-color="#cfd6e2"/><stop offset="0.52" stop-color="#b9c2d1"/><stop offset="1" stop-color="#e5eaf2"/></linearGradient>'
         f'<linearGradient id="gr{i}" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#000"/><stop offset="0.5" stop-color="#0b0e14"/><stop offset="1" stop-color="#1a202b"/></linearGradient>'
         f'<filter id="sh{i}" x="-50%" y="-50%" width="200%" height="200%"><feDropShadow dx="0" dy="4" stdDeviation="3" flood-color="#000" flood-opacity="0.6"/></filter></defs>'
         f'{ticks}<rect x="24" y="8" width="8" height="{h - 16}" rx="4" fill="url(#gr{i})" stroke="rgba(255,255,255,0.08)"/>'
         f'<rect x="26.5" y="{capy + 15:.1f}" width="3" height="{h - 8 - capy - 15:.1f}" rx="1.5" fill="{col}" opacity="0.55"/>'
         f'<g filter="url(#sh{i})"><rect x="12" y="{capy:.1f}" width="32" height="30" rx="6" fill="url(#c{i})"/>'
         f'<rect x="12.5" y="{capy + 0.5:.1f}" width="31" height="29" rx="5.5" fill="none" stroke="#fff" stroke-opacity="0.7"/>'
         + "".join(f'<line x1="17" y1="{capy + y:.1f}" x2="39" y2="{capy + y:.1f}" stroke="#7d8798" stroke-width="0.8"/>' for y in (8, 11, 19, 22))
         + f'<rect x="15" y="{capy + 14:.1f}" width="26" height="2.4" rx="1.2" fill="{col}"/></g>')
    return f'<svg width="56" height="{h}" viewBox="0 0 56 {h}" aria-label="Fader" style="display: block; overflow: visible">{s}</svg>'


def btn3d(lbl, on=False, col=ACC, dark_txt=False, w=30, h=22):
    if on:
        bg = f"linear-gradient(180deg, {M.mix_over(col, 0.85, '#ffffff')}, {col} 55%, {M.mix_over(col, 0.8, '#000000')})"
        sh = f"inset 0 1px 0 rgba(255,255,255,0.45), inset 0 -1px 0 rgba(0,0,0,0.25), 0 0 12px {M.hexa(col, 0.55)}, 0 1px 2px rgba(0,0,0,0.6)"
        c = "#1a1400" if dark_txt else "#fff"
    else:
        bg = "linear-gradient(180deg, #2c3445, #1b212c 60%, #151a23)"
        sh = "inset 0 1px 0 rgba(255,255,255,0.12), inset 0 -1px 0 rgba(0,0,0,0.4), 0 2px 3px rgba(0,0,0,0.55)"
        c = T["label"]
    return (f'<button type="button" style="width: {w}px; height: {h}px; border: 0; border-radius: 6px; background: {bg}; box-shadow: {sh}; color: {c}; '
            f'font: 700 11px {SANS}; text-shadow: {"0 1px 0 rgba(0,0,0,0.25)" if on and not dark_txt else "none"}; cursor: pointer">{lbl}</button>')


def gonio(sz, seed=2, width=0.55, pan=0.25):
    rnd = random.Random(seed)
    s = [f'<rect width="{sz}" height="{sz}" rx="10" fill="#05070b"/>']
    c = sz / 2
    for a in (0, 45, 90, 135):
        r = math.radians(a)
        s.append(f'<line x1="{c - math.cos(r) * c * 0.9:.1f}" y1="{c - math.sin(r) * c * 0.9:.1f}" x2="{c + math.cos(r) * c * 0.9:.1f}" y2="{c + math.sin(r) * c * 0.9:.1f}" stroke="rgba(255,255,255,{0.12 if a in (45, 135) else 0.06})"/>')
    s.append(f'<circle cx="{c}" cy="{c}" r="{c * 0.9:.1f}" fill="none" stroke="rgba(255,255,255,0.06)"/>')
    for t, x, y in ((sz * 0.12, c * 0.25, "L"), (sz * 0.88, c * 0.25, "R")):
        pass
    s.append(f'<text x="{c - c * 0.66:.1f}" y="{c - c * 0.6:.1f}" font-family="Inter" font-size="9" font-weight="600" fill="{T["dim"]}">L</text>'
             f'<text x="{c + c * 0.58:.1f}" y="{c - c * 0.6:.1f}" font-family="Inter" font-size="9" font-weight="600" fill="{T["dim"]}">R</text>'
             f'<text x="{c - 4:.1f}" y="14" font-family="Inter" font-size="9" font-weight="600" fill="{T["dim"]}">M</text>')
    for k in range(900):
        m = rnd.gauss(0, 0.32)
        sd = rnd.gauss(0, 0.32 * width)
        # rotate: mid = vertical, side = horizontal; pan tilts the cloud
        x = c + (sd + pan * m * 0.6) * c * 0.9
        y = c - m * c * 0.9
        if 6 < x < sz - 6 and 6 < y < sz - 6:
            s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="0.9" fill="#7fb2ff" fill-opacity="{0.25 + 0.5 * rnd.random():.2f}"/>')
    return f'<svg width="{sz}" height="{sz}" viewBox="0 0 {sz} {sz}" aria-label="Goniometer" style="display: block">{"".join(s)}</svg>'


def spectral_pan(w, h):
    """Frequency (y, log 20 Hz–20 kHz) × stereo position (x): this track as a coloured cloud, others ghosted."""
    s = [f'<rect width="{w}" height="{h}" rx="10" fill="#05070b"/>']
    def fy(f):
        return h - 18 - (h - 30) * (math.log10(f) - math.log10(20)) / 3

    def px(p):
        return 30 + (w - 44) * (p + 1) / 2
    for f, lab in ((50, "50"), (200, "200"), (1000, "1k"), (5000, "5k"), (15000, "15k")):
        s.append(f'<line x1="30" y1="{fy(f):.1f}" x2="{w - 14}" y2="{fy(f):.1f}" stroke="rgba(255,255,255,0.05)"/><text x="24" y="{fy(f) + 3:.1f}" text-anchor="end" font-family="JetBrains Mono" font-size="8.5" fill="{T["dim"]}">{lab}</text>')
    for p, lab in ((-1, "L"), (0, "C"), (1, "R")):
        s.append(f'<line x1="{px(p):.1f}" y1="10" x2="{px(p):.1f}" y2="{h - 18}" stroke="rgba(255,255,255,{0.1 if p == 0 else 0.05})"/><text x="{px(p):.1f}" y="{h - 5}" text-anchor="middle" font-family="Inter" font-size="9" font-weight="600" fill="{T["dim"]}">{lab}</text>')
    rnd = random.Random(5)
    # ghosts: bass centre-low, drums wide, vocal centre-mid
    for (fc, spread_f, pc, spread_p, n, col, alpha) in ((70, 0.25, 0, 0.06, 140, "#4f8dff", 0.18), (3000, 0.5, 0, 0.55, 220, "#f2c14e", 0.14), (900, 0.35, 0, 0.12, 160, "#ff6b8a", 0.16)):
        for _ in range(n):
            f = 10 ** (math.log10(fc) + rnd.gauss(0, spread_f))
            p = max(-1, min(1, rnd.gauss(pc, spread_p)))
            if 20 < f < 20000:
                s.append(f'<circle cx="{px(p):.1f}" cy="{fy(f):.1f}" r="2.2" fill="{col}" fill-opacity="{alpha}"/>')
    # this track: piano panned slightly right, wide in highs
    for _ in range(380):
        f = 10 ** (math.log10(600) + rnd.gauss(0, 0.45))
        width = 0.12 + 0.25 * max(0, (math.log10(max(f, 20)) - 2.3))
        p = max(-1, min(1, rnd.gauss(0.25, width)))
        if 20 < f < 20000:
            s.append(f'<circle cx="{px(p):.1f}" cy="{fy(f):.1f}" r="2.6" fill="#4fd17f" fill-opacity="{0.35 + 0.4 * rnd.random():.2f}"/>')
    s.append(f'<line x1="{px(0.25):.1f}" y1="10" x2="{px(0.25):.1f}" y2="{h - 18}" stroke="#4fd17f" stroke-width="1.5" stroke-dasharray="4 3"/>')
    return f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" aria-label="Spectrum by stereo position" style="display: block">{"".join(s)}</svg>'


def board_tactile():
    Wb, Hb = 1400, 1000
    knobs = (f'<div style="display: flex; gap: 34px; align-items: flex-end">'
             f'{knob3d(96, 0.62, ACC, "THRESHOLD", "−18.0 dB")}'
             f'{knob3d(96, 0.62, ACC, "HOVER", "−18.0 dB", "hover")}'
             f'{knob3d(96, 0.62, ACC, "DRAG", "−18.0 dB", "drag")}'
             f'{knob3d(96, 0.5, "#ffa14a", "BIPOLAR", "+0.0 dB", bipolar=True)}'
             f'{knob3d(96, 0.4, ACC, "MODULATED", "4.2 kHz", mod=0.25)}'
             f'{knob3d(64, 0.35, ACC, "MEDIUM", "35 %")}{knob3d(40, 0.7, ACC, "SMALL", "70 %")}{knob3d(28, 0.5, "#4fd17f", "PAN", "C", bipolar=True)}</div>')
    faders = (f'<div style="display: flex; gap: 40px; align-items: flex-end">{fader3d()}{fader3d(220, 0.45, "#4fd17f", True)}{fader3d(220, 0.8, "#ff6b8a", True)}</div>')
    btns = (f'<div style="display: flex; flex-direction: column; gap: 12px">'
            f'<div style="display: flex; gap: 8px; align-items: center">{btn3d("M")}{btn3d("S")}{btn3d("R")}{btn3d("I")}<span style="font: 500 11px {SANS}; color: {T["label"]}; margin-left: 8px">off</span></div>'
            f'<div style="display: flex; gap: 8px; align-items: center">{btn3d("M", True, M.MUTE_C)}{btn3d("S", True, M.SOLO_C, True)}{btn3d("R", True, M.ARM_C)}{btn3d("I", True, M.MON_C, True)}<span style="font: 500 11px {SANS}; color: {T["label"]}; margin-left: 8px">lit</span></div>'
            f'<div style="display: flex; gap: 8px; align-items: center">{btn3d("Bypass", False, w=70)}{btn3d("Bypass", True, ACC, w=70)}{btn3d("Clean", True, "#2f6fd8", w=70)}</div></div>')
    # pan popover
    pop = (f'<div style="position: absolute; left: 640px; top: 560px; width: 720px; padding: 14px; border-radius: 14px; background: rgba(18,23,32,0.97); '
           f'box-shadow: 0 0 0 1px rgba(255,255,255,0.10), 0 24px 60px rgba(0,0,0,0.6); display: flex; flex-direction: column; gap: 10px">'
           f'<div style="display: flex; align-items: center; gap: 10px"><span style="font: 600 13px {SANS}; color: {T["text"]}">Stereo field · Steinway Grand Piano</span><div style="flex: 1"></div>'
           f'{gen3.seg(["Scope", "Spectrum × pan"], 1, small=True)}</div>'
           f'<div style="display: flex; gap: 14px">'
           f'<div style="display: flex; flex-direction: column; gap: 8px">{gonio(200)}'
           f'<div style="display: flex; flex-direction: column; gap: 4px"><div style="display: flex; justify-content: space-between; font: 500 10px {MONO}; color: {T["dim"]}"><span>−1</span><span>correlation +0.62</span><span>+1</span></div>'
           f'<div style="position: relative; height: 6px; border-radius: 3px; background: linear-gradient(90deg, #ff5468, #ffb547 45%, #5ee39a)"><span style="position: absolute; left: 81%; top: -3px; width: 3px; height: 12px; border-radius: 2px; background: #fff"></span></div>'
           f'<div style="display: flex; justify-content: space-between; font: 500 10px {MONO}; color: {T["dim"]}; margin-top: 4px"><span>L</span><span>balance R 4.1 dB</span><span>R</span></div>'
           f'<div style="position: relative; height: 6px; border-radius: 3px; background: rgba(255,255,255,0.07)"><span style="position: absolute; left: 50%; width: 14%; height: 100%; border-radius: 3px; background: #4fd17f"></span></div></div></div>'
           f'<div style="display: flex; flex-direction: column; gap: 6px">{spectral_pan(480, 280)}'
           f'<div style="display: flex; gap: 12px; font: 500 10.5px {SANS}; color: {T["label"]}"><span style="color: #4fd17f">● this track</span><span style="color: #4f8dff">● Electric Bass</span><span style="color: #f2c14e">● Drummer</span><span style="color: #ff6b8a">● Lead Vocal</span><span>others ghosted at 15 %</span></div></div></div>'
           f'<div style="display: flex; align-items: center; gap: 14px">{knob3d(40, 0.6, "#4fd17f", "PAN", "R 25", bipolar=True)}{knob3d(40, 0.55, "#4fd17f", "WIDTH", "110 %")}'
           f'<span style="font: 400 11px {SANS}; color: {T["label"]}; line-height: 1.45; flex: 1">Drag in the right view to move the track: x = pan. The dashed line follows the pan knob. Opened by right-click (or Ctrl-click) on any pan knob › "Stereo field…"; Esc or click outside closes.</span></div></div>')
    notes = (f'<div style="position: absolute; left: 40px; top: 560px; width: 560px; display: flex; flex-direction: column; gap: 12px; font: 400 12px {SANS}; color: {T["label"]}; line-height: 1.55">'
             f'<div><b style="color: {T["text"]}">Knob.</b> Recessed track (#05070b, 7.5 % of size wide) with a 6 % white inner line; value arc in the accent, a blurred copy behind it as glow (60 % at rest, 90 % hover/drag). Body: radial gradient from 35 %/28 % (#4a5467 → #262d3a → #11151d) = light from the top-left; 36 knurl lines on the skirt; a 1.2 px edge stroke white 35 % → black 50 % top-to-bottom; contact shadow offset 5 % down. Pointer: white 5 % wide, black 50 % underlay, accent dot at the tip. Hover adds a 2 px accent ring at 35 %. Drag shows the value bubble above (accent fill, white mono). Modulation depth = dashed violet arc outside the ring.</div>'
             f'<div><b style="color: {T["text"]}">Fader.</b> Groove 8 px, black → #1a202b side-lit, 1 px white 8 % edge; the level under the cap fills the groove in the track colour at 55 %. Cap 32 × 30 radius 6: vertical metal gradient (#f7f9fd → #cfd6e2 | #b9c2d1 → #e5eaf2) with the seam at 50 %, 4 grip lines, a 2.4 px colour line in the middle, drop shadow 0 4 3 at 60 %.</div>'
             f'<div><b style="color: {T["text"]}">Buttons.</b> Off: dark bevel (#2c3445 → #151a23), top highlight 12 %, bottom 40 % black, 2 px drop. Lit: the state colour as a 3-stop bevel (85 % white mix → colour → 80 % black mix) + 12 px glow at 55 %. Press = shadows flip (inset top dark) and 1 px down.</div>'
             f'<div><b style="color: {T["text"]}">Cost.</b> All of it is shapes + gradients egui can draw (mesh with vertex colours for gradients, blurred arc = 3 wider arcs at falling alpha). Cache knob bodies per size and palette as textures; only the arc and pointer redraw on change.</div></div>')
    body = (f'<div style="position: absolute; inset: 0; background: radial-gradient(120% 70% at 50% 0%, rgba(91,155,255,0.08), transparent 60%), {T["app"]}"></div>'
            f'<div style="position: absolute; left: 40px; top: 24px">{M.txt("Tactile controls · knobs, faders, buttons · pan stereo field", 20, 600, T["text"])}</div>'
            f'<div style="position: absolute; left: 40px; top: 96px">{knobs}</div>'
            f'<div style="position: absolute; left: 40px; top: 290px; display: flex; gap: 70px; align-items: flex-end">{faders}{btns}'
            f'<div style="display: flex; flex-direction: column; gap: 8px; align-items: center">{knob3d(28, 0.6, "#4fd17f", "", bipolar=True)}'
            f'<div style="position: relative; width: 170px; padding: 5px; border-radius: 9px; background: rgba(24,30,42,0.97); box-shadow: 0 0 0 1px rgba(255,255,255,0.1), 0 14px 30px rgba(0,0,0,0.5)">'
            + "".join(f'<div style="height: 22px; padding: 0 8px; border-radius: 5px; display: flex; align-items: center; font: 500 11.5px {SANS}; color: {"#fff" if k == 0 else T["text"]}; background: {ACC if k == 0 else "transparent"}">{t}</div>'
                      for k, t in enumerate(["Stereo field…", "Reset to centre", "Pan law: −3 dB", "Binaural pan", "Stereo pan (balance)"]))
            + f'</div><span style="font: 400 10.5px {SANS}; color: {T["dim"]}">right-click on a pan knob</span></div></div>'
            + notes + pop)
    return page("Tactile controls · stereo field", Wb, Hb, body, bg=False)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    open(os.path.join(OUT, "Tactile-Controls.dc.html"), "w").write(board_tactile())
    print("ok")
