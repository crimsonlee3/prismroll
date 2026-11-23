"""Design round 3: our own versions of the Logic stock effects that had no equivalent:
Colour Verb (ChromaVerb-style), Silk Verb (SilverVerb-style), Flanger, Arpeggiator.
Own artwork, own names; the Logic names are working names for the import map only.
Usage: python3 gen4_logicfx.py <out_dir>"""
import math
import os
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403

OUT = sys.argv[1]


def hue(t):
    """frequency position 0..1 -> warm (low) to cool (high)"""
    return f"hsl({350 - 150 * t:.0f}, 82%, 62%)"


def panel(style, inner, r=16):
    return (f'<div style="position: absolute; {style}; background: {GLASS}; border: 1px solid {GLASS_BD}; border-radius: {r}px; '
            f'box-shadow: inset 0 1px 0 rgba(255,255,255,0.06); box-sizing: border-box; z-index: 2">{inner}</div>')


def hsl_slider(label, value, frac, col=ACC, w=130):
    return hslider(label, value, frac, col, w)


def lbl(t, x, y, anchor="start", size=9, col=None):
    return (f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-family="JetBrains Mono, monospace" font-size="{size}" fill="{col or SCALE}">{t}</text>')


# ---------------------------------------------------------------- Colour Verb
def board_colour_verb():
    W, H = 900, 584
    TOP, BOT = 44, 34
    DH = 300
    cx, cy = 260, TOP + DH / 2 + 4
    R0, R1 = 44, 128
    N = 120
    s = [defs_common()]
    # rings = time (0 .. 3 s), angle = frequency (log, 60 .. 16k around 300 deg)
    for t in (0.5, 1, 2, 3):
        r = R0 + (R1 - R0) * t / 3
        s.append(f'<circle cx="{cx}" cy="{cy}" r="{r:.1f}" fill="none" stroke="{GRID2 if t in (1, 3) else GRID}"/>')
        s.append(lbl(f"{t:g} s", cx + 4, cy - r + 11, "start", 9))
    for f, a in ((100, None), (1000, None), (10000, None)):
        pos = (math.log10(f) - math.log10(60)) / (math.log10(16000) - math.log10(60))
        ang = math.radians(-150 + 300 * pos)
        s.append(f'<line x1="{cx + R0 * math.sin(ang):.1f}" y1="{cy - R0 * math.cos(ang):.1f}" x2="{cx + (R1 + 8) * math.sin(ang):.1f}" y2="{cy - (R1 + 8) * math.cos(ang):.1f}" stroke="{GRID2}"/>')
        s.append(lbl(f"{f // 1000}k" if f >= 1000 else str(f), cx + (R1 + 20) * math.sin(ang), cy - (R1 + 20) * math.cos(ang) + 3, "middle", 9))

    def decay(pos):   # seconds, longer in the low-mids, shorter up top
        return 2.7 - 1.5 * max(0, pos - 0.55) - 0.9 * max(0, 0.15 - pos) * 4

    # the tail: for each frequency a radial bar to the time where it has decayed 60 dB; plus the current moment
    now = 0.9
    for i in range(N):
        pos = i / (N - 1)
        ang = math.radians(-150 + 300 * pos)
        wob = 0.12 * math.sin(i * 0.9) + 0.08 * math.sin(i * 0.37 + 1)
        d = max(0.25, decay(pos) * (1 + wob))
        rr = R0 + (R1 - R0) * min(d, 3) / 3
        col = hue(pos)
        x0, y0 = cx + R0 * math.sin(ang), cy - R0 * math.cos(ang)
        x1, y1 = cx + rr * math.sin(ang), cy - rr * math.cos(ang)
        s.append(f'<line x1="{x0:.1f}" y1="{y0:.1f}" x2="{x1:.1f}" y2="{y1:.1f}" stroke="{col}" stroke-opacity="0.22" stroke-width="3.2" stroke-linecap="round"/>')
        # lit part up to "now" (how much is still ringing)
        rn = R0 + (R1 - R0) * min(now, d) / 3
        lvl = max(0, 1 - now / d)
        xn, yn = cx + rn * math.sin(ang), cy - rn * math.cos(ang)
        s.append(f'<line x1="{x0:.1f}" y1="{y0:.1f}" x2="{xn:.1f}" y2="{yn:.1f}" stroke="{col}" stroke-opacity="{0.35 + 0.6 * lvl:.2f}" stroke-width="3.2" stroke-linecap="round"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{R0 + (R1 - R0) * now / 3:.1f}" fill="none" stroke="{ACC}" stroke-opacity="0.8" stroke-width="1.4" stroke-dasharray="3 4"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{R0 - 6}" fill="rgba(0,0,0,0.45)" stroke="rgba(255,255,255,0.08)"/>')
    s.append(f'<text x="{cx}" y="{cy - 2}" text-anchor="middle" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">DECAY</text>')
    s.append(f'<text x="{cx}" y="{cy + 14}" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="13" fill="{TEXT}">2.4 s</text>')

    # right: the envelope (attack, density wash, decay) over time and the damping curve over frequency
    EX, EW = 470, 410
    s.append(f'<g transform="translate({EX},{TOP + 18})">')
    s.append(f'<text x="0" y="8" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">ENVELOPE</text>')
    eh = 112
    pts = []
    for k in range(120):
        t = k / 119 * 3
        att = min(1, t / 0.12)
        v = att * math.exp(-t / 0.62) * (0.8 + 0.2 * math.sin(t * 38) * math.exp(-t * 2))
        pts.append((8 + (EW - 16) * k / 119, 22 + eh * (1 - v)))
    s.append(f'<path d="{P(pts)}L{EW - 8} {22 + eh}L8 {22 + eh}Z" fill="{ACC}" fill-opacity="0.16"/>')
    s.append(glow_curve(pts, w=2))
    for t in (0, 1, 2, 3):
        x = 8 + (EW - 16) * t / 3
        s.append(f'<line x1="{x:.1f}" y1="22" x2="{x:.1f}" y2="{22 + eh}" stroke="{GRID}"/>' + lbl(f"{t} s", x + 3, 22 + eh + 12))
    s.append(orb(8 + (EW - 16) * 0.12 / 3, 22 + eh * (1 - 1) + 1, BANDS[1], "A", False, r=6))
    s.append('</g>')
    dy = TOP + 18 + 22 + 112 + 40
    s.append(f'<g transform="translate({EX},{dy})">')
    s.append(f'<text x="0" y="8" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">DAMPING EQ</text>')
    dh = 54
    pts = []
    for k in range(140):
        pos = k / 139
        v = decay(pos) / 3
        pts.append((8 + (EW - 16) * pos, 22 + dh * (1 - v)))
    s.append(f'<path d="{P(pts)}L{EW - 8} {22 + dh}L8 {22 + dh}Z" fill="url(#specfill)"/>')
    s.append(glow_curve(pts, w=2))
    for pos, c in ((0.18, BANDS[1]), (0.82, BANDS[4])):
        s.append(orb(8 + (EW - 16) * pos, 22 + dh * (1 - decay(pos) / 3), c, "", False, r=6))
    s.append('</g>')
    svg = (f'<svg width="{W}" height="{DH + 40}" viewBox="0 0 {W} {DH + 40}" role="img" aria-label="Reverb tail by frequency and time, envelope and damping" style="position: absolute; left: 0; top: {TOP}px">'
           f'{"".join(s).replace(chr(10), "")}</svg>')
    # controls
    syn = lambda on: tbtn("Sync", on, h=18, pad=6)  # noqa: E731
    ctl = f"""<div style="display: flex; align-items: center; gap: 14px; padding: 8px 16px; height: 100%">
<div style="display: flex; flex-direction: column; gap: 10px">{dd("Concert Hall", 130, "ROOM TYPE")}{seg(["Main", "Details"], 0, small=True)}</div>
<div style="flex: 1; display: flex; justify-content: space-between; align-items: flex-end">{knob("ATTACK", "30 %", 0.30, BANDS[1], 52)}{knob("SIZE", "70 %", 0.7, ACC, 52, hover=True)}{knob("DENSITY", "65 %", 0.65, ACC, 52)}{knob("DISTANCE", "40 %", 0.4, ACC, 52)}
<div style="display: flex; flex-direction: column; align-items: center; gap: 0"><div style="height: 18px">{syn(False)}</div>{knob("PREDELAY", "24 ms", 0.2, ACC, 52)}</div>
<div style="display: flex; flex-direction: column; align-items: center; gap: 0"><div style="height: 18px">{syn(False)}</div>{knob("DECAY", "2.4 s", 0.5, ACC, 62)}</div></div>
<div style="width: 1px; align-self: stretch; background: rgba(255,255,255,0.07)"></div>
<div style="display: flex; flex-direction: column; gap: 6px; align-items: flex-start">{tbtn("Freeze")}{hsl_slider("DRY", "100 %", 0.95, ACC, 110)}{hsl_slider("WET", "28 %", 0.28, ACC, 110)}</div></div>"""
    p1 = panel(f"left: 14px; right: 14px; top: {TOP + DH + 38}px; height: 150px", ctl)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), "|", bb("Out", "+0.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Colour Verb", W, H, svg + p1 + top_bar("Colour Verb", "Large Hall · Velvet", "reverb") + bbar)


