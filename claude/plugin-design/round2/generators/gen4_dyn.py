"""Design round 2: Compressor laid out one-to-one with the Pro-C 2 workflow, in our own drawing.
One quiet GR band from the top, aligned IN/GR/OUT meters with the GR number at its needle, 30 dB scale.
Usage: python3 gen4_dyn.py <out_dir>"""
import math
import os
import random
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403

OUT = sys.argv[1]
W, H = 800, 520
TOP, BOT = 44, 34
MET_W = 92                # meter column (IN L/R · GR · OUT L/R) + its scale
DW = W - MET_W            # history + knee area
DH = H - TOP - BOT
RNG = 60                  # level display range (dB)
GR_RNG = 30               # GR meter scale (Traven: cap at 30 dB)
KNEE_W = 330              # knee/transfer overlay width (square-ish, from the left edge)


def ly(db):
    return TOP + (-db / RNG) * DH


def history(seed=4, n=340, thr=-18.0, ratio=4.0):
    rnd = random.Random(seed)
    inp, gr = [], []
    env = -30.0
    for i in range(n):
        hit = (i % 24) < 3
        lvl = -24 + rnd.uniform(-5, 3)
        if hit:
            lvl += 18 - (i % 24) * 3
        env += (lvl - env) * 0.5
        over = max(0.0, env - thr)
        g = -over * (1 - 1 / ratio)
        inp.append(env)
        gr.append(g)
    # GR ballistics as drawn: fast attack, slow release (matches the meter spec)
    sm, out = 0.0, []
    for g in gr:
        sm = g if g < sm else sm + (g - sm) * 0.08
        out.append(sm)
    return inp, out


