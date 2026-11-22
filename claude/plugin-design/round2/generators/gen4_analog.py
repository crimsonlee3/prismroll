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
            '</defs>')


TEX = {"FET 76": "brushd", "OPTO 2A": "brush", "BUS VCA": "grain", "CLASSIC VCA": "brush", "CONSOLE 73": "hammer",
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


def panel(h, col, label, model, sub, txt=INK, dark=True):
    tex = TEX.get(model, "grain")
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
    h = 180
    s = [panel(h, "#1a1c21", "", "FET 76", "FET LIMITING AMPLIFIER · 1176 LAYOUT")]
    s.append(knob(330, 100, 34, 0.55, "kb", ["", "", "", "", "", "", ""], "INPUT"))
    s.append(knob(450, 100, 34, 0.45, "kb", ["", "", "", "", "", "", ""], "OUTPUT"))
    s.append(knob(560, 92, 20, 0.6, "kb", ["7", "", "", "", "", "", "1"], "ATTACK", sweep=270))
    s.append(knob(640, 92, 20, 0.35, "kb", ["7", "", "", "", "", "", "1"], "RELEASE", sweep=270))
    for i, r in enumerate(("4", "8", "12", "20")):
        s.append(pbtn(706 + i * 40, 56, r, i == 0))
    s.append(lab(784, 46, "RATIO", 9))
    for i, r in enumerate(("GR", "+8", "+4", "OFF")):
        s.append(pbtn(706 + i * 40, 112, r, i == 0))
    s.append(lab(784, 154, "METER", 9))
    s.append(vu(888, 40, 190, 110, 0.42, "GAIN REDUCTION"))
    s.append(toggle(EAR + 90, 125, True, "ON", "OFF"))
    s.append(led(EAR + 118, 110))
    return h, s


def opto2a():
    h = 230
    s = [panel(h, "#b9bec4", "", "OPTO 2A", "TUBE OPTICAL LEVELING AMPLIFIER · LA-2A LAYOUT", "#22262c")]
    D = "#22262c"
    s.append(knob(330, 130, 44, 0.45, "kb", [str(v) for v in range(0, 101, 10)], "GAIN", D))
    s.append(vu(470, 52, 240, 140, 0.6, "VU"))
    s.append(knob(860, 130, 44, 0.55, "kb", [str(v) for v in range(0, 101, 10)], "PEAK REDUCTION", D))
    s.append(toggle(EAR + 80, 125, True, "COMPRESS", "LIMIT", D))
    s.append(knob(1010, 92, 18, 0.25, "kb", ["GAIN RED.", "+10", "+4"], "METER", D, style="chicken", sweep=120))
    s.append(toggle(1010, 175, True, "", "POWER", D))
    s.append(led(1050, 175, "#ff4a2a"))
    s.append(knob(EAR + 150, 190, 10, 0.5, "kgy", None, None, D))
    s.append(lab(EAR + 150, 216, "R37", 7, D))
    return h, s


def busvca():
    h = 180
    s = [panel(h, "#3a3f46", "", "BUS VCA", "STEREO BUS COMPRESSOR · SSL BUS LAYOUT")]
    s.append(knob(310, 95, 26, 0.6, "kgy", ["−20", "", "", "", "", "", "+20"], "THRESHOLD", sweep=270))
    s.append(knob(410, 95, 20, 0.33, "kr", ["2", "4", "10"], "RATIO", sweep=120, style="chicken"))
    s.append(knob(500, 95, 20, 0.4, "kbl", [".1", ".3", "1", "3", "10", "30"], "ATTACK", sweep=200, style="chicken"))
    s.append(knob(590, 95, 20, 0.8, "kbl", [".1", ".3", ".6", "1.2", "A"], "RELEASE", sweep=200, style="chicken"))
    s.append(knob(690, 95, 26, 0.3, "kgy", ["0", "", "", "", "", "", "+15"], "MAKE-UP", sweep=270))
    s.append(vu(790, 36, 200, 112, 0.25, "COMP"))
    s.append(pbtn(1040, 60, "IN", True, 44, 30, lit="#ffcc33"))
    s.append(pbtn(1040, 110, "SC HPF", False, 44, 30))
    return h, s


def classicvca():
    h = 150
    s = [panel(h, "#d6d9dd", "", "CLASSIC VCA", "VCA COMPRESSOR · DBX 160 LAYOUT", "#1d2126")]
    D = "#1d2126"
    s.append(knob(330, 78, 24, 0.55, "kb", ["", "", "", "", "", "", ""], "THRESHOLD", D))
    s.append(knob(440, 78, 24, 0.4, "kb", ["1", "", "", "", "", "", "∞"], "COMPRESSION", D))
    s.append(knob(550, 78, 24, 0.5, "kb", ["−20", "", "", "0", "", "", "+20"], "OUTPUT GAIN", D))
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
    col = "#5c7f9b"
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


def tubeeqp():
    h = 240
    s = [panel(h, "#566d80", "", "TUBE EQP", "PROGRAM EQUALIZER · EQP-1A LAYOUT")]
    s.append(knob(300, 125, 24, 0.5, "kb", ["20", "30", "60", "100"], "LOW FREQ CPS", sweep=150, style="chicken"))
    s.append(knob(410, 125, 26, 0.55, "kb", [str(v) for v in range(0, 11)], "BOOST"))
    s.append(knob(520, 125, 26, 0.3, "kb", [str(v) for v in range(0, 11)], "ATTEN"))
    s.append(knob(650, 125, 24, 0.5, "kb", ["3", "4", "5", "8", "10", "12", "16"], "HIGH FREQ KCS", sweep=240, style="chicken"))
    s.append(knob(760, 125, 26, 0.45, "kb", [str(v) for v in range(0, 11)], "BOOST"))
    s.append(knob(870, 125, 26, 0.5, "kb", ["SHARP", "", "", "", "", "BROAD"], "BANDWIDTH"))
    s.append(knob(980, 125, 26, 0.2, "kb", [str(v) for v in range(0, 11)], "ATTEN"))
    s.append(knob(1070, 120, 18, 0.5, "kb", ["5", "10", "20"], "ATTEN SEL KCS", sweep=120, style="chicken"))
    s.append(toggle(EAR + 80, 175, True, "IN", "OUT"))
    s.append(led(EAR + 110, 160, "#ff7a2a"))
    return h, s


def tubemeq():
    h = 220
    s = [panel(h, "#566d80", "", "TUBE MEQ", "MID-RANGE PROGRAM EQUALIZER · MEQ-5 LAYOUT")]
    s.append(knob(320, 115, 24, 0.5, "kb", ["0.2", "0.3", "0.5", "0.7", "1.0"], "LOW PEAK KC", sweep=200, style="chicken"))
    s.append(knob(440, 115, 26, 0.4, "kb", [str(v) for v in range(0, 11)], "PEAK"))
    s.append(knob(590, 115, 24, 0.45, "kb", ["0.2", "0.3", "0.5", "0.7", "1", "1.5", "2", "3", "4", "5", "7"], "DIP KC", sweep=280, style="chicken"))
    s.append(knob(710, 115, 26, 0.3, "kb", [str(v) for v in range(0, 11)], "DIP"))
    s.append(knob(860, 115, 24, 0.5, "kb", ["1.5", "2", "3", "4", "5"], "HIGH PEAK KC", sweep=200, style="chicken"))
    s.append(knob(980, 115, 26, 0.35, "kb", [str(v) for v in range(0, 11)], "PEAK"))
    s.append(toggle(EAR + 80, 160, True, "IN", "OUT"))
    s.append(led(EAR + 110, 145, "#ff7a2a"))
    return h, s


UNITS = [("FET 76", "Logic Compressor · Vintage FET", fet76), ("Opto 2A", "Logic Compressor · Vintage Opto", opto2a),
         ("Bus VCA", "Logic Compressor · Vintage VCA", busvca), ("Classic VCA", "Logic Compressor · Classic VCA", classicvca),
         ("Console 73", "Logic Vintage Console EQ", console73), ("Graphic 560", "Logic Vintage Graphic EQ", graphic560),
         ("Tube EQP", "Logic Vintage Tube EQ · upper section", tubeeqp),
         ("Tube MEQ", "Logic Vintage Tube EQ · lower (mid-range) section", tubemeq)]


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