# ---------------------------------------------------------------- Silk Verb
def board_silk_verb():
    W, H = 860, 500
    TOP, BOT = 44, 34
    DH = 150
    s = [defs_common()]
    # impulse response shape: early reflections as spikes, then the dense tail
    ph = DH - 24
    s.append(f'<text x="14" y="{TOP + 22}" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">IMPULSE RESPONSE</text>')
    for t in range(0, 6):
        x = 20 + (W - 40) * t / 5
        s.append(f'<line x1="{x:.1f}" y1="{TOP + 28}" x2="{x:.1f}" y2="{TOP + ph}" stroke="{GRID}"/>' + lbl(f"{t * 0.4:.1f} s", x + 3, TOP + ph + 10))
    base = TOP + ph
    # tail (filled)
    pts = []
    for k in range(260):
        t = k / 259
        v = math.exp(-t * 3.6) * (0.55 + 0.45 * math.sin(k * 2.7) * math.sin(k * 1.3 + 0.4))
        pts.append((20 + (W - 40) * t, base - (ph - 36) * max(0.02, abs(v)) * 0.9))
    s.append(f'<path d="{P(pts)}L{W - 20} {base}L20 {base}Z" fill="{ACC}" fill-opacity="0.20"/>')
    s.append(glow_curve(pts, w=1.6))
    # early reflections
    for i, (t, a) in enumerate(((0.01, 1.0), (0.05, 0.72), (0.08, 0.6), (0.12, 0.5), (0.16, 0.42), (0.21, 0.32), (0.27, 0.26))):
        x = 20 + (W - 40) * t
        s.append(f'<line x1="{x:.1f}" y1="{base}" x2="{x:.1f}" y2="{base - (ph - 36) * a:.1f}" stroke="{BANDS[1]}" stroke-width="2.4" stroke-linecap="round"/>')
    s.append(orb(20 + (W - 40) * 0.01, base - (ph - 36), BANDS[1], "ER", False, r=6))
    svg = (f'<svg width="{W}" height="{DH + 30}" viewBox="0 0 {W} {DH + 30}" role="img" aria-label="Impulse response of the reverb" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>')
    # crossover/ratio mini display on the right
    big = f"""<div style="display: flex; align-items: center; justify-content: space-between; padding: 6px 22px; height: 100%">
{knob("PREDELAY", "20 ms", 0.18, ACC, 56)}{knob("REFLECTIVITY", "70 %", 0.7, BANDS[1], 56)}{knob("SIZE", "60 %", 0.6, ACC, 64, hover=True)}{knob("DENSITY/TIME", "80 %", 0.8, ACC, 64)}
<div style="width: 1px; align-self: stretch; background: rgba(255,255,255,0.07)"></div>
<div style="display: flex; flex-direction: column; gap: 8px; width: 200px">{hsl_slider("LOW CUT", "80 Hz", 0.2, BANDS[1], 190)}{hsl_slider("HIGH CUT", "9 kHz", 0.75, BANDS[4], 190)}</div>
</div>"""
    sec = f"""<div style="display: flex; align-items: center; gap: 18px; padding: 6px 22px; height: 100%">
{toggle("Modulation", True)}{knob("RATE", "0.5 Hz", 0.2, BANDS[5], 36)}{knob("PHASE", "90°", 0.5, BANDS[5], 36)}{hsl_slider("INTENSITY", "30 %", 0.3, BANDS[5], 120)}
<div style="flex: 1"></div>{hsl_slider("DRY", "100 %", 0.95, ACC, 110)}{hsl_slider("WET", "24 %", 0.24, ACC, 110)}</div>"""
    p1 = panel(f"left: 14px; right: 14px; top: {DH + 62}px; height: 134px", big)
    p2 = panel(f"left: 14px; right: 14px; top: {DH + 204}px; height: 66px", sec)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), "|", bb("Out", "+0.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Silk Verb", W, H, svg + p1 + p2 + top_bar("Silk Verb", "Smooth Plate", "reverb · simple") + bbar)


