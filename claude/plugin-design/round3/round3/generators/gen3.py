"""Pro Wave plug-in mockups, v2: higher-end look (full-window displays, glass panels, lit knobs).
Usage: python3 gen2.py <out_dir> [Board.dc.html ...]"""
import math, random, json, os, sys

OUT = sys.argv[1]

# ---- tokens v2 ----------------------------------------------------------
W_TOP, W_BOT = "#141a26", "#07090d"
TEXT, LABEL, SCALE = "#eef2f8", "#97a3b8", "#7c889c"
ACC, ACC_D = "#5b9bff", "#2f6fd8"
CURVE = "#f4f7ff"
LEVEL = "#6f86ad"
RED, OK, WARN = "#ff5468", "#5ee39a", "#ffb547"
BANDS = ["#ff5f86", "#ffa14a", "#f5d94a", "#5fe39a", "#45c9ff", "#a88bff"]
GRID, GRID2 = "rgba(255,255,255,0.045)", "rgba(255,255,255,0.10)"
GLASS = "rgba(19,25,35,0.66)"
GLASS_BD = "rgba(255,255,255,0.08)"
MONO = "'JetBrains Mono', ui-monospace, monospace"
SANS = "Inter, system-ui, sans-serif"
FONTS = ('<link rel="preconnect" href="https://fonts.googleapis.com">'
         '<link href="https://fonts.googleapis.com/css2?family=Inter:wght@300;400;500;600;700&amp;'
         'family=JetBrains+Mono:wght@400;500&amp;display=swap" rel="stylesheet">')
_uid = [0]


def uid(p):
    _uid[0] += 1
    return f"{p}{_uid[0]}"


