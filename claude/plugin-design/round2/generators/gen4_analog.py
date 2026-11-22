"""Analog set faceplates: our own drawings in the layout of the classic hardware (no vendor artwork, names or logos).
FET 76 (1176), Opto 2A (LA-2A), Bus VCA (SSL bus), Classic VCA (dbx 160), Console 73 (1073), Graphic 560 (API 560), Tube EQP (EQP-1A).
Usage: python3 gen4_analog.py <out_dir>"""
import math
import os
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import page, uid, MONO, SANS

OUT = sys.argv[1]
PW = 1180            # faceplate width
EAR = 46             # rack ear width
CREAM = "#f1e6c8"
INK = "#e9edf3"


def defs():
    return ('<defs>'
            '<linearGradient id="brush" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0.10"/><stop offset="0.5" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity="0.22"/></linearGradient>'
            '<pattern id="hair" width="3" height="1" patternUnits="userSpaceOnUse"><rect width="3" height="1" fill="#fff" fill-opacity="0.03"/><rect y="0" width="1" height="1" fill="#000" fill-opacity="0.05"/></pattern>'
            '<radialGradient id="kb" cx="35%" cy="28%" r="80%"><stop offset="0" stop-color="#5a6270"/><stop offset="0.5" stop-color="#22262e"/><stop offset="1" stop-color="#0b0d11"/></radialGradient>'
            '<radialGradient id="kr" cx="35%" cy="28%" r="80%"><stop offset="0" stop-color="#ff8a7a"/><stop offset="0.5" stop-color="#c3362b"/><stop offset="1" stop-color="#5e1510"/></radialGradient>'
            '<radialGradient id="kgy" cx="35%" cy="28%" r="80%"><stop offset="0" stop-color="#dfe4ea"/><stop offset="0.55" stop-color="#9aa3ae"/><stop offset="1" stop-color="#4b525c"/></radialGradient>'
            '<radialGradient id="kbl" cx="35%" cy="28%" r="80%"><stop offset="0" stop-color="#8fb3d9"/><stop offset="0.55" stop-color="#3c6a9c"/><stop offset="1" stop-color="#16304d"/></radialGradient>'
            '<radialGradient id="vu" cx="50%" cy="100%" r="110%"><stop offset="0" stop-color="#fff6dc"/><stop offset="1" stop-color="#e6d6a6"/></radialGradient>'
            '<filter id="ds" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="3" stdDeviation="2.5" flood-color="#000" flood-opacity="0.55"/></filter>'
            '<filter id="glow" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="2.5"/></filter>'
            # brushed metal: long horizontal noise streaks
            '<filter id="fbrush" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="0.0025 0.75" numOctaves="3" seed="3"/>'
            '<feColorMatrix type="matrix" values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 0.55 -0.12"/></filter>'
            '<filter id="fbrushd" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="0.003 0.9" numOctaves="2" seed="9"/>'
            '<feColorMatrix type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 0.6 -0.15"/></filter>'
            # hammertone: lit bumpy texture
            '<filter id="fhammer" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="0.045" numOctaves="3" seed="5" result="n"/>'
            '<feDiffuseLighting in="n" surfaceScale="2.2" lighting-color="#fff" result="l"><feDistantLight azimuth="235" elevation="55"/></feDiffuseLighting>'
            '<feColorMatrix in="l" type="matrix" values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  -0.9 0 0 0 0.62"/></filter>'
            # fine paint grain
            '<filter id="fgrain" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves="1" seed="2"/>'
            '<feColorMatrix type="matrix" values="0 0 0 0 0.5  0 0 0 0 0.5  0 0 0 0 0.5  0 0 0 0.35 0"/></filter>'
            '<radialGradient id="vig" cx="50%" cy="45%" r="75%"><stop offset="0.6" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity="0.38"/></radialGradient>'
            '<linearGradient id="bevel" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0.28"/><stop offset="0.04" stop-color="#fff" stop-opacity="0"/><stop offset="0.95" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity="0.45"/></linearGradient>'
            '<radialGradient id="spec" cx="38%" cy="28%" r="45%"><stop offset="0" stop-color="#fff" stop-opacity="0.55"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>'
            '<radialGradient id="cap" cx="40%" cy="32%" r="75%"><stop offset="0" stop-color="#f4f6f9"/><stop offset="0.5" stop-color="#b9c0ca"/><stop offset="1" stop-color="#5d646e"/></radialGradient>'
            '<radialGradient id="screw" cx="38%" cy="30%" r="80%"><stop offset="0" stop-color="#eef1f5"/><stop offset="0.55" stop-color="#9aa1ab"/><stop offset="1" stop-color="#3c4148"/></radialGradient>'
            '<linearGradient id="chrome" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#6d737c"/><stop offset="0.35" stop-color="#f5f7fa"/><stop offset="0.6" stop-color="#aeb4bd"/><stop offset="1" stop-color="#4a4f57"/></linearGradient>'
            '<linearGradient id="bezelg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5a5f68"/><stop offset="0.5" stop-color="#1b1d21"/><stop offset="1" stop-color="#0a0b0d"/></linearGradient>'
            '<radialGradient id="backlight" cx="50%" cy="85%" r="80%"><stop offset="0" stop-color="#ffd58a" stop-opacity="0.55"/><stop offset="1" stop-color="#ffd58a" stop-opacity="0"/></radialGradient>'
            '<linearGradient id="glass" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0.42"/><stop offset="0.38" stop-color="#fff" stop-opacity="0.06"/><stop offset="0.39" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>'
            '<radialGradient id="chromeR" cx="40%" cy="30%" r="80%"><stop offset="0" stop-color="#ffffff"/><stop offset="0.35" stop-color="#cfd4db"/><stop offset="0.7" stop-color="#7d838c"/><stop offset="1" stop-color="#3a3e44"/></radialGradient>'
            '<radialGradient id="turned" cx="45%" cy="35%" r="70%"><stop offset="0" stop-color="#f6f7f9"/><stop offset="0.6" stop-color="#b3b9c2"/><stop offset="1" stop-color="#80868f"/></radialGradient>'
            '<linearGradient id="btnW" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fbfaf5"/><stop offset="1" stop-color="#cfcbbf"/></linearGradient>'
            '<linearGradient id="btnD" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3d4148"/><stop offset="1" stop-color="#1c1e22"/></linearGradient>'
            '<radialGradient id="kblk" cx="38%" cy="28%" r="85%"><stop offset="0" stop-color="#4a4d53"/><stop offset="0.45" stop-color="#17181b"/><stop offset="1" stop-color="#050506"/></radialGradient>'
            '</defs>')