# ---------------------------------------------------------------- Flanger
def board_flanger():
    W, H = 860, 548
    TOP, BOT = 44, 34
    DH = 232
    s = [defs_common()]
    sp = [(fx(f, 0, W), 0) for f in FREQS]
    # comb filter response at the current sweep position
    phase = 0.9
    delay_ms = 1.4 + 1.0 * math.sin(phase)
    fb = 0.55

    def comb_db(f):
        a = 2 * math.pi * f * delay_ms / 1000
        re = 1 + fb * math.cos(a)
        im = fb * math.sin(a)
        return 20 * math.log10(max(1e-3, 1 / max(1e-3, math.hypot(1 - fb * math.cos(a), fb * math.sin(a)))) * 0.9)

    s.append(freq_grid(W, TOP, DH, 24, [0, 12, -12], labels_y=TOP + DH - 8))
    spec = spectrum(5, [(180, 9, 0.28), (900, 7, 0.3), (3200, 6, 0.3), (9000, 4, 0.3)], base=-58, tilt=3)
    spts = [(fx(f, 0, W), TOP + DH * (-(v + 0.0) / 78)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(spts)}L{W} {TOP + DH}L0 {TOP + DH}Z" fill="url(#specfill)"/>')
    # ghost trails of earlier sweep positions
    for k in range(1, 6):
        ph2 = phase - k * 0.28
        d2 = 1.4 + 1.0 * math.sin(ph2)
        pts = []
        for f in FREQS:
            a = 2 * math.pi * f * d2 / 1000
            m = 1 / max(1e-3, math.hypot(1 - fb * math.cos(a), fb * math.sin(a)))
            pts.append((fx(f, 0, W), gy(20 * math.log10(m * 0.9), TOP, DH, 24)))
        s.append(f'<path d="{P(pts)}" fill="none" stroke="{ACC}" stroke-opacity="{0.18 - k * 0.025:.3f}" stroke-width="1.4"/>')
    pts = []
    for f in FREQS:
        a = 2 * math.pi * f * delay_ms / 1000
        m = 1 / max(1e-3, math.hypot(1 - fb * math.cos(a), fb * math.sin(a)))
        pts.append((fx(f, 0, W), gy(20 * math.log10(m * 0.9), TOP, DH, 24)))
    s.append(glow_curve(pts, w=2.4))
    s.append(f'<text x="14" y="{TOP + 22}" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">COMB RESPONSE · DELAY {delay_ms:.2f} ms</text>')
    svg = (f'<svg width="{W}" height="{DH}" viewBox="0 {TOP} {W} {DH}" role="img" aria-label="Flanger comb response sweeping with the LFO" style="position: absolute; left: 0; top: {TOP}px">{"".join(s)}</svg>')
    # LFO strip
    ly0 = TOP + DH + 10
    lfo_pts = [(10 + (W - 48) * k / 199, 8 + 30 * (0.5 - 0.5 * math.sin(k / 199 * 4 * math.pi))) for k in range(200)]
    lfo = (f'<svg width="{W - 28}" height="46" viewBox="0 0 {W - 28} 46" role="img" aria-label="LFO shape" style="display: block">{defs_common()}<path d="{P(lfo_pts)}" fill="none" stroke="{BANDS[5]}" stroke-width="2"/>'
           f'<line x1="{10 + (W - 48) * (phase / (4 * math.pi)):.1f}" y1="2" x2="{10 + (W - 48) * (phase / (4 * math.pi)):.1f}" y2="44" stroke="{ACC}" stroke-width="1.4"/></svg>')
    ctl = f"""<div style="display: flex; align-items: center; gap: 14px; padding: 6px 16px; height: 100%">
<div style="display: flex; flex-direction: column; align-items: center; gap: 0"><div style="height: 20px">{toggle("Sync", False)}</div>{knob("RATE", "0.42 Hz", 0.32, BANDS[5], 62, hover=True)}</div>
{knob("INTENSITY", "62 %", 0.62, ACC, 62)}{knob("FEEDBACK", "55 %", 0.77, BANDS[1], 62, bipolar=True)}{knob("MIX", "50 %", 0.5, ACC, 62)}
<div style="width: 1px; align-self: stretch; background: rgba(255,255,255,0.07)"></div>
<div style="display: flex; flex-direction: column; gap: 6px; flex: 1"><span style="font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">ADVANCED (ours · neutral defaults on import)</span>
<div style="display: flex; align-items: flex-end; gap: 4px">{seg(["Sine", "Triangle", "Random"], 0, small=True)}{knob("DELAY", "1.4 ms", 0.28, ACC, 34)}{knob("STEREO", "90°", 0.5, ACC, 34)}{knob("LOW CUT", "20 Hz", 0.0, ACC, 34)}<div style="white-space: nowrap; padding-bottom: 14px">{toggle("Thru-zero", False)}</div></div></div></div>"""
    p1 = panel(f"left: 14px; right: 14px; top: {ly0}px; height: 54px; padding: 4px 0", lfo)
    p2 = panel(f"left: 14px; right: 14px; top: {ly0 + 64}px; height: 140px", ctl)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), "|", bb("Tempo", "Host 120 BPM"), "|", bb("Bypass", ic="power")])
    return page("Flanger", W, H, svg + p1 + p2 + top_bar("Flanger", "Jet Sweep", "modulation") + bbar)