def page(title, w, h, body, bg=True):
    props = json.dumps({"$preview": {"width": w, "height": h}})
    back = (f"background: radial-gradient(120% 70% at 50% 0%, rgba(91,155,255,0.10), rgba(91,155,255,0) 60%), "
            f"linear-gradient(180deg, {W_TOP}, {W_BOT});") if bg else f"background: {W_BOT};"
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
{FONTS}
<style>
body{{margin:0}}
a{{color:{ACC}}}a:hover{{color:#9cc2ff}}
</style>
</helmet>
<div style="position: relative; width: {w}px; height: {h}px; box-sizing: border-box; {back} font-family: {SANS}; color: {TEXT}; overflow: hidden; border-radius: 12px; box-shadow: inset 0 0 0 1px rgba(255,255,255,0.06), 0 30px 80px rgba(0,0,0,0.55)">
{body}
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{props}'>
class Component extends DCLogic {{
renderVals() {{ return {{}}; }}
}}
</script>
</body>
</html>
"""


def glass(style, inner, radius=14):
    return (f'<div style="position: absolute; {style}; box-sizing: border-box; background: {GLASS}; '
            f'backdrop-filter: blur(16px) saturate(140%); -webkit-backdrop-filter: blur(16px) saturate(140%); '
            f'border: 1px solid {GLASS_BD}; border-radius: {radius}px; '
            f'box-shadow: inset 0 1px 0 rgba(255,255,255,0.07), 0 18px 40px rgba(0,0,0,0.45)">{inner}</div>')


# ---- icons & small controls ---------------------------------------------
ICONS = {
    "undo": '<path d="M5 6H10a3 3 0 0 1 0 6H6"/><path d="M7 3.5L4.5 6 7 8.5"/>',
    "redo": '<path d="M11 6H6a3 3 0 0 0 0 6h4"/><path d="M9 3.5L11.5 6 9 8.5"/>',
    "help": '<circle cx="8" cy="8" r="6"/><path d="M6.4 6.3a1.7 1.7 0 1 1 2.4 1.6c-.5.3-.8.6-.8 1.2"/><circle cx="8" cy="11.4" r=".4"/>',
    "gear": '<circle cx="8" cy="8" r="2.2"/><path d="M8 1.8v1.8M8 12.4v1.8M1.8 8h1.8M12.4 8h1.8M3.6 3.6l1.3 1.3M11.1 11.1l1.3 1.3M3.6 12.4l1.3-1.3M11.1 4.9l1.3-1.3"/>',
    "star": '<path d="M8 2.2l1.8 3.7 4 .5-3 2.8.8 4L8 11.3 4.4 13.2l.8-4-3-2.8 4-.5z"/>',
    "left": '<path d="M10 3.5L5.5 8 10 12.5"/>',
    "right": '<path d="M6 3.5L10.5 8 6 12.5"/>',
    "full": '<path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10"/>',
    "midi": '<rect x="2" y="4" width="12" height="8" rx="2"/><path d="M5 7v2M8 7v2M11 7v2"/>',
    "power": '<path d="M8 2.5v5"/><path d="M4.6 4.6a4.8 4.8 0 1 0 6.8 0"/>',
    "close": '<path d="M4 4l8 8M12 4l-8 8"/>',
    "split": '<circle cx="4.5" cy="4.5" r="1.8"/><circle cx="4.5" cy="11.5" r="1.8"/><path d="M6 5.5L13 11M6 10.5L13 5"/>',
    "search": '<circle cx="7" cy="7" r="4"/><path d="M10 10l3.5 3.5"/>',
    "chev": '<path d="M4.5 6.5L8 10l3.5-3.5"/>',
    "sc": '<path d="M2 8h3l2-4 2 8 2-4h3"/>',
    "brush": '<path d="M10.5 2.5l3 3-6 6-3-3z"/><path d="M4.5 8.5L2.5 13.5 7.5 11.5"/>',
    "spec": '<path d="M2 13V9M5 13V5M8 13V7M11 13V3M14 13V8"/>',
    "solo": '<path d="M5 11c0 1.5 1.3 2 3 2s3-.6 3-2-1.3-1.8-3-2.3S5 7.7 5 6.2 6.3 4 8 4s3 .5 3 1.8"/>',
    "list": '<path d="M3 4h10M3 8h10M3 12h10"/>',
}


def icon(kind, size=14, color=LABEL, sw=1.5):
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 16 16" fill="none" stroke="{color}" stroke-width="{sw}" '
            f'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{ICONS[kind]}</svg>')


def ibtn(kind, label, active=False, color=None, size=26):
    col = color or (TEXT if active else LABEL)
    bg = "rgba(91,155,255,0.20)" if active else "rgba(255,255,255,0.035)"
    return (f'<button type="button" aria-label="{label}" style="width: {size}px; height: {size}px; display: flex; align-items: center; justify-content: center; '
            f'padding: 0; background: {bg}; border: 0; border-radius: 7px; cursor: pointer">{icon(kind, 14, col)}</button>')


def tbtn(text, active=False, color=None, h=24, pad=10, mono=False):
    col = color or (TEXT if active else LABEL)
    bg = "rgba(91,155,255,0.20)" if active else "rgba(255,255,255,0.035)"
    ring = f"box-shadow: inset 0 0 0 1px rgba(91,155,255,0.55);" if active else ""
    font = f"500 11px {MONO}" if mono else f"500 11px {SANS}"
    return (f'<button type="button" style="height: {h}px; padding: 0 {pad}px; display: flex; align-items: center; gap: 6px; background: {bg}; {ring} '
            f'border: 0; border-radius: 7px; color: {col}; font: {font}; letter-spacing: 0.01em; cursor: pointer">{text}</button>')


def seg(items, lit, small=False, accent=ACC):
    h = 22 if small else 26
    cells = "".join(
        f'<button type="button" style="height: {h - 4}px; padding: 0 {8 if small else 11}px; border: 0; border-radius: 6px; '
        f'background: {"linear-gradient(180deg, rgba(91,155,255,0.34), rgba(47,111,216,0.30))" if i == lit else "transparent"}; '
        f'box-shadow: {"inset 0 1px 0 rgba(255,255,255,0.14), 0 0 12px rgba(91,155,255,0.25)" if i == lit else "none"}; '
        f'color: {TEXT if i == lit else LABEL}; font: {"600" if i == lit else "500"} {10 if small else 11}px {SANS}; cursor: pointer">{t}</button>'
        for i, t in enumerate(items))
    return (f'<div style="display: inline-flex; gap: 2px; padding: 2px; height: {h}px; box-sizing: border-box; '
            f'background: rgba(0,0,0,0.28); box-shadow: inset 0 1px 2px rgba(0,0,0,0.5), inset 0 0 0 1px rgba(255,255,255,0.04); border-radius: 8px">{cells}</div>')


def dd(text, w=None, label=None):
    width = f"width: {w}px; " if w else ""
    lab = f'<span style="font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">{label}</span>' if label else ""
    return (f'<div style="display: flex; flex-direction: column; gap: 5px; align-items: flex-start">{lab}'
            f'<button type="button" style="{width}height: 26px; padding: 0 8px 0 11px; display: flex; align-items: center; justify-content: space-between; gap: 8px; '
            f'background: rgba(0,0,0,0.28); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.06); border: 0; border-radius: 8px; color: {TEXT}; font: 500 12px {SANS}; cursor: pointer">{text}{icon("chev", 12)}</button></div>')


def toggle(label, on):
    x = 14 if on else 2
    track = f"linear-gradient(180deg, {ACC}, {ACC_D})" if on else "rgba(255,255,255,0.10)"
    glow = "box-shadow: 0 0 10px rgba(91,155,255,0.45);" if on else ""
    return (f'<button type="button" role="switch" aria-checked="{"true" if on else "false"}" style="display: flex; align-items: center; gap: 8px; background: none; border: 0; padding: 0; cursor: pointer; font: 500 11px {SANS}; color: {TEXT if on else LABEL}">'
            f'<span style="position: relative; width: 28px; height: 16px; border-radius: 8px; background: {track}; {glow}">'
            f'<span style="position: absolute; top: 2px; left: {x}px; width: 12px; height: 12px; border-radius: 6px; background: #fff; box-shadow: 0 1px 2px rgba(0,0,0,0.5)"></span></span>{label}</button>')


def cap(text):
    return f'<span style="font: 600 9px {SANS}; letter-spacing: 0.16em; color: {LABEL}">{text}</span>'


def arc(cx, cy, r, a0, a1):
    def pt(a):
        rad = math.radians(a)
        return cx + r * math.sin(rad), cy - r * math.cos(rad)
    if a1 < a0:
        a0, a1 = a1, a0
    if a1 - a0 < 0.05:
        a1 = a0 + 0.05
    x0, y0 = pt(a0)
    x1, y1 = pt(a1)
    return f"M{x0:.2f} {y0:.2f}A{r} {r} 0 {1 if a1 - a0 > 180 else 0} 1 {x1:.2f} {y1:.2f}"


def knob(label, value, frac, color=ACC, size=54, bipolar=False, hover=False, auto=False, bubble=None, dim=False, ring=None):
    s = size + 16 + (10 if ring is not None else 0)
    c = s / 2
    r = size / 2 + 2
    a_v = -135 + 270 * frac
    a0 = 0 if bipolar else -135
    g1, g2, fl = uid("kc"), uid("kr"), uid("kf")
    rad = math.radians(a_v)
    cr = size / 2 - 5
    ix0, iy0 = c + (cr - 9) * math.sin(rad), c - (cr - 9) * math.cos(rad)
    ix1, iy1 = c + (cr - 2.5) * math.sin(rad), c - (cr - 2.5) * math.cos(rad)
    col = "#4a5568" if dim else color
    glow_op = 0.9 if hover else 0.6
    bub = ""
    if bubble:
        bub = (f'<div style="position: absolute; top: -16px; left: 50%; transform: translateX(-50%); white-space: nowrap; padding: 3px 8px; '
               f'background: rgba(9,12,18,0.92); box-shadow: 0 0 0 1px {color}, 0 6px 16px rgba(0,0,0,0.5); border-radius: 7px; font: 500 11px {MONO}; color: {TEXT}">{bubble}</div>')
    autod = f'<circle cx="{s - 9}" cy="9" r="3" fill="{ACC}"/>' if auto else ""
    halo = (f'<circle cx="{c}" cy="{c}" r="{cr + 1}" fill="none" stroke="{color}" stroke-opacity="0.35" stroke-width="2" filter="url(#{fl})"/>' if hover else "")
    if ring is not None:
        halo += (f'<path d="{arc(c, c, r + 6, -135, 135)}" fill="none" stroke="rgba(255,255,255,0.05)" stroke-width="2" stroke-linecap="round"/>'
                 f'<path d="{arc(c, c, r + 6, -135, -135 + 270 * ring)}" fill="none" stroke="{color}" stroke-opacity="0.55" stroke-width="2" stroke-linecap="round"/>')
    return f"""<div style="position: relative; display: flex; flex-direction: column; align-items: center; gap: 1px; width: {max(s, 66)}px">{bub}
<svg width="{s}" height="{s}" viewBox="0 0 {s} {s}" role="img" aria-label="{label} {value}">
<defs>
<radialGradient id="{g1}" cx="38%" cy="28%" r="85%"><stop offset="0" stop-color="#4a5468"/><stop offset="0.45" stop-color="#2a3140"/><stop offset="1" stop-color="#151a23"/></radialGradient>
<linearGradient id="{g2}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="rgba(255,255,255,0.22)"/><stop offset="1" stop-color="rgba(255,255,255,0.02)"/></linearGradient>
<filter id="{fl}" x="-40%" y="-40%" width="180%" height="180%"><feGaussianBlur stdDeviation="2.4"/></filter>
</defs>
<circle cx="{c}" cy="{c}" r="{r + 4}" fill="rgba(0,0,0,0.30)"/>
<path d="{arc(c, c, r, -135, 135)}" fill="none" stroke="rgba(255,255,255,0.08)" stroke-width="3.2" stroke-linecap="round"/>
<path d="{arc(c, c, r, a0, a_v)}" fill="none" stroke="{col}" stroke-width="5" stroke-opacity="{glow_op}" stroke-linecap="round" filter="url(#{fl})"/>
<path d="{arc(c, c, r, a0, a_v)}" fill="none" stroke="{col}" stroke-width="3.2" stroke-linecap="round"/>
<circle cx="{c}" cy="{c + 2}" r="{cr}" fill="rgba(0,0,0,0.55)" filter="url(#{fl})"/>
{halo}<circle cx="{c}" cy="{c}" r="{cr}" fill="url(#{g1})"/>
<circle cx="{c}" cy="{c}" r="{cr - 0.5}" fill="none" stroke="url(#{g2})" stroke-width="1"/>
<line x1="{ix0:.2f}" y1="{iy0:.2f}" x2="{ix1:.2f}" y2="{iy1:.2f}" stroke="{TEXT}" stroke-width="2.4" stroke-linecap="round"/>{autod}
</svg>
<span style="font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">{label}</span>
<span style="font: 500 12px {MONO}; color: {TEXT}">{value}</span>
</div>"""


def adv_btn(open_=False):
    return tbtn(("Advanced " + icon("chev", 11, TEXT if open_ else LABEL)), active=open_)


def hslider(label, value, frac, color=ACC, w=150, bipolar=False):
    a, b = (0.5, frac) if bipolar else (0, frac)
    lo, hi = min(a, b), max(a, b)
    return (f'<div style="display: flex; flex-direction: column; gap: 5px; width: {w}px">'
            f'<div style="display: flex; justify-content: space-between"><span style="font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">{label}</span>'
            f'<span style="font: 500 11px {MONO}; color: {TEXT}">{value}</span></div>'
            f'<div style="position: relative; height: 6px; border-radius: 3px; background: rgba(0,0,0,0.45); box-shadow: inset 0 1px 2px rgba(0,0,0,0.6)">'
            f'<div style="position: absolute; top: 0; bottom: 0; left: {lo * 100:.0f}%; width: {(hi - lo) * 100:.0f}%; border-radius: 3px; background: linear-gradient(90deg, {ACC_D}, {color}); box-shadow: 0 0 8px rgba(91,155,255,0.45)"></div>'
            f'<div style="position: absolute; top: -4px; left: calc({frac * 100:.0f}% - 7px); width: 14px; height: 14px; border-radius: 7px; background: linear-gradient(180deg, #f4f7ff, #b9c4d8); box-shadow: 0 1px 4px rgba(0,0,0,0.6)"></div></div></div>')


def logo(sz=22):
    return (f'<div style="display: flex; align-items: center; gap: 9px">'
            f'<svg width="{sz}" height="{sz}" viewBox="0 0 22 22" aria-hidden="true"><defs><linearGradient id="lg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#7fb2ff"/><stop offset="1" stop-color="{ACC_D}"/></linearGradient></defs>'
            f'<rect width="22" height="22" rx="6.5" fill="url(#lg)"/><path d="M3.5 11c1.8-5.5 3.6-5.5 5.4 0s3.6 5.5 5.4 0 3-4.6 4.8-1.6" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"/></svg>'
            f'</div>')


def top_bar(name, preset, sub=None):
    subt = f'<span style="font: 400 11px {SANS}; color: {LABEL}">{sub}</span>' if sub else ""
    return f"""<div style="position: absolute; left: 0; right: 0; top: 0; height: 44px; display: flex; align-items: center; gap: 10px; padding: 0 12px; box-sizing: border-box; background: linear-gradient(180deg, rgba(12,15,22,0.92), rgba(12,15,22,0.70)); backdrop-filter: blur(14px); -webkit-backdrop-filter: blur(14px); box-shadow: inset 0 -1px 0 rgba(255,255,255,0.05); z-index: 3">
{logo()}
<div style="display: flex; flex-direction: column; line-height: 1.1"><span style="font: 600 14px {SANS}; letter-spacing: -0.01em; color: {TEXT}">{name}</span>{subt}</div>
<div style="flex: 1; display: flex; justify-content: center">
<div style="display: flex; align-items: center; gap: 4px; height: 28px; padding: 0 6px; min-width: 300px; box-sizing: border-box; background: rgba(0,0,0,0.32); box-shadow: inset 0 1px 2px rgba(0,0,0,0.5), inset 0 0 0 1px rgba(255,255,255,0.05); border-radius: 9px">
<button type="button" aria-label="Previous preset" style="background: none; border: 0; padding: 3px; display: flex; cursor: pointer">{icon('left', 13)}</button>
<span style="flex: 1; text-align: center; font: 500 12px {SANS}; color: {TEXT}">{preset}</span>
<button type="button" aria-label="Favourite" style="background: none; border: 0; padding: 3px; display: flex; cursor: pointer">{icon('star', 13, WARN)}</button>
<button type="button" aria-label="Next preset" style="background: none; border: 0; padding: 3px; display: flex; cursor: pointer">{icon('right', 13)}</button>
</div></div>
<div style="display: flex; gap: 4px">{ibtn('undo', 'Undo')}{ibtn('redo', 'Redo')}</div>
<div style="display: flex; gap: 2px; padding: 2px; background: rgba(0,0,0,0.28); border-radius: 8px">{tbtn('A', True, h=22, pad=8)}{tbtn('B', h=22, pad=8)}</div>
<div style="display: flex; gap: 4px">{ibtn('help', 'Help mode')}{ibtn('gear', 'Settings')}</div>
</div>"""


def bottom_bar(items):
    parts = []
    for it in items:
        parts.append(f'<div style="width: 1px; height: 14px; background: rgba(255,255,255,0.08)"></div>' if it == "|" else it)
    sizes = "".join(
        f'<button type="button" style="height: 20px; padding: 0 6px; background: {"rgba(91,155,255,0.22)" if s == "M" else "transparent"}; border: 0; border-radius: 5px; color: {TEXT if s == "M" else LABEL}; font: 600 10px {SANS}; cursor: pointer">{s}</button>'
        for s in ["S", "M", "L", "XL"])
    return f"""<div style="position: absolute; left: 0; right: 0; bottom: 0; height: 34px; display: flex; align-items: center; gap: 12px; padding: 0 12px; box-sizing: border-box; background: linear-gradient(0deg, rgba(10,13,19,0.94), rgba(10,13,19,0.72)); backdrop-filter: blur(14px); -webkit-backdrop-filter: blur(14px); box-shadow: inset 0 1px 0 rgba(255,255,255,0.05); z-index: 3">
{''.join(parts)}<div style="flex: 1"></div>
<div style="display: flex; align-items: center; gap: 2px">{sizes}<button type="button" aria-label="Full screen" style="background: none; border: 0; display: flex; padding: 3px; cursor: pointer">{icon('full', 13)}</button></div></div>"""


def bb(label, value=None, lit=False, ic=None):
    inner = (icon(ic, 12, ACC if lit else LABEL) if ic else "")
    inner += f'<span style="color: {TEXT if lit else LABEL}">{label}</span>'
    if value:
        inner += f'<span style="font: 500 11px {MONO}; color: {ACC if lit else TEXT}">{value}</span>'
    return f'<button type="button" style="display: flex; align-items: center; gap: 6px; background: none; border: 0; padding: 0; font: 500 11px {SANS}; cursor: pointer">{inner}</button>'


# ---- maths --------------------------------------------------------------
SR = 48000.0


def biquad(kind, f0, gain=0.0, q=0.707):
    A = 10 ** (gain / 40)
    w0 = 2 * math.pi * f0 / SR
    cw, sw = math.cos(w0), math.sin(w0)
    al = sw / (2 * q)
    if kind == "bell":
        return [1 + al * A, -2 * cw, 1 - al * A], [1 + al / A, -2 * cw, 1 - al / A]
    if kind in ("lshelf", "hshelf"):
        s = 2 * math.sqrt(A) * al
        if kind == "lshelf":
            return ([A * ((A + 1) - (A - 1) * cw + s), 2 * A * ((A - 1) - (A + 1) * cw), A * ((A + 1) - (A - 1) * cw - s)],
                    [(A + 1) + (A - 1) * cw + s, -2 * ((A - 1) + (A + 1) * cw), (A + 1) + (A - 1) * cw - s])
        return ([A * ((A + 1) + (A - 1) * cw + s), -2 * A * ((A - 1) + (A + 1) * cw), A * ((A + 1) + (A - 1) * cw - s)],
                [(A + 1) - (A - 1) * cw + s, 2 * ((A - 1) - (A + 1) * cw), (A + 1) - (A - 1) * cw - s])
    if kind == "hp":
        return [(1 + cw) / 2, -(1 + cw), (1 + cw) / 2], [1 + al, -2 * cw, 1 - al]
    if kind == "lp":
        return [(1 - cw) / 2, 1 - cw, (1 - cw) / 2], [1 + al, -2 * cw, 1 - al]


def mag_db(ba, f):
    b, a = ba
    w = 2 * math.pi * f / SR
    z1 = complex(math.cos(-w), math.sin(-w))
    z2 = z1 * z1
    return 20 * math.log10(max(abs((b[0] + b[1] * z1 + b[2] * z2) / (a[0] + a[1] * z1 + a[2] * z2)), 1e-9))


def band_db(b, f):
    if b["kind"] in ("hp", "lp"):
        st = b.get("slope", 24) // 12
        return sum(mag_db(biquad(b["kind"], b["f"], 0, b.get("q", 0.707) if i == 0 else 0.707), f) for i in range(st))
    return mag_db(biquad(b["kind"], b["f"], b.get("g", 0), b.get("q", 0.707)), f)


FREQS = [10 * (3000 ** (i / 499)) for i in range(500)]


def fx(f, x0, w):
    return x0 + w * math.log10(f / 10) / math.log10(3000)


def gy(db, y0, h, rng):
    return y0 + h / 2 - db / rng * (h / 2)


def P(pts):
    return "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in pts)


def spectrum(seed, peaks, base=-46, tilt=4.0):
    rnd = random.Random(seed)
    raw = []
    for f in FREQS:
        lf = math.log10(f)
        v = base - tilt * (lf - 3)
        for pf, amp, wd in peaks:
            v += amp * math.exp(-((lf - math.log10(pf)) ** 2) / (2 * wd * wd))
        if f < 30:
            v -= (30 - f) * 1.4
        if f > 15000:
            v -= (f - 15000) / 500
        v += rnd.uniform(-2.2, 2.2)
        raw.append(v)
    out = []
    for i in range(len(raw)):
        win = raw[max(0, i - 3): i + 4]
        out.append(sum(win) / len(win))
    return out


def defs_common():
    return (f'<defs>'
            f'<filter id="bloom" x="-5%" y="-30%" width="110%" height="160%"><feGaussianBlur stdDeviation="4"/></filter>'
            f'<filter id="soft" x="-5%" y="-30%" width="110%" height="160%"><feGaussianBlur stdDeviation="1.6"/></filter>'
            f'<filter id="halo" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="5"/></filter>'
            f'<linearGradient id="specfill" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{LEVEL}" stop-opacity="0.55"/><stop offset="1" stop-color="{LEVEL}" stop-opacity="0.03"/></linearGradient>'
            f'<linearGradient id="postfill" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#bcd3ff" stop-opacity="0.16"/><stop offset="1" stop-color="#bcd3ff" stop-opacity="0"/></linearGradient>'
            f'<radialGradient id="vign" cx="50%" cy="35%" r="75%"><stop offset="0.6" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity="0.45"/></radialGradient>'
            f'</defs>')


def freq_grid(W, y0, H, rng, marks, labels_y=None):
    g = []
    for f in [20, 30, 40, 50, 60, 70, 80, 90, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 2000, 3000, 4000, 5000, 6000, 7000, 8000, 9000, 10000, 20000]:
        x = fx(f, 0, W)
        g.append(f'<line x1="{x:.1f}" y1="{y0}" x2="{x:.1f}" y2="{y0 + H}" stroke="{GRID2 if f in (100, 1000, 10000) else GRID}"/>')
    for d in marks:
        y = gy(d, y0, H, rng)
        g.append(f'<line x1="0" y1="{y:.1f}" x2="{W}" y2="{y:.1f}" stroke="{GRID2 if d == 0 else GRID}"/>')
        g.append(f'<text x="{W - 10}" y="{y - 4:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9.5" fill="{SCALE}">{"+" if d > 0 else ""}{d}</text>')
    ly = labels_y if labels_y is not None else y0 + H - 8
    for f, t in [(20, "20"), (50, "50"), (100, "100"), (200, "200"), (500, "500"), (1000, "1k"), (2000, "2k"), (5000, "5k"), (10000, "10k"), (20000, "20k")]:
        g.append(f'<text x="{fx(f, 0, W) + 4:.1f}" y="{ly}" font-family="JetBrains Mono, monospace" font-size="9.5" fill="{SCALE}">{t}</text>')
    return "".join(g)


def orb(x, y, col, n, sel=False, r=7):
    rid = uid("orb")
    out = (f'<defs><radialGradient id="{rid}" cx="35%" cy="30%" r="80%"><stop offset="0" stop-color="#ffffff" stop-opacity="0.95"/>'
           f'<stop offset="0.35" stop-color="{col}"/><stop offset="1" stop-color="{col}" stop-opacity="0.75"/></radialGradient></defs>')
    if sel:
        out += f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r + 9}" fill="{col}" fill-opacity="0.35" filter="url(#halo)"/>'
        out += f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r + 5}" fill="none" stroke="{col}" stroke-opacity="0.55" stroke-width="1.2"/>'
        out += f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r + 1}" fill="url(#{rid})" stroke="#fff" stroke-opacity="0.9" stroke-width="1.2"/>'
        out += f'<text x="{x:.1f}" y="{y + 3.3:.1f}" text-anchor="middle" font-family="Inter, sans-serif" font-size="9" font-weight="700" fill="#0a0d13">{n}</text>'
    else:
        out += f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r + 4}" fill="{col}" fill-opacity="0.18" filter="url(#halo)"/>'
        out += f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r}" fill="rgba(8,10,15,0.75)" stroke="{col}" stroke-width="2"/>'
        out += f'<text x="{x:.1f}" y="{y + 3.2:.1f}" text-anchor="middle" font-family="Inter, sans-serif" font-size="8.5" font-weight="700" fill="{col}">{n}</text>'
    return out


def glow_curve(pts, color=CURVE, glow=ACC, w=2.4):
    d = P(pts)
    return (f'<path d="{d}" fill="none" stroke="{glow}" stroke-width="9" stroke-opacity="0.30" filter="url(#bloom)"/>'
            f'<path d="{d}" fill="none" stroke="{glow}" stroke-width="4" stroke-opacity="0.45" filter="url(#soft)"/>'
            f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{w}" stroke-linejoin="round"/>')


def band_fill(pts, zero, col, sel):
    gid = uid("bf")
    ys = [y for _, y in pts]
    up = min(ys) < zero - 2
    top = min(ys) if up else zero
    bot = zero if up else max(ys)
    op = 0.55 if sel else 0.22
    if up:
        grad = f'<linearGradient id="{gid}" gradientUnits="userSpaceOnUse" x1="0" y1="{top:.1f}" x2="0" y2="{bot:.1f}"><stop offset="0" stop-color="{col}" stop-opacity="{op}"/><stop offset="1" stop-color="{col}" stop-opacity="0.02"/></linearGradient>'
    else:
        grad = f'<linearGradient id="{gid}" gradientUnits="userSpaceOnUse" x1="0" y1="{top:.1f}" x2="0" y2="{bot:.1f}"><stop offset="0" stop-color="{col}" stop-opacity="0.02"/><stop offset="1" stop-color="{col}" stop-opacity="{op}"/></linearGradient>'
    return (f'<defs>{grad}</defs><path d="{P(pts)}L{pts[-1][0]:.1f} {zero:.1f}L{pts[0][0]:.1f} {zero:.1f}Z" fill="url(#{gid})"/>'
            f'<path d="{P(pts)}" fill="none" stroke="{col}" stroke-width="{2 if sel else 1.2}" stroke-opacity="{1 if sel else 0.55}"/>')


def svg_wrap(W, H, label, inner):
    return (f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="{label}" style="position: absolute; left: 0; top: 0; display: block">'
            f'{defs_common()}{inner}<rect width="{W}" height="{H}" fill="url(#vign)"/></svg>')


def float_label(x, y, col, parts):
    inner = "".join(f'<span style="color: {c}">{t}</span>' for t, c in parts)
    return (f'<div style="position: absolute; left: {x:.0f}px; top: {y:.0f}px; display: flex; gap: 8px; padding: 4px 9px; background: rgba(8,11,17,0.82); '
            f'backdrop-filter: blur(8px); box-shadow: 0 0 0 1px {col}, 0 8px 20px rgba(0,0,0,0.45); border-radius: 8px; font: 500 11px {MONO}; z-index: 2">{inner}</div>')


# =========================================================================
def eq_board():
    W, H = 920, 560
    TOP, BOT = 44, 34
    DH = H - TOP - BOT
    bands = [
        {"kind": "hp", "f": 32, "slope": 24, "q": 0.8, "c": 0},
        {"kind": "bell", "f": 115, "g": 3.0, "q": 1.0, "c": 1},
        {"kind": "bell", "f": 420, "g": -4.5, "q": 2.6, "c": 2},
        {"kind": "bell", "f": 3200, "g": 2.5, "q": 0.9, "c": 3, "dyn": -3.0},
        {"kind": "hshelf", "f": 9500, "g": 3.5, "q": 0.7, "c": 4},
    ]
    sel = 2
    rng = 12
    spec = spectrum(3, [(60, 15, 0.18), (130, 10, 0.2), (900, 4, 0.3), (2800, 7, 0.25), (7000, 3, 0.2)], base=-50, tilt=4)
    s = []
    s.append(freq_grid(W, TOP, DH, rng, [-9, -6, -3, 0, 3, 6, 9], labels_y=TOP + DH - 104))
    total = [sum(band_db(b, f) for b in bands) for f in FREQS]

    def sy(v):
        return TOP + DH * (-v / 90)
    pre = [(fx(f, 0, W), sy(v)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(pre)}L{W} {H}L0 {H}Z" fill="url(#specfill)"/>')
    post = [(fx(f, 0, W), sy(v + t)) for f, v, t in zip(FREQS, spec, total)]
    s.append(f'<path d="{P(post)}L{W} {H}L0 {H}Z" fill="url(#postfill)"/>')
    s.append(f'<path d="{P(post)}" fill="none" stroke="#dfe8ff" stroke-opacity="0.6" stroke-width="1.1"/>')
    zero = gy(0, TOP, DH, rng)
    for i, b in enumerate(bands):
        pts = [(fx(f, 0, W), gy(max(-rng * 1.3, min(rng * 1.3, band_db(b, f))), TOP, DH, rng)) for f in FREQS]
        s.append(band_fill(pts, zero, BANDS[b["c"]], i == sel))
    tpts = [(fx(f, 0, W), gy(max(-rng * 1.4, min(rng * 1.4, t)), TOP, DH, rng)) for f, t in zip(FREQS, total)]
    s.append(glow_curve(tpts))
    # hover preview (dashed) of a new band
    pv = {"kind": "bell", "f": 1500, "g": 0.0001, "q": 1.0}
    for i, b in enumerate(bands):
        g = b.get("g", 0) if b["kind"] in ("bell", "lshelf", "hshelf") else 0
        if b["kind"] == "hshelf":
            g /= 2
        x, y = fx(b["f"], 0, W), gy(g, TOP, DH, rng)
        if b.get("dyn"):
            dy = gy(g + b["dyn"], TOP, DH, rng)
            s.append(f'<line x1="{x:.1f}" y1="{y + 9:.1f}" x2="{x:.1f}" y2="{dy:.1f}" stroke="{BANDS[b["c"]]}" stroke-width="2" stroke-dasharray="2 3" stroke-linecap="round"/>')
            s.append(f'<rect x="{x - 6:.1f}" y="{dy - 2:.1f}" width="12" height="4" rx="2" fill="{BANDS[b["c"]]}"/>')
        s.append(orb(x, y, BANDS[b["c"]], i + 1, i == sel))
    # piano strip
    for n in range(12, 133):
        f = 440 * 2 ** ((n - 69) / 12)
        if 10 <= f <= 30000:
            black = n % 12 in (1, 3, 6, 8, 10)
            s.append(f'<rect x="{fx(f, 0, W) - 1.3:.1f}" y="{H - BOT - 7}" width="2.6" height="7" rx="1" fill="{"#05070a" if black else "rgba(255,255,255,0.16)"}"/>')
    svg = svg_wrap(W, H, "Equalizer display with spectrum", "".join(s))
    b = bands[sel]
    col = BANDS[b["c"]]
    bx = fx(b["f"], 0, W)
    lab = float_label(bx + 18, gy(b["g"], TOP, DH, rng) - 40, col, [("420 Hz", TEXT), ("−4.5 dB", col), ("Q 2.60", LABEL)])
    knobs = (knob("FREQ", "420 Hz", 0.45, col, 50, hover=True) + knob("GAIN", "−4.5 dB", 0.425, col, 50, bipolar=True, auto=True)
             + knob("Q", "2.60", 0.62, col, 50) + knob("DYN RANGE", "off", 0.5, col, 40, bipolar=True, dim=True))
    pw = 560
    pleft = max(14, min(W - pw - 14, bx - pw / 2))
    panel_inner = f"""<div style="display: flex; align-items: center; gap: 12px; padding: 10px 14px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 8px">
<div style="display: flex; gap: 6px">{ibtn('power', 'Band bypass', color=col)}{ibtn('solo', 'Solo band')}{ibtn('split', 'Split L/R or M/S')}</div>
{dd('Bell', 104)}{dd('12 dB/oct', 104)}</div>
<div style="display: flex; gap: 0">{knobs}</div>
<div style="display: flex; flex-direction: column; gap: 8px; align-items: center; margin-left: auto">
<div style="display: flex; align-items: center; gap: 4px">{ibtn('left', 'Previous band', size=22)}<span style="width: 22px; text-align: center; font: 600 13px {MONO}; color: {col}">3</span>{ibtn('right', 'Next band', size=22)}</div>
{dd('Stereo', 86)}{ibtn('close', 'Delete band', color=RED)}</div></div>"""
    panel = glass(f"left: {pleft:.0f}px; bottom: {BOT + 14}px; width: {pw}px; height: 120px; border-top: 2px solid {col}", panel_inner, 16)
    corner = (f'<div style="position: absolute; left: 14px; top: {TOP + 12}px; display: flex; gap: 6px; z-index: 2">{tbtn(icon("brush", 12) + "Sketch")}{tbtn(icon("spec", 12, ACC) + "Grab", True)}</div>'
              f'<div style="position: absolute; right: 14px; top: {TOP + 12}px; display: flex; align-items: center; gap: 8px; z-index: 2">{seg(["3", "6", "12", "30"], 2, small=True)}<span style="font: 500 10px {SANS}; color: {LABEL}">dB</span></div>')
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Zero Latency"), "|", bb("Analyzer", "Pre · Post", True, "spec"), "|",
                       bb("Channel", "Stereo"), "|", bb("Auto Gain"), bb("Gain", "+0.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Channel EQ", W, H, svg + lab + corner + panel + top_bar("Channel EQ", "Vocal · Air and Body") + bbar)


# -------------------------------------------------------------------------
def history_data(seed, n, thresh, ratio, kind):
    rnd = random.Random(seed)
    inp, gr = [], []
    env = -30
    for i in range(n):
        beat = (i % 30) < 5
        lvl = -27 + rnd.uniform(-4, 2) + 3 * math.sin(i / 17)
        if beat:
            lvl += 16 - (i % 30) * 2.6
        if kind == "gate" and (i // 50) % 2 == 1:
            lvl -= 20
        env += (lvl - env) * 0.45
        if kind == "gate":
            g = 0 if env > thresh else -24
        else:
            g = -max(0, env - thresh) * (1 - 1 / ratio)
        inp.append(env)
        gr.append(g)
    return inp, gr


def history_svg(W, y0, H, inp, gr, rng, out_col="#3d6bd0", in_col="#8ea3c9"):
    n = len(inp)
    st = W / (n - 1)

    def y(db):
        return y0 + H * (-db / rng)
    pin = [(i * st, y(v)) for i, v in enumerate(inp)]
    pout = [(i * st, y(v + g)) for i, (v, g) in enumerate(zip(inp, gr))]
    pgr = [(i * st, y0 + H * (-g / rng)) for i, g in enumerate(gr)]
    a, b, c = uid("hi"), uid("ho"), uid("hg")
    return (f'<defs><linearGradient id="{a}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{in_col}" stop-opacity="0.42"/><stop offset="1" stop-color="{in_col}" stop-opacity="0.06"/></linearGradient>'
            f'<linearGradient id="{b}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{out_col}" stop-opacity="0.95"/><stop offset="1" stop-color="{out_col}" stop-opacity="0.25"/></linearGradient>'
            f'<linearGradient id="{c}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{RED}" stop-opacity="0.35"/><stop offset="1" stop-color="{RED}" stop-opacity="0"/></linearGradient></defs>'
            f'<path d="{P(pin)}L{W} {y0 + H}L0 {y0 + H}Z" fill="url(#{a})"/>'
            f'<path d="{P(pout)}L{W} {y0 + H}L0 {y0 + H}Z" fill="url(#{b})"/>'
            f'<path d="{P(pout)}" fill="none" stroke="#a9c6ff" stroke-width="1.1"/>'
            f'<path d="{P(pgr)}L{W} {y0}L0 {y0}Z" fill="url(#{c})"/>'
            + glow_curve(pgr, color="#ff8796", glow=RED, w=1.8))


def dyn_grid(W, y0, H, rng, marks):
    g = []
    for m in marks:
        y = y0 + H * (-m / rng)
        g.append(f'<line x1="0" y1="{y:.1f}" x2="{W}" y2="{y:.1f}" stroke="{GRID}"/><text x="{W - 10}" y="{y - 4:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9.5" fill="{SCALE}">{m}</text>')
    return "".join(g)


def meter(h, peak, rms, label, color="#8fb6ff", gr=False, rng=48, w=12):
    def y(db):
        return max(0, min(h, (-db) / rng * h))
    gid = uid("mg")
    if gr:
        bar = (f'<defs><linearGradient id="{gid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ff8796"/><stop offset="1" stop-color="{RED}"/></linearGradient></defs>'
               f'<rect x="1" y="0" width="{w - 2}" height="{y(peak):.1f}" rx="2" fill="url(#{gid})"/>')
        col = RED
    else:
        bar = (f'<defs><linearGradient id="{gid}" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="{color}" stop-opacity="0.65"/><stop offset="1" stop-color="{color}"/></linearGradient></defs>'
               f'<rect x="1" y="{y(peak):.1f}" width="{w - 2}" height="{h - y(peak):.1f}" rx="2" fill="{color}" fill-opacity="0.28"/>'
               f'<rect x="3" y="{y(rms):.1f}" width="{w - 6}" height="{h - y(rms):.1f}" rx="1.5" fill="url(#{gid})"/>'
               f'<rect x="1" y="{y(peak + 1.5):.1f}" width="{w - 2}" height="1.6" rx="0.8" fill="{TEXT}"/>')
        col = TEXT
    return (f'<div style="display: flex; flex-direction: column; align-items: center; gap: 5px">'
            f'<span style="font: 500 10px {MONO}; color: {col}">{peak:.1f}</span>'
            f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="{label} meter"><rect width="{w}" height="{h}" rx="3" fill="rgba(0,0,0,0.45)"/>{bar}</svg>'
            f'{cap(label)}</div>')


def meters_glass(style, h, ms):
    return glass(style, f'<div style="display: flex; gap: 8px; justify-content: center; padding: 10px 10px 8px; height: 100%; box-sizing: border-box">{"".join(ms)}</div>', 14)


def comp_board(ADV=False):
    W, H = 820, 520
    TOP, BOT = 44, 34
    DH = H - TOP - BOT
    rng = 48
    inp, gr = history_data(11, 300, -20, 4, "comp")
    s = [dyn_grid(W, TOP, DH, rng, [-6, -12, -18, -24, -30, -36, -42])]
    s.append(history_svg(W, TOP, DH, inp, gr, rng))
    ty = TOP + DH * 20 / rng
    s.append(f'<line x1="0" y1="{ty:.1f}" x2="{W}" y2="{ty:.1f}" stroke="{ACC}" stroke-width="1.2" stroke-dasharray="6 5"/>')
    svg = svg_wrap(W, H, "Compressor level history", "".join(s))
    # knee panel (glass, top-left)
    KS = 128
    pts = []
    for i in range(101):
        x = -rng + rng * i / 100
        t, k, r = -20, 9, 4
        if 2 * (x - t) < -k:
            yv = x
        elif 2 * abs(x - t) <= k:
            yv = x + (1 / r - 1) * (x - t + k / 2) ** 2 / (2 * k)
        else:
            yv = t + (x - t) / r
        pts.append((KS * (x + rng) / rng, KS * (-yv / rng)))
    knee = (f'<svg width="{KS}" height="{KS}" viewBox="0 0 {KS} {KS}" role="img" aria-label="Knee display" style="display: block">{defs_common()}'
            f'<line x1="0" y1="{KS}" x2="{KS}" y2="0" stroke="{GRID2}" stroke-dasharray="3 4"/>'
            f'{"".join(f"<line x1=\"0\" y1=\"{KS * m / 4:.1f}\" x2=\"{KS}\" y2=\"{KS * m / 4:.1f}\" stroke=\"{GRID}\"/><line x1=\"{KS * m / 4:.1f}\" y1=\"0\" x2=\"{KS * m / 4:.1f}\" y2=\"{KS}\" stroke=\"{GRID}\"/>" for m in range(1, 4))}'
            f'{glow_curve(pts)}<circle cx="{KS * 0.74:.1f}" cy="{KS - KS * 0.74 * 0.62:.1f}" r="4.5" fill="#fff" stroke="{ACC}" stroke-width="2"/></svg>')
    kneep = glass(f"left: 14px; top: {TOP + 14}px; width: {KS + 20}px; height: {KS + 44}px", f'<div style="padding: 8px 10px; display: flex; flex-direction: column; gap: 6px">{cap("KNEE · TRANSFER")}{knee}</div>', 14)
    thr_lab = float_label(KS + 48, ty - 32, ACC, [("THRESHOLD", LABEL), ("−20.0 dB", TEXT)])
    meters = meters_glass(f"right: 14px; top: {TOP + 14}px; width: 116px; height: {DH - 200}px", DH - 260,
                          [meter(DH - 262, -6.2, -14.0, "IN"), meter(DH - 262, -7.4, 0, "GR", gr=True), meter(DH - 262, -9.8, -16.5, "OUT")])
    ctl = f"""<div style="display: flex; align-items: center; gap: 18px; padding: 8px 18px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 10px">{dd("Vocal", 120, "STYLE")}{toggle("Auto gain", True)}</div>
<div style="flex: 1; display: flex; justify-content: center; gap: 10px; align-items: flex-end">
{knob("THRESHOLD", "−20.0 dB", 0.6, ACC, 64, hover=True, bubble="−20.0 dB")}{knob("RATIO", "4.0 : 1", 0.38, ACC, 64)}{knob("ATTACK", "8.0 ms", 0.35, ACC, 64, auto=True)}{knob("RELEASE", "120 ms", 0.5, ACC, 64)}{knob("OUTPUT", "+3.1 dB", 0.58, ACC, 64, bipolar=True)}</div>
<div style="display: flex; flex-direction: column; gap: 10px; align-items: flex-end">{adv_btn(ADV)}{tbtn(icon("sc", 12) + "Side chain")}</div></div>"""
    panel = glass(f"left: 14px; right: 14px; bottom: {BOT + 14}px; height: 124px", ctl, 16)
    sc = ""
    if ADV:
        rows = (hslider("KNEE", "9.0 dB", 0.25) + hslider("RANGE", "24 dB", 0.4) + hslider("LOOKAHEAD", "2.0 ms", 0.2)
                + hslider("HOLD", "0 ms", 0.0) + hslider("DRY / WET", "100%", 1.0) + hslider("STEREO LINK", "100%", 1.0))
        adv_inner = (f'<div style="display: flex; flex-direction: column; gap: 14px; padding: 14px 16px">{cap("ADVANCED")}'
                     f'<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px 18px">{rows}</div>'
                     f'<div style="display: flex; gap: 16px; align-items: center">{toggle("Auto release", False)}{toggle("Lookahead", True)}</div>'
                     f'<div style="display: flex; justify-content: space-between; align-items: center"><span style="font: 500 11px {SANS}; color: {LABEL}">Oversampling</span>{seg(["Off", "2×", "4×"], 0, small=True)}</div></div>')
        sc = glass(f"right: 14px; bottom: {BOT + 148}px; width: 360px; height: 252px", adv_inner, 16)
    rng_btn = f'<div style="position: absolute; left: {KS + 48}px; top: {TOP + 14}px; z-index: 2">{seg(["9", "18", "30", "48", "90"], 3, small=True)}</div>'
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), "|", bb("In", "0.0 dB"), bb("Out", "+3.1 dB"), "|", bb("Bypass", ic="power")])
    return page("Compressor" + (" · Advanced open" if ADV else ""), W, H, svg + kneep + thr_lab + rng_btn + meters + panel + sc + top_bar("Compressor", "Lead Vocal · Smooth") + bbar)


def lim_board():
    W, H = 820, 520
    TOP, BOT = 44, 34
    DH = H - TOP - BOT
    rng = 30
    inp, gr = history_data(23, 300, -10, 50, "lim")
    inp = [v + 6 for v in inp]
    s = [dyn_grid(W, TOP, DH, rng, [-3, -6, -9, -12, -18, -24])]
    s.append(history_svg(W, TOP, DH, inp, gr, rng))
    s.append(glow_curve([(i * W / 60, TOP + DH * (9.8 + 1.0 * math.sin(i / 4)) / rng) for i in range(61)], color=OK, glow=OK, w=1.4))
    svg = svg_wrap(W, H, "Limiter level history", "".join(s))
    labels = "".join(float_label(x, TOP + 54, RED, [(t, "#ffc4cb")]) for x, t in [(120, "−3.4"), (260, "−4.1"), (400, "−2.8")])
    # gain slider glass (left)
    sl = f"""<div style="position: relative; height: 100%; display: flex; flex-direction: column; align-items: center; padding: 10px 0">
{cap("GAIN")}
<div style="position: relative; flex: 1; width: 10px; margin: 10px 0; border-radius: 5px; background: rgba(0,0,0,0.5); box-shadow: inset 0 1px 2px rgba(0,0,0,0.6)">
<div style="position: absolute; left: 0; right: 0; bottom: 0; height: 58%; border-radius: 5px; background: linear-gradient(0deg, {ACC_D}, {ACC}); box-shadow: 0 0 12px rgba(91,155,255,0.55)"></div>
<div style="position: absolute; left: -15px; bottom: calc(58% - 9px); width: 40px; height: 18px; border-radius: 6px; background: linear-gradient(180deg, #f4f7ff, #b9c4d8); box-shadow: 0 2px 6px rgba(0,0,0,0.5), 0 0 14px rgba(91,155,255,0.6)"></div></div>
<span style="font: 500 12px {MONO}; color: {TEXT}">+6.2 dB</span></div>"""
    slider = glass(f"left: 14px; top: {TOP + 14}px; width: 74px; bottom: {BOT + 134}px", sl, 14)
    loud_rows = "".join(
        f'<div style="display: flex; justify-content: space-between; align-items: baseline"><span style="font: 600 9px {SANS}; letter-spacing: 0.12em; color: {LABEL}">{k}</span><span style="font: 500 15px {MONO}; color: {c}">{v}</span></div>'
        for k, v, c in [("MOMENTARY", "−8.9", TEXT), ("SHORT TERM", "−9.4", TEXT), ("INTEGRATED", "−9.8", OK), ("LRA", "4.2 LU", TEXT), ("TRUE PEAK", "−1.0", OK)])
    loud = glass(f"right: 14px; top: {TOP + 14}px; width: 236px; bottom: {BOT + 132}px",
                 f'<div style="display: flex; gap: 12px; padding: 12px; height: 100%; box-sizing: border-box">{meter(DH - 210, -1.0, -8.2, "OUT", color=OK, rng=30)}{meter(DH - 210, -4.1, 0, "GR", gr=True, rng=30)}'
                 f'<div style="flex: 1; display: flex; flex-direction: column; gap: 9px">{cap("LOUDNESS · LUFS")}{loud_rows}<div style="flex: 1"></div>{seg(["−9", "−14", "−16", "−23"], 1, small=True)}</div></div>', 14)
    ctl = f"""<div style="display: flex; align-items: center; gap: 18px; padding: 8px 18px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 10px">{dd("Modern", 120, "STYLE")}{toggle("True peak", True)}</div>
<div style="flex: 1; display: flex; justify-content: center; gap: 14px; align-items: flex-end">{knob("RELEASE", "Auto", 0.4, ACC, 60)}{knob("OUTPUT", "−1.0 dBTP", 0.96, OK, 64, hover=True)}</div>
<div style="display: flex; flex-direction: column; gap: 10px; align-items: flex-end">{adv_btn()}{tbtn("Audition")}</div></div>"""
    panel = glass(f"left: 14px; right: 14px; bottom: {BOT + 14}px; height: 108px", ctl, 16)
    mode = f'<div style="position: absolute; left: 104px; top: {TOP + 14}px; z-index: 2">{seg(["Fast", "Slow", "Infinite"], 1, small=True)}</div>'
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Meter", "Loudness", True), "|", bb("Bypass", ic="power")])
    return page("Limiter", W, H, svg + labels + slider + loud + mode + panel + top_bar("Limiter", "Master · Loud and Open") + bbar)


def gate_board():
    W, H = 820, 520
    TOP, BOT = 44, 34
    DH = H - TOP - BOT
    rng = 60
    inp, gr = history_data(31, 300, -30, 100, "gate")
    s = [dyn_grid(W, TOP, DH, rng, [-10, -20, -30, -40, -50])]
    s.append(history_svg(W, TOP, DH, inp, gr, rng))
    yo, yc = TOP + DH * 30 / rng, TOP + DH * 36 / rng
    s.append(f'<rect x="0" y="{yo:.1f}" width="{W}" height="{yc - yo:.1f}" fill="{ACC}" fill-opacity="0.07"/>')
    s.append(f'<line x1="0" y1="{yo:.1f}" x2="{W}" y2="{yo:.1f}" stroke="{ACC}" stroke-width="1.2" stroke-dasharray="6 5"/><line x1="0" y1="{yc:.1f}" x2="{W}" y2="{yc:.1f}" stroke="{ACC}" stroke-opacity="0.5" stroke-dasharray="2 5"/>')
    svg = svg_wrap(W, H, "Gate level history", "".join(s))
    lab = float_label(20, yo - 30, ACC, [("OPEN", LABEL), ("−30 dB", TEXT), ("CLOSE", LABEL), ("−36 dB", TEXT)])
    modes = ''
    meters = meters_glass(f"right: 14px; top: {TOP + 14}px; width: 116px; height: {DH - 190}px", 0,
                          [meter(DH - 252, -8.0, -20, "IN", rng=60), meter(DH - 252, -24, 0, "GR", gr=True, rng=60), meter(DH - 252, -8.0, -22, "OUT", rng=60)])
    ctl = f"""<div style="display: flex; align-items: center; gap: 18px; padding: 8px 18px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 10px">{dd("Gate", 120, "MODE")}</div>
<div style="flex: 1; display: flex; justify-content: center; gap: 12px; align-items: flex-end">
{knob("THRESHOLD", "−30.0 dB", 0.5, ACC, 64, hover=True)}{knob("RANGE", "−24 dB", 0.4, ACC, 64, bipolar=True)}{knob("ATTACK", "0.5 ms", 0.15, ACC, 64)}{knob("RELEASE", "180 ms", 0.55, ACC, 64)}</div>
<div style="display: flex; flex-direction: column; gap: 10px; align-items: flex-end">{adv_btn()}{tbtn(icon("sc", 12) + "Side chain")}</div></div>"""
    panel = glass(f"left: 14px; right: 14px; bottom: {BOT + 14}px; height: 124px", ctl, 16)
    sc = ""
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), bb("Link", "100%"), "|", bb("Dry / Wet", "100%"), "|", bb("Bypass", ic="power")])
    return page("Noise Gate", W, H, svg + lab + modes + meters + sc + panel + top_bar("Noise Gate", "Drums · Tight Toms") + bbar)


def deess_board():
    W, H = 820, 520
    TOP, BOT = 44, 34
    DH = H - TOP - BOT
    SH = 120
    spec = spectrum(5, [(250, 8, 0.3), (6500, 12, 0.09), (9000, 7, 0.12)], base=-48, tilt=3)
    s = [freq_grid(W, TOP, SH, 30, [], labels_y=TOP + SH - 8)]
    sp = [(fx(f, 0, W), TOP + SH * (-v / 80)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(sp)}L{W} {TOP + SH}L0 {TOP + SH}Z" fill="url(#specfill)"/>')
    xa, xb = fx(5500, 0, W), fx(11500, 0, W)
    col = BANDS[4]
    s.append(f'<rect x="{xa:.1f}" y="{TOP}" width="{xb - xa:.1f}" height="{SH}" fill="{col}" fill-opacity="0.13"/>')
    for x in (xa, xb):
        s.append(f'<line x1="{x:.1f}" y1="{TOP}" x2="{x:.1f}" y2="{TOP + SH}" stroke="{col}" stroke-width="2"/><rect x="{x - 4:.1f}" y="{TOP + SH / 2 - 11}" width="8" height="22" rx="4" fill="{col}"/>')
    sp_in = [(x, y) for x, y in sp if xa <= x <= xb]
    s.append(glow_curve(sp_in, color="#bff0ff", glow=col, w=1.6))
    rng = 48
    hy = TOP + SH + 1
    hh = DH - SH - 1
    inp, gr = history_data(41, 300, -26, 6, "comp")
    s.append(f'<line x1="0" y1="{hy}" x2="{W}" y2="{hy}" stroke="rgba(255,255,255,0.08)"/>')
    s.append(dyn_grid(W, hy, hh, rng, [-12, -24, -36]))
    s.append(history_svg(W, hy, hh, inp, gr, rng, out_col="#2a8fb8", in_col="#86c7e0"))
    svg = svg_wrap(W, H, "De-esser detection band and history", "".join(s))
    blab = float_label(xa + 10, TOP + 10, col, [("5.5 – 11.5 kHz", TEXT)])
    modes = ''
    listen = ''
    meters = meters_glass(f"right: 14px; top: {hy + 12}px; width: 116px; height: {hh - 150}px", 0,
                          [meter(hh - 210, -10, -18, "IN"), meter(hh - 210, -6.3, 0, "GR", gr=True), meter(hh - 210, -12, -20, "OUT")])
    ctl = f"""<div style="display: flex; align-items: center; gap: 18px; padding: 8px 18px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 10px">{dd("Single vocal", 130, "MODE")}</div>
<div style="flex: 1; display: flex; justify-content: center; gap: 14px; align-items: flex-end">{knob("THRESHOLD", "−26.0 dB", 0.48, col, 64, hover=True)}{knob("RANGE", "6.0 dB", 0.25, col, 64)}</div>
<div style="display: flex; flex-direction: column; gap: 10px; align-items: flex-end">{adv_btn()}{tbtn("Listen")}</div></div>"""
    panel = glass(f"left: 14px; right: 144px; bottom: {BOT + 14}px; height: 112px", ctl, 16)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), "|", bb("Bypass", ic="power")])
    return page("De-esser", W, H, svg + blab + modes + listen + meters + panel + top_bar("De-esser", "Vocal · Gentle") + bbar)


def mb_board():
    """Pro-MB-style: you place your own bands; the rest of the spectrum stays untouched."""
    W, H = 920, 560
    TOP, BOT = 44, 34
    DH = H - TOP - BOT
    rng = 24
    zero_y = TOP + DH * 0.40
    def yy(db):
        return zero_y - db / rng * (DH * 0.40)
    bands = [
        {"lo": 42, "hi": 165, "slope": (24, 24), "range": -9.0, "gr": -5.6, "c": BANDS[0], "mode": "Compress", "name": "Low end"},
        {"lo": 2300, "hi": 6200, "slope": (12, 24), "range": -7.0, "gr": -3.8, "c": BANDS[4], "mode": "Compress", "name": "Harshness"},
        {"lo": 9500, "hi": 22000, "slope": (24, 6), "range": 5.0, "gr": 2.4, "c": BANDS[5], "mode": "Compress ↑", "name": "Air"},
    ]
    sel = 1

    def shape(b, f):
        lf = math.log10(f)
        la, lb = math.log10(b["lo"]), math.log10(b["hi"])
        wa = 0.9 / (b["slope"][0] / 6) ** 0.8
        wb = 0.9 / (b["slope"][1] / 6) ** 0.8
        if lf < la:
            t = max(0.0, 1 - (la - lf) / wa)
        elif lf > lb:
            t = max(0.0, 1 - (lf - lb) / wb)
        else:
            return 1.0
        return 0.5 - 0.5 * math.cos(math.pi * t)

    spec = spectrum(9, [(70, 16, 0.2), (250, 6, 0.3), (3500, 7, 0.22), (12000, 2, 0.2)], base=-46, tilt=4)
    s = [freq_grid(W, TOP, DH, rng, [], labels_y=TOP + DH - 150)]
    for d in (-18, -12, -6, 0, 6):
        y = yy(d)
        s.append(f'<line x1="0" y1="{y:.1f}" x2="{W}" y2="{y:.1f}" stroke="{GRID2 if d == 0 else GRID}"/>'
                 f'<text x="{W - 10}" y="{y - 4:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9.5" fill="{SCALE}">{"+" if d > 0 else ""}{d}</text>')
    sp = [(fx(f, 0, W), TOP + DH * (-v / 90)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(sp)}L{W} {H}L0 {H}Z" fill="url(#specfill)"/>')
    total = [sum(b["gr"] * shape(b, f) for b in bands) for f in FREQS]
    post = [(fx(f, 0, W), TOP + DH * (-(v + t) / 90)) for f, v, t in zip(FREQS, spec, total)]
    s.append(f'<path d="{P(post)}" fill="none" stroke="#dfe8ff" stroke-opacity="0.5" stroke-width="1.1"/>')
    # untouched gap marker
    ga, gb = fx(165, 0, W), fx(2300, 0, W)
    s.append(f'<text x="{(ga + gb) / 2:.1f}" y="{zero_y + 22:.1f}" text-anchor="middle" font-family="Inter, sans-serif" font-size="11" fill="{LABEL}" fill-opacity="0.8">untouched</text>')
    # hover preview of a new band + the add button
    pa, pb = fx(420, 0, W), fx(1100, 0, W)
    s.append(f'<rect x="{pa:.1f}" y="{TOP + 6}" width="{pb - pa:.1f}" height="{DH - 12}" rx="10" fill="{ACC}" fill-opacity="0.05" stroke="{ACC}" stroke-opacity="0.45" stroke-dasharray="4 5"/>')
    for i, b in enumerate(bands):
        col = b["c"]
        on = i == sel
        xa, xb = fx(b["lo"], 0, W), fx(b["hi"], 0, W)
        pts_r = [(fx(f, 0, W), yy(b["range"] * shape(b, f))) for f in FREQS if shape(b, f) > 0.001]
        pts_g = [(fx(f, 0, W), yy(b["gr"] * shape(b, f))) for f in FREQS if shape(b, f) > 0.001]
        gid, hid = uid("mbz"), uid("mbh")
        up = b["range"] > 0
        # potential range (hatched, faint)
        s.append(f'<defs><pattern id="{hid}" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line x1="0" y1="0" x2="0" y2="6" stroke="{col}" stroke-opacity="{0.28 if on else 0.14}" stroke-width="1.4"/></pattern></defs>')
        s.append(f'<path d="{P(pts_r)}L{pts_r[-1][0]:.1f} {zero_y:.1f}L{pts_r[0][0]:.1f} {zero_y:.1f}Z" fill="url(#{hid})"/>')
        s.append(f'<path d="{P(pts_r)}" fill="none" stroke="{col}" stroke-opacity="{0.7 if on else 0.35}" stroke-width="1" stroke-dasharray="3 4"/>')
        # live gain change (bright, gradient)
        s.append(band_fill(pts_g, zero_y, col, on))
        if on:
            s.append(glow_curve(pts_g, color="#e6fbff", glow=col, w=2))
        # crossover lines with slope tabs
        for x, sl in ((xa, b["slope"][0]), (xb, b["slope"][1])):
            s.append(f'<line x1="{x:.1f}" y1="{TOP + 8}" x2="{x:.1f}" y2="{TOP + DH - 8}" stroke="{col}" stroke-opacity="{0.55 if on else 0.22}" stroke-width="{1.4 if on else 1}"/>')
            if on:
                s.append(f'<rect x="{x - 15:.1f}" y="{TOP + DH - 176}" width="30" height="16" rx="5" fill="rgba(8,11,17,0.85)" stroke="{col}" stroke-opacity="0.7"/>'
                         f'<text x="{x:.1f}" y="{TOP + DH - 164.5}" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="9" fill="{TEXT}">{sl}</text>')
        cx = fx(math.sqrt(b["lo"] * b["hi"]), 0, W)
        # range handle
        s.append(f'<rect x="{cx - 9:.1f}" y="{yy(b["range"]) - 2:.1f}" width="18" height="4" rx="2" fill="{col}" fill-opacity="{1 if on else 0.6}"/>')
        s.append(orb(cx, zero_y, col, i + 1, on))
        s.append(f'<text x="{cx:.1f}" y="{TOP + 70}" text-anchor="middle" font-family="Inter, sans-serif" font-size="11" font-weight="600" fill="{col}" fill-opacity="{1 if on else 0.75}">{b["name"]}</text>')
        s.append(f'<text x="{cx:.1f}" y="{TOP + 85}" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="10" fill="{TEXT}" fill-opacity="0.85">{b["gr"]:+.1f} dB</text>')
    tp = [(fx(f, 0, W), yy(t)) for f, t in zip(FREQS, total)]
    s.append(glow_curve(tp, w=2.2))
    svg = svg_wrap(W, H, "Multi-band display with freely placed bands", "".join(s))
    add = (f'<div style="position: absolute; left: {(pa + pb) / 2 - 15:.0f}px; top: {TOP + 54}px; z-index: 2">'
           f'<button type="button" aria-label="Add band here" style="width: 30px; height: 30px; border-radius: 15px; border: 0; background: linear-gradient(180deg, {ACC}, {ACC_D}); color: #fff; font: 600 18px {SANS}; line-height: 30px; box-shadow: 0 0 16px rgba(91,155,255,0.6); cursor: pointer">+</button></div>')
    b = bands[sel]
    col = b["c"]
    knobs = (knob("THRESHOLD", "−22 dB", 0.52, col, 62, hover=True, ring=0.66)
             + knob("RANGE", "−7.0 dB", 0.36, col, 56, bipolar=True)
             + knob("ATTACK", "10 ms", 0.4, col, 48) + knob("RELEASE", "120 ms", 0.5, col, 48)
             + knob("OUTPUT", "+0.0 dB", 0.5, col, 48, bipolar=True))
    inner = f"""<div style="display: flex; align-items: center; gap: 14px; padding: 8px 14px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 8px">
<div style="display: flex; gap: 6px">{ibtn('power', 'Band bypass', color=col)}{ibtn('solo', 'Solo band')}</div>
{seg(["Compress", "Expand"], 0, small=True)}</div>
<div style="display: flex; align-items: flex-end">{knobs}</div>
<div style="display: flex; flex-direction: column; gap: 8px; align-items: flex-end; margin-left: auto">
<div style="display: flex; gap: 6px; align-items: center"><span style="font: 600 13px {MONO}; color: {col}">2</span>{ibtn('close', 'Delete band', color=RED)}</div>
{tbtn("Expert " + icon("chev", 11))}</div></div>"""
    bx = fx(math.sqrt(b["lo"] * b["hi"]), 0, W)
    pw = 640
    pleft = max(14, min(W - pw - 14, bx - pw / 2))
    arrow = (f'<div style="position: absolute; left: {bx - 8:.0f}px; bottom: {BOT + 14 + 128 - 1}px; width: 0; height: 0; border-left: 8px solid transparent; '
             f'border-right: 8px solid transparent; border-bottom: 8px solid {col}; filter: drop-shadow(0 0 6px {col}); z-index: 3"></div>')
    panel = glass(f"left: {pleft:.0f}px; bottom: {BOT + 14}px; width: {pw}px; height: 128px; border-top: 2px solid {col}", inner, 16)
    lab = float_label(fx(6200, 0, W) + 10, yy(b["gr"]) + 6, col, [("2.3 – 6.2 kHz", TEXT), ("GR −3.8", col)])
    rng_btn = f'<div style="position: absolute; right: 14px; top: {TOP + 12}px; display: flex; align-items: center; gap: 8px; z-index: 2">{seg(["6", "12", "24", "30"], 2, small=True)}<span style="font: 500 10px {SANS}; color: {LABEL}">dB</span></div>'
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Phase", "Dynamic"), "|", bb("Analyzer", "Pre · Post", True, "spec"), "|", bb("Channel", "Stereo"), "|", bb("Dry / Wet", "100%"), bb("Out", "+0.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Multi-Band Compressor", W, H, svg + add + lab + rng_btn + arrow + panel + top_bar("Multi-Band Compressor", "Mix Bus · Tame and Lift") + bbar)


def filter_board():
    W, H = 920, 560
    TOP, BOT = 44, 34
    DH = H - TOP - BOT
    rng = 30
    units = [{"kind": "lp", "f": 2400, "q": 3.2, "slope": 24, "c": 5}, {"kind": "hp", "f": 90, "q": 0.9, "slope": 12, "c": 1}]
    spec = spectrum(17, [(90, 12, 0.2), (700, 6, 0.3), (3000, 6, 0.3)], base=-48, tilt=4)
    s = [freq_grid(W, TOP, DH, rng, [-24, -12, 0, 12, 24], labels_y=TOP + DH - 104)]
    tot = [sum(band_db(u, f) for u in units) for f in FREQS]
    sp = [(fx(f, 0, W), TOP + DH * (-(v + t) / 90)) for f, v, t in zip(FREQS, spec, tot)]
    s.append(f'<path d="{P(sp)}L{W} {H}L0 {H}Z" fill="url(#specfill)"/>')
    zero = gy(0, TOP, DH, rng)
    for i, u in enumerate(units):
        pts = [(fx(f, 0, W), gy(max(-40, min(40, band_db(u, f))), TOP, DH, rng)) for f in FREQS]
        s.append(band_fill(pts, zero, BANDS[u["c"]], i == 0))
    tp = [(fx(f, 0, W), gy(max(-40, min(40, t)), TOP, DH, rng)) for f, t in zip(FREQS, tot)]
    s.append(glow_curve(tp))
    xa, xb = fx(900, 0, W), fx(6000, 0, W)
    my = zero - 70
    s.append(f'<line x1="{xa:.1f}" y1="{my:.1f}" x2="{xb:.1f}" y2="{my:.1f}" stroke="{BANDS[5]}" stroke-width="4" stroke-opacity="0.35" stroke-linecap="round"/>'
             f'<circle cx="{fx(2400, 0, W):.1f}" cy="{my:.1f}" r="3.5" fill="{BANDS[5]}"/>')
    for i, u in enumerate(units):
        x = fx(u["f"], 0, W)
        s.append(orb(x, gy(band_db(u, u["f"]), TOP, DH, rng), BANDS[u["c"]], i + 1, i == 0))
    svg = svg_wrap(W, H, "Filter display", "".join(s))
    col = BANDS[5]
    mods = glass(f"left: 14px; top: {TOP + 14}px; width: 190px; height: 156px",
                 f'<div style="display: flex; flex-direction: column; gap: 8px; padding: 12px">{cap("MODULATION")}'
                 + "".join(f'<div style="display: flex; align-items: center; gap: 8px; font: 500 12px {SANS}; color: {TEXT}"><span style="width: 10px; height: 10px; border-radius: 3px; background: {c}; box-shadow: 0 0 8px {c}"></span>{t}</div>' for t, c in [("LFO 1 · 1/4 · sine", BANDS[5]), ("Envelope follower", BANDS[3])])
                 + f'<span style="font: 500 12px {SANS}; color: {LABEL}">+ Add source</span><div style="margin-top: 2px">{seg(["Serial", "Parallel"], 0, small=True)}</div></div>', 14)
    mlab = float_label(xa, my - 32, col, [("LFO 1 → cutoff", TEXT), ("±1.4 oct", col)])
    knobs = (knob("CUTOFF", "2.40 kHz", 0.62, col, 52, hover=True) + knob("RESONANCE", "62%", 0.62, col, 52) + knob("DRIVE", "3.0 dB", 0.3, col, 44) + knob("PAN", "C", 0.5, col, 40, bipolar=True))
    inner = f"""<div style="display: flex; align-items: center; gap: 12px; padding: 10px 14px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 8px"><div style="display: flex; gap: 6px">{ibtn('power', 'Unit bypass', color=col)}{ibtn('solo', 'Solo unit')}</div>{dd("Low pass", 104)}{dd("24 dB/oct", 104)}</div>
<div style="display: flex">{knobs}</div>
<div style="display: flex; flex-direction: column; gap: 8px; align-items: center; margin-left: auto"><span style="font: 600 13px {MONO}; color: {col}">1</span>{ibtn('close', 'Delete unit', color=RED)}</div></div>"""
    bx = fx(2400, 0, W)
    pw = 520
    panel = glass(f"left: {max(14, min(W - pw - 14, bx - pw / 2)):.0f}px; bottom: {BOT + 14}px; width: {pw}px; height: 120px; border-top: 2px solid {col}", inner, 16)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Oversampling", "2×", True), "|", bb("Channel", "Stereo"), "|", bb("Dry / Wet", "100%"), bb("Out", "+0.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Filter", W, H, svg + mods + mlab + panel + top_bar("Filter", "Sweeps · Slow Open") + bbar)


def sat_board():
    W, H = 920, 560
    TOP, BOT = 44, 34
    DH = H - TOP - BOT
    xs = [180, 2200]
    edges = [10] + xs + [30000]
    drives = [0.35, 0.7, 0.45]
    names = ["Warm tape", "Tube push", "Soft clip"]
    cols = [BANDS[1], BANDS[0], BANDS[4]]
    spec = spectrum(13, [(80, 14, 0.2), (1200, 5, 0.3), (5000, 4, 0.3)], base=-48, tilt=4)
    s = [freq_grid(W, TOP, DH, 30, [], labels_y=TOP + DH - 156)]
    sp = [(fx(f, 0, W), TOP + DH * (-v / 90)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(sp)}L{W} {H}L0 {H}Z" fill="url(#specfill)"/>')
    for i in range(3):
        xa, xb = fx(edges[i], 0, W), fx(edges[i + 1], 0, W)
        sel = i == 1
        gid = uid("sr")
        s.append(f'<defs><linearGradient id="{gid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{cols[i]}" stop-opacity="{0.18 if sel else 0.07}"/><stop offset="1" stop-color="{cols[i]}" stop-opacity="0"/></linearGradient></defs>')
        s.append(f'<rect x="{xa:.1f}" y="{TOP}" width="{xb - xa:.1f}" height="{DH}" fill="url(#{gid})"/>')
        cx, cy, r = (xa + xb) / 2, TOP + DH * 0.30, 44
        pts = []
        for k in range(61):
            t = -1 + 2 * k / 60
            d = 1 + drives[i] * 6
            pts.append((cx + t * r, cy - math.tanh(t * d) / math.tanh(d) * r))
        s.append(f'<rect x="{cx - r - 8:.1f}" y="{cy - r - 8:.1f}" width="{2 * r + 16}" height="{2 * r + 16}" rx="14" fill="rgba(0,0,0,0.35)" stroke="{cols[i]}" stroke-opacity="{0.6 if sel else 0.25}"/>')
        s.append(f'<line x1="{cx - r:.1f}" y1="{cy + r:.1f}" x2="{cx + r:.1f}" y2="{cy - r:.1f}" stroke="{GRID2}" stroke-dasharray="2 4"/>')
        s.append(glow_curve(pts, color="#ffffff" if sel else cols[i], glow=cols[i], w=2.2))
        s.append(f'<text x="{cx:.1f}" y="{cy + r + 30:.1f}" text-anchor="middle" font-family="Inter, sans-serif" font-size="12" font-weight="600" fill="{cols[i]}">{names[i]}</text>')
        s.append(f'<text x="{cx:.1f}" y="{cy + r + 46:.1f}" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="11" fill="{TEXT}">drive {int(drives[i] * 100)}%</text>')
    for x in xs:
        px = fx(x, 0, W)
        s.append(f'<line x1="{px:.1f}" y1="{TOP}" x2="{px:.1f}" y2="{H}" stroke="rgba(255,255,255,0.22)"/><rect x="{px - 4:.1f}" y="{TOP + DH * 0.30 - 14:.1f}" width="8" height="28" rx="4" fill="#e9eef7" fill-opacity="0.9"/>')
    svg = svg_wrap(W, H, "Multiband saturation display", "".join(s))
    col = cols[1]
    ctl = f"""<div style="display: flex; align-items: center; gap: 18px; padding: 8px 18px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 10px">{dd("Tube push", 132, "BAND 2 STYLE")}{toggle("Auto level", True)}</div>
<div style="flex: 1; display: flex; justify-content: center; gap: 14px; align-items: flex-end">{knob("DRIVE", "70%", 0.7, col, 68, hover=True)}{knob("TONE", "+1.5", 0.58, col, 60, bipolar=True)}{knob("DRY / WET", "80%", 0.8, col, 60)}</div>
<div style="display: flex; flex-direction: column; gap: 10px; align-items: flex-end">{adv_btn()}{tbtn("+ Modulation")}</div></div>"""
    panel = glass(f"left: 14px; right: 14px; bottom: {BOT + 14}px; height: 124px; border-top: 2px solid {col}", ctl, 16)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), "|", bb("Out", "−1.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Saturation", W, H, svg + panel + top_bar("Saturation", "Drums · Crunch Bus") + bbar)


def delay_board():
    W, H = 920, 560
    TOP, BOT = 44, 34
    DH = 236
    s = []
    beats = 8
    x0, x1 = 50, W - 30
    for b in range(beats * 4 + 1):
        x = x0 + (x1 - x0) * b / (beats * 4)
        s.append(f'<line x1="{x:.1f}" y1="{TOP + 10}" x2="{x:.1f}" y2="{TOP + DH}" stroke="{GRID2 if b % 4 == 0 else GRID}"/>')
        if b % 4 == 0:
            s.append(f'<text x="{x + 4:.1f}" y="{TOP + DH - 8}" font-family="JetBrains Mono, monospace" font-size="9.5" fill="{SCALE}">{b // 4 + 1}</text>')
    mid = TOP + 10 + (DH - 10) / 2
    s.append(f'<line x1="{x0}" y1="{mid:.1f}" x2="{x1}" y2="{mid:.1f}" stroke="{GRID2}"/>')
    s.append(f'<text x="16" y="{mid - 40:.1f}" font-family="Inter, sans-serif" font-size="10" font-weight="600" fill="{LABEL}">L</text><text x="16" y="{mid + 48:.1f}" font-family="Inter, sans-serif" font-size="10" font-weight="600" fill="{LABEL}">R</text>')
    amp = 92
    s.append(f'<rect x="{x0 - 2}" y="{mid - amp:.1f}" width="4" height="{amp * 2}" rx="2" fill="{CURVE}"/>')
    for k in range(1, 14):
        for t, top, col in [(3 * k, True, BANDS[4]), (4 * k, False, BANDS[1])]:
            if t > beats * 4:
                continue
            x = x0 + (x1 - x0) * t / (beats * 4)
            hh = amp * (0.74 ** k)
            y = mid - hh if top else mid
            gid = uid("tap")
            s.append(f'<defs><linearGradient id="{gid}" x1="0" y1="{0 if top else 1}" x2="0" y2="{1 if top else 0}"><stop offset="0" stop-color="{col}"/><stop offset="1" stop-color="{col}" stop-opacity="0.25"/></linearGradient></defs>')
            s.append(f'<rect x="{x - 2.5:.1f}" y="{y:.1f}" width="5" height="{hh:.1f}" rx="2.5" fill="url(#{gid})"/>')
            if k == 1:
                s.append(orb(x, (mid - hh) if top else (mid + hh), col, "L" if top else "R", True, r=6))
    FH = 112
    fy = TOP + DH + 1
    fu = [{"kind": "hp", "f": 250, "q": 0.7, "slope": 12}, {"kind": "lp", "f": 5200, "q": 1.4, "slope": 12}]
    s.append(f'<line x1="0" y1="{fy}" x2="{W}" y2="{fy}" stroke="rgba(255,255,255,0.08)"/>')
    s.append(freq_grid(W, fy, FH, 30, [], labels_y=fy + FH - 8))
    tot = [(fx(f, 0, W), gy(max(-40, min(40, sum(band_db(u, f) for u in fu))), fy, FH, 30)) for f in FREQS]
    s.append(f'<path d="{P(tot)}L{W} {fy + FH}L0 {fy + FH}Z" fill="url(#postfill)"/>')
    s.append(glow_curve(tot, w=2))
    for u, c in zip(fu, [BANDS[4], BANDS[1]]):
        s.append(orb(fx(u["f"], 0, W), gy(band_db(u, u["f"]), fy, FH, 30), c, "", False, r=5.5))
    s.append(f'<text x="14" y="{fy + 18}" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">FEEDBACK FILTER</text>')
    svg = svg_wrap(W, H, "Delay taps and feedback filter", "".join(s))
    ctl = f"""<div style="display: flex; align-items: center; gap: 18px; padding: 8px 18px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 10px">{dd("Tape", 120, "CHARACTER")}{toggle("Sync to tempo", True)}</div>
<div style="flex: 1; display: flex; justify-content: center; gap: 12px; align-items: flex-end">{knob("TIME L", "1/8 dot", 0.375, BANDS[4], 62, hover=True)}{knob("TIME R", "1/4", 0.5, BANDS[1], 62)}{knob("FEEDBACK", "38%", 0.38, ACC, 62)}{knob("DRY / WET", "24%", 0.24, ACC, 62)}</div>
<div style="display: flex; flex-direction: column; gap: 10px; align-items: flex-end">{adv_btn()}{tbtn("Ping-pong")}</div></div>"""
    panel = glass(f"left: 14px; right: 14px; bottom: {BOT + 14}px; height: 120px", ctl, 16)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Tempo", "Host 92 BPM"), "|", bb("Channel", "Stereo"), "|", bb("Out", "+0.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Tape Delay", W, H, svg + panel + top_bar("Tape Delay", "Vocal · Dotted Throw") + bbar)


def reverb_board():
    W, H = 920, 560
    TOP, BOT = 44, 34
    DH = 252
    tmax = 4.0

    def decay(f):
        lf = math.log10(f)
        return 2.6 - 0.9 * max(0, lf - 3.2) - 0.5 * max(0, 2.1 - lf)
    s = [freq_grid(W, TOP, DH, 30, [], labels_y=TOP + DH - 8)]
    for t in (1, 2, 3):
        y = TOP + DH - DH * t / tmax
        s.append(f'<line x1="0" y1="{y:.1f}" x2="{W}" y2="{y:.1f}" stroke="{GRID}"/><text x="{W - 10}" y="{y - 4:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9.5" fill="{SCALE}">{t} s</text>')
    # decay "waterfall": stacked translucent decaying contours
    for k in range(9):
        scale = 1 - k * 0.11
        pts = [(fx(f, 0, W), TOP + DH - DH * decay(f) * scale / tmax) for f in FREQS]
        op = 0.20 * (1 - k / 9)
        s.append(f'<path d="{P(pts)}L{W} {TOP + DH}L0 {TOP + DH}Z" fill="{ACC}" fill-opacity="{op:.3f}"/>')
    pts = [(fx(f, 0, W), TOP + DH - DH * decay(f) / tmax) for f in FREQS]
    s.append(glow_curve(pts))
    for f, c in [(120, BANDS[1]), (1600, ACC), (8000, BANDS[4])]:
        s.append(orb(fx(f, 0, W), TOP + DH - DH * decay(f) / tmax, c, "", f == 1600, r=6))
    s.append(f'<text x="14" y="{TOP + 22}" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">DECAY BY FREQUENCY</text>')
    EH = 92
    ey = TOP + DH + 1
    eu = [{"kind": "lshelf", "f": 200, "g": -3, "q": 0.7}, {"kind": "hshelf", "f": 6000, "g": -4, "q": 0.7}]
    s.append(f'<line x1="0" y1="{ey}" x2="{W}" y2="{ey}" stroke="rgba(255,255,255,0.08)"/>')
    s.append(freq_grid(W, ey, EH, 12, [0], labels_y=ey + EH - 8))
    tp = [(fx(f, 0, W), gy(sum(band_db(u, f) for u in eu), ey, EH, 12)) for f in FREQS]
    s.append(glow_curve(tp, w=2))
    s.append(f'<text x="14" y="{ey + 18}" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.4" fill="{LABEL}">POST EQ</text>')
    svg = svg_wrap(W, H, "Reverb decay and post EQ", "".join(s))
    dl = float_label(fx(1600, 0, W) + 16, TOP + DH - DH * decay(1600) / tmax - 36, ACC, [("1.6 kHz", TEXT), ("2.4 s", ACC)])
    ctl = f"""<div style="display: flex; align-items: center; gap: 18px; padding: 8px 18px; height: 100%; box-sizing: border-box">
<div style="display: flex; flex-direction: column; gap: 10px">{dd("Large hall · 3.2 s", 160, "SPACE")}{seg(["Algorithmic", "Impulse"], 1, small=True)}</div>
<div style="flex: 1; display: flex; justify-content: center; gap: 12px; align-items: flex-end">{knob("SIZE", "68%", 0.68, ACC, 62, hover=True)}{knob("DECAY", "112%", 0.56, ACC, 62)}{knob("BRIGHTNESS", "−1.5", 0.45, ACC, 62, bipolar=True)}{knob("DRY / WET", "22%", 0.22, ACC, 62)}</div>
<div style="display: flex; flex-direction: column; gap: 10px; align-items: flex-end">{adv_btn()}{tbtn("Freeze")}</div></div>"""
    panel = glass(f"left: 14px; right: 14px; bottom: {BOT + 14}px; height: 120px", ctl, 16)
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Stereo"), "|", bb("Out", "+0.0 dB"), "|", bb("Bypass", ic="power")])
    return page("Space Designer", W, H, svg + dl + panel + top_bar("Space Designer", "Vocal · Velvet Hall") + bbar)


def components_board():
    W, H = 1320, 940

    def card(title, inner, w=None, grow=False):
        width = f"width: {w}px; " if w else ""
        return (f'<div style="{width}{"flex: 1; " if grow else ""}display: flex; flex-direction: column; gap: 14px; padding: 18px; box-sizing: border-box; '
                f'background: {GLASS}; border: 1px solid {GLASS_BD}; border-radius: 16px; box-shadow: inset 0 1px 0 rgba(255,255,255,0.06), 0 18px 40px rgba(0,0,0,0.35)">{cap(title)}{inner}</div>')
    knobs = ('<div style="display: flex; gap: 14px; align-items: flex-end; padding-top: 18px">'
             + knob("IDLE", "50%", 0.5, ACC, 60) + knob("HOVER", "50%", 0.5, ACC, 60, hover=True)
             + knob("DRAG", "−4.5 dB", 0.42, ACC, 60, hover=True, bipolar=True, bubble="−4.52 dB")
             + knob("AUTOMATED", "120 ms", 0.55, ACC, 60, auto=True) + knob("BAND", "420 Hz", 0.45, BANDS[2], 60)
             + knob("OFF", "—", 0.0, ACC, 48, dim=True) + knob("SMALL", "2 ms", 0.2, ACC, 38) + '</div>'
             f'<span style="font: 400 12px {SANS}; color: {LABEL}">Drag up/down, speed-sensitive · Shift fine · wheel · double-click types a value · Cmd- or Option-click resets</span>')
    typein = (f'<div style="display: flex; gap: 12px; align-items: center"><div style="width: 120px; height: 28px; display: flex; align-items: center; padding: 0 10px; box-sizing: border-box; background: rgba(0,0,0,0.4); box-shadow: 0 0 0 1px {ACC}, 0 0 14px rgba(91,155,255,0.35); border-radius: 8px; font: 500 12px {MONO}; color: {TEXT}">C#2+13<span style="width: 1px; height: 14px; background: {TEXT}; margin-left: 2px"></span></div>'
              f'<span style="font: 400 12px {SANS}; color: {LABEL}">accepts 2k · A4 · C#2+13 · 50% · 2x (+6 dB) · −3</span></div>')
    controls = (f'<div style="display: flex; gap: 16px; align-items: center; flex-wrap: wrap">{toggle("On", True)}{toggle("Off", False)}{seg(["Clean", "Classic", "Opto", "Vocal"], 1)}'
                f'{dd("Bell", 96)}{tbtn("Side chain")}{tbtn("Grab", True)}{ibtn("power", "Bypass", color=ACC)}{ibtn("undo", "Undo")}</div>')
    colours = '<div style="display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 10px">' + "".join(
        f'<div style="display: flex; flex-direction: column; gap: 5px"><span style="height: 34px; border-radius: 9px; background: {c}; box-shadow: inset 0 0 0 1px rgba(255,255,255,0.08)"></span><span style="font: 500 10px {MONO}; color: {LABEL}">{n}</span></div>'
        for n, c in [("accent", ACC), ("curve", CURVE), ("level", LEVEL), ("reduction", RED), ("ok", OK), ("band 1", BANDS[0]), ("band 2", BANDS[1]), ("band 3", BANDS[2]), ("band 4", BANDS[3]), ("band 5", BANDS[4]), ("band 6", BANDS[5]), ("warn", WARN), ("window", W_TOP), ("deep", W_BOT), ("glass", "rgba(19,25,35,0.9)")]) + '</div>'
    typo = (f'<div style="display: flex; flex-direction: column; gap: 6px"><span style="font: 600 15px {SANS}; letter-spacing: -0.01em">Channel EQ · Inter Semibold 15</span>'
            f'<span style="font: 500 12px {SANS}">Controls · Inter Medium 12</span><span style="font: 600 9px {SANS}; letter-spacing: 0.16em; color: {LABEL}">CAPTIONS · INTER SEMIBOLD 9, TRACKED</span>'
            f'<span style="font: 500 13px {MONO}">−4.52 dB · 420 Hz · Q 2.60 · JetBrains Mono</span></div>')
    motion = (f'<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px 16px; font: 400 12px {SANS}; color: {LABEL}">'
              + "".join(f'<span>{a}</span><span style="font: 500 12px {MONO}; color: {TEXT}">{b}</span>' for a, b in [
                  ("Hover glow in / out", "90 / 160 ms"), ("Floating panel", "140 ms slide + fade"), ("Panel follows band", "120 ms glide"),
                  ("Menus", "110 ms"), ("Frame rate", "display (60/120 Hz)"), ("Glass", "16 px blur, 66% fill"), ("Idle window", "no repaint")]) + '</div>')
    menu = (f'<div style="width: 196px; padding: 5px; background: rgba(16,21,30,0.96); box-shadow: 0 0 0 1px {GLASS_BD}, 0 18px 40px rgba(0,0,0,0.55); border-radius: 12px">'
            + "".join(f'<div style="display: flex; align-items: center; gap: 8px; height: 26px; padding: 0 10px; border-radius: 7px; background: {"linear-gradient(180deg, rgba(91,155,255,0.34), rgba(47,111,216,0.28))" if i == 0 else "transparent"}; font: 500 12px {SANS}; color: {TEXT}">{t}</div>'
                      for i, t in enumerate(["Bell", "Low shelf", "Low cut", "High shelf", "High cut", "Notch", "Band pass", "Tilt shelf", "Flat tilt", "All pass"])) + '</div>')
    presets = f"""<div style="width: 340px; display: flex; flex-direction: column; gap: 10px; padding: 12px; background: rgba(16,21,30,0.96); box-shadow: 0 0 0 1px {GLASS_BD}, 0 18px 40px rgba(0,0,0,0.55); border-radius: 14px">
<label style="display: flex; align-items: center; gap: 8px; height: 30px; padding: 0 10px; background: rgba(0,0,0,0.35); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.06); border-radius: 9px">{icon("search", 13)}<input type="text" value="vocal" aria-label="Search presets" style="flex: 1; background: none; border: 0; outline: none; color: {TEXT}; font: 500 12px {SANS}"></label>
{seg(["All", "Favourites", "Recent", "Mine"], 0, small=True)}
<div style="display: flex; gap: 10px"><div style="display: flex; flex-direction: column; gap: 2px; width: 96px">{''.join(f'<span style="font: 500 12px {SANS}; padding: 4px 8px; border-radius: 6px; color: {TEXT if i == 1 else LABEL}; background: {"rgba(91,155,255,0.20)" if i == 1 else "transparent"}">{t}</span>' for i, t in enumerate(["Drums", "Vocal", "Bass", "Mix bus", "Master"]))}</div>
<div style="flex: 1; display: flex; flex-direction: column; gap: 2px">{''.join(f'<div style="display: flex; justify-content: space-between; align-items: center; font: 500 12px {SANS}; padding: 4px 8px; border-radius: 6px; color: {TEXT}; background: {"rgba(255,255,255,0.06)" if i == 0 else "transparent"}">{t}{icon("star", 12, WARN if fav else "#3a4558")}</div>' for i, (t, fav) in enumerate([("Air and Body", True), ("De-mud", False), ("Presence lift", True), ("Telephone", False), ("Warm close", False)]))}</div></div>
<div style="display: flex; gap: 6px; justify-content: flex-end">{tbtn("Copy")}{tbtn("Paste")}{tbtn("Save as…", True)}</div></div>"""
    analyzer = f"""<div style="width: 310px; display: flex; flex-direction: column; gap: 10px; padding: 14px; background: rgba(16,21,30,0.96); box-shadow: 0 0 0 1px {GLASS_BD}, 0 18px 40px rgba(0,0,0,0.55); border-radius: 14px">
<div style="display: flex; gap: 6px">{tbtn("Pre", True)}{tbtn("Post", True)}{tbtn("SC / Ext")}</div>
{''.join(f'<div style="display: flex; justify-content: space-between; align-items: center"><span style="font: 500 11px {SANS}; color: {LABEL}">{k}</span>{v}</div>' for k, v in [("Range", seg(["60", "90", "120"], 1, small=True)), ("Resolution", seg(["Low", "Med", "High", "Max"], 2, small=True)), ("Speed", seg(["V.fast", "Fast", "Med", "Slow", "V.slow"], 2, small=True)), ("Tilt", seg(["0", "1.5", "3", "4.5", "6"], 3, small=True))])}
<div style="display: flex; gap: 14px">{toggle("Freeze", False)}{toggle("Peak hold", True)}{toggle("Grab", True)}</div></div>"""
    meters = (f'<div style="display: flex; gap: 20px; align-items: flex-start">{meter(160, -3.2, -12.0, "PEAK")}{meter(160, -6.0, 0, "GR", gr=True)}{meter(160, -0.4, -6.0, "HOT", color=WARN)}{meter(160, -1.0, -8.0, "TP OK", color=OK)}'
              f'<div style="display: flex; flex-direction: column; gap: 8px; font: 400 12px {SANS}; color: {LABEL}; width: 190px"><span>Peak: instant rise, 20 dB/s fall, 1.5 s hold tick; click the number to reset.</span><span>Inner bar: RMS or loudness.</span><span>GR follows the engine exactly.</span></div></div>')
    body = f"""<div style="position: absolute; inset: 0; display: flex; flex-direction: column; gap: 16px; padding: 22px">
<div style="display: flex; align-items: center; gap: 14px">{logo(28)}<span style="font: 600 24px {SANS}; letter-spacing: -0.02em">Shared components</span><span style="font: 400 13px {SANS}; color: {LABEL}">one library for every plug-in · drawn by our own code · Inter + JetBrains Mono (OFL)</span></div>
<div style="display: flex; gap: 16px">{card("KNOBS", knobs + typein, grow=True)}{card("COLOURS", colours, w=430)}</div>
<div style="display: flex; gap: 16px">{card("CONTROLS", controls + typo, grow=True)}{card("MOTION", motion, w=430)}</div>
<div style="display: flex; gap: 16px; align-items: flex-start">{card("PRESET BROWSER", presets, w=378)}{card("ANALYZER SETTINGS", analyzer, w=348)}{card("SHAPE MENU", menu, w=234)}{card("METERS", meters, grow=True)}</div></div>"""
    return page("Shared components", W, H, body)


BOARDS = {
    "CompressorAdvanced.dc.html": lambda: comp_board(True),
    "Main.dc.html": eq_board, "MultiBand.dc.html": mb_board, "Filter.dc.html": filter_board,
    "Compressor.dc.html": comp_board, "Limiter.dc.html": lim_board, "Gate.dc.html": gate_board, "DeEsser.dc.html": deess_board,
    "Reverb.dc.html": reverb_board, "Delay.dc.html": delay_board, "Saturation.dc.html": sat_board,
    "Components.dc.html": components_board,
}
SIZES = {"Main.dc.html": (920, 560), "MultiBand.dc.html": (920, 560), "Filter.dc.html": (920, 560), "Compressor.dc.html": (820, 520),
         "Limiter.dc.html": (820, 520), "Gate.dc.html": (820, 520), "DeEsser.dc.html": (820, 520), "Reverb.dc.html": (920, 560),
         "Delay.dc.html": (920, 560), "Saturation.dc.html": (920, 560), "Components.dc.html": (1320, 940)}
if __name__ == "__main__":
    for name in (sys.argv[2:] or list(BOARDS)):
        html = BOARDS[name]()
        with open(os.path.join(OUT, name), "w") as fh:
            fh.write(html)
        print(name, len(html))
