"""Bundle round (next three): Noise Gate (Pro-G workflow), DeEsser (Pro-DS workflow), Reverb (Pro-R workflow). Our drawing.
Usage: python3 gen4_bundle2.py <out_dir>"""
import math
import os
import random
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403

OUT = sys.argv[1]
TOP, BOT = 44, 34


def panel_box(top, h, inner, left=12, right=12, justify="space-between"):
    return (f'<div style="position: absolute; left: {left}px; right: {right}px; top: {top}px; height: {h}px; display: flex; align-items: center; justify-content: {justify}; gap: 12px; padding: 0 16px; box-sizing: border-box; '
            f'background: {GLASS}; border: 1px solid {GLASS_BD}; border-radius: 16px; box-shadow: inset 0 1px 0 rgba(255,255,255,0.06); z-index: 2">{inner}</div>')


def wave_history(W, y0, h, seed, n=320, gate=None, ess=None):
    """Waveform history (mirrored), with gated (closed) spans dimmed or de-essed spans tinted."""
    rnd = random.Random(seed)
    st = W / (n - 1)
    mid = y0 + h / 2
    s = []
    amps = []
    for i in range(n):
        phrase = (i % 60) < 42
        a = (0.15 + 0.75 * rnd.random() * (1 if phrase else 0.12)) * (1 - 0.4 * ((i % 60) / 60))
        amps.append(a)
    for i, a in enumerate(amps):
        x = i * st
        closed = gate and not ((i % 60) < 44)
        sib = ess and ((i % 60) in range(14, 20) or (i % 60) in range(33, 37))
        col = "#5b9bff" if not closed else "#3a4558"
        op = 0.85 if not closed else 0.35
        s.append(f'<line x1="{x:.1f}" y1="{mid - a * h / 2 * (0.6 if sib else 1):.1f}" x2="{x:.1f}" y2="{mid + a * h / 2 * (0.6 if sib else 1):.1f}" stroke="{col}" stroke-opacity="{op}" stroke-width="{st * 0.75:.2f}"/>')
        if sib:
            s.append(f'<line x1="{x:.1f}" y1="{mid - a * h / 2:.1f}" x2="{x:.1f}" y2="{mid - a * h / 2 * 0.6:.1f}" stroke="{RED}" stroke-opacity="0.75" stroke-width="{st * 0.75:.2f}"/>'
                     f'<line x1="{x:.1f}" y1="{mid + a * h / 2 * 0.6:.1f}" x2="{x:.1f}" y2="{mid + a * h / 2:.1f}" stroke="{RED}" stroke-opacity="0.75" stroke-width="{st * 0.75:.2f}"/>')
    return "".join(s)