# ---------------------------------------------------------------- Arpeggiator
def board_arp():
    W, H = 900, 580
    TOP, BOT = 44, 34
    steps = 16
    vel = [100, 70, 85, 60, 110, 70, 90, 55, 100, 75, 85, 60, 118, 70, 92, 50]
    gate = [1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 0, 1]
    tie = {4, 12}
    pitch = [0, 2, 1, 0, 3, 1, 2, 0, 4, 2, 1, 0, 5, 3, 1, 0]
    GX, GY, GW, GH = 14, TOP + 14, 872, 190
    cw = (GW - 16) / steps
    cells = []
    for i in range(steps):
        x = 8 + i * cw
        on = gate[i]
        h = (GH - 62) * vel[i] / 127
        cur = i == 6
        col = ACC if on else "rgba(255,255,255,0.10)"
        cells.append(f'<div style="position: absolute; left: {x:.1f}px; top: 28px; width: {cw - 6:.1f}px; height: {GH - 62}px; border-radius: 8px; background: rgba(0,0,0,0.32); box-shadow: inset 0 0 0 1px rgba(255,255,255,{0.18 if cur else 0.05})"></div>')
        if on:
            cells.append(f'<div style="position: absolute; left: {x:.1f}px; width: {cw - 6:.1f}px; top: {28 + (GH - 62) - h:.1f}px; height: {h:.1f}px; border-radius: 8px; background: linear-gradient(180deg, {hue(pitch[i] / 6)}, rgba(0,0,0,0.0)); opacity: {0.95 if cur else 0.7}"></div>')
            cells.append(f'<div style="position: absolute; left: {x:.1f}px; width: {cw - 6:.1f}px; top: {28 + (GH - 62) - h:.1f}px; height: 3px; border-radius: 2px; background: {hue(pitch[i] / 6)}; box-shadow: 0 0 10px {hue(pitch[i] / 6)}"></div>')
        if i in tie:
            cells.append(f'<div style="position: absolute; left: {x + cw - 8:.1f}px; top: {28 + (GH - 62) - 14:.1f}px; width: 14px; height: 4px; border-radius: 2px; background: {TEXT}"></div>')
        cells.append(f'<div style="position: absolute; left: {x:.1f}px; width: {cw - 6:.1f}px; top: {GH - 28}px; text-align: center; font: 500 10px {MONO}; color: {TEXT if cur else LABEL}">{i + 1}</div>')
        cells.append(f'<div style="position: absolute; left: {x + (cw - 6) / 2 - 5:.1f}px; top: {GH - 16}px; width: 10px; height: 10px; border-radius: 5px; background: {ACC if on else "rgba(255,255,255,0.12)"}; {"box-shadow: 0 0 8px " + ACC if on else ""}"></div>')
    cells.append(f'<div style="position: absolute; left: 8px; top: 6px; font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">VELOCITY · STEP ON/OFF · TIE · PITCH COLOUR</div>')
    cells.append(f'<div style="position: absolute; right: 12px; top: 4px; display: flex; gap: 6px">{seg(["Velocity", "Gate", "Pitch"], 0, small=True)}</div>')
    grid = panel(f"left: {GX}px; top: {GY}px; width: {GW}px; height: {GH}px", "".join(cells))
    # keyboard of held notes (C3 chord) and the resulting sequence
    kx0, ky0, kw, kh = 14, TOP + 14 + GH + 10, 872, 70
    keys = []
    white = [0, 2, 4, 5, 7, 9, 11]
    nw = 28
    ww = (kw - 16) / nw
    held = {48, 52, 55, 59}
    out_notes = {48, 52, 55, 59, 60, 64}
    k = 0
    for oct_ in range(4):
        for wi, semi in enumerate(white):
            n = 36 + oct_ * 12 + semi
            x = 8 + k * ww
            fill = "linear-gradient(180deg, #e9eef8, #c5cee0)"
            if n in held:
                fill = f"linear-gradient(180deg, {ACC}, #2f6fd8)"
            elif n in out_notes:
                fill = f"linear-gradient(180deg, {BANDS[3]}, #3aa87a)"
            keys.append(f'<div style="position: absolute; left: {x:.1f}px; top: 22px; width: {ww - 1.5:.1f}px; height: 40px; border-radius: 0 0 4px 4px; background: {fill}; box-shadow: inset 0 -2px 0 rgba(0,0,0,0.25)"></div>')
            k += 1
    k = 0
    for oct_ in range(4):
        for wi, semi in enumerate(white):
            if semi in (0, 2, 5, 7, 9):
                n = 36 + oct_ * 12 + semi + 1
                x = 8 + k * ww + ww * 0.62
                fill = "linear-gradient(180deg, #232a38, #0c1018)"
                if n in held:
                    fill = f"linear-gradient(180deg, {ACC}, #1e4fae)"
                elif n in out_notes:
                    fill = f"linear-gradient(180deg, {BANDS[3]}, #2b7f5c)"
                keys.append(f'<div style="position: absolute; left: {x:.1f}px; top: 22px; width: {ww * 0.62:.1f}px; height: 24px; border-radius: 0 0 3px 3px; background: {fill}; box-shadow: 0 2px 3px rgba(0,0,0,0.5)"></div>')
            k += 1
    keys.append(f'<div style="position: absolute; left: 8px; top: 4px; font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">HELD NOTES</div>'
                f'<div style="position: absolute; left: 100px; top: 4px; width: 8px; height: 8px; border-radius: 4px; background: {ACC}"></div>'
                f'<div style="position: absolute; left: 190px; top: 4px; font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">ARPEGGIO NOTES (octave range / inversions add)</div>'
                f'<div style="position: absolute; left: 172px; top: 4px; width: 8px; height: 8px; border-radius: 4px; background: {BANDS[3]}"></div>')
    kbd = panel(f"left: {kx0}px; top: {ky0}px; width: {kw}px; height: {kh}px", "".join(keys), 12)
    # controls
    mode = ["Up", "Down", "Up/Down", "Outside-in", "Random", "As played"]
    modes = "".join(f'<button type="button" style="height: 26px; padding: 0 10px; border: 0; border-radius: 7px; background: {"linear-gradient(180deg, rgba(91,155,255,0.34), rgba(47,111,216,0.30))" if i == 2 else "rgba(0,0,0,0.28)"}; color: {TEXT if i == 2 else LABEL}; font: {"600" if i == 2 else "500"} 11px {SANS}; box-shadow: {"0 0 12px rgba(91,155,255,0.25)" if i == 2 else "inset 0 0 0 1px rgba(255,255,255,0.05)"}">{m}</button>' for i, m in enumerate(mode))
    ctl = f"""<div style="display: flex; flex-direction: column; gap: 10px; padding: 10px 16px; height: 100%">
<div style="display: flex; align-items: center; gap: 6px"><span style="font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}; width: 54px">DIRECTION</span>{modes}{tbtn("Lock")}
<div style="flex: 1"></div>{toggle("Latch", True)}</div>
<div style="display: flex; align-items: flex-end; justify-content: space-between">
<div style="display: flex; flex-direction: column; gap: 8px">{dd("1/16", 90, "RATE")}{seg(["1/4", "1/8", "1/16", "1/32"], 2, small=True)}{seg(["Straight", "Triplet", "Dotted"], 0, small=True)}</div>
<div style="display: flex; flex-direction: column; gap: 6px; align-items: center">{seg(["Oct Range", "Inversions"], 0, small=True)}{seg(["1", "2", "3", "4"], 1, small=True)}<span style="font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">POSITION</span></div>
{knob("VARIATION", "1", 0.0, ACC, 44)}{knob("NOTE LENGTH", "Gate", 0.5, ACC, 44)}{knob("LENGTH RND", "0 %", 0.0, ACC, 40)}{knob("VEL BASE", "64", 0.5, ACC, 40)}{knob("VEL RANGE", "0", 0.0, ACC, 40)}{knob("SWING", "12 %", 0.12, BANDS[1], 44)}
<div style="display: flex; flex-direction: column; gap: 8px; align-items: flex-end">{seg(["Live", "Grid"], 1, small=True)}<div style="display: flex; gap: 4px">{tbtn("Capture")}{tbtn("Clear")}</div></div></div></div>"""
    p = panel(f"left: 14px; right: 14px; top: {ky0 + kh + 10}px; height: 176px", ctl)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "All"), "|", bb("Tempo", "Host 120 BPM"), "|", bb("Panic", ic="power")])
    return page("Arpeggiator", W, H, grid + kbd + p + top_bar("Arpeggiator", "Rising Pulse", "MIDI effect") + bbar)