TEX = {"FET 76": "brushd", "": "brush", "BUS VCA": "grain", "CLASSIC VCA": "brush", "CONSOLE 73": "grain",
       "GRAPHIC 560": "grain", "TUBE EQP": "hammer", "TUBE MEQ": "hammer"}


def screw(x, y, r=7):
    return (f'<circle cx="{x}" cy="{y + 1.2:.1f}" r="{r + 1}" fill="#000" fill-opacity="0.5"/>'
            f'<circle cx="{x}" cy="{y:.1f}" r="{r}" fill="url(#screw)"/>'
            f'<path d="M{x - r * 0.55:.1f} {y:.1f}h{r * 1.1:.1f}M{x:.1f} {y - r * 0.55:.1f}v{r * 1.1:.1f}" stroke="#2a2e34" stroke-width="1.6" stroke-linecap="round"/>'
            f'<path d="M{x - r * 0.55:.1f} {y + 0.8:.1f}h{r * 1.1:.1f}" stroke="#fff" stroke-opacity="0.35" stroke-width="0.6"/>')


def etxt(x, y, t, size, w, col, ls=1.0, anchor="start", op=1.0):
    """Engraved/printed text: a 0.8 px light or dark offset under the ink, like silkscreen on metal."""
    light = col.lower() in ("#e9edf3", "#eef1f5", "#ffffff") or col.lower().startswith("#e") or col.lower().startswith("#f")
    sh = "#000" if light else "#fff"
    return (f'<text x="{x}" y="{y + 0.8:.1f}" text-anchor="{anchor}" font-family="Inter" font-size="{size}" font-weight="{w}" letter-spacing="{ls}" fill="{sh}" fill-opacity="{0.45 if light else 0.35}">{t}</text>'
            f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-family="Inter" font-size="{size}" font-weight="{w}" letter-spacing="{ls}" fill="{col}" fill-opacity="{op}">{t}</text>')


def panel(h, col, label, model, sub, txt=INK, dark=True, tex=None):
    tex = tex or TEX.get(model, "grain")
    filt = {"brush": "fbrush", "brushd": "fbrushd", "hammer": "fhammer", "grain": "fgrain"}[tex]
    s = [f'<rect x="0" y="3" width="{PW}" height="{h}" rx="6" fill="#000" fill-opacity="0.6"/>',
         f'<rect x="0" y="0" width="{PW}" height="{h}" rx="6" fill="{col}"/>',
         f'<rect x="0" y="0" width="{PW}" height="{h}" rx="6" fill="#000" filter="url(#{filt})"/>',
         f'<rect x="0" y="0" width="{PW}" height="{h}" rx="6" fill="url(#brush)"/>',
         f'<rect x="0" y="0" width="{PW}" height="{h}" rx="6" fill="url(#vig)"/>',
         # rack ears: separate folded strips, slightly darker, with a crease
         f'<rect x="0" y="0" width="{EAR}" height="{h}" rx="6" fill="#000" fill-opacity="0.16"/><rect x="{PW - EAR}" y="0" width="{EAR}" height="{h}" rx="6" fill="#000" fill-opacity="0.16"/>',
         f'<line x1="{EAR}" y1="2" x2="{EAR}" y2="{h - 2}" stroke="#000" stroke-opacity="0.45"/><line x1="{EAR + 1}" y1="2" x2="{EAR + 1}" y2="{h - 2}" stroke="#fff" stroke-opacity="0.12"/>',
         f'<line x1="{PW - EAR}" y1="2" x2="{PW - EAR}" y2="{h - 2}" stroke="#000" stroke-opacity="0.45"/><line x1="{PW - EAR + 1}" y1="2" x2="{PW - EAR + 1}" y2="{h - 2}" stroke="#fff" stroke-opacity="0.12"/>',
         f'<rect x="0" y="0" width="{PW}" height="{h}" rx="6" fill="url(#bevel)"/>',
         f'<rect x="0.5" y="0.5" width="{PW - 1}" height="{h - 1}" rx="5.5" fill="none" stroke="#fff" stroke-opacity="0.18"/>']
    for x in (EAR / 2, PW - EAR / 2):
        for y in (h * 0.2, h * 0.8) if h > 120 else (h / 2,):
            s.append(f'<rect x="{x - 10}" y="{y - 6:.1f}" width="20" height="12" rx="6" fill="#000" fill-opacity="0.65"/>')
            s.append(screw(x, y, 6.5))
    if model:
        s.append(etxt(EAR + 18, 28, "PRO WAVE", 11, 700, txt, 2.5, op=0.9))
        s.append(etxt(EAR + 18, 50, model, 20, 800, txt, 1))
        s.append(etxt(EAR + 18, 66, sub, 9.5, 500, txt, 1.5, op=0.7))
    return "".join(s)


def lab(x, y, t, size=9, col=INK, anchor="middle", w=600, op=0.9):
    return etxt(x, y, t, size, w, col, 1.2, anchor, op)


def _lab_flat(x, y, t, size=9, col=INK, anchor="middle", w=600, op=0.9):
    return f'<text x="{x:.1f}" y="{y:.1f}" text-anchor="{anchor}" font-family="Inter" font-size="{size}" font-weight="{w}" letter-spacing="1.2" fill="{col}" fill-opacity="{op}">{t}</text>'


def knob(cx, cy, r, frac, kind="kb", scale=None, title=None, col=INK, pointer="#f4f4f4", style="round", sweep=300):
    a0 = -sweep / 2
    av = a0 + sweep * frac
    s = []
    if scale:
        n = len(scale)
        for i, t in enumerate(scale):
            a = math.radians(a0 + sweep * i / (n - 1))
            x0, y0 = cx + math.sin(a) * (r + 5), cy - math.cos(a) * (r + 5)
            x1, y1 = cx + math.sin(a) * (r + 10), cy - math.cos(a) * (r + 10)
            s.append(f'<line x1="{x0:.1f}" y1="{y0:.1f}" x2="{x1:.1f}" y2="{y1:.1f}" stroke="{col}" stroke-opacity="0.8" stroke-width="1.2"/>')
            if t != "":
                xt, yt = cx + math.sin(a) * (r + 19), cy - math.cos(a) * (r + 19) + 3
                s.append(f'<text x="{xt:.1f}" y="{yt:.1f}" text-anchor="middle" font-family="Inter" font-size="8" font-weight="600" fill="{col}" fill-opacity="0.85">{t}</text>')
    if title:
        s.append(lab(cx, cy + r + (34 if scale else 18), title, 9, col))
    ar = math.radians(av)
    if style == "chicken":
        # pointer-shaped knob (chicken head), our own outline
        L = r * 1.25
        tip = (cx + math.sin(ar) * L, cy - math.cos(ar) * L)
        back = (cx - math.sin(ar) * r * 0.75, cy + math.cos(ar) * r * 0.75)
        px, py = math.cos(ar), math.sin(ar)
        w = r * 0.55
        pts = [tip, (cx + px * w, cy + py * w), (back[0] + px * w * 0.8, back[1] + py * w * 0.8), (back[0] - px * w * 0.8, back[1] - py * w * 0.8), (cx - px * w, cy - py * w)]
        d = "M" + " L".join(f"{a:.1f} {b:.1f}" for a, b in pts) + "Z"
        s.append(f'<circle cx="{cx}" cy="{cy}" r="{r * 0.9:.1f}" fill="#000" fill-opacity="0.35" filter="url(#ds)"/>')
        s.append(f'<path d="{d}" fill="url(#{kind})" stroke="#000" stroke-opacity="0.5" filter="url(#ds)"/>')
        s.append(f'<line x1="{cx:.1f}" y1="{cy:.1f}" x2="{tip[0]:.1f}" y2="{tip[1]:.1f}" stroke="{pointer}" stroke-width="2" stroke-linecap="round"/>')
        s.append(f'<circle cx="{cx - r * 0.15:.1f}" cy="{cy - r * 0.2:.1f}" r="{r * 0.5:.1f}" fill="url(#spec)"/>')
        return "".join(s)
    # skirted round knob
    s.append(f'<circle cx="{cx + 1.5}" cy="{cy + 4}" r="{r + 3}" fill="#000" fill-opacity="0.55" filter="url(#ds)"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="url(#{kind})"/>')
    for k in range(40):
        a = math.radians(k * 9)
        s.append(f'<line x1="{cx + math.sin(a) * (r - 1):.1f}" y1="{cy - math.cos(a) * (r - 1):.1f}" x2="{cx + math.sin(a) * (r - r * 0.16):.1f}" y2="{cy - math.cos(a) * (r - r * 0.16):.1f}" stroke="#000" stroke-opacity="0.3"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{r * 0.78:.1f}" fill="url(#{kind})" stroke="#fff" stroke-opacity="0.15"/>')
    if kind == "kb" and r >= 18:
        s.append(f'<circle cx="{cx}" cy="{cy}" r="{r * 0.42:.1f}" fill="url(#cap)" stroke="#000" stroke-opacity="0.35"/>')
    s.append(f'<line x1="{cx + math.sin(ar) * r * 0.25:.1f}" y1="{cy - math.cos(ar) * r * 0.25:.1f}" x2="{cx + math.sin(ar) * (r - 3):.1f}" y2="{cy - math.cos(ar) * (r - 3):.1f}" stroke="#000" stroke-opacity="0.5" stroke-width="{max(2, r * 0.09) + 1.2:.1f}" stroke-linecap="round"/>')
    s.append(f'<line x1="{cx + math.sin(ar) * r * 0.25:.1f}" y1="{cy - math.cos(ar) * r * 0.25:.1f}" x2="{cx + math.sin(ar) * (r - 3):.1f}" y2="{cy - math.cos(ar) * (r - 3):.1f}" stroke="{pointer}" stroke-width="{max(2, r * 0.09):.1f}" stroke-linecap="round"/>')
    s.append(f'<ellipse cx="{cx - r * 0.18:.1f}" cy="{cy - r * 0.3:.1f}" rx="{r * 0.62:.1f}" ry="{r * 0.42:.1f}" fill="url(#spec)"/>')
    return "".join(s)


def ckob(cx, cy, r, frac, sweep=270, dots=11, scale=None, title=None, col=INK, face="#121317"):
    """Chrome knob on a black dial plate (1176-style): dial plate with printed ticks, knurled chrome skirt,
    polished cap with a turned (concentric) finish, engraved pointer line, soft contact shadow."""
    a0 = -sweep / 2
    av = a0 + sweep * frac
    s = []
    plate = r * 1.55
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{plate:.1f}" fill="{face}" stroke="#000" stroke-opacity="0.6"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{plate - 1:.1f}" fill="none" stroke="#fff" stroke-opacity="0.08"/>')
    for i in range(dots):
        a = math.radians(a0 + sweep * i / (dots - 1))
        x0, y0 = cx + math.sin(a) * (r + 4), cy - math.cos(a) * (r + 4)
        x1, y1 = cx + math.sin(a) * (r + (10 if i % 2 == 0 else 7)), cy - math.cos(a) * (r + (10 if i % 2 == 0 else 7))
        s.append(f'<line x1="{x0:.1f}" y1="{y0:.1f}" x2="{x1:.1f}" y2="{y1:.1f}" stroke="{col}" stroke-width="1.3" stroke-opacity="0.9"/>')
    if scale:
        n = len(scale)
        for i, t in enumerate(scale):
            a = math.radians(a0 + sweep * i / (n - 1))
            s.append(etxt(cx + math.sin(a) * (plate + 9), cy - math.cos(a) * (plate + 9) + 3, t, 8.5, 600, col, 0.3, "middle"))
    if title:
        s.append(lab(cx, cy + plate + 24, title, 9.5, col))
    s.append(f'<circle cx="{cx + 1.5}" cy="{cy + 4}" r="{r + 2}" fill="#000" fill-opacity="0.6" filter="url(#ds)"/>')
    # knurled chrome skirt
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="url(#chromeR)"/>')
    for k in range(60):
        a = math.radians(k * 6)
        s.append(f'<line x1="{cx + math.sin(a) * (r - 0.5):.1f}" y1="{cy - math.cos(a) * (r - 0.5):.1f}" x2="{cx + math.sin(a) * (r * 0.8):.1f}" y2="{cy - math.cos(a) * (r * 0.8):.1f}" stroke="#000" stroke-opacity="{0.28 if k % 2 else 0.12}" stroke-width="1"/>')
    # turned cap
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{r * 0.74:.1f}" fill="url(#turned)" stroke="#000" stroke-opacity="0.35"/>')
    for k in range(1, 5):
        s.append(f'<circle cx="{cx}" cy="{cy}" r="{r * 0.74 * k / 5:.1f}" fill="none" stroke="#fff" stroke-opacity="0.12"/>')
    ar = math.radians(av)
    s.append(f'<line x1="{cx + math.sin(ar) * r * 0.15:.1f}" y1="{cy - math.cos(ar) * r * 0.15:.1f}" x2="{cx + math.sin(ar) * r * 0.95:.1f}" y2="{cy - math.cos(ar) * r * 0.95:.1f}" stroke="#111" stroke-width="{max(2, r * 0.08):.1f}" stroke-linecap="round"/>')
    s.append(f'<ellipse cx="{cx - r * 0.2:.1f}" cy="{cy - r * 0.35:.1f}" rx="{r * 0.55:.1f}" ry="{r * 0.3:.1f}" fill="url(#spec)"/>')
    return "".join(s)


def lamp(x, y, col="#ff2a1a", r=8):
    """Jewel pilot lamp: chrome bezel ring, faceted lens with glow and a highlight."""
    return (f'<circle cx="{x}" cy="{y}" r="{r + 14}" fill="{col}" fill-opacity="0.18" filter="url(#glow)"/>'
            f'<circle cx="{x + 1}" cy="{y + 2}" r="{r + 4}" fill="#000" fill-opacity="0.55"/>'
            f'<circle cx="{x}" cy="{y}" r="{r + 3.5}" fill="url(#chromeR)"/>'
            f'<circle cx="{x}" cy="{y}" r="{r}" fill="{col}"/>'
            + "".join(f'<path d="M{x} {y} L{x + r * math.cos(math.radians(a)):.1f} {y + r * math.sin(math.radians(a)):.1f}" stroke="#fff" stroke-opacity="0.15"/>' for a in range(0, 360, 45))
            + f'<circle cx="{x}" cy="{y}" r="{r * 0.55:.1f}" fill="#ffd2b0" fill-opacity="0.65" filter="url(#glow)"/>'
            f'<ellipse cx="{x - r * 0.3:.1f}" cy="{y - r * 0.4:.1f}" rx="{r * 0.4:.1f}" ry="{r * 0.25:.1f}" fill="#fff" fill-opacity="0.8"/>')


def vbtn(x, y, t, on=False, w=40, h=28):
    """1176-style square push button: white plastic when in, dark grey when out; lit sliver when engaged."""
    body = "url(#btnW)" if on else "url(#btnD)"
    return (f'<rect x="{x - 1}" y="{y + 2}" width="{w + 2}" height="{h + 1}" rx="3" fill="#000" fill-opacity="0.6"/>'
            f'<rect x="{x}" y="{y + (1.5 if on else 0)}" width="{w}" height="{h}" rx="3" fill="{body}" stroke="#000" stroke-opacity="0.6"/>'
            f'<rect x="{x + 2}" y="{y + (3 if on else 1.5)}" width="{w - 4}" height="3" rx="1.5" fill="#fff" fill-opacity="{0.55 if on else 0.12}"/>'
            f'<text x="{x + w / 2}" y="{y + h / 2 + 4.5 + (1.5 if on else 0)}" text-anchor="middle" font-family="Inter" font-size="11" font-weight="700" fill="{"#1a1a1a" if on else "#c9ced6"}">{t}</text>')


def vu(x, y, w, h, needle=0.55, label="VU", red_from=0.72):
    cx, cy = x + w / 2, y + h * 1.05
    R = h * 0.92
    s = [f'<rect x="{x - 9}" y="{y - 6}" width="{w + 18}" height="{h + 18}" rx="9" fill="#000" fill-opacity="0.55" filter="url(#ds)"/>',
         f'<rect x="{x - 9}" y="{y - 9}" width="{w + 18}" height="{h + 18}" rx="9" fill="url(#bezelg)"/>',
         f'<rect x="{x - 2}" y="{y - 2}" width="{w + 4}" height="{h + 4}" rx="5" fill="#000"/>',
         f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4" fill="url(#vu)"/>',
         f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4" fill="url(#backlight)"/>']
    marks = [-20, -10, -7, -5, -3, -2, -1, 0, 1, 2, 3]
    for i, m in enumerate(marks):
        f = i / (len(marks) - 1)
        a = math.radians(-50 + 100 * f)
        x0, y0 = cx + math.sin(a) * R * 0.78, cy - math.cos(a) * R * 0.78
        x1, y1 = cx + math.sin(a) * R * 0.88, cy - math.cos(a) * R * 0.88
        red = f >= red_from
        s.append(f'<line x1="{x0:.1f}" y1="{y0:.1f}" x2="{x1:.1f}" y2="{y1:.1f}" stroke="{"#c0281c" if red else "#222"}" stroke-width="1.3"/>')
        xt, yt = cx + math.sin(a) * R * 0.98, cy - math.cos(a) * R * 0.98 + 3
        s.append(f'<text x="{xt:.1f}" y="{yt:.1f}" text-anchor="middle" font-family="Inter" font-size="8" font-weight="600" fill="{"#c0281c" if red else "#222"}">{abs(m) if m else 0}</text>')
    a0, a1 = math.radians(-50 + 100 * red_from), math.radians(50)
    s.append(f'<path d="M{cx + math.sin(a0) * R * 0.86:.1f} {cy - math.cos(a0) * R * 0.86:.1f} A{R * 0.86:.1f} {R * 0.86:.1f} 0 0 1 {cx + math.sin(a1) * R * 0.86:.1f} {cy - math.cos(a1) * R * 0.86:.1f}" fill="none" stroke="#c0281c" stroke-width="3"/>')
    s.append(f'<text x="{cx:.1f}" y="{y + h * 0.72:.1f}" text-anchor="middle" font-family="Inter" font-size="11" font-weight="700" fill="#222">{label}</text>')
    an = math.radians(-50 + 100 * needle)
    s.append(f'<clipPath id="vc{int(x)}{int(y)}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4"/></clipPath>')
    s.append(f'<line x1="{cx:.1f}" y1="{cy:.1f}" x2="{cx + math.sin(an) * R * 0.95:.1f}" y2="{cy - math.cos(an) * R * 0.95:.1f}" stroke="#111" stroke-width="1.4" clip-path="url(#vc{int(x)}{int(y)})"/>')
    s.append(f'<circle cx="{cx:.1f}" cy="{y + h - 4:.1f}" r="6" fill="#1b1d21"/>')
    s.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4" fill="url(#glass)"/>')
    s.append(f'<rect x="{x + 0.5}" y="{y + 0.5}" width="{w - 1}" height="{h - 1}" rx="4" fill="none" stroke="#000" stroke-opacity="0.35" stroke-width="3"/>')
    return "".join(s)


def toggle(x, y, up=True, top="", bot="", col=INK):
    hexp = " ".join(f"{x + 10 * math.cos(math.radians(a)):.1f},{y + 10 * math.sin(math.radians(a)):.1f}" for a in range(0, 360, 60))
    s = [f'<circle cx="{x + 1}" cy="{y + 2}" r="11" fill="#000" fill-opacity="0.5"/>', f'<polygon points="{hexp}" fill="url(#screw)" stroke="#000" stroke-opacity="0.4"/>', f'<circle cx="{x}" cy="{y}" r="5.5" fill="url(#cap)"/>']
    ty = y - 16 if up else y + 16
    y0, hh = (ty, 16) if up else (y, 16)
    s.append(f'<rect x="{x - 2.8}" y="{y0 - 2}" width="5.6" height="{hh + 4}" rx="2.8" fill="url(#chrome)" stroke="#000" stroke-opacity="0.45"/>'
             f'<circle cx="{x}" cy="{ty}" r="4.2" fill="url(#cap)" stroke="#000" stroke-opacity="0.45"/>')
    if top:
        s.append(lab(x, y - 24, top, 8, col))
    if bot:
        s.append(lab(x, y + 32, bot, 8, col))
    return "".join(s)


def pbtn(x, y, t, on=False, w=34, h=24, col="#e9edf3", lit="#ff5a3c"):
    return (f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="3" fill="{"#f6f2e8" if on else "#2c3038"}" stroke="#000" stroke-opacity="0.5" filter="url(#ds)"/>'
            + (f'<rect x="{x + w / 2 - 5}" y="{y + 4}" width="10" height="3" rx="1.5" fill="{lit}"/><rect x="{x + w / 2 - 5}" y="{y + 4}" width="10" height="3" rx="1.5" fill="{lit}" filter="url(#glow)"/>' if on else "")
            + f'<text x="{x + w / 2}" y="{y + h - 6}" text-anchor="middle" font-family="Inter" font-size="9" font-weight="700" fill="{"#222" if on else col}">{t}</text>')


def led(x, y, col="#ff3b2f", on=True):
    return (f'<circle cx="{x}" cy="{y}" r="4" fill="{col if on else "#3a2020"}"/>' + (f'<circle cx="{x}" cy="{y}" r="5" fill="{col}" filter="url(#glow)" opacity="0.8"/>' if on else ""))


# ---------------------------------------------------------------- the seven units
def fet76():
    h = 230
    s = [panel(h, "#141518", "", "FET 76", "1176 LAYOUT")]
    s.append(ckob(320, 132, 34, 0.55, scale=["∞", "48", "36", "30", "24", "18", "12", "6", "0"], title="INPUT"))
    s.append(ckob(470, 132, 34, 0.45, scale=["∞", "48", "36", "30", "24", "18", "12", "6", "0"], title="OUTPUT"))
    s.append(ckob(590, 80, 17, 0.62, dots=7, scale=["1", "", "", "", "", "", "7"], title=None))
    s.append(lab(590, 122, "ATTACK", 8.5))
    s.append(ckob(590, 168, 17, 0.35, dots=7, scale=["1", "", "", "", "", "", "7"], title=None))
    s.append(lab(590, 210, "RELEASE", 8.5))
    # ratio buttons: vertical column, 20 at the top (as on the hardware)
    s.append(lab(690, 34, "RATIO", 9))
    for i, r in enumerate(("20", "12", "8", "4")):
        s.append(vbtn(670, 44 + i * 40, r, r == "4"))
    s.append(vu(760, 48, 240, 128, 0.42, "GAIN REDUCTION"))
    s.append(lab(1050, 34, "METER", 9))
    for i, r in enumerate(("GR", "+8", "+4", "OFF")):
        s.append(vbtn(1030, 44 + i * 40, r, r == "GR"))
    s.append(toggle(EAR + 80, 160, True, "ON", "OFF"))
    s.append(lamp(EAR + 80, 105, "#ff3a20", 7))
    # silver name plate under the meter
    s.append(f'<rect x="800" y="192" width="160" height="22" rx="3" fill="url(#chrome)" stroke="#000" stroke-opacity="0.5"/>'
             f'<text x="880" y="207.5" text-anchor="middle" font-family="Inter" font-size="10" font-weight="800" letter-spacing="2" fill="#1b1d21">PEAK LIMITER</text>')
    return h, s


def opto2a():
    h = 250
    D = "#2a1f1f"
    MAR = "#8a1c1c"
    s = [panel(h, "#c3c6ca", "", "", "", D)]
    # maroon script name with two swoosh rules (LA-2A-style screen print, our own lettering)
    s.append(f'<text x="{EAR + 30}" y="66" font-family="DejaVu Serif, Georgia, serif" font-style="italic" font-size="34" font-weight="700" fill="{MAR}">Opto 2A</text>')
    s.append(f'<path d="M{EAR + 28} 78 H{EAR + 190} l26 -34 H{EAR + 420}" fill="none" stroke="{MAR}" stroke-width="2.2"/>'
             f'<path d="M{EAR + 28} 84 H{EAR + 196} l26 -34 H{EAR + 420}" fill="none" stroke="{MAR}" stroke-width="2.2"/>')
    s.append(etxt(EAR + 232, 40, "LEVELING  AMPLIFIER", 12, 700, MAR, 2.2))
    s.append(etxt(EAR + 440, 48, "PRO WAVE · MODEL PW-2A", 9, 600, D, 1.6, op=0.8))
    s.append(knob(330, 160, 40, 0.45, "kblk", [str(v) for v in range(0, 101, 10)], "GAIN", D))
    s.append(vu(470, 96, 250, 130, 0.6, "VU"))
    s.append(knob(870, 160, 40, 0.55, "kblk", [str(v) for v in range(0, 101, 10)], "PEAK REDUCTION", D))
    s.append(toggle(EAR + 70, 165, True, "LIMIT", "COMP", D))
    s.append(knob(1010, 80, 16, 0.25, "kblk", ["GAIN RED", "+10", "+4"], None, D, style="chicken", sweep=120))
    s.append(lab(1010, 120, "METER", 8.5, D))
    s.append(lamp(1010, 160, "#ff2a1a", 8))
    s.append(toggle(1010, 205, True, "", "", D))
    s.append(lab(1048, 209, "POWER", 8.5, D, "start"))
    s.append(f'<circle cx="{EAR + 160}" cy="212" r="7" fill="#000" fill-opacity="0.75"/><circle cx="{EAR + 160}" cy="212" r="4" fill="url(#screw)"/>')
    s.append(lab(EAR + 160, 236, "R37", 7.5, D))
    return h, s


def busvca():
    h = 180
    s = [panel(h, "#3a3f46", "", "BUS VCA", "SSL BUS LAYOUT")]
    s.append(ckob(310, 92, 22, 0.6, sweep=270, dots=9, scale=["−20", "+20"][:0] or None, title="THRESHOLD"))
    s.append(knob(410, 95, 20, 0.33, "kr", ["2", "4", "10"], "RATIO", sweep=120, style="chicken"))
    s.append(knob(500, 95, 20, 0.4, "kbl", [".1", ".3", "1", "3", "10", "30"], "ATTACK", sweep=200, style="chicken"))
    s.append(knob(590, 95, 20, 0.8, "kbl", [".1", ".3", ".6", "1.2", "A"], "RELEASE", sweep=200, style="chicken"))
    s.append(ckob(690, 92, 22, 0.3, sweep=270, dots=9, title="MAKE-UP"))
    s.append(vu(790, 36, 200, 112, 0.25, "COMP"))
    s.append(pbtn(1040, 60, "IN", True, 44, 30, lit="#ffcc33"))
    s.append(pbtn(1040, 110, "SC HPF", False, 44, 30))
    return h, s


def classicvca():
    h = 150
    s = [panel(h, "#d6d9dd", "", "CLASSIC VCA", "VCA COMPRESSOR · DBX 160 LAYOUT", "#1d2126")]
    D = "#1d2126"
    s.append(knob(330, 78, 24, 0.55, "kblk", ["", "", "", "", "", "", ""], "THRESHOLD", D))
    s.append(knob(440, 78, 24, 0.4, "kblk", ["1", "", "", "", "", "", "∞"], "COMPRESSION", D))
    s.append(knob(550, 78, 24, 0.5, "kblk", ["−20", "", "", "0", "", "", "+20"], "OUTPUT GAIN", D))
    # LED ladder + mode buttons
    for i in range(12):
        on = i < 5
        c = "#2fd36b" if i < 8 else ("#ffbf2f" if i < 10 else "#ff3b2f")
        s.append(f'<rect x="{660 + i * 26}" y="56" width="20" height="10" rx="2" fill="{c if on else "#20242a"}"/>')
        if on:
            s.append(f'<rect x="{660 + i * 26}" y="56" width="20" height="10" rx="2" fill="{c}" filter="url(#glow)" opacity="0.7"/>')
    s.append(lab(660, 48, "BELOW", 8, D, "start") + lab(816, 48, "THRESHOLD", 8, D) + lab(970, 48, "ABOVE", 8, D, "end"))
    for i, t in enumerate(("IN", "OUT", "GR")):
        s.append(pbtn(660 + i * 46, 86, t, i == 2, 40, 24))
    s.append(pbtn(860, 86, "OVEREASY", False, 76, 24))
    s.append(pbtn(950, 86, "STEREO", True, 60, 24, lit="#2fd36b"))
    return h, s


def console73():
    h = 300
    col = "#6f8ea6"
    s = [panel(h, col, "", "CONSOLE 73", "MIC PRE + 3-BAND EQ · 1073 LAYOUT")]
    s.append(knob(330, 150, 40, 0.55, "kr", ["−80", "", "", "", "", "", "", "−20", "+10", "", "", "+80"], "MIC / LINE", sweep=300))
    s.append(knob(330, 245, 14, 0.5, "kgy", None, "OUTPUT", sweep=270))
    s.append(knob(500, 90, 22, 0.6, "kbl", ["−16", "", "", "0", "", "", "+16"], "HIGH 12 kHz", sweep=270))
    # mid: freq selector + gain (concentric represented side by side)
    s.append(knob(640, 150, 30, 0.4, "kgy", [".36", ".7", "1.6", "3.2", "4.8", "7.2"], "MID FREQ kHz", sweep=200, style="chicken"))
    s.append(knob(640, 150, 13, 0.6, "kr", None, None))
    s.append(lab(640, 232, "MID GAIN (INNER)", 8))
    s.append(knob(800, 150, 30, 0.33, "kgy", ["OFF", "35", "60", "110", "220"], "LOW FREQ Hz", sweep=200, style="chicken"))
    s.append(knob(800, 150, 13, 0.55, "kbl", None, None))
    s.append(lab(800, 232, "LOW GAIN (INNER)", 8))
    s.append(knob(950, 110, 22, 0.25, "kb", ["OFF", "50", "80", "160", "300"], "HIGH PASS Hz", sweep=200, style="chicken"))
    s.append(toggle(940, 230, True, "EQ", ""))
    s.append(toggle(1010, 230, False, "PHASE", ""))
    s.append(led(975, 195, "#ff4a2a"))
    s.append(toggle(EAR + 80, 230, True, "48V", ""))
    return h, s


def graphic560():
    h = 280
    s = [panel(h, "#17191d", "", "GRAPHIC 560", "10-BAND GRAPHIC EQ · API 560 LAYOUT")]
    bands = ["31", "63", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"]
    vals = [0.6, 0.55, 0.5, 0.42, 0.5, 0.5, 0.58, 0.66, 0.6, 0.55]
    x0 = 320
    for i, (b, v) in enumerate(zip(bands, vals)):
        x = x0 + i * 68
        s.append(f'<rect x="{x - 3}" y="80" width="6" height="150" rx="3" fill="#000" stroke="#fff" stroke-opacity="0.08"/>')
        for k in range(7):
            yy = 80 + 150 * k / 6
            s.append(f'<line x1="{x - 16}" y1="{yy:.1f}" x2="{x - 9}" y2="{yy:.1f}" stroke="{INK}" stroke-opacity="0.5"/>')
        y = 80 + 150 * (1 - v)
        s.append(f'<rect x="{x - 15}" y="{y - 10:.1f}" width="30" height="20" rx="3" fill="#2d3138" stroke="#000" filter="url(#ds)"/>'
                 f'<line x1="{x - 12}" y1="{y:.1f}" x2="{x + 12}" y2="{y:.1f}" stroke="#ff9a3c" stroke-width="2"/>')
        s.append(lab(x, 252, b, 9))
    for t, yy in (("+12", 84), ("0", 158), ("−12", 233)):
        s.append(lab(x0 - 30, yy, t, 8, INK, "end"))
    s.append(pbtn(1040, 110, "IN", True, 50, 30, lit="#2fd36b"))
    return h, s


def pultec_panel(h, title, sub):
    W_ = "#f3efe6"
    s = [panel(h, "#5d7686", "", "", "", W_, tex="hammer")]
    # chrome name plate centred at the top, screen-printed serif caps
    s.append(f'<rect x="{PW / 2 - 170}" y="14" width="340" height="40" rx="4" fill="url(#chrome)" stroke="#000" stroke-opacity="0.5"/>'
             f'<rect x="{PW / 2 - 166}" y="18" width="332" height="32" rx="3" fill="none" stroke="#000" stroke-opacity="0.25"/>'
             f'<text x="{PW / 2}" y="34" text-anchor="middle" font-family="DejaVu Serif, Georgia, serif" font-size="15" font-weight="700" letter-spacing="3" fill="#1b1d21">{title}</text>'
             f'<text x="{PW / 2}" y="46" text-anchor="middle" font-family="DejaVu Serif, Georgia, serif" font-size="8.5" letter-spacing="2" fill="#2a2d33">PRO WAVE · {sub}</text>')
    return s


def pk(cx, cy, r, frac, scale, title, sweep=300):
    """Pultec-style black skirted knob with a white pointer line and serif white legends."""
    W_ = "#f3efe6"
    out = knob(cx, cy, r, frac, "kblk", scale, None, W_, "#f3efe6", sweep=sweep)
    out += etxt(cx, cy + r + 36, title, 9.5, 700, W_, 1.6, "middle")
    return out


def tubeeqp():
    h = 300
    s = pultec_panel(h, "PROGRAM EQUALIZER", "MODEL PW-EQP")
    s.append(pk(300, 128, 28, 0.5, [str(v) for v in range(0, 11)], "BOOST"))
    s.append(pk(410, 128, 28, 0.3, [str(v) for v in range(0, 11)], "ATTEN"))
    s.append(pk(355, 238, 18, 0.5, ["20", "30", "60", "100"], "LOW FREQUENCY  CPS", sweep=150))
    s.append(pk(560, 128, 28, 0.45, [str(v) for v in range(0, 11)], "BOOST"))
    s.append(pk(670, 128, 28, 0.5, ["SHARP", "", "", "", "", "", "", "", "", "", "BROAD"], "BANDWIDTH"))
    s.append(pk(615, 238, 18, 0.5, ["3", "4", "5", "8", "10", "12", "16"], "HIGH FREQUENCY  KCS", sweep=240))
    s.append(pk(840, 128, 28, 0.2, [str(v) for v in range(0, 11)], "ATTEN"))
    s.append(pk(840, 238, 18, 0.5, ["5", "10", "20"], "ATTEN SEL  KCS", sweep=120))
    s.append(f'<line x1="480" y1="84" x2="480" y2="286" stroke="#000" stroke-opacity="0.25"/><line x1="481" y1="84" x2="481" y2="286" stroke="#fff" stroke-opacity="0.12"/>'
             f'<line x1="760" y1="84" x2="760" y2="286" stroke="#000" stroke-opacity="0.25"/><line x1="761" y1="84" x2="761" y2="286" stroke="#fff" stroke-opacity="0.12"/>')
    s.append(etxt(355, 76, "LOW FREQUENCY", 10, 700, "#f3efe6", 2, "middle"))
    s.append(etxt(615, 76, "HIGH FREQUENCY", 10, 700, "#f3efe6", 2, "middle"))
    s.append(etxt(840, 76, "ATTENUATION", 10, 700, "#f3efe6", 2, "middle"))
    s.append(lamp(1010, 120, "#ff2a1a", 9))
    s.append(toggle(1010, 200, True, "IN", "OUT", "#f3efe6"))
    return h, s


def tubemeq():
    h = 240
    s = pultec_panel(h, "MID-RANGE EQUALIZER", "MODEL PW-MEQ")
    s.append(pk(300, 130, 18, 0.5, ["0.2", "0.3", "0.5", "0.7", "1.0"], "PEAK  KC", sweep=200))
    s.append(pk(410, 130, 28, 0.4, [str(v) for v in range(0, 11)], "PEAK"))
    s.append(pk(560, 130, 18, 0.45, ["0.2", "0.3", "0.5", "0.7", "1", "1.5", "2", "3", "4", "5", "7"], "DIP  KC", sweep=280))
    s.append(pk(670, 130, 28, 0.3, [str(v) for v in range(0, 11)], "DIP"))
    s.append(pk(800, 130, 18, 0.5, ["1.5", "2", "3", "4", "5"], "PEAK  KC", sweep=200))
    s.append(pk(910, 130, 28, 0.35, [str(v) for v in range(0, 11)], "PEAK"))
    s.append(etxt(355, 82, "LOW PEAK", 10, 700, "#f3efe6", 2, "middle"))
    s.append(etxt(615, 82, "MID DIP", 10, 700, "#f3efe6", 2, "middle"))
    s.append(etxt(855, 82, "HIGH PEAK", 10, 700, "#f3efe6", 2, "middle"))
    s.append(lamp(1040, 110, "#ff2a1a", 9))
    s.append(toggle(1040, 175, True, "IN", "OUT", "#f3efe6"))
    return h, s


DRAWER_H = 104


def drawer(y0, items, note="ADVANCED · LOGIC-MATCHED CONTROLS (one-to-one with the Logic plug-in this unit loads from)"):
    """Fold-down Advanced drawer under a faceplate: every control the matching Logic plug-in has,
    in the same hardware language (small black knobs, push buttons). Greyed = present in Logic but hidden for this circuit there too."""
    s = [f'<rect x="{EAR + 6}" y="{y0}" width="{PW - 2 * EAR - 12}" height="{DRAWER_H}" rx="6" fill="#0c0d10"/>',
         f'<rect x="{EAR + 6}" y="{y0}" width="{PW - 2 * EAR - 12}" height="{DRAWER_H}" rx="6" fill="#000" filter="url(#fgrain)"/>',
         f'<rect x="{EAR + 6}" y="{y0}" width="{PW - 2 * EAR - 12}" height="8" fill="#000" fill-opacity="0.6"/>',
         f'<rect x="{EAR + 6.5}" y="{y0 + 0.5}" width="{PW - 2 * EAR - 13}" height="{DRAWER_H - 1}" rx="6" fill="none" stroke="#fff" stroke-opacity="0.08"/>',
         etxt(EAR + 20, y0 + 22, note, 8, 700, "#9aa2ae", 1.4)]
    x = EAR + 34
    cy = y0 + 58
    for it in items:
        kind = it[0]
        dim = it[-1] == "dim"
        op = 0.35 if dim else 1
        if kind == "k":
            _, label, frac = it[:3]
            s.append(f'<g opacity="{op}">' + knob(x + 14, cy - 4, 12, frac, "kblk", None, None, INK, "#f4f4f4", sweep=270) + etxt(x + 14, cy + 30, label, 7.5, 700, "#c9ced6", 0.8, "middle") + '</g>')
            x += 62
        elif kind == "b":
            _, label, opts, lit = it[:4]
            w = max(34, max(len(o) for o in opts) * 7 + 12)
            s.append(f'<g opacity="{op}">')
            for i, o in enumerate(opts):
                bx = x + i * (w + 3)
                on = i == lit
                s.append(f'<rect x="{bx}" y="{cy - 14}" width="{w}" height="20" rx="3" fill="{"url(#btnW)" if on else "url(#btnD)"}" stroke="#000" stroke-opacity="0.6"/>'
                         f'<text x="{bx + w / 2}" y="{cy}" text-anchor="middle" font-family="Inter" font-size="8.5" font-weight="700" fill="{"#1a1a1a" if on else "#c9ced6"}">{o}</text>')
            tw = len(opts) * (w + 3) - 3
            s.append(etxt(x + tw / 2, cy + 30, label, 7.5, 700, "#c9ced6", 0.8, "middle") + '</g>')
            x += tw + 18
        elif kind == "sep":
            s.append(f'<line x1="{x}" y1="{y0 + 32}" x2="{x}" y2="{y0 + DRAWER_H - 10}" stroke="#fff" stroke-opacity="0.1"/>')
            s.append(etxt(x + 8, y0 + 40, it[1], 7.5, 800, "#7c889c", 1.2))
            x += 14
    return "".join(s)


COMP_ITEMS = [("k", "INPUT", 0.5), ("k", "THRESHOLD", 0.6), ("k", "RATIO", 0.35), ("k", "KNEE", 0.2), ("k", "ATTACK", 0.3), ("k", "RELEASE", 0.45),
              ("b", "AUTO REL", ["AUTO"], 0), ("k", "MAKE UP", 0.4), ("b", "AUTO GAIN", ["OFF", "0", "−12"], 2),
              ("sep", "OUTPUT"), ("b", "LIMITER", ["ON"], -1), ("k", "LIM THR", 0.9), ("b", "DISTORTION", ["OFF", "SOFT", "HARD", "CLIP"], 0), ("k", "MIX", 1.0), ("k", "OUTPUT", 0.5)]
SC_ITEMS = [("sep", "SIDE CHAIN"), ("b", "DETECT", ["MAX", "SUM"], 0), ("b", "FILTER", ["OFF", "LISTEN", "ON"], 0), ("b", "MODE", ["LP", "BP", "HP", "PAR", "HS"], 2),
            ("k", "FREQ", 0.3), ("k", "Q", 0.4), ("k", "GAIN", 0.5), ("b", "SOURCE", ["INT", "EXT"], 0)]
EQ_OUT = [("sep", "OUTPUT"), ("k", "DRIVE", 0.45), ("b", "MODEL", ["SILKY", "PUNCHY", "SMOOTH"], 0), ("b", "PHASE", ["NATURAL", "LINEAR"], 0), ("k", "VOLUME", 0.5)]


def with_drawers(unit_fn, rows):
    """Append one or two drawer rows under a unit's faceplate."""
    def f():
        h, parts = unit_fn()
        y = h + 8
        for r in rows:
            parts.append(drawer(y, r))
            y += DRAWER_H + 8
        return y, parts
    return f


CV_ITEMS = [it if it[1] not in ("KNEE", "ATTACK", "RELEASE", "AUTO REL") else it + ("dim",) for it in COMP_ITEMS]
UNITS = [("FET 76", "Logic Compressor · Vintage FET", with_drawers(fet76, [COMP_ITEMS, SC_ITEMS])),
         ("Opto 2A", "Logic Compressor · Vintage Opto", with_drawers(opto2a, [COMP_ITEMS, SC_ITEMS])),
         ("Bus VCA", "Logic Compressor · Vintage VCA", with_drawers(busvca, [COMP_ITEMS, SC_ITEMS])),
         ("Classic VCA", "Logic Compressor · Classic VCA (Knee/Attack/Release greyed: Logic hides them for this circuit)", with_drawers(classicvca, [CV_ITEMS, SC_ITEMS])),
         ("Console 73", "Logic Vintage Console EQ", with_drawers(console73, [[("b", "EQ", ["IN"], 0), ("b", "LOW CUT", ["ON"], 0), ("b", "LOW", ["ON"], 0), ("b", "LOW SHAPE", ["SHELF", "PEAK"], 0),
                                                                              ("b", "MID", ["ON"], 0), ("b", "HIGH", ["ON"], 0), ("b", "HIGH SHAPE", ["SHELF", "PEAK"], 0)] + EQ_OUT])),
         ("Graphic 560", "Logic Vintage Graphic EQ", with_drawers(graphic560, [[("b", "EQ", ["IN"], 0), ("k", "TUNE", 0.5)] + EQ_OUT])),
         ("Tube EQP", "Logic Vintage Tube EQ · upper section", with_drawers(tubeeqp, [[("b", "EQP", ["IN"], 0), ("b", "MEQ", ["IN"], 0)] + EQ_OUT])),
         ("Tube MEQ", "Logic Vintage Tube EQ · lower (mid-range) section (shares the Tube EQP output stage)", tubemeq)]


def board():
    blocks = []
    y = 70
    for name, logic, fn in UNITS:
        h, parts = fn()
        blocks.append(f'<div style="position: absolute; left: 40px; top: {y}px; font: 600 12px {SANS}; color: #eef2f8">{name}'
                      f'<span style="font: 500 11px {SANS}; color: #97a3b8; margin-left: 10px">loads from: {logic}</span></div>')
        blocks.append(f'<svg width="{PW}" height="{h}" viewBox="0 0 {PW} {h}" role="img" aria-label="{name} faceplate" style="position: absolute; left: 40px; top: {y + 22}px; filter: drop-shadow(0 18px 30px rgba(0,0,0,0.5))">{defs()}{"".join(parts)}</svg>')
        y += h + 70
    Hb = y + 10
    body = (f'<div style="position: absolute; inset: 0; background: radial-gradient(120% 60% at 50% 0%, rgba(91,155,255,0.08), transparent 60%), #0a0d13"></div>'
            f'<div style="position: absolute; left: 40px; top: 22px; display: flex; align-items: baseline; gap: 14px"><span style="font: 600 20px {SANS}; color: #eef2f8">Analog set · faceplates</span>'
            f'<span style="font: 400 12px {SANS}; color: #97a3b8">Our drawings in the hardware\'s control layout (function one-to-one). No vendor names, logos or artwork. Rack ears, screws, VU and switches are generic parts.</span></div>'
            + "".join(blocks))
    return page("Analog set faceplates", PW + 80, Hb, body, bg=False)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    open(os.path.join(OUT, "Analog-Faceplates.dc.html"), "w").write(board())
    print("ok")