def board_comp():
    inp, gr = history()
    n = len(inp)
    st = DW / (n - 1)
    s = [defs_common()]
    # grid + scale on the meter side
    for d in range(0, -61, 10):
        y = ly(d)
        s.append(f'<line x1="0" y1="{y:.1f}" x2="{DW}" y2="{y:.1f}" stroke="{GRID if d else GRID2}"/>')
        s.append(f'<text x="{DW + 18}" y="{y + 3.5:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{d}</text>')
    # input (light, as thin vertical strokes like a waveform history) and output (filled)
    lines = "".join(f'M{i * st:.1f} {ly(v):.1f}L{i * st:.1f} {ly(-60):.1f}' for i, v in enumerate(inp))
    s.append(f'<path d="{lines}" stroke="#9fb0cc" stroke-opacity="0.32" stroke-width="{max(1.0, st * 0.7):.2f}"/>')
    pout = [(i * st, ly(v + g)) for i, (v, g) in enumerate(zip(inp, gr))]
    gid = uid("co")
    s.append(f'<defs><linearGradient id="{gid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3d6bd0" stop-opacity="0.55"/><stop offset="1" stop-color="#3d6bd0" stop-opacity="0.08"/></linearGradient></defs>')
    s.append(f'<path d="{P(pout)}L{DW} {ly(-60)}L0 {ly(-60)}Z" fill="url(#{gid})"/>')
    s.append(f'<path d="{P(pout)}" fill="none" stroke="#a9c6ff" stroke-width="1"/>')
    # ONE quiet GR band hanging from the top (replaces the "bunch of red lines")
    pgr = [(i * st, TOP + (-g / RNG) * DH) for i, g in enumerate(gr)]
    rid = uid("gr")
    s.append(f'<defs><linearGradient id="{rid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{RED}" stop-opacity="0.55"/><stop offset="1" stop-color="{RED}" stop-opacity="0.30"/></linearGradient></defs>')
    s.append(f'<path d="{P(pgr)}L{DW} {TOP}L0 {TOP}Z" fill="url(#{rid})"/>')
    s.append(f'<path d="{P(pgr)}" fill="none" stroke="#ff8a97" stroke-width="1.4"/>')
    # threshold line
    s.append(f'<line x1="0" y1="{ly(-18):.1f}" x2="{DW}" y2="{ly(-18):.1f}" stroke="{ACC}" stroke-opacity="0.8" stroke-dasharray="6 5"/>')
    # knee / transfer overlay (left square), with its own faint backdrop
    kx0, ky1 = 0, ly(-60)
    kw = KNEE_W
    pts = []
    thr, ratio, knee = -18.0, 4.0, 6.0
    for i in range(121):
        x = -60 + 60 * i / 120
        if 2 * (x - thr) < -knee:
            yv = x
        elif 2 * abs(x - thr) <= knee:
            yv = x + (1 / ratio - 1) * (x - thr + knee / 2) ** 2 / (2 * knee)
        else:
            yv = thr + (x - thr) / ratio
        pts.append((kx0 + kw * (x + 60) / 60, ly(yv)))
    s.append(f'<rect x="0" y="{TOP}" width="{kw}" height="{DH}" fill="rgba(5,8,13,0.35)"/>')
    s.append(f'<line x1="{kw}" y1="{TOP}" x2="{kw}" y2="{ky1:.1f}" stroke="rgba(255,255,255,0.06)"/>')
    s.append(glow_curve(pts, w=2))
    s.append(f'<rect width="{DW}" height="{H}" fill="url(#vign)"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Compressor level history and transfer curve" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    knee_tab = (f'<button type="button" aria-label="Hide transfer curve" style="position: absolute; left: {kw - 11}px; top: {TOP + 64}px; width: 22px; height: 62px; border: 0; border-radius: 11px; '
                f'background: rgba(22,28,38,0.95); box-shadow: 0 0 0 1px rgba(255,255,255,0.1); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; cursor: pointer; z-index: 2">'
                f'{icon("left", 11)}<span style="writing-mode: vertical-rl; font: 600 8px {SANS}; letter-spacing: 0.14em; color: {LABEL}">KNEE</span></button>')
    # meters: IN L/R · GR · OUT L/R, aligned on one baseline; GR number rides on the GR needle
    mh = DH - 24
    mtop = TOP + 18

    def bar(x, peak, col):
        t = mtop + (-peak / RNG) * mh
        g = uid("mb")
        return (f'<defs><linearGradient id="{g}" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="{col}" stop-opacity="0.5"/><stop offset="1" stop-color="{col}"/></linearGradient></defs>'
                f'<rect x="{x}" y="{mtop}" width="7" height="{mh}" rx="2" fill="rgba(255,255,255,0.05)"/>'
                f'<rect x="{x}" y="{t:.1f}" width="7" height="{mtop + mh - t:.1f}" rx="2" fill="url(#{g})"/>'
                f'<rect x="{x}" y="{t - 5:.1f}" width="7" height="1.6" fill="{TEXT}"/>')
    gr_now = 7.4
    gt = mtop + gr_now / GR_RNG * mh
    mx = DW + 26
    mets = (bar(mx, -5.7, OK) + bar(mx + 9, -6.1, OK)
            + f'<rect x="{mx + 24}" y="{mtop}" width="9" height="{mh}" rx="2" fill="rgba(255,255,255,0.05)"/>'
            + f'<rect x="{mx + 24}" y="{mtop}" width="9" height="{gt - mtop:.1f}" rx="2" fill="{RED}"/>'
            + bar(mx + 42, -6.7, OK) + bar(mx + 51, -7.0, OK))
    for d in (0, 5, 10, 15, 20, 25, 30):  # GR scale ticks (30 dB cap)
        y = mtop + d / GR_RNG * mh
        mets += f'<line x1="{mx + 34}" y1="{y:.1f}" x2="{mx + 37}" y2="{y:.1f}" stroke="{RED}" stroke-opacity="0.6"/>'
    meters = (f'<svg width="{MET_W}" height="{H}" viewBox="{DW} 0 {MET_W} {H}" role="img" aria-label="Input, gain reduction and output meters" style="position: absolute; left: {DW}px; top: 0">'
              f'<rect x="{DW + 22}" y="{TOP}" width="{MET_W - 22}" height="{DH}" fill="rgba(0,0,0,0.3)"/>{mets}</svg>')
    mlab = (f'<div style="position: absolute; left: {mx - 2}px; top: {TOP + 2}px; width: 64px; display: flex; justify-content: space-between; font: 500 9px {MONO}; color: {TEXT}; z-index: 2">'
            f'<span>−5.7</span><span>−6.7</span></div>'
            f'<div style="position: absolute; left: {mx + 14}px; top: {gt - 8:.0f}px; padding: 1px 4px; border-radius: 4px; background: {RED}; font: 600 9.5px {MONO}; color: #fff; z-index: 2">−{gr_now:.1f}</div>'
            f'<div style="position: absolute; left: {mx - 2}px; bottom: {BOT + 4}px; width: 64px; display: flex; justify-content: space-between; font: 600 8px {SANS}; letter-spacing: 0.1em; color: {LABEL}; z-index: 2"><span>IN</span><span style="color: {RED}">GR</span><span>OUT</span></div>')
    rng_chip = (f'<button type="button" style="position: absolute; left: {DW - 58}px; top: {TOP + 8}px; height: 20px; padding: 0 7px; border: 0; border-radius: 6px; background: rgba(0,0,0,0.4); '
                f'box-shadow: inset 0 0 0 1px rgba(255,255,255,0.08); color: {TEXT}; font: 500 10px {MONO}; z-index: 2">30 dB</button>')
    thr_lab = float_label(KNEE_W + 22, ly(-18) - 30, ACC, [("THRESHOLD", LABEL), ("−18.0 dB", TEXT)])
    # control panel (Pro-C arrangement): knobs on top row, sliders under, Style in the middle
    pnl_top = H - BOT - 182
    sl = lambda lab, val, frac, lo, hi: (  # noqa: E731
        f'<div style="display: flex; flex-direction: column; gap: 3px; width: 108px">'
        f'<div style="position: relative; height: 14px; border-radius: 4px; background: rgba(0,0,0,0.45); box-shadow: inset 0 1px 2px rgba(0,0,0,0.6)">'
        f'<div style="position: absolute; left: 0; top: 0; bottom: 0; width: {frac * 100:.0f}%; border-radius: 4px; background: linear-gradient(90deg, {ACC_D}aa, {ACC}aa)"></div>'
        f'<div style="position: absolute; left: calc({frac * 100:.0f}% - 3px); top: -2px; width: 6px; height: 18px; border-radius: 3px; background: #e9eef7"></div></div>'
        f'<div style="display: flex; justify-content: space-between; font: 500 8.5px {MONO}; color: {SCALE}"><span>{lo}</span><span>{hi}</span></div>'
        f'<span style="text-align: center; font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">{lab}<span style="font: 500 10px {MONO}; color: {TEXT}; letter-spacing: 0; margin-left: 6px">{val}</span></span></div>')
    panel = f"""<div style="position: absolute; left: 14px; top: {pnl_top}px; width: {DW - 28}px; height: 170px; z-index: 3">
<div style="position: absolute; left: 0; right: 0; top: 34px; bottom: 0; background: {GLASS}; backdrop-filter: blur(16px); -webkit-backdrop-filter: blur(16px); border: 1px solid {GLASS_BD}; border-radius: 14px; box-shadow: inset 0 1px 0 rgba(255,255,255,0.06), 0 16px 36px rgba(0,0,0,0.45)"></div>
<div style="position: absolute; left: 2px; top: 0; display: flex; align-items: flex-start; gap: 6px">
{ibtn("solo", "Listen to the side chain", size=22)}
{knob("THRESHOLD", "−18.0 dB", 0.7, ACC, 60, hover=True, ring=0.62)}{knob("RATIO", "4.0 : 1", 0.38, ACC, 60)}</div>
<div style="position: absolute; left: 252px; top: 30px; display: flex; flex-direction: column; align-items: center; gap: 6px">
<button type="button" style="height: 18px; padding: 0 8px; border: 0; background: none; color: {LABEL}; font: 600 9px {SANS}; letter-spacing: 0.14em; display: flex; gap: 4px; align-items: center; cursor: pointer">{icon("chev", 10)}DISPLAY</button>
<button type="button" style="width: 92px; height: 26px; border: 0; border-radius: 8px; background: linear-gradient(180deg, rgba(91,155,255,0.32), rgba(47,111,216,0.26)); box-shadow: inset 0 1px 0 rgba(255,255,255,0.14); color: {TEXT}; font: 600 12px {SANS}; cursor: pointer">Clean {icon("chev", 10, TEXT)}</button>
{cap("STYLE")}</div>
<div style="position: absolute; left: 352px; top: 0; display: flex; gap: 6px">{knob("ATTACK", "10 ms", 0.35, ACC, 60)}{knob("RELEASE", "120 ms", 0.5, ACC, 60)}</div>
<div style="position: absolute; right: 4px; top: 8px; display: flex; gap: 0; align-items: flex-end">{knob("GAIN", "+0.0 dB", 0.5, ACC, 40, bipolar=True)}{knob("DRY", "0 %", 0.0, ACC, 40, dim=True)}</div>
<div style="position: absolute; left: 372px; top: 128px">{toggle("Auto release", False)}</div><div style="position: absolute; right: 70px; top: 128px">{toggle("Auto gain", True)}</div>
<div style="position: absolute; left: 34px; top: 112px; display: flex; gap: 20px">{sl("KNEE", "6 dB", 0.3, "hard", "soft")}{sl("RANGE", "30 dB", 1.0, "0", "30")}</div>
<div style="position: absolute; left: 470px; top: 98px; display: none"></div>
</div>
<div style="position: absolute; left: {(DW - 28) / 2 - 50 + 14:.0f}px; top: {pnl_top + 146}px; z-index: 4">{tbtn(icon("chev", 10) + "SIDE CHAIN", h=20, pad=8)}</div>"""
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Oversampling", "Off"), "|", bb("Lookahead", "Off"), "|", bb("Hold", "0 ms"),
                       '<div style="flex: 1"></div>', bb("In", "0.0"), bb("Out", "0.0")])
    body = svg + meters + mlab + knee_tab + rng_chip + thr_lab + panel + top_bar("Compressor", "Default") + bbar
    return page("Compressor · Pro-C workflow", W, H, body)


BOARDS4 = {"Compressor-2.dc.html": board_comp}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS4.items():
        html = fn()
        open(os.path.join(OUT, n), "w").write(html)
        print(n, len(html))
