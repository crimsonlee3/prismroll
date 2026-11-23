"""Bundle round: Saturation (Saturn workflow), Filter (Volcano workflow), Simple Filter (Simplon), Micro Filter (Micro). Our drawing.
Usage: python3 gen4_bundle3.py <out_dir>"""
import math
import os
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403
from gen4_bundle2 import panel_box

OUT = sys.argv[1]
TOP, BOT = 44, 34


def freq_axis(W, y0, h):
    s = []
    for f, t in ((50, "50"), (100, "100"), (200, "200"), (500, "500"), (1000, "1k"), (2000, "2k"), (5000, "5k"), (10000, "10k")):
        x = fx(f, 0, W)
        s.append(f'<line x1="{x:.1f}" y1="{y0}" x2="{x:.1f}" y2="{y0 + h}" stroke="{GRID}"/><text x="{x + 3:.1f}" y="{y0 + h - 6}" font-family="JetBrains Mono" font-size="9" fill="{SCALE}">{t}</text>')
    return "".join(s)


def board_sat():
    W, H = 940, 540
    PH = 170
    DH = H - TOP - BOT - PH
    spec = spectrum(21, [(90, 10, 0.3), (700, 6, 0.4), (4000, 5, 0.4)], base=-56, tilt=3)
    s = [defs_common(), freq_axis(W, TOP, DH)]
    sp = [(fx(f, 0, W), TOP + DH * (-v / 70)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(sp)}L{W} {TOP + DH}L0 {TOP + DH}Z" fill="url(#specfill)"/>')
    bands = [(20, 220, BANDS[1], "Warm Tape", 0.55), (220, 3500, BANDS[4], "Clean Tube", 0.3), (3500, 20000, BANDS[5], "Gentle Saturation", 0.2)]
    for k, (f0, f1, col, style, drive) in enumerate(bands):
        x0, x1 = fx(f0, 0, W), fx(f1, 0, W)
        sel = k == 0
        s.append(f'<rect x="{x0:.1f}" y="{TOP}" width="{x1 - x0:.1f}" height="{DH}" fill="{col}" fill-opacity="{0.13 if sel else 0.05}"/>')
        # drive bar from the bottom
        s.append(f'<rect x="{x0 + 6:.1f}" y="{TOP + DH - 20 - drive * (DH - 60):.1f}" width="{x1 - x0 - 12:.1f}" height="3" rx="1.5" fill="{col}"/>')
        if k:
            s.append(f'<line x1="{x0:.1f}" y1="{TOP}" x2="{x0:.1f}" y2="{TOP + DH}" stroke="{col}" stroke-width="1.6"/><rect x="{x0 - 4:.1f}" y="{TOP + DH / 2 - 14:.1f}" width="8" height="28" rx="4" fill="#e9eef7"/>')
        cx = (x0 + x1) / 2
        s.append(orb(cx, TOP + DH - 20 - drive * (DH - 60), col, k + 1, sel, r=7))
        s.append(f'<text x="{cx:.1f}" y="{TOP + 22}" text-anchor="middle" font-family="Inter" font-size="10.5" font-weight="600" fill="{col}">{style}</text>')
    s.append(f'<rect width="{W}" height="{H}" fill="url(#vign)"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Multiband saturation display" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    col = BANDS[1]
    tone = "".join(f'<div style="display: flex; flex-direction: column; align-items: center; gap: 4px"><div style="width: 6px; height: 54px; border-radius: 3px; background: rgba(0,0,0,0.5); position: relative">'
                   f'<div style="position: absolute; left: -5px; top: {54 * (1 - v) - 6:.0f}px; width: 16px; height: 10px; border-radius: 3px; background: #e9eef7"></div></div>'
                   f'<span style="font: 600 8px {SANS}; color: {LABEL}">{t}</span></div>' for t, v in (("LOW", 0.6), ("LO-MID", 0.5), ("HI-MID", 0.45), ("HIGH", 0.4)))
    pnl = panel_box(TOP + DH + 8, PH - 16,
                    f'<div style="display: flex; flex-direction: column; gap: 6px; align-items: flex-start">{ibtn("power", "Band on", True, col)}{dd("Warm Tape", 130)}<span style="font: 500 11px {MONO}; color: {LABEL}">band 1 · 20–220 Hz</span></div>'
                    f'{knob("DRIVE", "+12 dB", 0.55, col, 66, hover=True)}{knob("MIX", "100 %", 1.0, col, 40)}'
                    f'<div style="display: flex; align-items: flex-end">{knob("FEEDBACK", "0 %", 0.0, col, 34, dim=True)}{knob("FREQ", "120 Hz", 0.3, col, 30)}</div>'
                    f'{knob("DYNAMICS", "+20 %", 0.6, col, 38, bipolar=True)}'
                    f'<div style="display: flex; flex-direction: column; gap: 4px; align-items: center"><div style="display: flex; gap: 10px">{tone}</div>{cap("TONE")}</div>'
                    f'{knob("LEVEL", "−3.0 dB", 0.45, col, 40, bipolar=True)}'
                    f'<div style="display: flex; flex-direction: column; gap: 6px">{tbtn("+ Modulation")}{tbtn("Solo band")}</div>')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Linear phase", "Off"), "|", bb("High quality", "On", True), "|", bb("Bands", "3"), '<div style="flex: 1"></div>', bb("Out", "0.0 dB")])
    return page("Saturation · Saturn workflow", W, H, svg + pnl + top_bar("Saturation", "Bus warmth") + bbar)


def lp_db(f, fc, q, slope=24):
    r = f / fc
    n = slope / 12
    peak = 20 * math.log10(max(q, 0.5)) * math.exp(-(math.log2(r) ** 2) / 0.08)
    return (-10 * n * math.log10(1 + r ** 4) if r > 0 else 0) + peak


def board_filter():
    W, H = 900, 520
    PH = 150
    DH = H - TOP - BOT - PH
    spec = spectrum(5, [(120, 10, 0.3), (900, 7, 0.4), (5000, 5, 0.4)], base=-52, tilt=3)

    def gy(db):
        return TOP + DH * 0.35 - db / 36 * DH * 0.6
    s = [defs_common(), freq_axis(W, TOP, DH)]
    tot = [lp_db(f, 1800, 2.2) for f in FREQS]
    sp = [(fx(f, 0, W), TOP + DH * (-(v + max(-40, t)) / 70)) for f, v, t in zip(FREQS, spec, tot)]
    s.append(f'<path d="{P(sp)}L{W} {TOP + DH}L0 {TOP + DH}Z" fill="url(#specfill)"/>')
    pts = [(fx(f, 0, W), min(TOP + DH, gy(t))) for f, t in zip(FREQS, tot)]
    s.append(f'<path d="{P(pts)}L{W} {TOP + DH}L0 {TOP + DH}Z" fill="{ACC}" fill-opacity="0.08"/>')
    s.append(glow_curve(pts, w=2.2))
    # modulation range: cutoff sweep span
    x0, x1 = fx(700, 0, W), fx(4200, 0, W)
    s.append(f'<rect x="{x0:.1f}" y="{gy(0) - 8:.1f}" width="{x1 - x0:.1f}" height="4" rx="2" fill="{BANDS[5]}" fill-opacity="0.7"/>')
    s.append(orb(fx(1800, 0, W), gy(lp_db(1800, 1800, 2.2)), ACC, 1, True, r=8))
    s.append(f'<rect width="{W}" height="{H}" fill="url(#vign)"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Filter response" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    lab = f'<div style="position: absolute; left: {x0:.0f}px; top: {gy(0) - 30:.0f}px; font: 500 10.5px {SANS}; color: {BANDS[5]}; z-index: 2">LFO sweep 700 Hz – 4.2 kHz</div>'
    route = f'<div style="position: absolute; right: 14px; top: {TOP + 12}px; z-index: 2; display: flex; gap: 6px">{seg(["1", "2", "3", "4"], 0, small=True)}{dd("Serial", 84)}</div>'
    pnl = panel_box(TOP + DH + 8, PH - 16,
                    f'<div style="display: flex; flex-direction: column; gap: 6px">{dd("Low pass", 110)}{dd("Gentle", 110)}</div>'
                    f'{knob("FREQUENCY", "1.80 kHz", 0.6, ACC, 66, hover=True, ring=0.2)}{knob("PEAK", "+6.8 dB", 0.55, ACC, 44)}'
                    f'{seg(["12", "24", "48"], 1, small=True)}{knob("DRIVE", "20 %", 0.2, BANDS[1], 38)}{knob("PAN", "C", 0.5, ACC, 34, bipolar=True)}{knob("LEVEL", "0 dB", 0.5, ACC, 38, bipolar=True)}'
                    f'<div style="display: flex; flex-direction: column; gap: 6px">{tbtn("+ Modulation")}{tbtn("Envelope follower")}</div>')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Routing", "Serial"), "|", bb("Oversampling", "2×"), '<div style="flex: 1"></div>', bb("Out", "0.0 dB")])
    return page("Filter · Volcano workflow", W, H, svg + lab + route + pnl + top_bar("Filter", "Slow sweep") + bbar)


def board_small(kind):
    """Simplon-class (two filters) and Micro-class (one filter, tiny) in one compact window each."""
    if kind == "simple":
        W, H, name, preset = 760, 380, "Simple Filter", "Dual tone"
    else:
        W, H, name, preset = 640, 340, "Micro Filter", "Wah"
    PH = 110
    DH = H - TOP - BOT - PH
    s = [defs_common()]
    for f in (100, 1000, 10000):
        x = fx(f, 0, W)
        s.append(f'<line x1="{x:.1f}" y1="{TOP}" x2="{x:.1f}" y2="{TOP + DH}" stroke="{GRID}"/>')

    def gy(db):
        return TOP + DH * 0.38 - db / 36 * DH * 0.6
    if kind == "simple":
        tot = [lp_db(f, 5000, 1.3) - 10 * math.log10(1 + (120 / f) ** 4) for f in FREQS]
        nodes = [(120, BANDS[4], 1), (5000, BANDS[1], 2)]
    else:
        tot = [20 * math.log10(max(0.05, 1 / math.sqrt((1 - (f / 900) ** 2) ** 2 + (f / 900 / 4) ** 2))) - 10 for f in FREQS]
        nodes = [(900, ACC, 1)]
    pts = [(fx(f, 0, W), min(TOP + DH, gy(t))) for f, t in zip(FREQS, tot)]
    s.append(f'<path d="{P(pts)}L{W} {TOP + DH}L0 {TOP + DH}Z" fill="{ACC}" fill-opacity="0.08"/>')
    s.append(glow_curve(pts, w=2))
    for f, c, n in nodes:
        i = min(range(len(FREQS)), key=lambda j: abs(FREQS[j] - f))
        s.append(orb(fx(f, 0, W), min(TOP + DH - 8, gy(tot[i])), c, n, n == 1, r=7))
    s.append(f'<rect width="{W}" height="{H}" fill="url(#vign)"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="{name} response" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    if kind == "simple":
        inner = (f'<div style="display: flex; flex-direction: column; gap: 6px">{dd("High pass", 110)}{seg(["12", "24"], 0, small=True)}</div>'
                 f'{knob("FREQ 1", "120 Hz", 0.25, BANDS[4], 40)}{knob("PEAK 1", "0 dB", 0.1, BANDS[4], 30)}'
                 f'<div style="display: flex; flex-direction: column; gap: 6px; align-items: center">{dd("Serial", 76)}{toggle("Gentle", True)}</div>'
                 f'{knob("FREQ 2", "5.0 kHz", 0.75, BANDS[1], 40)}{knob("PEAK 2", "+2 dB", 0.3, BANDS[1], 30)}'
                 f'<div style="display: flex; flex-direction: column; gap: 6px">{dd("Low pass", 110)}{seg(["12", "24"], 1, small=True)}</div>')
    else:
        inner = (f'{knob("LEVEL", "0 dB", 0.5, ACC, 30, bipolar=True)}{knob("FREQUENCY", "900 Hz", 0.5, ACC, 46, hover=True)}{knob("PEAK", "+12 dB", 0.7, ACC, 34)}'
                 f'{knob("SPEED", "1/8", 0.4, BANDS[5], 30)}{knob("RESPONSE", "60 %", 0.6, BANDS[5], 30)}')
    pnl = panel_box(TOP + DH + 6, PH - 12, inner)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), '<div style="flex: 1"></div>', bb("Out", "0.0 dB")])
    return page(f"{name}", W, H, svg + pnl + top_bar(name, preset) + bbar)


BOARDS = {"Saturation-2.dc.html": board_sat, "Filter-2.dc.html": board_filter,
          "SimpleFilter-2.dc.html": lambda: board_small("simple"), "MicroFilter-2.dc.html": lambda: board_small("micro")}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS.items():
        open(os.path.join(OUT, n), "w").write(fn())
        print(n)
