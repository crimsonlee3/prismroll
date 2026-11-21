"""Bundle round (first two): Limiter in the Pro-L workflow, Multipressor in the Pro-MB workflow. Our drawing.
Usage: python3 gen4_bundle.py <out_dir>"""
import math
import os
import random
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403

OUT = sys.argv[1]
TOP, BOT = 44, 34


def board_limiter():
    W, H = 900, 520
    MW = 96
    DW = W - MW
    PH = 118
    DH = H - TOP - BOT - PH
    rnd = random.Random(7)
    n = 300
    st = DW / (n - 1)

    def y(db):
        return TOP + (-db / 36) * DH
    inp, gr = [], []
    env = -10
    for i in range(n):
        hit = (i % 18) < 2
        lvl = -5 + rnd.uniform(-4, 2) + (7 if hit else 0)
        env += (lvl - env) * 0.6
        inp.append(env)
        gr.append(min(0, -1.0 - (env + 1.0)) if env > -1.0 else 0)
    sm, grs = 0, []
    for g in gr:
        sm = g if g < sm else sm + (g - sm) * 0.12
        grs.append(sm)
    s = [defs_common()]
    for d in range(0, -37, 6):
        s.append(f'<line x1="0" y1="{y(d):.1f}" x2="{DW}" y2="{y(d):.1f}" stroke="{GRID if d else GRID2}"/>')
        s.append(f'<text x="{DW - 6}" y="{y(d) - 3:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{d}</text>')
    lines = "".join(f'M{i * st:.1f} {y(min(0, v)):.1f}L{i * st:.1f} {y(-36):.1f}' for i, v in enumerate(inp))
    s.append(f'<path d="{lines}" stroke="#9fb0cc" stroke-opacity="0.30" stroke-width="{st * 0.8:.2f}"/>')
    pout = [(i * st, y(min(-1.0, v + g))) for i, (v, g) in enumerate(zip(inp, grs))]
    s.append(f'<path d="{P(pout)}L{DW} {y(-36)}L0 {y(-36)}Z" fill="#3d6bd0" fill-opacity="0.45"/><path d="{P(pout)}" fill="none" stroke="#a9c6ff" stroke-width="1"/>')
    pgr = [(i * st, TOP + (-g / 36) * DH * 3) for i, g in enumerate(grs)]
    s.append(f'<path d="{P(pgr)}L{DW} {TOP}L0 {TOP}Z" fill="{RED}" fill-opacity="0.45"/><path d="{P(pgr)}" fill="none" stroke="#ff8a97" stroke-width="1.3"/>')
    s.append(f'<line x1="0" y1="{y(-1):.1f}" x2="{DW}" y2="{y(-1):.1f}" stroke="{WARN}" stroke-dasharray="5 4" stroke-opacity="0.8"/>')
    s.append(f'<rect width="{DW}" height="{H}" fill="url(#vign)"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Limiter level history" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    ceil = float_label(DW - 170, y(-1) + 40, WARN, [("CEILING", LABEL), ("−1.0 dBTP", TEXT)])
    # meters: GR, OUT L/R (true peak), loudness
    mx = DW + 10
    mh = DH - 20
    mets = (f'<div style="position: absolute; left: {DW}px; top: {TOP}px; width: {MW}px; height: {DH}px; background: rgba(0,0,0,0.3); display: flex; gap: 5px; justify-content: center; padding-top: 22px; box-sizing: border-box">'
            f'<div style="width: 9px; height: {mh}px; border-radius: 2px; background: rgba(255,255,255,0.05); position: relative"><div style="position: absolute; top: 0; left: 0; right: 0; height: 22%; border-radius: 2px; background: {RED}"></div></div>'
            + "".join(f'<div style="width: 7px; height: {mh}px; border-radius: 2px; background: rgba(255,255,255,0.05); position: relative"><div style="position: absolute; bottom: 0; left: 0; right: 0; height: {p}%; border-radius: 2px; background: linear-gradient(0deg, {OK}88, {OK} 85%, {WARN})"></div></div>' for p in (93, 92))
            + f'<div style="width: 18px; height: {mh}px; border-radius: 3px; background: rgba(255,255,255,0.05); position: relative"><div style="position: absolute; bottom: 0; left: 0; right: 0; height: 66%; border-radius: 3px; background: linear-gradient(0deg, {ACC_D}, {ACC})"></div>'
            f'<div style="position: absolute; left: -3px; right: -3px; bottom: 62%; height: 2px; background: #fff"></div></div></div>'
            f'<div style="position: absolute; left: {DW + 6}px; top: {TOP + 4}px; width: {MW - 12}px; display: flex; justify-content: space-between; font: 500 9px {MONO}; color: {TEXT}"><span style="color: #ff8a97">−2.3</span><span>−1.0</span><span style="color: #9cc2ff">−9.4</span></div>'
            f'<div style="position: absolute; left: {DW + 6}px; top: {TOP + DH - 16}px; width: {MW - 12}px; display: flex; justify-content: space-between; font: 600 8px {SANS}; letter-spacing: .08em; color: {LABEL}"><span>GR</span><span>TP</span><span>LUFS</span></div>')
    pnl = (f'<div style="position: absolute; left: 12px; right: 12px; top: {TOP + DH + 6}px; height: {PH - 14}px; display: flex; align-items: center; justify-content: space-between; padding: 0 14px; box-sizing: border-box; '
           f'background: {GLASS}; border: 1px solid {GLASS_BD}; border-radius: 16px; box-shadow: inset 0 1px 0 rgba(255,255,255,0.06)">'
           f'{knob("GAIN", "+6.0 dB", 0.4, ACC, 58, hover=True)}'
           f'<div style="display: flex; flex-direction: column; align-items: center; gap: 6px">{dd("Modern", 110)}{cap("STYLE")}</div>'
           f'{knob("LOOKAHEAD", "1.0 ms", 0.4, ACC, 38)}{knob("ATTACK", "3.0 ms", 0.3, ACC, 38)}{knob("RELEASE", "40 ms", 0.45, ACC, 38)}'
           f'<div style="display: flex; flex-direction: column; gap: 8px">{cap("CHANNEL LINKING")}{hslider("TRANSIENTS", "100 %", 1.0, ACC, 120)}{hslider("RELEASE", "100 %", 1.0, ACC, 120)}</div>'
           f'{knob("OUTPUT", "−1.0 dBTP", 0.94, WARN, 46)}</div>')
    bbar = bottom_bar([bb("True peak", "On", True), "|", bb("Oversampling", "4×"), "|", bb("Dither", "Off"), "|", bb("DC", "Off"), "|", bb("1:1", "Unity"), "|", bb("Audition", "Off"),
                       '<div style="flex: 1"></div>', bb("Int", "−9.4 LUFS"), bb("Short", "−8.7")])
    return page("Limiter · Pro-L workflow", W, H, svg + ceil + mets + pnl + top_bar("Limiter", "Transparent master") + bbar)


def board_mb():
    W, H = 960, 560
    PH = 150
    DH = H - TOP - BOT - PH
    DW = W
    spec = spectrum(12, [(80, 12, 0.3), (400, 8, 0.4), (2500, 7, 0.4), (8000, 5, 0.4)], base=-58, tilt=3)

    def yy(db):
        return TOP + 20 + (DH - 40) * (-db / 60)
    s = [defs_common()]
    for f, t in ((50, "50"), (100, "100"), (200, "200"), (500, "500"), (1000, "1k"), (2000, "2k"), (5000, "5k"), (10000, "10k")):
        x = fx(f, 0, DW)
        s.append(f'<line x1="{x:.1f}" y1="{TOP}" x2="{x:.1f}" y2="{TOP + DH}" stroke="{GRID}"/><text x="{x + 3:.1f}" y="{TOP + DH - 6}" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{t}</text>')
    sp = [(fx(f, 0, DW), yy(v)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(sp)}L{DW} {TOP + DH}L0 {TOP + DH}Z" fill="url(#specfill)"/>')
    bands = [(20, 160, BANDS[0], -4.2, "LOW"), (160, 1800, BANDS[3], -1.6, "MID"), (1800, 7000, BANDS[4], -3.1, "HIGH"), (7000, 20000, BANDS[5], 0, "AIR")]
    for k, (f0, f1, col, gr, name) in enumerate(bands):
        x0, x1 = fx(f0, 0, DW), fx(f1, 0, DW)
        sel = k == 1
        s.append(f'<rect x="{x0:.1f}" y="{TOP}" width="{x1 - x0:.1f}" height="{DH}" fill="{col}" fill-opacity="{0.12 if sel else 0.06}"/>')
        # GR shown as a band "dip" from the top
        s.append(f'<rect x="{x0 + 2:.1f}" y="{TOP}" width="{x1 - x0 - 4:.1f}" height="{-gr * 7:.1f}" rx="2" fill="{col}" fill-opacity="0.55"/>')
        if k:
            s.append(f'<line x1="{x0:.1f}" y1="{TOP}" x2="{x0:.1f}" y2="{TOP + DH}" stroke="{col}" stroke-width="1.6" stroke-opacity="0.8"/><rect x="{x0 - 4:.1f}" y="{TOP + DH / 2 - 14:.1f}" width="8" height="28" rx="4" fill="#e9eef7"/>')
        cx = (x0 + x1) / 2
        s.append(orb(cx, yy(-24 + gr * 2), col, k + 1, sel, r=7))
        s.append(f'<text x="{cx:.1f}" y="{TOP + 50}" text-anchor="middle" font-family="Inter, sans-serif" font-size="10" font-weight="600" letter-spacing="1.2" fill="{col}">{name} {gr:+.1f}</text>')
    s.append(f'<rect width="{W}" height="{H}" fill="url(#vign)"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Multiband display" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    sm = "".join(f'<div style="position: absolute; left: {(fx(f0, 0, DW) + fx(f1, 0, DW)) / 2 - 22:.0f}px; top: {TOP + 60}px; display: flex; gap: 3px; z-index: 2">{tbtn("S", h=18, pad=5)}{tbtn("M", h=18, pad=5)}</div>' for f0, f1, *_ in bands)
    pnl = (f'<div style="position: absolute; left: 12px; right: 12px; top: {TOP + DH + 8}px; height: {PH - 16}px; display: flex; align-items: center; gap: 14px; padding: 0 16px; box-sizing: border-box; '
           f'background: {GLASS}; border: 1px solid {GLASS_BD}; border-radius: 16px; box-shadow: inset 0 1px 0 rgba(255,255,255,0.06)">'
           f'<div style="display: flex; flex-direction: column; gap: 6px; align-items: flex-start">{ibtn("power", "Band on", True, BANDS[3])}{seg(["Compress", "Expand"], 0, small=True)}<span style="font: 500 11px {MONO}; color: {LABEL}">MID · 160 Hz – 1.8 kHz</span></div>'
           f'{knob("THRESHOLD", "−22 dB", 0.55, BANDS[3], 54, hover=True)}{knob("RANGE", "−12 dB", 0.4, BANDS[3], 42, bipolar=True)}{knob("ATTACK", "10 ms", 0.35, BANDS[3], 38)}{knob("RELEASE", "120 ms", 0.5, BANDS[3], 38)}'
           f'<div style="display: flex; flex-direction: column; gap: 8px">{hslider("RATIO", "3.0 : 1", 0.35, BANDS[3], 130)}{hslider("KNEE", "12 dB", 0.4, BANDS[3], 130)}{hslider("LOOKAHEAD", "5 ms", 0.25, BANDS[3], 130)}</div>'
           f'{knob("OUTPUT", "+1.5 dB", 0.55, BANDS[3], 42, bipolar=True)}<div style="display: flex; flex-direction: column; gap: 6px">{adv_btn()}{tbtn("Side chain")}</div></div>')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Mode", "Dynamic phase"), "|", bb("Oversampling", "Off"), "|", bb("Lookahead", "On", True), "|", bb("Analyzer", "Pre + Post", True),
                       '<div style="flex: 1"></div>', bb("Out", "0.0 dB")])
    hint = f'<div style="position: absolute; left: 16px; top: {TOP + DH - 40}px; font: 400 11px {SANS}; color: {SCALE}; z-index: 2">Click empty space to add a band · drag a crossover handle · drag a node up/down for threshold</div>'
    return page("Multipressor · Pro-MB workflow", W, H, svg + sm + hint + pnl + top_bar("Multipressor", "Mix glue") + bbar)


BOARDS = {"Limiter-2.dc.html": board_limiter, "Multipressor-2.dc.html": board_mb}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS.items():
        open(os.path.join(OUT, n), "w").write(fn())
        print(n)