def board_gate():
    W, H = 860, 500
    PH = 150
    DH = H - TOP - BOT - PH
    s = [defs_common(), f'<line x1="0" y1="{TOP + DH / 2}" x2="{W}" y2="{TOP + DH / 2}" stroke="{GRID2}"/>', wave_history(W, TOP + 10, DH - 20, 4, gate=True)]
    # open/closed lane at the bottom of the display
    for i in range(0, 320):
        if (i % 60) < 44:
            pass
    lane = "".join(f'<rect x="{(k * 60) * W / 319:.1f}" y="{TOP + DH - 8}" width="{44 * W / 319:.1f}" height="4" rx="2" fill="{OK}" fill-opacity="0.8"/>' for k in range(6))
    # transfer graph (expander/gate) in a square on the left
    kw = 200
    tx = []
    thr, rng = -40, -60
    for i in range(101):
        x = -80 + 80 * i / 100
        yv = x if x > thr else max(x + rng, thr + (x - thr) * 8)
        tx.append((kw * (x + 80) / 80, min(TOP + DH - 2, TOP + DH * (-yv / 80))))
    gx = (f'<rect x="0" y="{TOP}" width="{kw}" height="{DH}" fill="rgba(5,8,13,0.55)"/>{glow_curve(tx, w=2)}'
          f'<line x1="{kw * (thr + 80) / 80:.1f}" y1="{TOP}" x2="{kw * (thr + 80) / 80:.1f}" y2="{TOP + DH}" stroke="{ACC}" stroke-dasharray="4 4" stroke-opacity="0.7"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Gate waveform history and transfer curve" style="position: absolute; left: 0; top: 0">{"".join(s)}{lane}{gx}<rect width="{W}" height="{H}" fill="url(#vign)"/></svg>'
    lab = (f'<div style="position: absolute; left: {kw + 12}px; top: {TOP + DH - 30}px; font: 500 10.5px {SANS}; color: {LABEL}; z-index: 2"><span style="color: {OK}">▬</span> open · dimmed = closed</div>')
    pnl = panel_box(TOP + DH + 8, PH - 16,
                    f'{knob("THRESHOLD", "−40 dB", 0.5, ACC, 56, hover=True)}{knob("RATIO", "8 : 1", 0.6, ACC, 40)}{knob("RANGE", "−60 dB", 0.75, ACC, 40)}'
                    f'<div style="display: flex; flex-direction: column; align-items: center; gap: 6px">{dd("Classic", 100)}{cap("STYLE")}</div>'
                    f'{knob("ATTACK", "0.5 ms", 0.2, ACC, 38)}{knob("HOLD", "50 ms", 0.35, ACC, 38)}{knob("RELEASE", "120 ms", 0.45, ACC, 38)}'
                    f'<div style="display: flex; flex-direction: column; gap: 8px">{hslider("KNEE", "6 dB", 0.3, ACC, 110)}{hslider("LOOKAHEAD", "2 ms", 0.2, ACC, 110)}</div>'
                    f'<div style="display: flex; flex-direction: column; gap: 6px">{adv_btn()}{tbtn("Side chain")}</div>')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Mode", "Gate"), "|", bb("Channel", "Stereo linked"), "|", bb("Lookahead", "On", True), '<div style="flex: 1"></div>', bb("Out", "0.0 dB")])
    return page("Noise Gate · Pro-G workflow", W, H, svg + lab + pnl + top_bar("Noise Gate", "Drum tighten") + bbar)


def board_deess():
    W, H = 860, 500
    PH = 140
    DH = H - TOP - BOT - PH
    s = [defs_common(), f'<line x1="0" y1="{TOP + DH / 2 - 12}" x2="{W}" y2="{TOP + DH / 2 - 12}" stroke="{GRID2}"/>', wave_history(W, TOP + 10, DH - 60, 9, ess=True)]
    # band range strip (freq) at the bottom of the display
    sy = TOP + DH - 36
    s.append(f'<rect x="12" y="{sy}" width="{W - 24}" height="24" rx="8" fill="rgba(0,0,0,0.45)" stroke="rgba(255,255,255,0.08)"/>')
    for f, t in ((2000, "2k"), (4000, "4k"), (6000, "6k"), (8000, "8k"), (12000, "12k"), (16000, "16k")):
        x = 12 + (W - 24) * (math.log10(f) - math.log10(2000)) / (math.log10(20000) - math.log10(2000))
        s.append(f'<text x="{x:.1f}" y="{sy + 16}" text-anchor="middle" font-family="JetBrains Mono" font-size="9" fill="{SCALE}">{t}</text>')
    x0 = 12 + (W - 24) * (math.log10(6000) - math.log10(2000)) / 1
    x1 = 12 + (W - 24) * (math.log10(12000) - math.log10(2000)) / 1
    s.append(f'<rect x="{x0:.1f}" y="{sy + 2}" width="{x1 - x0:.1f}" height="20" rx="6" fill="{RED}" fill-opacity="0.25" stroke="{RED}" stroke-opacity="0.7"/>'
             f'<rect x="{x0 - 3:.1f}" y="{sy - 2}" width="6" height="28" rx="3" fill="#e9eef7"/><rect x="{x1 - 3:.1f}" y="{sy - 2}" width="6" height="28" rx="3" fill="#e9eef7"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="De-esser waveform with reduced sibilance in red" style="position: absolute; left: 0; top: 0">{"".join(s)}<rect width="{W}" height="{H}" fill="url(#vign)"/></svg>'
    lab = (f'<div style="position: absolute; left: 16px; top: {TOP + 10}px; font: 500 10.5px {SANS}; color: {LABEL}; z-index: 2"><span style="color: {RED}">▮</span> removed sibilance · detection band 6–12 kHz (drag the handles)</div>')
    pnl = panel_box(TOP + DH + 8, PH - 16,
                    f'{knob("THRESHOLD", "−28 dB", 0.45, RED, 56, hover=True)}{knob("RANGE", "−9 dB", 0.4, RED, 42)}'
                    f'<div style="display: flex; flex-direction: column; align-items: center; gap: 6px">{seg(["Single vocal", "Allround"], 0, small=True)}{cap("MODE")}</div>'
                    f'<div style="display: flex; flex-direction: column; align-items: center; gap: 6px">{seg(["Wide band", "Split band"], 1, small=True)}{cap("PROCESSING")}</div>'
                    f'{knob("STEREO LINK", "100 % mid", 1.0, ACC, 38)}{knob("LOOKAHEAD", "5 ms", 0.3, ACC, 38)}'
                    f'<div style="display: flex; flex-direction: column; gap: 6px">{tbtn("Audition", False)}{tbtn("Side chain")}</div>')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Oversampling", "Off"), "|", bb("Detection", "Internal"), '<div style="flex: 1"></div>', bb("GR", "−4.1 dB"), bb("Out", "0.0")])
    return page("DeEsser · Pro-DS workflow", W, H, svg + lab + pnl + top_bar("DeEsser", "Vocal · bright") + bbar)


def board_reverb():
    W, H = 900, 540
    KH = 130
    DY = TOP + KH + 10
    DH = H - BOT - DY - 34
    spec = spectrum(15, [(200, 8, 0.4), (1500, 6, 0.4), (6000, 4, 0.4)], base=-56, tilt=3)

    def yy(v):
        return DY + DH * (0.5 - v)
    s = [defs_common()]
    for f, t in ((50, "50"), (100, "100"), (200, "200"), (500, "500"), (1000, "1k"), (2000, "2k"), (5000, "5k"), (10000, "10k")):
        x = fx(f, 0, W)
        s.append(f'<line x1="{x:.1f}" y1="{DY}" x2="{x:.1f}" y2="{DY + DH}" stroke="{GRID}"/><text x="{x + 3:.1f}" y="{DY + DH - 6}" font-family="JetBrains Mono" font-size="9" fill="{SCALE}">{t}</text>')
    sp = [(fx(f, 0, W), DY + DH * (-v / 70)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(sp)}L{W} {DY + DH}L0 {DY + DH}Z" fill="url(#specfill)"/>')
    decay = [(fx(f, 0, W), yy(0.18 * math.exp(-((math.log10(f) - 2.3) ** 2) / 0.4) - 0.22 * max(0, math.log10(f) - 3.6))) for f in FREQS]
    post = [(fx(f, 0, W), yy(-0.08 - 0.25 * max(0, math.log10(f) - 3.9) - 0.2 * max(0, 2.0 - math.log10(f)))) for f in FREQS]
    s.append(glow_curve(decay, color="#9cc2ff", glow=ACC, w=2))
    s.append(glow_curve(post, color="#ffc48a", glow=BANDS[1], w=2))
    s.append(orb(fx(220, 0, W), yy(0.18), ACC, "D", True, r=7))
    s.append(orb(fx(9000, 0, W), yy(-0.08 - 0.25 * (math.log10(9000) - 3.9)), BANDS[1], "P", False, r=7))
    s.append(f'<rect width="{W}" height="{H}" fill="url(#vign)"/>')
    svg = f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Decay rate EQ and post EQ" style="position: absolute; left: 0; top: 0">{"".join(s)}</svg>'
    keys = "".join(f'<div style="flex: 1; height: 100%; background: {"#e9edf4" if k % 12 not in (1, 3, 6, 8, 10) else "#11161f"}; border-right: 1px solid rgba(0,0,0,0.25)"></div>' for k in range(88))
    piano = f'<div style="position: absolute; left: 0; right: 0; top: {DY + DH}px; height: 34px; display: flex; opacity: 0.55">{keys}</div>'
    legend = (f'<div style="position: absolute; right: 14px; top: {DY + 8}px; display: flex; gap: 12px; font: 500 10.5px {SANS}; z-index: 2"><span style="color: #9cc2ff">● Decay rate EQ (how long each band rings)</span><span style="color: #ffc48a">● Post EQ</span></div>')
    top = panel_box(TOP + 8, KH - 6,
                    f'{knob("PREDELAY", "12 ms", 0.25, ACC, 38)}'
                    f'<div style="display: flex; flex-direction: column; align-items: center; gap: 6px">{dd("Modern", 96)}{cap("CHARACTER")}</div>'
                    f'{knob("THICKNESS", "40 %", 0.4, ACC, 38)}{knob("DISTANCE", "55 %", 0.55, ACC, 42)}'
                    f'{knob("SPACE", "2.50 s", 0.6, ACC, 68, hover=True)}'
                    f'{knob("BRIGHTNESS", "+1.0", 0.55, ACC, 42, bipolar=True)}{knob("WIDTH", "120 %", 0.7, ACC, 38)}'
                    f'<div style="display: flex; flex-direction: column; align-items: center; gap: 6px">{knob("DUCKING", "0 dB", 0.0, ACC, 32, dim=True)}{toggle("Gate", False)}</div>'
                    f'{knob("MIX", "22 %", 0.22, ACC, 46)}')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Freeze", "Off"), "|", bb("Lock mix", "Off"), "|", bb("Stereo", "Wide"), '<div style="flex: 1"></div>', bb("Out", "0.0 dB")])
    return page("Reverb · Pro-R workflow", W, H, svg + piano + legend + top + top_bar("Reverb", "Vocal plate") + bbar)


BOARDS = {"NoiseGate-2.dc.html": board_gate, "DeEsser-2.dc.html": board_deess, "Reverb-2.dc.html": board_reverb}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS.items():
        open(os.path.join(OUT, n), "w").write(fn())
        print(n)