def board_colour_details():
    W, H = 900, 584
    TOP = 44
    s = [defs_common(), freq_grid(W, TOP + 10, 250, 24, [0, 12, -12], labels_y=TOP + 250)]
    bands = [("HP", 30, "cut", ACC), ("LS", 120, 2.0, BANDS[1]), ("P1", 400, -2.5, BANDS[2]), ("P2", 2500, 1.5, BANDS[3]), ("HS", 7000, -3.0, BANDS[4]), ("LP", 16000, "cut", BANDS[5])]
    units = [{"kind": "lshelf", "f": 120, "g": 2.0, "q": 0.7}, {"kind": "bell", "f": 400, "g": -2.5, "q": 1.0}, {"kind": "bell", "f": 2500, "g": 1.5, "q": 1.0}, {"kind": "hshelf", "f": 7000, "g": -3.0, "q": 0.7}]
    pts = [(fx(f, 0, W), gy(sum(band_db(u, f) for u in units), TOP + 10, 250, 24)) for f in FREQS]
    s.append(glow_curve(pts, w=2.4))
    for n, (name, f, g, col) in enumerate(bands):
        y = gy(0 if g == "cut" else g, TOP + 10, 250, 24)
        s.append(orb(fx(f, 0, W), y, col, n + 1, n == 2, r=7))
    s.append(f'<text x="14" y="{TOP + 28}" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">OUTPUT EQ · SIX BANDS</text>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Output EQ" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    det = f"""<div style="display: flex; align-items: center; gap: 26px; padding: 8px 22px; height: 100%">
<div style="display: flex; flex-direction: column; gap: 10px">{seg(["Main", "Details"], 1, small=True)}{dd("Quality: High", 130, "QUALITY")}</div>
<div style="display: flex; gap: 6px; align-items: flex-end">{knob("WIDTH", "100 %", 0.75, ACC, 56)}{knob("EARLY / LATE", "50 %", 0.5, BANDS[1], 56, bipolar=True)}</div>
<div style="display: flex; flex-direction: column; gap: 8px">{toggle("Mono Maker", True)}{hsl_slider("MONO MAKER FREQ", "120 Hz", 0.25, ACC, 150)}</div>
<div style="width: 1px; align-self: stretch; background: rgba(255,255,255,0.07)"></div>
<div style="display: flex; flex-direction: column; gap: 8px">{hsl_slider("MOD RATE", "0.6 Hz", 0.2, BANDS[5], 130)}{hsl_slider("MOD DEPTH", "18 %", 0.18, BANDS[5], 130)}</div></div>"""
    p1 = panel(f"left: 14px; right: 14px; top: {TOP + 280}px; height: 120px", det)
    note = (f'<div style="position: absolute; left: 20px; right: 20px; top: {TOP + 412}px; font: 400 11.5px {SANS}; color: {LABEL}; line-height: 1.5">'
            f'<b style="color: {TEXT}">Logic parity.</b> Apple names these controls (Width, Mono Maker + frequency, Quality, Early/Late, modulation, six-band Output EQ) but the manual page gives no ranges or band types. '
            f'Band layout above is our proposal; <b style="color: {WARN}">confirm ranges, Quality steps and the six band types in Logic\'s own Details window</b> before the import mapping is final.</div>')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), "|", bb("Out", "+0.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Colour Verb · details", W, H, svg + p1 + note + top_bar("Colour Verb", "Large Hall · Velvet", "details") + bbar)


BOARDS4 = {"ColourVerb.dc.html": board_colour_verb, "ColourVerb-Details.dc.html": board_colour_details, "SilkVerb.dc.html": board_silk_verb, "Flanger.dc.html": board_flanger, "Arpeggiator.dc.html": board_arp}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS4.items():
        html = fn()
        open(os.path.join(OUT, n), "w").write(html)
        print(n, len(html))
