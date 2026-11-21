"""Generates the Pro Wave plug-in mockup artboards (.dc.html) with real computed curves."""
import math, random, json, os, sys

OUT = sys.argv[1]
random.seed(7)

# ---- tokens -------------------------------------------------------------
BG_T, BG_B = "#222a38", "#131821"
BAR = "#151a23"
D_T, D_B = "#0e131b", "#080b10"
GRID, GRID2, EDGE = "#1b2330", "#2a3547", "#2c3647"
TEXT, LABEL, SCALE = "#e3eaf4", "#8c9ab0", "#7f8ca1"
ACC, ACC2 = "#4f8cff", "#2f6fd8"
CURVE, LEVEL, RED = "#f2f6ff", "#5b6e8c", "#ff4d5e"
OK, WARN = "#5ce08a", "#ffb020"
BANDS = ["#ff5e7e", "#ff9f43", "#f4d53c", "#5ce08a", "#3cc8ff", "#a782ff"]
MONO = "'JetBrains Mono', ui-monospace, monospace"
SANS = "Inter, system-ui, sans-serif"

FONTS = ('<link rel="preconnect" href="https://fonts.googleapis.com">'
         '<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&amp;'
         'family=JetBrains+Mono:wght@400;500&amp;display=swap" rel="stylesheet">')


def f1(v):
    return f"{v:.1f}".rstrip("0").rstrip(".")


def page(title, w, h, body):
    props = json.dumps({"$preview": {"width": w, "height": h}})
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
a{{color:{ACC}}}a:hover{{color:#8fb4ff}}
</style>
</helmet>
<div style="width: {w}px; height: {h}px; box-sizing: border-box; display: flex; flex-direction: column; background: linear-gradient(180deg, {BG_T}, {BG_B}); font-family: {SANS}; color: {TEXT}; overflow: hidden; border-radius: 10px; border: 1px solid #0a0d12">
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


# ---- small pieces -------------------------------------------------------
def icon(kind, size=14, color=LABEL):
    p = {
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
    }[kind]
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 16 16" fill="none" stroke="{color}" '
            f'stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{p}</svg>')


def btn(content, label=None, active=False, w=None, pad="0 8px", fg=None):
    bg = "rgba(79,140,255,0.18)" if active else "transparent"
    bd = ACC if active else EDGE
    col = fg or (TEXT if active else LABEL)
    width = f"width: {w}px; " if w else ""
    aria = f' aria-label="{label}"' if label else ""
    return (f'<button type="button"{aria} style="{width}height: 22px; padding: {pad}; display: flex; '
            f'align-items: center; justify-content: center; gap: 5px; background: {bg}; border: 1px solid {bd}; '
            f'border-radius: 5px; color: {col}; font: 500 11px {SANS}; cursor: pointer">{content}</button>')


def logo():
    return ('<div style="display: flex; align-items: center; gap: 8px">'
            f'<svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><rect width="20" height="20" rx="5" fill="{ACC2}"/>'
            '<path d="M3 10c1.6-5 3.2-5 4.8 0s3.2 5 4.8 0 2.8-4.2 4.4-1.5" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round"/></svg>'
            f'<span style="font: 700 10px {SANS}; letter-spacing: 0.14em; color: {LABEL}">PRO WAVE</span></div>')


def top_bar(name, preset):
    return f"""<div style="height: 34px; flex: none; display: flex; align-items: center; gap: 10px; padding: 0 10px; background: {BAR}; border-bottom: 1px solid #0b0e13">
{logo()}
<span style="font: 600 14px {SANS}; color: {TEXT}">{name}</span>
<div style="flex: 1; display: flex; justify-content: center">
<div style="display: flex; align-items: center; gap: 2px; height: 24px; padding: 0 4px; background: #0e1219; border: 1px solid {EDGE}; border-radius: 6px; min-width: 250px">
<button type="button" aria-label="Previous preset" style="background: none; border: 0; padding: 2px; display: flex; cursor: pointer">{icon('left')}</button>
<span style="flex: 1; text-align: center; font: 500 12px {SANS}; color: {TEXT}">{preset}</span>
<button type="button" aria-label="Favourite" style="background: none; border: 0; padding: 2px; display: flex; cursor: pointer">{icon('star', 13, WARN)}</button>
<button type="button" aria-label="Next preset" style="background: none; border: 0; padding: 2px; display: flex; cursor: pointer">{icon('right')}</button>
</div></div>
{btn(icon('undo'), 'Undo', w=26, pad='0')}{btn(icon('redo'), 'Redo', w=26, pad='0')}
<div style="display: flex; gap: 0">{btn('A', active=True, w=24, pad='0')}{btn('B', w=24, pad='0')}</div>
{btn('Copy', pad='0 7px')}
{btn(icon('help'), 'Help mode', w=26, pad='0')}{btn(icon('gear'), 'Settings', w=26, pad='0')}
</div>"""


def bottom_bar(items, right_extra=""):
    parts = []
    for it in items:
        if it == "|":
            parts.append(f'<div style="width: 1px; height: 14px; background: {EDGE}"></div>')
        else:
            parts.append(it)
    sizes = "".join(
        f'<button type="button" style="height: 18px; padding: 0 5px; background: {"rgba(79,140,255,0.18)" if s == "M" else "transparent"}; border: 0; border-radius: 4px; color: {TEXT if s == "M" else LABEL}; font: 600 10px {SANS}; cursor: pointer">{s}</button>'
        for s in ["S", "M", "L", "XL"])
    return f"""<div style="height: 30px; flex: none; display: flex; align-items: center; gap: 10px; padding: 0 10px; background: {BAR}; border-top: 1px solid #0b0e13; font: 500 11px {SANS}; color: {LABEL}">
{''.join(parts)}
<div style="flex: 1"></div>{right_extra}
<div style="display: flex; align-items: center; gap: 2px">{sizes}<button type="button" aria-label="Full screen" style="background: none; border: 0; display: flex; padding: 2px; cursor: pointer">{icon('full', 13)}</button></div>
</div>"""


def bb_item(label, value=None, lit=False, ic=None):
    col = ACC if lit else LABEL
    inner = (icon(ic, 12, col) if ic else "") + f'<span style="color: {TEXT if lit else LABEL}">{label}</span>'
    if value:
        inner += f'<span style="font: 500 11px {MONO}; color: {TEXT}">{value}</span>'
    return f'<button type="button" style="display: flex; align-items: center; gap: 5px; background: none; border: 0; padding: 0; font: 500 11px {SANS}; cursor: pointer">{inner}</button>'


def arc_path(cx, cy, r, a0, a1):
    def pt(a):
        rad = math.radians(a)
        return cx + r * math.sin(rad), cy - r * math.cos(rad)
    if abs(a1 - a0) < 0.01:
        a1 = a0 + 0.01
    if a1 < a0:
        a0, a1 = a1, a0
    x0, y0 = pt(a0)
    x1, y1 = pt(a1)
    large = 1 if (a1 - a0) > 180 else 0
    return f"M{x0:.2f} {y0:.2f}A{r} {r} 0 {large} 1 {x1:.2f} {y1:.2f}"


def knob(label, value, frac, color=ACC, size=44, bipolar=False, hover=False, auto=False, bubble=None):
    s = size
    c = s / 2
    r = s / 2 - 4
    a_v = -135 + 270 * frac
    a_start = 0 if bipolar else -135
    track = arc_path(c, c, r, -135, 135)
    val = arc_path(c, c, r, a_start, a_v)
    rad = math.radians(a_v)
    dx, dy = c + (r - 7) * math.sin(rad), c - (r - 7) * math.cos(rad)
    glow = (f'<path d="{val}" fill="none" stroke="{color}" stroke-width="{7 if hover else 5}" '
            f'stroke-opacity="{0.35 if hover else 0.18}" stroke-linecap="round"/>')
    ring = f'<circle cx="{c}" cy="{c}" r="{r - 4}" fill="none" stroke="{color}" stroke-opacity="0.45"/>' if hover else ""
    dot = f'<circle cx="{s - 4}" cy="5" r="2.6" fill="{ACC}"/>' if auto else ""
    bub = ""
    if bubble:
        bub = (f'<div style="position: absolute; top: -22px; left: 50%; transform: translateX(-50%); white-space: nowrap; '
               f'padding: 2px 7px; background: #0b0f16; border: 1px solid {color}; border-radius: 5px; font: 500 11px {MONO}; color: {TEXT}">{bubble}</div>')
    return f"""<div style="position: relative; display: flex; flex-direction: column; align-items: center; gap: 2px; width: {max(s + 8, 58)}px">{bub}
<svg width="{s}" height="{s}" viewBox="0 0 {s} {s}" role="img" aria-label="{label} {value}">
<defs><radialGradient id="kb{label.replace(' ', '')}{s}" cx="40%" cy="30%" r="80%"><stop offset="0" stop-color="#323c4f"/><stop offset="1" stop-color="#1a202b"/></radialGradient></defs>
<circle cx="{c}" cy="{c}" r="{r - 5}" fill="url(#kb{label.replace(' ', '')}{s})" stroke="#0b0e13"/>
{ring}<path d="{track}" fill="none" stroke="#2a3344" stroke-width="3" stroke-linecap="round"/>
{glow}<path d="{val}" fill="none" stroke="{color}" stroke-width="3" stroke-linecap="round"/>
<circle cx="{dx:.2f}" cy="{dy:.2f}" r="2" fill="{TEXT}"/>{dot}
</svg>
<span style="font: 500 10px {SANS}; color: {LABEL}; letter-spacing: 0.02em">{label}</span>
<span style="font: 500 11px {MONO}; color: {TEXT}">{value}</span>
</div>"""


def segmented(items, lit, accent=ACC, small=False):
    h = 20 if small else 22
    cells = "".join(
        f'<button type="button" style="height: {h - 2}px; padding: 0 {7 if small else 9}px; border: 0; border-radius: 4px; '
        f'background: {"rgba(79,140,255,0.22)" if i == lit else "transparent"}; color: {TEXT if i == lit else LABEL}; '
        f'font: {"600" if i == lit else "500"} {10 if small else 11}px {SANS}; cursor: pointer">{t}</button>'
        for i, t in enumerate(items))
    return f'<div style="display: flex; gap: 1px; padding: 1px; height: {h}px; box-sizing: border-box; background: #0e1219; border: 1px solid {EDGE}; border-radius: 6px">{cells}</div>'


def dropdown(text, w=None, label=None):
    width = f"width: {w}px; " if w else ""
    lab = f'<span style="font: 500 10px {SANS}; color: {LABEL}">{label}</span>' if label else ""
    return (f'<div style="display: flex; flex-direction: column; gap: 3px; align-items: flex-start">{lab}'
            f'<button type="button" style="{width}height: 22px; padding: 0 6px 0 9px; display: flex; align-items: center; justify-content: space-between; gap: 6px; '
            f'background: #0e1219; border: 1px solid {EDGE}; border-radius: 5px; color: {TEXT}; font: 500 11px {SANS}; cursor: pointer">{text}{icon("chev", 12)}</button></div>')


def toggle(label, on):
    knob_x = 13 if on else 2
    return (f'<button type="button" role="switch" aria-checked="{"true" if on else "false"}" style="display: flex; align-items: center; gap: 6px; background: none; border: 0; padding: 0; cursor: pointer; font: 500 11px {SANS}; color: {TEXT if on else LABEL}">'
            f'<span style="position: relative; width: 26px; height: 14px; border-radius: 7px; background: {ACC if on else "#2a3344"}">'
            f'<span style="position: absolute; top: 2px; left: {knob_x}px; width: 10px; height: 10px; border-radius: 5px; background: #fff"></span></span>{label}</button>')


def vmeter(h, peak_db, rms_db, label, color="#7fb0ff", gr=False, rng=60):
    def y(db):
        return max(0, min(h, (-db) / rng * h))
    if gr:
        bar = f'<rect x="2" y="0" width="10" height="{y(-peak_db):.1f}" rx="1.5" fill="{RED}"/>'
        top = f"{peak_db:.1f}"
    else:
        bar = (f'<rect x="2" y="{y(peak_db):.1f}" width="10" height="{h - y(peak_db):.1f}" rx="1.5" fill="{color}" fill-opacity="0.45"/>'
               f'<rect x="4" y="{y(rms_db):.1f}" width="6" height="{h - y(rms_db):.1f}" rx="1" fill="{color}"/>'
               f'<rect x="2" y="{y(peak_db + 1.5):.1f}" width="10" height="1.5" fill="{TEXT}"/>')
        top = f"{peak_db:.1f}"
    return f"""<div style="display: flex; flex-direction: column; align-items: center; gap: 3px">
<span style="font: 500 10px {MONO}; color: {RED if gr else TEXT}">{top}</span>
<svg width="14" height="{h}" viewBox="0 0 14 {h}" role="img" aria-label="{label} meter"><rect x="2" y="0" width="10" height="{h}" rx="1.5" fill="#0b0f15" stroke="#1c2431"/>{bar}</svg>
<span style="font: 600 9px {SANS}; color: {LABEL}">{label}</span></div>"""


def meter_scale(h, marks, rng=60):
    items = "".join(
        f'<span style="position: absolute; top: {(-m) / rng * h - 6:.1f}px; right: 0; font: 400 9px {MONO}; color: {SCALE}">{m}</span>'
        for m in marks)
    return f'<div style="position: relative; width: 20px; height: {h}px; margin-top: 16px">{items}</div>'


# ---- maths: biquads -----------------------------------------------------
SR = 48000.0


def biquad(kind, f0, gain=0.0, q=0.707):
    A = 10 ** (gain / 40)
    w0 = 2 * math.pi * f0 / SR
    cw, sw = math.cos(w0), math.sin(w0)
    al = sw / (2 * q)
    if kind == "bell":
        b = [1 + al * A, -2 * cw, 1 - al * A]; a = [1 + al / A, -2 * cw, 1 - al / A]
    elif kind == "lshelf":
        s = 2 * math.sqrt(A) * al
        b = [A * ((A + 1) - (A - 1) * cw + s), 2 * A * ((A - 1) - (A + 1) * cw), A * ((A + 1) - (A - 1) * cw - s)]
        a = [(A + 1) + (A - 1) * cw + s, -2 * ((A - 1) + (A + 1) * cw), (A + 1) + (A - 1) * cw - s]
    elif kind == "hshelf":
        s = 2 * math.sqrt(A) * al
        b = [A * ((A + 1) + (A - 1) * cw + s), -2 * A * ((A - 1) + (A + 1) * cw), A * ((A + 1) + (A - 1) * cw - s)]
        a = [(A + 1) - (A - 1) * cw + s, 2 * ((A - 1) - (A + 1) * cw), (A + 1) - (A - 1) * cw - s]
    elif kind == "hp":
        b = [(1 + cw) / 2, -(1 + cw), (1 + cw) / 2]; a = [1 + al, -2 * cw, 1 - al]
    elif kind == "lp":
        b = [(1 - cw) / 2, 1 - cw, (1 - cw) / 2]; a = [1 + al, -2 * cw, 1 - al]
    elif kind == "bp":
        b = [al, 0, -al]; a = [1 + al, -2 * cw, 1 - al]
    return b, a


def mag_db(ba, f):
    b, a = ba
    w = 2 * math.pi * f / SR
    z1 = complex(math.cos(-w), math.sin(-w))
    z2 = z1 * z1
    num = b[0] + b[1] * z1 + b[2] * z2
    den = a[0] + a[1] * z1 + a[2] * z2
    return 20 * math.log10(max(abs(num / den), 1e-9))


def band_db(band, f):
    kind, f0, g, q = band["kind"], band["f"], band.get("g", 0), band.get("q", 0.707)
    if kind in ("hp", "lp"):
        stages = band.get("slope", 24) // 12
        return sum(mag_db(biquad(kind, f0, 0, q if i == 0 else 0.707), f) for i in range(stages))
    return mag_db(biquad(kind, f0, g, q), f)


FREQS = [10 * (3000 ** (i / 399)) for i in range(400)]  # 10 Hz .. 30 kHz


def fx(f, x0, w):
    return x0 + w * math.log10(f / 10) / math.log10(3000)


def gy(db, y0, h, rng):
    return y0 + h / 2 - db / rng * (h / 2)


def path(pts):
    return "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in pts)


def spectrum(seed, peaks, base=-40, tilt_drop=0.0):
    rnd = random.Random(seed)
    out = []
    for f in FREQS:
        lf = math.log10(f)
        v = base - tilt_drop * (lf - 3)
        for pf, amp, width in peaks:
            v += amp * math.exp(-((lf - math.log10(pf)) ** 2) / (2 * width ** 2))
        if f < 30:
            v -= (30 - f) * 1.2
        if f > 16000:
            v -= (f - 16000) / 600
        v += rnd.uniform(-1.6, 1.6)
        out.append(v)
    # smooth
    sm = []
    for i in range(len(out)):
        win = out[max(0, i - 2): i + 3]
        sm.append(sum(win) / len(win))
    return sm


def freq_grid(x0, y0, w, h, rng, db_marks, spec_marks=True):
    g = []
    for f in [20, 30, 40, 50, 60, 70, 80, 90, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 2000, 3000,
              4000, 5000, 6000, 7000, 8000, 9000, 10000, 20000]:
        x = fx(f, x0, w)
        strong = f in (100, 1000, 10000)
        g.append(f'<line x1="{x:.1f}" y1="{y0}" x2="{x:.1f}" y2="{y0 + h}" stroke="{GRID2 if strong else GRID}" stroke-width="1"/>')
    for d in db_marks:
        y = gy(d, y0, h, rng)
        g.append(f'<line x1="{x0}" y1="{y:.1f}" x2="{x0 + w}" y2="{y:.1f}" stroke="{GRID2 if d == 0 else GRID}" stroke-width="1"/>')
        g.append(f'<text x="{x0 + w - 4}" y="{y - 3:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{"+" if d > 0 else ""}{d}</text>')
    for f, t in [(50, "50"), (100, "100"), (200, "200"), (500, "500"), (1000, "1k"), (2000, "2k"), (5000, "5k"), (10000, "10k"), (20000, "20k")]:
        x = fx(f, x0, w)
        g.append(f'<text x="{x + 3:.1f}" y="{y0 + h - 5}" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{t}</text>')
    return "".join(g)


# ---- EQ display ---------------------------------------------------------
def eq_display(W, H, bands, selected, rng=12, spec_pre=None, show_preview=None, piano=False):
    x0, y0, w, h = 0, 0, W, H
    out = [f'<defs><linearGradient id="dsp" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{D_T}"/><stop offset="1" stop-color="{D_B}"/></linearGradient>'
           f'<filter id="glow" x="-10%" y="-50%" width="120%" height="200%"><feGaussianBlur stdDeviation="3"/></filter></defs>'
           f'<rect width="{W}" height="{H}" fill="url(#dsp)"/>']
    out.append(freq_grid(x0, y0, w, h, rng, [-9, -6, -3, 0, 3, 6, 9] if rng == 12 else [-24, -12, 0, 12, 24]))
    total = [sum(band_db(b, f) for b in bands if not b.get("off")) for f in FREQS]
    # analyzer: pre filled, post line (spectrum dB scale -90..0 mapped to full height)
    if spec_pre:
        def sy(v):
            return y0 + h * (-v / 90)
        pre_pts = [(fx(f, x0, w), sy(v)) for f, v in zip(FREQS, spec_pre)]
        out.append(f'<path d="{path(pre_pts)}L{x0 + w} {y0 + h}L{x0} {y0 + h}Z" fill="{LEVEL}" fill-opacity="0.28"/>')
        post_pts = [(fx(f, x0, w), sy(v + t)) for f, v, t in zip(FREQS, spec_pre, total)]
        out.append(f'<path d="{path(post_pts)}" fill="none" stroke="#cfd8e8" stroke-opacity="0.55" stroke-width="1.2"/>')
        # peak hold faint
        hold = [(x, y - 4) for x, y in post_pts]
        out.append(f'<path d="{path(hold)}" fill="none" stroke="#cfd8e8" stroke-opacity="0.15" stroke-width="1" stroke-dasharray="2 3"/>')
    zero = gy(0, y0, h, rng)
    # band fills
    for i, b in enumerate(bands):
        col = BANDS[b["c"]]
        pts = [(fx(f, x0, w), gy(max(-rng * 1.2, min(rng * 1.2, band_db(b, f))), y0, h, rng)) for f in FREQS]
        sel = i == selected
        op = 0.26 if sel else 0.10
        if b.get("off"):
            op = 0.04
        out.append(f'<path d="{path(pts)}L{x0 + w} {zero:.1f}L{x0} {zero:.1f}Z" fill="{col}" fill-opacity="{op}"/>')
        out.append(f'<path d="{path(pts)}" fill="none" stroke="{col}" stroke-opacity="{0.95 if sel else 0.45}" stroke-width="{2 if sel else 1.2}"/>')
    if show_preview:
        pv = show_preview
        pts = [(fx(f, x0, w), gy(band_db(pv, f), y0, h, rng)) for f in FREQS]
        out.append(f'<path d="{path(pts)}" fill="none" stroke="{ACC}" stroke-opacity="0.6" stroke-width="1.3" stroke-dasharray="4 4"/>')
    tpts = [(fx(f, x0, w), gy(max(-rng * 1.3, min(rng * 1.3, t)), y0, h, rng)) for f, t in zip(FREQS, total)]
    out.append(f'<path d="{path(tpts)}" fill="none" stroke="{ACC}" stroke-width="7" stroke-opacity="0.35" filter="url(#glow)"/>')
    out.append(f'<path d="{path(tpts)}" fill="none" stroke="{CURVE}" stroke-width="2.4"/>')
    # nodes
    for i, b in enumerate(bands):
        col = BANDS[b["c"]]
        f0 = b["f"]
        g = b.get("g", 0) if b["kind"] in ("bell", "lshelf", "hshelf") else 0
        if b["kind"] in ("lshelf", "hshelf"):
            g = g / 2
        x, y = fx(f0, x0, w), gy(g, y0, h, rng)
        sel = i == selected
        if sel:
            out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="13" fill="{col}" fill-opacity="0.18"/>')
        out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{6.5 if sel else 5.5}" fill="{col if sel else D_B}" stroke="{col}" stroke-width="2"/>')
        out.append(f'<text x="{x:.1f}" y="{y + 3.3:.1f}" text-anchor="middle" font-family="Inter, sans-serif" font-size="8" font-weight="700" fill="{D_B if sel else col}">{i + 1}</text>')
        if b.get("dyn"):
            dy = gy(b["g"] + b["dyn"], y0, h, rng)
            out.append(f'<line x1="{x:.1f}" y1="{y:.1f}" x2="{x:.1f}" y2="{dy:.1f}" stroke="{col}" stroke-width="2" stroke-dasharray="2 2"/>')
            out.append(f'<rect x="{x - 4:.1f}" y="{dy - 1.5:.1f}" width="8" height="3" rx="1.5" fill="{col}"/>')
    if piano:
        keys = []
        kx0 = 0
        for n in range(12, 133):
            f = 440 * 2 ** ((n - 69) / 12)
            if f < 10 or f > 30000:
                continue
            black = n % 12 in (1, 3, 6, 8, 10)
            x = fx(f, x0, w)
            keys.append(f'<rect x="{x - 1.2:.1f}" y="{H - 8}" width="2.4" height="8" fill="{"#0a0d12" if black else "#3a4558"}"/>')
        out.append("".join(keys))
    return "".join(out), total


def labels_for(bands, selected, W, H, rng):
    b = bands[selected]
    col = BANDS[b["c"]]
    x, y = fx(b["f"], 0, W), gy(b.get("g", 0), 0, H, rng)
    f = b["f"]
    ft = f"{f / 1000:.2f} kHz" if f >= 1000 else f"{f:.0f} Hz"
    return (f'<div style="position: absolute; left: {x + 14:.0f}px; top: {y - 34:.0f}px; display: flex; gap: 6px; padding: 3px 7px; '
            f'background: rgba(11,15,22,0.85); border: 1px solid {col}; border-radius: 5px; font: 500 10px {MONO}; color: {TEXT}">'
            f'<span>{ft}</span><span style="color: {col}">{b.get("g", 0):+.1f} dB</span><span style="color: {LABEL}">Q {b.get("q", 0.7):.2f}</span></div>')


def band_panel(b, n, total_bands, knobs, x_center, W, extra_left=""):
    col = BANDS[b["c"]]
    pw = 468 if not extra_left else 520
    left = max(10, min(W - pw - 10, x_center - pw / 2))
    return f"""<div style="position: absolute; left: {left:.0f}px; bottom: 12px; width: {pw}px; box-sizing: border-box; display: flex; align-items: center; gap: 8px; padding: 8px 10px; background: rgba(21,26,35,0.94); border: 1px solid {EDGE}; border-top: 2px solid {col}; border-radius: 10px; box-shadow: 0 10px 30px rgba(0,0,0,0.5)">
<div style="display: flex; flex-direction: column; gap: 6px; align-items: flex-start">
<div style="display: flex; gap: 4px">{btn(icon('power', 12, col), 'Band bypass', w=24, pad='0')}{btn(icon('split', 12), 'Split L/R or M/S', w=24, pad='0')}</div>
{dropdown(b.get("shape", "Bell"), w=84)}
{dropdown(b.get("slope", "12 dB/oct"), w=84)}
</div>
{extra_left}
<div style="display: flex; gap: 2px">{knobs}</div>
<div style="display: flex; flex-direction: column; gap: 6px; align-items: center; margin-left: auto">
<div style="display: flex; align-items: center; gap: 2px">{btn(icon('left', 12), 'Previous band', w=20, pad='0')}<span style="width: 22px; text-align: center; font: 600 12px {MONO}; color: {col}">{n}</span>{btn(icon('right', 12), 'Next band', w=20, pad='0')}</div>
{dropdown("Stereo", w=74)}
{btn(icon('close', 12, RED), 'Delete band', w=24, pad='0')}
</div>
</div>"""


# =========================================================================
def eq_board():
    W, H = 900, 520
    DW, DH = W - 2, H - 34 - 30 - 2
    bands = [
        {"kind": "hp", "f": 32, "slope": 24, "q": 0.8, "c": 0, "shape": "Low Cut", "slope_t": "24"},
        {"kind": "bell", "f": 115, "g": 3.0, "q": 1.0, "c": 1},
        {"kind": "bell", "f": 420, "g": -4.5, "q": 2.6, "c": 2, "shape": "Bell", "slope": "12 dB/oct"},
        {"kind": "bell", "f": 3200, "g": 2.5, "q": 0.9, "c": 3, "dyn": -3.0},
        {"kind": "hshelf", "f": 9500, "g": 3.5, "q": 0.7, "c": 4},
    ]
    bands[0]["slope"] = 24
    spec = spectrum(3, [(60, 14, 0.18), (130, 10, 0.2), (900, 4, 0.3), (2800, 7, 0.25), (7000, 3, 0.2)], base=-52, tilt_drop=4)
    svg, _ = eq_display(DW, DH, bands, 2, 12, spec, piano=True)
    sel = bands[2]
    knobs = (knob("FREQ", "420 Hz", 0.45, BANDS[2], hover=True) + knob("GAIN", "-4.5 dB", 0.425, BANDS[2], bipolar=True, auto=True)
             + knob("Q", "2.60", 0.62, BANDS[2]) + knob("DYN", "off", 0.5, "#3a4558", bipolar=True))
    panel_b = dict(sel); panel_b["slope"] = "12 dB/oct"
    panel = band_panel(panel_b, 3, 5, knobs, fx(420, 0, DW), DW)
    range_btn = (f'<div style="position: absolute; right: 8px; top: 8px; display: flex; gap: 6px; align-items: center">'
                 f'{segmented(["3", "6", "12", "30"], 2, small=True)}<span style="font: 500 10px {SANS}; color: {LABEL}">dB</span></div>')
    sketch = f'<div style="position: absolute; left: 8px; top: 8px">{btn(icon("brush", 12) + "Sketch", "EQ sketch")}</div>'
    display = f"""<div style="position: relative; flex: 1; margin: 0 1px">
<svg width="{DW}" height="{DH}" viewBox="0 0 {DW} {DH}" role="img" aria-label="Equalizer display with spectrum" style="display: block">{svg}</svg>
{labels_for(bands, 2, DW, DH, 12)}{range_btn}{sketch}{panel}
</div>"""
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Zero Latency", lit=False), "|",
                     bb_item("Analyzer", "Pre+Post", lit=True), "|", bb_item("Channel", "Stereo"), "|",
                     bb_item("Auto Gain"), bb_item("Gain", "+0.0 dB"), "|", bb_item("Bypass", ic="power")])
    return page("Channel EQ", W, H, top_bar("Channel EQ", "Vocal · Air and Body") + display + bb)


# -------------------------------------------------------------------------
def history(W, H, seed, thresh=-18, ratio=4.0, gr_scale=1.0, kind="comp", rng=48):
    rnd = random.Random(seed)
    n = 260
    inp, outp, gr = [], [], []
    env = -30
    for i in range(n):
        t = i / n
        beat = (i % 26) < 4
        lvl = -26 + 9 * math.sin(t * 9) * 0.3 + rnd.uniform(-4, 2)
        if beat:
            lvl += 14 - (i % 26) * 2.5
        if kind == "gate" and (i // 40) % 2 == 1:
            lvl -= 18
        env = env + (lvl - env) * 0.5
        if kind in ("comp", "lim", "deess"):
            over = max(0, env - thresh)
            g = -over * (1 - 1 / ratio) * gr_scale
        elif kind == "gate":
            g = 0 if env > thresh else -24
        gr.append(g)
        inp.append(env)
        outp.append(env + g)

    def y(db):
        return H * (-db / rng)
    step = W / (n - 1)
    pin = [(i * step, y(v)) for i, v in enumerate(inp)]
    pout = [(i * step, y(v)) for i, v in enumerate(outp)]
    pgr = [(i * step, H * (-g / rng) * 0.9) for i, g in enumerate(gr)]
    s = []
    s.append(f'<path d="{path(pin)}L{W} {H}L0 {H}Z" fill="#7c8db0" fill-opacity="0.35"/>')
    s.append(f'<path d="{path(pout)}L{W} {H}L0 {H}Z" fill="#3a5fa8" fill-opacity="0.75"/>')
    s.append(f'<path d="{path(pout)}" fill="none" stroke="#9bbcff" stroke-width="1"/>')
    s.append(f'<path d="{path(pgr)}" fill="none" stroke="{RED}" stroke-width="1.8"/>')
    s.append(f'<path d="{path(pgr)}L{W} 0L0 0Z" fill="{RED}" fill-opacity="0.12"/>')
    return s, gr


def dyn_grid(W, H, rng, marks):
    g = [f'<rect width="{W}" height="{H}" fill="url(#dsp)"/>']
    for m in marks:
        y = H * (-m / rng)
        g.append(f'<line x1="0" y1="{y:.1f}" x2="{W}" y2="{y:.1f}" stroke="{GRID}"/>')
        g.append(f'<text x="{W - 4}" y="{y - 3:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{m}</text>')
    return "".join(g)


DEFS = (f'<defs><linearGradient id="dsp" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{D_T}"/><stop offset="1" stop-color="{D_B}"/></linearGradient>'
        f'<filter id="glow" x="-10%" y="-50%" width="120%" height="200%"><feGaussianBlur stdDeviation="3"/></filter></defs>')


def knee_svg(S, thresh, ratio, knee, rng=48):
    pts = []
    for i in range(101):
        x_db = -rng + rng * i / 100
        if 2 * (x_db - thresh) < -knee:
            y_db = x_db
        elif 2 * abs(x_db - thresh) <= knee and knee > 0:
            y_db = x_db + (1 / ratio - 1) * (x_db - thresh + knee / 2) ** 2 / (2 * knee)
        else:
            y_db = thresh + (x_db - thresh) / ratio
        pts.append((S * (x_db + rng) / rng, S * (-y_db / rng)))
    tx = S * (thresh + rng) / rng
    return (f'<rect width="{S}" height="{S}" fill="url(#dsp)"/>'
            f'<line x1="0" y1="{S}" x2="{S}" y2="0" stroke="{GRID2}" stroke-dasharray="3 3"/>'
            f'<line x1="{tx:.1f}" y1="0" x2="{tx:.1f}" y2="{S}" stroke="{ACC}" stroke-opacity="0.35"/>'
            f'<path d="{path(pts)}" fill="none" stroke="{ACC}" stroke-width="5" stroke-opacity="0.3" filter="url(#glow)"/>'
            f'<path d="{path(pts)}" fill="none" stroke="{CURVE}" stroke-width="2"/>'
            f'<circle cx="{S * 0.78:.1f}" cy="{S - S * 0.78 * 0.55:.1f}" r="4" fill="{ACC}"/>')


def comp_board():
    W, H = 780, 480
    dh = 238
    kw = 150
    hw = W - kw - 70 - 2
    hist, gr = history(hw, dh, 11, thresh=-20, ratio=4)
    disp = f"""<div style="display: flex; height: {dh}px; flex: none; border-bottom: 1px solid #0b0e13">
<div style="position: relative; width: {kw}px; border-right: 1px solid #0b0e13">
<svg width="{kw}" height="{dh}" viewBox="0 0 {kw} {dh}" role="img" aria-label="Knee display" style="display: block">{DEFS}{knee_svg(kw, -20, 4, 9, 48)}<rect y="{kw}" width="{kw}" height="{dh - kw}" fill="{D_B}"/>
<text x="10" y="{kw + 22}" font-family="Inter, sans-serif" font-size="10" fill="{LABEL}">KNEE</text><text x="10" y="{kw + 40}" font-family="JetBrains Mono, monospace" font-size="12" fill="{TEXT}">9.0 dB</text>
<text x="10" y="{kw + 62}" font-family="Inter, sans-serif" font-size="10" fill="{LABEL}">RANGE</text><text x="10" y="{kw + 80}" font-family="JetBrains Mono, monospace" font-size="12" fill="{TEXT}">24.0 dB</text></svg>
</div>
<div style="position: relative; flex: 1">
<svg width="{hw}" height="{dh}" viewBox="0 0 {hw} {dh}" role="img" aria-label="Level history" style="display: block">{DEFS}{dyn_grid(hw, dh, 48, [-6, -12, -18, -24, -30, -36, -42])}{''.join(hist)}
<line x1="0" y1="{dh * 20 / 48:.1f}" x2="{hw}" y2="{dh * 20 / 48:.1f}" stroke="{ACC}" stroke-width="1.2" stroke-dasharray="6 4"/>
<text x="8" y="{dh * 20 / 48 - 5:.1f}" font-family="JetBrains Mono, monospace" font-size="10" fill="{ACC}">-20.0 dB</text></svg>
<div style="position: absolute; left: 10px; top: 8px; display: flex; gap: 6px">{segmented(["9", "18", "30", "48", "90"], 3, small=True)}</div>
<div style="position: absolute; right: 8px; top: 8px">{btn("Knee", active=True)}</div>
</div>
<div style="width: 70px; display: flex; gap: 4px; justify-content: center; padding-top: 6px; background: {D_B}; border-left: 1px solid #0b0e13">
{vmeter(dh - 46, -6.2, -14.0, "IN", rng=48)}{vmeter(dh - 46, -7.4, 0, "GR", gr=True, rng=48)}{vmeter(dh - 46, -9.8, -16.5, "OUT", rng=48)}
</div></div>"""
    styles = segmented(["Clean", "Classic", "Opto", "Vocal", "Master", "Bus", "Punch", "Pump"], 4)
    ctrl = f"""<div style="flex: 1; display: flex; flex-direction: column; gap: 8px; padding: 10px 14px">
<div style="display: flex; align-items: center; gap: 10px"><span style="font: 500 10px {SANS}; color: {LABEL}">STYLE</span>{styles}<div style="flex: 1"></div>{toggle("Auto Gain", True)}{toggle("Auto Release", False)}</div>
<div style="display: flex; justify-content: space-between; align-items: flex-end">
{knob("THRESHOLD", "-20.0 dB", 0.6, ACC, 52, hover=True, bubble="-20.0 dB")}{knob("RATIO", "4.0:1", 0.38, ACC, 52)}{knob("KNEE", "9.0 dB", 0.25, ACC, 40)}{knob("RANGE", "24 dB", 0.4, ACC, 40)}
{knob("ATTACK", "8.0 ms", 0.35, ACC, 52, auto=True)}{knob("RELEASE", "120 ms", 0.5, ACC, 52)}{knob("LOOKAHEAD", "2.0 ms", 0.2, ACC, 40)}{knob("HOLD", "0 ms", 0, ACC, 40)}
{knob("MIX", "100%", 1.0, ACC, 40)}{knob("GAIN", "+3.1 dB", 0.58, ACC, 40, bipolar=True)}
</div>
<div style="display: flex; justify-content: center">{btn(icon("sc", 12) + "Side Chain", "Side chain")}</div>
</div>"""
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Oversampling", "Off"), "|", bb_item("Lookahead", "On", lit=True), "|",
                     bb_item("Channel", "Stereo"), bb_item("Link", "100%"), "|", bb_item("In", "0.0 dB"), bb_item("Out", "+3.1 dB"), "|", bb_item("Bypass", ic="power")])
    return page("Compressor", W, H, top_bar("Compressor", "Lead Vocal · Smooth") + disp + ctrl + bb)


def lim_board():
    W, H = 780, 480
    dh = H - 34 - 30 - 92
    sw = 64
    lw = 160
    hw = W - sw - lw - 2
    hist, gr = history(hw, dh, 23, thresh=-9, ratio=40, kind="lim", rng=36)
    labels = "".join(
        f'<div style="position: absolute; left: {x}px; top: 6px; padding: 1px 5px; background: rgba(255,77,94,0.2); border: 1px solid {RED}; border-radius: 4px; font: 500 10px {MONO}; color: #ffc2c8">{t}</div>'
        for x, t in [(54, "-3.4"), (180, "-4.1"), (306, "-2.8"), (430, "-3.9")])
    slider_y = dh * 0.42
    gain_slider = f"""<div style="width: {sw}px; position: relative; background: {D_B}; border-right: 1px solid #0b0e13">
<span style="position: absolute; top: 6px; width: 100%; text-align: center; font: 500 10px {SANS}; color: {LABEL}">GAIN</span>
<div style="position: absolute; left: 28px; top: 24px; width: 8px; height: {dh - 56}px; border-radius: 4px; background: #1c2431"></div>
<div style="position: absolute; left: 28px; top: {24 + slider_y:.0f}px; width: 8px; height: {dh - 56 - slider_y:.0f}px; border-radius: 4px; background: {ACC}"></div>
<div style="position: absolute; left: 14px; top: {16 + slider_y:.0f}px; width: 36px; height: 16px; border-radius: 4px; background: #e3eaf4; box-shadow: 0 0 10px rgba(79,140,255,0.6)"></div>
<span style="position: absolute; bottom: 8px; width: 100%; text-align: center; font: 500 11px {MONO}; color: {TEXT}">+6.2 dB</span>
</div>"""
    loud = f"""<div style="width: {lw}px; display: flex; gap: 8px; padding: 8px; box-sizing: border-box; background: {D_B}; border-left: 1px solid #0b0e13">
{vmeter(dh - 40, -1.0, -8.2, "OUT", color=OK, rng=36)}{vmeter(dh - 40, -4.1, 0, "GR", gr=True, rng=36)}
<div style="flex: 1; display: flex; flex-direction: column; gap: 7px; padding-top: 2px">
<span style="font: 600 10px {SANS}; color: {LABEL}">LOUDNESS</span>
{''.join(f'<div style="display: flex; flex-direction: column"><span style="font: 500 9px {SANS}; color: {LABEL}">{k}</span><span style="font: 500 14px {MONO}; color: {c}">{v}</span></div>' for k, v, c in [("MOMENTARY", "-8.9", TEXT), ("SHORT TERM", "-9.4", TEXT), ("INTEGRATED", "-9.8", OK), ("RANGE (LRA)", "4.2 LU", TEXT), ("TRUE PEAK", "-1.0 dBTP", OK)])}
<span style="font: 500 9px {SANS}; color: {LABEL}">Target −9 LUFS</span>
</div></div>"""
    disp = f"""<div style="display: flex; height: {dh}px; flex: none; border-bottom: 1px solid #0b0e13">{gain_slider}
<div style="position: relative; flex: 1">
<svg width="{hw}" height="{dh}" viewBox="0 0 {hw} {dh}" role="img" aria-label="Limiter level history" style="display: block">{DEFS}{dyn_grid(hw, dh, 36, [-3, -6, -9, -12, -18, -24, -30])}{''.join(hist)}
<path d="{path([(i * hw / 40, dh * (9.8 + 1.2 * math.sin(i / 3)) / 36) for i in range(41)])}" fill="none" stroke="{OK}" stroke-width="1.2" stroke-opacity="0.8"/></svg>
{labels}
<div style="position: absolute; right: 8px; bottom: 8px">{segmented(["Fast", "Slow", "Infinite"], 1, small=True)}</div>
</div>{loud}</div>"""
    ctrl = f"""<div style="flex: 1; display: flex; align-items: center; gap: 14px; padding: 6px 14px">
{dropdown("Modern", w=110, label="STYLE")}
{knob("LOOKAHEAD", "3.0 ms", 0.3, ACC, 44)}{knob("ATTACK", "0.6 s", 0.45, ACC, 44)}{knob("RELEASE", "0.3 s", 0.35, ACC, 44)}
{knob("TRANSIENTS", "40%", 0.4, ACC, 40)}{knob("RELEASE LINK", "60%", 0.6, ACC, 40)}
<div style="flex: 1"></div>
{knob("OUTPUT", "-1.0 dBTP", 0.96, OK, 52, hover=True)}
<div style="display: flex; flex-direction: column; gap: 6px">{toggle("True Peak", True)}{toggle("Unity Gain", False)}</div>
</div>"""
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Oversampling", "4×", lit=True), "|", bb_item("Dither", "16 bit"), "|",
                     bb_item("Meter", "Loudness", lit=True), "|", bb_item("Audition"), "|", bb_item("Bypass", ic="power")])
    return page("Limiter", W, H, top_bar("Limiter", "Master · Loud and Open") + disp + ctrl + bb)


def gate_board():
    W, H = 780, 480
    dh = 260
    hw = W - 70 - 2
    hist, _ = history(hw, dh, 31, thresh=-30, kind="gate", rng=60)
    disp = f"""<div style="display: flex; height: {dh}px; flex: none; border-bottom: 1px solid #0b0e13">
<div style="position: relative; flex: 1">
<svg width="{hw}" height="{dh}" viewBox="0 0 {hw} {dh}" role="img" aria-label="Gate level history" style="display: block">{DEFS}{dyn_grid(hw, dh, 60, [-10, -20, -30, -40, -50])}{''.join(hist)}
<line x1="0" y1="{dh * 30 / 60}" x2="{hw}" y2="{dh * 30 / 60}" stroke="{ACC}" stroke-width="1.2" stroke-dasharray="6 4"/>
<line x1="0" y1="{dh * 36 / 60}" x2="{hw}" y2="{dh * 36 / 60}" stroke="{ACC}" stroke-opacity="0.45" stroke-dasharray="2 4"/>
<text x="8" y="{dh * 30 / 60 - 5}" font-family="JetBrains Mono, monospace" font-size="10" fill="{ACC}">open −30 dB</text>
<text x="8" y="{dh * 36 / 60 + 13}" font-family="JetBrains Mono, monospace" font-size="10" fill="{ACC}" fill-opacity="0.7">close −36 dB (hysteresis)</text></svg>
<div style="position: absolute; left: 10px; top: 8px">{segmented(["Gate", "Expander", "Ducker"], 0)}</div>
</div>
<div style="width: 70px; display: flex; gap: 4px; justify-content: center; padding-top: 6px; background: {D_B}; border-left: 1px solid #0b0e13">
{vmeter(dh - 46, -8.0, -20, "IN")}{vmeter(dh - 46, -24, 0, "GR", gr=True)}{vmeter(dh - 46, -8.0, -22, "OUT")}
</div></div>"""
    ctrl = f"""<div style="flex: 1; display: flex; flex-direction: column; justify-content: center; gap: 8px; padding: 6px 14px">
<div style="display: flex; justify-content: space-between; align-items: flex-end">
{knob("THRESHOLD", "-30.0 dB", 0.5, ACC, 52, hover=True)}{knob("RATIO", "100:1", 1.0, ACC, 44)}{knob("RANGE", "-24 dB", 0.4, ACC, 44)}{knob("HYSTERESIS", "6 dB", 0.3, ACC, 40)}
{knob("ATTACK", "0.5 ms", 0.15, ACC, 44)}{knob("HOLD", "40 ms", 0.3, ACC, 44)}{knob("RELEASE", "180 ms", 0.55, ACC, 44)}{knob("LOOKAHEAD", "1.0 ms", 0.1, ACC, 40)}
</div>
<div style="display: flex; justify-content: center">{btn(icon("sc", 12) + "Side Chain", "Side chain")}</div></div>"""
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Channel", "Stereo"), bb_item("Link", "100%"), "|", bb_item("Mix", "100%"), "|", bb_item("Bypass", ic="power")])
    return page("Noise Gate", W, H, top_bar("Noise Gate", "Drums · Tight Toms") + disp + ctrl + bb)


def deess_board():
    W, H = 780, 480
    dh = 200
    hw = W - 70 - 2
    hist, _ = history(hw, dh, 41, thresh=-26, ratio=6, kind="deess", rng=48)
    # band strip
    sh = 70
    spec = spectrum(5, [(250, 8, 0.3), (6500, 10, 0.1), (9000, 6, 0.12)], base=-50, tilt_drop=3)
    x_lo, x_hi = fx(5500, 0, W - 2), fx(11500, 0, W - 2)
    sp = [(fx(f, 0, W - 2), sh * (-v / 80)) for f, v in zip(FREQS, spec)]
    strip = f"""<div style="position: relative; height: {sh}px; flex: none; border-bottom: 1px solid #0b0e13">
<svg width="{W - 2}" height="{sh}" viewBox="0 0 {W - 2} {sh}" role="img" aria-label="Detection band" style="display: block">{DEFS}<rect width="{W - 2}" height="{sh}" fill="url(#dsp)"/>
<path d="{path(sp)}L{W - 2} {sh}L0 {sh}Z" fill="{LEVEL}" fill-opacity="0.35"/>
<rect x="{x_lo:.1f}" y="0" width="{x_hi - x_lo:.1f}" height="{sh}" fill="{BANDS[4]}" fill-opacity="0.16"/>
<line x1="{x_lo:.1f}" y1="0" x2="{x_lo:.1f}" y2="{sh}" stroke="{BANDS[4]}" stroke-width="2"/><line x1="{x_hi:.1f}" y1="0" x2="{x_hi:.1f}" y2="{sh}" stroke="{BANDS[4]}" stroke-width="2"/>
<rect x="{x_lo - 3:.1f}" y="{sh / 2 - 8}" width="6" height="16" rx="3" fill="{BANDS[4]}"/><rect x="{x_hi - 3:.1f}" y="{sh / 2 - 8}" width="6" height="16" rx="3" fill="{BANDS[4]}"/>
<text x="{x_lo + 8:.1f}" y="14" font-family="JetBrains Mono, monospace" font-size="10" fill="{TEXT}">5.5 kHz – 11.5 kHz</text></svg></div>"""
    disp = f"""<div style="display: flex; height: {dh}px; flex: none; border-bottom: 1px solid #0b0e13">
<div style="position: relative; flex: 1">
<svg width="{hw}" height="{dh}" viewBox="0 0 {hw} {dh}" role="img" aria-label="Detection level history" style="display: block">{DEFS}{dyn_grid(hw, dh, 48, [-12, -24, -36])}{''.join(hist)}
<line x1="0" y1="{dh * 26 / 48:.1f}" x2="{hw}" y2="{dh * 26 / 48:.1f}" stroke="{ACC}" stroke-dasharray="6 4"/></svg>
<div style="position: absolute; left: 10px; top: 8px">{segmented(["Single Vocal", "Allround"], 0)}</div>
<div style="position: absolute; right: 8px; top: 8px">{btn("Listen", "Listen to trigger")}</div>
</div>
<div style="width: 70px; display: flex; gap: 4px; justify-content: center; padding-top: 6px; background: {D_B}; border-left: 1px solid #0b0e13">
{vmeter(dh - 46, -10, -18, "IN", rng=48)}{vmeter(dh - 46, -6.3, 0, "GR", gr=True, rng=48)}{vmeter(dh - 46, -12, -20, "OUT", rng=48)}</div></div>"""
    ctrl = f"""<div style="flex: 1; display: flex; align-items: center; justify-content: space-between; padding: 6px 18px">
{knob("THRESHOLD", "-26.0 dB", 0.48, ACC, 52, hover=True)}{knob("RANGE", "6.0 dB", 0.25, ACC, 44)}{knob("LOOKAHEAD", "5 ms", 0.5, ACC, 40)}{knob("STEREO LINK", "100%", 1.0, ACC, 40)}
<div style="display: flex; flex-direction: column; gap: 6px">{segmented(["Wide Band", "Split Band"], 1, small=True)}{toggle("Band follows voice", False)}</div></div>"""
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Oversampling", "Off"), "|", bb_item("Channel", "Stereo"), "|", bb_item("Bypass", ic="power")])
    return page("De-esser", W, H, top_bar("De-esser", "Vocal · Gentle") + strip + disp + ctrl + bb)


def mb_board():
    W, H = 900, 520
    DW, DH = W - 2, H - 34 - 30 - 2
    xs = [140, 900, 4500]
    spec = spectrum(9, [(70, 16, 0.2), (250, 6, 0.3), (2500, 5, 0.3)], base=-50, tilt_drop=4)
    s = [DEFS, f'<rect width="{DW}" height="{DH}" fill="url(#dsp)"/>', freq_grid(0, 0, DW, DH, 30, [-24, -12, 0, 12, 24])]
    sp = [(fx(f, 0, DW), DH * (-v / 90)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{path(sp)}L{DW} {DH}L0 {DH}Z" fill="{LEVEL}" fill-opacity="0.28"/>')
    edges = [10] + xs + [30000]
    grs = [-6.5, -3.0, -1.2, -4.2]
    zero = gy(0, 0, DH, 30)
    for i in range(4):
        col = BANDS[[0, 2, 3, 4][i]]
        xa, xb = fx(edges[i], 0, DW), fx(edges[i + 1], 0, DW)
        sel = i == 1
        s.append(f'<rect x="{xa:.1f}" y="0" width="{xb - xa:.1f}" height="{DH}" fill="{col}" fill-opacity="{0.10 if sel else 0.04}"/>')
        # GR shape: dip across band, smooth edges
        pts = []
        for f in FREQS:
            if f < edges[i] * 0.6 or f > edges[i + 1] * 1.6:
                continue
            lf = math.log10(f)
            la, lb = math.log10(edges[i]), math.log10(edges[i + 1])
            k = 1.0
            if lf < la:
                k = max(0, 1 - (la - lf) / 0.2)
            if lf > lb:
                k = max(0, 1 - (lf - lb) / 0.2)
            pts.append((fx(f, 0, DW), gy(grs[i] * k, 0, DH, 30)))
        s.append(f'<path d="{path(pts)}" fill="none" stroke="{col}" stroke-width="{2.2 if sel else 1.4}"/>')
        s.append(f'<path d="{path(pts)}L{pts[-1][0]:.1f} {zero:.1f}L{pts[0][0]:.1f} {zero:.1f}Z" fill="{col}" fill-opacity="{0.3 if sel else 0.15}"/>')
        # band handle at its threshold
        cx = (xa + xb) / 2
        s.append(f'<circle cx="{cx:.1f}" cy="{gy(grs[i], 0, DH, 30) + 0:.1f}" r="{6.5 if sel else 5.5}" fill="{col if sel else D_B}" stroke="{col}" stroke-width="2"/>')
    for x in xs:
        px = fx(x, 0, DW)
        s.append(f'<line x1="{px:.1f}" y1="0" x2="{px:.1f}" y2="{DH}" stroke="{TEXT}" stroke-opacity="0.35"/>')
        s.append(f'<rect x="{px - 3:.1f}" y="{zero - 10:.1f}" width="6" height="20" rx="3" fill="{TEXT}" fill-opacity="0.8"/>')
        s.append(f'<text x="{px + 6:.1f}" y="16" font-family="JetBrains Mono, monospace" font-size="10" fill="{LABEL}">{x if x < 1000 else str(x / 1000) + "k"}</text>')
    knobs = (knob("THRESHOLD", "-24 dB", 0.5, BANDS[2], hover=True) + knob("RATIO", "3.0:1", 0.3, BANDS[2]) + knob("ATTACK", "15 ms", 0.4, BANDS[2])
             + knob("RELEASE", "150 ms", 0.5, BANDS[2]) + knob("KNEE", "12 dB", 0.4, BANDS[2]) + knob("GAIN", "+1.0 dB", 0.52, BANDS[2], bipolar=True))
    extra = f'<div style="display: flex; flex-direction: column; gap: 6px">{segmented(["Comp", "Expand"], 0, small=True)}</div>'
    panel = f"""<div style="position: absolute; left: {fx(375, 0, DW) - 290:.0f}px; bottom: 12px; width: 600px; box-sizing: border-box; display: flex; align-items: center; gap: 8px; padding: 8px 10px; background: rgba(21,26,35,0.94); border: 1px solid {EDGE}; border-top: 2px solid {BANDS[2]}; border-radius: 10px; box-shadow: 0 10px 30px rgba(0,0,0,0.5)">
<div style="display: flex; flex-direction: column; gap: 6px">{btn(icon('power', 12, BANDS[2]), 'Band bypass', w=24, pad='0')}{btn('S', 'Solo band', w=24, pad='0')}</div>{extra}
<div style="display: flex; gap: 0">{knobs}</div>
<div style="display: flex; flex-direction: column; gap: 6px; align-items: center; margin-left: auto"><span style="font: 600 12px {MONO}; color: {BANDS[2]}">2</span>{btn(icon('close', 12, RED), 'Delete band', w=24, pad='0')}</div></div>"""
    display = f"""<div style="position: relative; flex: 1; margin: 0 1px"><svg width="{DW}" height="{DH}" viewBox="0 0 {DW} {DH}" role="img" aria-label="Multi-band display" style="display: block">{''.join(s)}</svg>{panel}</div>"""
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Crossover", "Dynamic Phase"), "|", bb_item("Lookahead", "5 ms"), "|", bb_item("Analyzer", "Pre+SC", lit=True), "|",
                     bb_item("Channel", "Stereo"), "|", bb_item("Mix", "100%"), bb_item("Out", "+0.0 dB"), "|", bb_item("Bypass", ic="power")])
    return page("Multi-Band Compressor", W, H, top_bar("Multi-Band Compressor", "Mix Bus · Glue") + display + bb)


def filter_board():
    W, H = 900, 520
    DW, DH = W - 2, H - 34 - 30 - 2
    units = [
        {"kind": "lp", "f": 2400, "q": 3.2, "slope": 24, "c": 5},
        {"kind": "hp", "f": 90, "q": 0.9, "slope": 12, "c": 1},
    ]
    s = [DEFS, f'<rect width="{DW}" height="{DH}" fill="url(#dsp)"/>', freq_grid(0, 0, DW, DH, 30, [-24, -12, 0, 12, 24])]
    total = []
    zero = gy(0, 0, DH, 30)
    for i, u in enumerate(units):
        col = BANDS[u["c"]]
        pts = [(fx(f, 0, DW), gy(max(-36, min(36, band_db(u, f))), 0, DH, 30)) for f in FREQS]
        s.append(f'<path d="{path(pts)}L{DW} {zero:.1f}L0 {zero:.1f}Z" fill="{col}" fill-opacity="{0.2 if i == 0 else 0.08}"/>')
        s.append(f'<path d="{path(pts)}" fill="none" stroke="{col}" stroke-width="{2 if i == 0 else 1.3}" stroke-opacity="{1 if i == 0 else 0.6}"/>')
    tot = [(fx(f, 0, DW), gy(max(-36, min(36, sum(band_db(u, f) for u in units))), 0, DH, 30)) for f in FREQS]
    s.append(f'<path d="{path(tot)}" fill="none" stroke="{ACC}" stroke-width="7" stroke-opacity="0.35" filter="url(#glow)"/>')
    s.append(f'<path d="{path(tot)}" fill="none" stroke="{CURVE}" stroke-width="2.4"/>')
    # modulation range on unit 1
    xa, xb = fx(900, 0, DW), fx(6000, 0, DW)
    s.append(f'<line x1="{xa:.1f}" y1="{zero - 40:.1f}" x2="{xb:.1f}" y2="{zero - 40:.1f}" stroke="{BANDS[5]}" stroke-width="3" stroke-opacity="0.5" stroke-linecap="round"/>')
    s.append(f'<text x="{xa:.1f}" y="{zero - 48:.1f}" font-family="Inter, sans-serif" font-size="10" fill="{BANDS[5]}">LFO 1 → cutoff</text>')
    for i, u in enumerate(units):
        col = BANDS[u["c"]]
        x = fx(u["f"], 0, DW)
        y = gy(band_db(u, u["f"]), 0, DH, 30)
        if i == 0:
            s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="13" fill="{col}" fill-opacity="0.18"/>')
        s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="6.5" fill="{col if i == 0 else D_B}" stroke="{col}" stroke-width="2"/>')
    knobs = (knob("CUTOFF", "2.40 kHz", 0.62, BANDS[5], hover=True) + knob("RESO", "62%", 0.62, BANDS[5]) + knob("DRIVE", "3.0 dB", 0.3, BANDS[5]) + knob("PAN", "C", 0.5, BANDS[5], bipolar=True))
    pb = {"c": 5, "shape": "Low Pass", "slope": "24 dB/oct"}
    panel = band_panel(pb, 1, 2, knobs, fx(2400, 0, DW), DW)
    mods = f"""<div style="position: absolute; left: 10px; top: 10px; display: flex; flex-direction: column; gap: 6px; padding: 8px; background: rgba(21,26,35,0.9); border: 1px solid {EDGE}; border-radius: 8px">
<span style="font: 600 10px {SANS}; color: {LABEL}">MODULATION</span>
{''.join(f'<div style="display: flex; align-items: center; gap: 6px; font: 500 11px {SANS}; color: {TEXT}"><span style="width: 8px; height: 8px; border-radius: 2px; background: {c}"></span>{t}</div>' for t, c in [("LFO 1 · 1/4 · Sine", BANDS[5]), ("Env Follower", BANDS[3]), ("+ Add source", LABEL)])}
<span style="font: 500 10px {SANS}; color: {LABEL}">Routing</span>{segmented(["Serial", "Parallel"], 0, small=True)}</div>"""
    display = f"""<div style="position: relative; flex: 1; margin: 0 1px"><svg width="{DW}" height="{DH}" viewBox="0 0 {DW} {DH}" role="img" aria-label="Filter display" style="display: block">{''.join(s)}</svg>{mods}{panel}</div>"""
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Oversampling", "2×", lit=True), "|", bb_item("Channel", "Stereo"), "|", bb_item("Mix", "100%"), bb_item("Out", "+0.0 dB"), "|", bb_item("Bypass", ic="power")])
    return page("Filter", W, H, top_bar("Filter", "Sweeps · Slow Open") + display + bb)


def sat_board():
    W, H = 900, 520
    DW = W - 2
    DH = 250
    xs = [180, 2200]
    edges = [10] + xs + [30000]
    drives = [0.35, 0.7, 0.45]
    names = ["Warm Tape", "Tube Push", "Soft Clip"]
    s = [DEFS, f'<rect width="{DW}" height="{DH}" fill="url(#dsp)"/>', freq_grid(0, 0, DW, DH, 30, [-24, -12, 0, 12, 24])]
    spec = spectrum(13, [(80, 14, 0.2), (1200, 5, 0.3), (5000, 4, 0.3)], base=-50, tilt_drop=4)
    sp = [(fx(f, 0, DW), DH * (-v / 90)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{path(sp)}L{DW} {DH}L0 {DH}Z" fill="{LEVEL}" fill-opacity="0.25"/>')
    for i in range(3):
        col = BANDS[[1, 0, 4][i]]
        xa, xb = fx(edges[i], 0, DW), fx(edges[i + 1], 0, DW)
        sel = i == 1
        s.append(f'<rect x="{xa:.1f}" y="0" width="{xb - xa:.1f}" height="{DH}" fill="{col}" fill-opacity="{0.10 if sel else 0.04}"/>')
        # transfer curve icon in band
        cx, cy, r = (xa + xb) / 2, DH * 0.42, 34
        pts = []
        for k in range(41):
            t = -1 + 2 * k / 40
            d = 1 + drives[i] * 6
            y = math.tanh(t * d) / math.tanh(d)
            pts.append((cx + t * r, cy - y * r))
        s.append(f'<rect x="{cx - r:.1f}" y="{cy - r:.1f}" width="{2 * r}" height="{2 * r}" rx="6" fill="#0b0f15" stroke="{col}" stroke-opacity="0.4"/>')
        s.append(f'<line x1="{cx - r:.1f}" y1="{cy + r:.1f}" x2="{cx + r:.1f}" y2="{cy - r:.1f}" stroke="{GRID2}" stroke-dasharray="2 3"/>')
        s.append(f'<path d="{path(pts)}" fill="none" stroke="{col}" stroke-width="2.2"/>')
        s.append(f'<text x="{cx:.1f}" y="{cy + r + 16:.1f}" text-anchor="middle" font-family="Inter, sans-serif" font-size="11" font-weight="600" fill="{col}">{names[i]}</text>')
        s.append(f'<text x="{cx:.1f}" y="{cy + r + 30:.1f}" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="10" fill="{TEXT}">drive {int(drives[i] * 100)}%</text>')
    for x in xs:
        px = fx(x, 0, DW)
        s.append(f'<line x1="{px:.1f}" y1="0" x2="{px:.1f}" y2="{DH}" stroke="{TEXT}" stroke-opacity="0.35"/><rect x="{px - 3:.1f}" y="{DH / 2 - 10}" width="6" height="20" rx="3" fill="{TEXT}" fill-opacity="0.8"/>')
    col = BANDS[0]
    ctrl = f"""<div style="flex: 1; display: flex; align-items: center; gap: 12px; padding: 8px 16px; border-top: 2px solid {col}">
<div style="display: flex; flex-direction: column; gap: 8px">{dropdown("Tube Push", w=120, label="BAND 2 STYLE")}{segmented(["Clean", "Warm", "Hot"], 1, small=True)}</div>
{knob("DRIVE", "70%", 0.7, col, 56, hover=True)}{knob("TONE", "+1.5", 0.58, col, 44, bipolar=True)}{knob("DYNAMICS", "20%", 0.6, col, 44, bipolar=True)}{knob("FEEDBACK", "0%", 0.0, col, 40)}
{knob("LEVEL", "-2.0 dB", 0.45, col, 44, bipolar=True)}{knob("MIX", "80%", 0.8, col, 44)}
<div style="flex: 1"></div>
<div style="display: flex; flex-direction: column; gap: 6px; align-items: flex-end">{toggle("Auto level", True)}{btn("+ Modulation", "Add modulation")}</div>
</div>"""
    display = f"""<div style="position: relative; height: {DH}px; flex: none; margin: 0 1px"><svg width="{DW}" height="{DH}" viewBox="0 0 {DW} {DH}" role="img" aria-label="Multiband saturation display" style="display: block">{''.join(s)}</svg></div>"""
    styles_note = f'<div style="padding: 0 16px 8px; font: 500 10px {SANS}; color: {LABEL}">Styles: Clean · Warm Tape · Tube Push · Transistor · Amp · Fuzz · Soft Clip · Rectify</div>'
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Oversampling", "4×", lit=True), "|", bb_item("Crossover", "Linear"), "|", bb_item("Channel", "Stereo"), "|", bb_item("Mix", "100%"), bb_item("Out", "-1.0 dB"), "|", bb_item("Bypass", ic="power")])
    return page("Saturation", W, H, top_bar("Saturation", "Drums · Crunch Bus") + display + ctrl + styles_note + bb)


def delay_board():
    W, H = 880, 540
    DW = W - 2
    DH = 200
    s = [DEFS, f'<rect width="{DW}" height="{DH}" fill="url(#dsp)"/>']
    beats = 8
    for b in range(beats * 4 + 1):
        x = 40 + (DW - 60) * b / (beats * 4)
        s.append(f'<line x1="{x:.1f}" y1="0" x2="{x:.1f}" y2="{DH}" stroke="{GRID2 if b % 4 == 0 else GRID}"/>')
        if b % 4 == 0:
            s.append(f'<text x="{x + 3:.1f}" y="{DH - 6}" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{b // 4 + 1}</text>')
    s.append(f'<line x1="40" y1="{DH / 2}" x2="{DW - 20}" y2="{DH / 2}" stroke="{GRID2}"/>')
    s.append(f'<text x="8" y="{DH / 4 + 4}" font-family="Inter, sans-serif" font-size="10" fill="{LABEL}">L</text><text x="8" y="{DH * 3 / 4 + 4}" font-family="Inter, sans-serif" font-size="10" fill="{LABEL}">R</text>')
    s.append(f'<rect x="40" y="{DH / 2 - 70}" width="4" height="70" fill="{CURVE}"/><rect x="40" y="{DH / 2}" width="4" height="70" fill="{CURVE}"/>')
    lvl = 1.0
    for k in range(1, 12):
        tl = 3 * k  # 3 sixteenths (dotted eighth)
        tr = 4 * k  # quarter
        lvl *= 0.72
        for t, top, col in [(tl, True, BANDS[4]), (tr, False, BANDS[1])]:
            if t > beats * 4:
                continue
            x = 40 + (DW - 60) * t / (beats * 4)
            hh = 70 * (0.72 ** k)
            y = DH / 2 - hh if top else DH / 2
            s.append(f'<rect x="{x - 2:.1f}" y="{y:.1f}" width="4" height="{hh:.1f}" rx="1" fill="{col}"/>')
            if k == 1:
                s.append(f'<circle cx="{x:.1f}" cy="{(DH / 2 - hh) if top else (DH / 2 + hh):.1f}" r="6" fill="{D_B}" stroke="{col}" stroke-width="2"/>')
    FH = 110
    f_units = [{"kind": "hp", "f": 250, "q": 0.7, "slope": 12, "c": 4}, {"kind": "lp", "f": 5200, "q": 1.4, "slope": 12, "c": 1}]
    fs = [DEFS, f'<rect width="{DW}" height="{FH}" fill="url(#dsp)"/>', freq_grid(0, 0, DW, FH, 30, [-24, 0])]
    tot = [(fx(f, 0, DW), gy(max(-36, min(36, sum(band_db(u, f) for u in f_units))), 0, FH, 30)) for f in FREQS]
    fs.append(f'<path d="{path(tot)}L{DW} {FH}L0 {FH}Z" fill="{ACC}" fill-opacity="0.12"/>')
    fs.append(f'<path d="{path(tot)}" fill="none" stroke="{CURVE}" stroke-width="2"/>')
    for u in f_units:
        x = fx(u["f"], 0, DW)
        fs.append(f'<circle cx="{x:.1f}" cy="{gy(band_db(u, u["f"]), 0, FH, 30):.1f}" r="5.5" fill="{D_B}" stroke="{BANDS[u["c"]]}" stroke-width="2"/>')
    fs.append(f'<text x="8" y="14" font-family="Inter, sans-serif" font-size="10" fill="{LABEL}">FEEDBACK FILTER</text>')
    ctrl = f"""<div style="flex: 1; display: flex; align-items: center; gap: 10px; padding: 6px 14px">
{knob("TIME L", "1/8 dot", 0.375, BANDS[4], 52, hover=True)}{knob("TIME R", "1/4", 0.5, BANDS[1], 52)}
<div style="display: flex; flex-direction: column; gap: 6px">{toggle("Sync", True)}{toggle("Ping-pong", False)}{toggle("Link L/R", False)}</div>
{knob("FEEDBACK", "38%", 0.38, ACC, 48)}{knob("CROSS", "12%", 0.12, ACC, 40)}{knob("WIDTH", "100%", 0.5, ACC, 40, bipolar=True)}
{knob("WOW", "15%", 0.15, ACC, 40)}{knob("FLUTTER", "8%", 0.08, ACC, 40)}{knob("DRIVE", "2 dB", 0.2, ACC, 40)}
<div style="flex: 1"></div>{knob("MIX", "24%", 0.24, ACC, 48)}</div>"""
    body = (f'<div style="height: {DH}px; flex: none; margin: 0 1px"><svg width="{DW}" height="{DH}" viewBox="0 0 {DW} {DH}" role="img" aria-label="Delay taps" style="display: block">{"".join(s)}</svg></div>'
            f'<div style="height: {FH}px; flex: none; margin: 0 1px; border-top: 1px solid #0b0e13"><svg width="{DW}" height="{FH}" viewBox="0 0 {DW} {FH}" role="img" aria-label="Feedback filter" style="display: block">{"".join(fs)}</svg></div>')
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Tempo", "Host 92 BPM"), "|", bb_item("Mode", "Tape"), "|", bb_item("Channel", "Stereo"), "|", bb_item("Out", "+0.0 dB"), "|", bb_item("Bypass", ic="power")])
    return page("Tape Delay", W, H, top_bar("Tape Delay", "Vocal · Dotted Throw") + body + ctrl + bb)


def reverb_board():
    W, H = 880, 540
    DW = W - 2
    DH = 230
    s = [DEFS, f'<rect width="{DW}" height="{DH}" fill="url(#dsp)"/>']
    # decay "heat" columns: decay time by frequency
    def decay(f):
        lf = math.log10(f)
        return 2.6 - 0.9 * max(0, lf - 3.2) - 0.5 * max(0, 2.1 - lf)
    s.append(freq_grid(0, 0, DW, DH, 30, []))
    tmax = 4.0
    for f in FREQS[::4]:
        x = fx(f, 0, DW)
        d = decay(f)
        hpx = DH * d / tmax
        s.append(f'<rect x="{x - 1:.1f}" y="{DH - hpx:.1f}" width="3.2" height="{hpx:.1f}" fill="url(#dk)"/>')
    s.insert(1, f'<defs><linearGradient id="dk" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="{ACC}" stop-opacity="0.55"/><stop offset="1" stop-color="{ACC}" stop-opacity="0.04"/></linearGradient></defs>')
    pts = [(fx(f, 0, DW), DH - DH * decay(f) / tmax) for f in FREQS]
    s.append(f'<path d="{path(pts)}" fill="none" stroke="{ACC}" stroke-width="7" stroke-opacity="0.35" filter="url(#glow)"/>')
    s.append(f'<path d="{path(pts)}" fill="none" stroke="{CURVE}" stroke-width="2.2"/>')
    for f in (120, 1600, 8000):
        x = fx(f, 0, DW)
        s.append(f'<circle cx="{x:.1f}" cy="{DH - DH * decay(f) / tmax:.1f}" r="5.5" fill="{D_B}" stroke="{CURVE}" stroke-width="2"/>')
    for t in (1, 2, 3):
        y = DH - DH * t / tmax
        s.append(f'<line x1="0" y1="{y:.1f}" x2="{DW}" y2="{y:.1f}" stroke="{GRID}"/><text x="{DW - 4}" y="{y - 3:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{t} s</text>')
    s.append(f'<text x="10" y="18" font-family="Inter, sans-serif" font-size="10" fill="{LABEL}">DECAY RATE</text>')
    EH = 90
    eq_u = [{"kind": "lshelf", "f": 200, "g": -3, "q": 0.7, "c": 1}, {"kind": "hshelf", "f": 6000, "g": -4, "q": 0.7, "c": 4}]
    es = [DEFS, f'<rect width="{DW}" height="{EH}" fill="url(#dsp)"/>', freq_grid(0, 0, DW, EH, 12, [0])]
    tot = [(fx(f, 0, DW), gy(sum(band_db(u, f) for u in eq_u), 0, EH, 12)) for f in FREQS]
    es.append(f'<path d="{path(tot)}" fill="none" stroke="{CURVE}" stroke-width="2"/>')
    es.append(f'<text x="8" y="14" font-family="Inter, sans-serif" font-size="10" fill="{LABEL}">POST EQ</text>')
    ctrl = f"""<div style="flex: 1; display: flex; align-items: center; gap: 10px; padding: 6px 14px">
<div style="display: flex; flex-direction: column; gap: 8px">{dropdown("Large Hall · 3.2 s", w=150, label="SPACE / IMPULSE")}{segmented(["Algorithmic", "Impulse"], 1, small=True)}</div>
{knob("SPACE", "68%", 0.68, ACC, 52, hover=True)}{knob("DECAY", "112%", 0.56, ACC, 52)}{knob("DISTANCE", "40%", 0.4, ACC, 44)}{knob("BRIGHTNESS", "-1.5", 0.45, ACC, 44, bipolar=True)}
{knob("CHARACTER", "30%", 0.3, ACC, 40)}{knob("WIDTH", "120%", 0.6, ACC, 40, bipolar=True)}{knob("PREDELAY", "1/32", 0.25, ACC, 40)}
<div style="flex: 1"></div>{knob("MIX", "22%", 0.22, ACC, 48)}</div>"""
    body = (f'<div style="height: {DH}px; flex: none; margin: 0 1px"><svg width="{DW}" height="{DH}" viewBox="0 0 {DW} {DH}" role="img" aria-label="Decay by frequency" style="display: block">{"".join(s)}</svg></div>'
            f'<div style="height: {EH}px; flex: none; margin: 0 1px; border-top: 1px solid #0b0e13"><svg width="{DW}" height="{EH}" viewBox="0 0 {DW} {EH}" role="img" aria-label="Post EQ" style="display: block">{"".join(es)}</svg></div>')
    bb = bottom_bar([bb_item("MIDI Learn", ic="midi"), "|", bb_item("Freeze"), "|", bb_item("Ducking", "Off"), "|", bb_item("Channel", "Stereo"), "|", bb_item("Out", "+0.0 dB"), "|", bb_item("Bypass", ic="power")])
    return page("Space Designer", W, H, top_bar("Space Designer", "Vocal · Velvet Hall") + body + ctrl + bb)


# ---- component sheet ----------------------------------------------------
def components_board():
    W, H = 1280, 900

    def card(title, inner, w=None, grow=False):
        width = f"width: {w}px; " if w else ""
        return (f'<div style="{width}{"flex: 1; " if grow else ""}display: flex; flex-direction: column; gap: 12px; padding: 16px; box-sizing: border-box; background: rgba(14,18,25,0.7); border: 1px solid {EDGE}; border-radius: 10px">'
                f'<span style="font: 600 11px {SANS}; letter-spacing: 0.08em; color: {LABEL}">{title}</span>{inner}</div>')

    knobs = ('<div style="display: flex; gap: 18px; align-items: flex-end; padding-top: 22px">'
             + knob("IDLE", "50%", 0.5, ACC, 52)
             + knob("HOVER", "50%", 0.5, ACC, 52, hover=True)
             + knob("DRAG", "-4.5 dB", 0.42, ACC, 52, hover=True, bipolar=True, bubble="-4.52 dB")
             + knob("AUTOMATED", "120 ms", 0.55, ACC, 52, auto=True)
             + knob("BAND COLOUR", "420 Hz", 0.45, BANDS[2], 52)
             + knob("SMALL", "2.0 ms", 0.2, ACC, 36) + '</div>'
             f'<span style="font: 400 12px {SANS}; color: {LABEL}">Drag up/down (speed-sensitive) · Shift = fine · wheel · double-click = type · Cmd- or Option-click = default</span>')
    typein = (f'<div style="display: flex; gap: 10px; align-items: center"><div style="width: 110px; height: 26px; display: flex; align-items: center; padding: 0 8px; box-sizing: border-box; background: #0b0f16; border: 1px solid {ACC}; border-radius: 5px; font: 500 12px {MONO}; color: {TEXT}">C#2+13<span style="width: 1px; height: 14px; background: {TEXT}; margin-left: 2px"></span></div>'
              f'<span style="font: 400 12px {SANS}; color: {LABEL}">accepts 2k · A4 · C#2+13 · 50% · 2x (= +6 dB) · −3</span></div>')
    controls = (f'<div style="display: flex; gap: 18px; align-items: center; flex-wrap: wrap">{toggle("On", True)}{toggle("Off", False)}{segmented(["Clean", "Classic", "Opto", "Vocal"], 1)}'
                f'{dropdown("Bell", w=90)}{btn("A", active=True, w=24, pad="0")}{btn("Button")}</div>')
    menu = f"""<div style="position: relative; width: 190px; padding: 4px; background: #121823; border: 1px solid {EDGE}; border-radius: 8px; box-shadow: 0 12px 30px rgba(0,0,0,0.55)">
{''.join(f'<div style="display: flex; align-items: center; gap: 8px; height: 24px; padding: 0 8px; border-radius: 5px; background: {"rgba(79,140,255,0.22)" if i == 0 else "transparent"}; font: 500 12px {SANS}; color: {TEXT}">{t}</div>' for i, t in enumerate(["Bell", "Low Shelf", "Low Cut", "High Shelf", "High Cut", "Notch", "Band Pass", "Tilt Shelf", "Flat Tilt", "All Pass"]))}</div>"""
    presets = f"""<div style="width: 330px; display: flex; flex-direction: column; gap: 8px; padding: 10px; background: #121823; border: 1px solid {EDGE}; border-radius: 10px; box-shadow: 0 12px 30px rgba(0,0,0,0.55)">
<label style="display: flex; align-items: center; gap: 6px; height: 26px; padding: 0 8px; background: #0b0f16; border: 1px solid {EDGE}; border-radius: 6px">{icon("search", 13)}<input type="text" value="vocal" aria-label="Search presets" style="flex: 1; background: none; border: 0; outline: none; color: {TEXT}; font: 500 12px {SANS}"></label>
<div style="display: flex; gap: 6px">{segmented(["All", "Favourites", "Recent", "Mine"], 0, small=True)}</div>
<div style="display: flex; gap: 10px">
<div style="display: flex; flex-direction: column; gap: 2px; width: 100px">{''.join(f'<span style="font: 500 12px {SANS}; padding: 3px 6px; border-radius: 4px; color: {TEXT if i == 1 else LABEL}; background: {"rgba(79,140,255,0.18)" if i == 1 else "transparent"}">{t}</span>' for i, t in enumerate(["Drums", "Vocal", "Bass", "Mix Bus", "Master"]))}</div>
<div style="flex: 1; display: flex; flex-direction: column; gap: 2px">{''.join(f'<div style="display: flex; justify-content: space-between; align-items: center; font: 500 12px {SANS}; padding: 3px 6px; border-radius: 4px; color: {TEXT}; background: {"#1b2433" if i == 0 else "transparent"}">{t}{icon("star", 12, WARN if fav else "#3a4558")}</div>' for i, (t, fav) in enumerate([("Air and Body", True), ("De-Mud", False), ("Presence Lift", True), ("Telephone", False), ("Warm Close", False)]))}</div>
</div>
<div style="display: flex; gap: 6px; justify-content: flex-end">{btn("Copy")}{btn("Paste")}{btn("Save As…", active=True)}</div></div>"""
    analyzer = f"""<div style="width: 300px; display: flex; flex-direction: column; gap: 10px; padding: 12px; background: #121823; border: 1px solid {EDGE}; border-radius: 10px; box-shadow: 0 12px 30px rgba(0,0,0,0.55)">
<div style="display: flex; gap: 6px">{btn("Pre", active=True)}{btn("Post", active=True)}{btn("SC / Ext")}</div>
{''.join(f'<div style="display: flex; justify-content: space-between; align-items: center"><span style="font: 500 11px {SANS}; color: {LABEL}">{k}</span>{v}</div>' for k, v in [("Range", segmented(["60", "90", "120"], 1, small=True)), ("Resolution", segmented(["Low", "Med", "High", "Max"], 2, small=True)), ("Speed", segmented(["V.Fast", "Fast", "Med", "Slow", "V.Slow"], 2, small=True)), ("Tilt", segmented(["0", "1.5", "3", "4.5", "6"], 3, small=True))])}
<div style="display: flex; gap: 14px">{toggle("Freeze", False)}{toggle("Peak hold", True)}{toggle("Grab", True)}</div></div>"""
    meters = (f'<div style="display: flex; gap: 22px; align-items: flex-start">'
              f'<div style="display: flex; gap: 4px">{meter_scale(150, [0, -6, -12, -24, -36, -48])}{vmeter(150, -3.2, -12.0, "PEAK/RMS")}</div>'
              f'{vmeter(150, -6.0, 0, "GR", gr=True)}{vmeter(150, -0.4, -6.0, "NEAR CLIP", color=WARN)}{vmeter(150, -1.0, -8.0, "TP OK", color=OK)}'
              f'<div style="display: flex; flex-direction: column; gap: 6px; font: 400 12px {SANS}; color: {LABEL}; width: 220px">'
              f'<span>Peak: instant attack, 20 dB/s fall, hold tick 1.5 s, click the number to reset.</span>'
              f'<span>Inner bar: RMS or loudness (K-12/14/20 or LUFS scales).</span><span>GR follows the engine exactly, red from the top.</span></div></div>')
    colours = '<div style="display: flex; gap: 10px; flex-wrap: wrap">' + "".join(
        f'<div style="display: flex; flex-direction: column; gap: 4px; align-items: flex-start"><span style="width: 56px; height: 34px; border-radius: 6px; background: {c}; border: 1px solid #0b0e13"></span><span style="font: 500 10px {MONO}; color: {LABEL}">{n}</span></div>'
        for n, c in [("accent", ACC), ("curve", CURVE), ("level", LEVEL), ("reduction", RED), ("ok", OK), ("warn", WARN), ("band 1", BANDS[0]), ("band 2", BANDS[1]), ("band 3", BANDS[2]), ("band 4", BANDS[3]), ("band 5", BANDS[4]), ("band 6", BANDS[5]), ("display", D_B), ("bar", BAR), ("edge", EDGE)]) + '</div>'
    typo = (f'<div style="display: flex; flex-direction: column; gap: 6px"><span style="font: 600 15px {SANS}">Channel EQ — Inter Semibold 15</span>'
            f'<span style="font: 500 12px {SANS}; color: {TEXT}">Controls — Inter Medium 12</span><span style="font: 500 11px {SANS}; color: {LABEL}">LABELS — Inter Medium 11</span>'
            f'<span style="font: 500 13px {MONO}">-4.52 dB · 420 Hz · Q 2.60 — JetBrains Mono 13</span></div>')
    motion = (f'<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 4px 16px; font: 400 12px {SANS}; color: {LABEL}">'
              + "".join(f'<span>{a}</span><span style="font: 500 12px {MONO}; color: {TEXT}">{b}</span>' for a, b in [
                  ("Hover glow in / out", "90 / 160 ms"), ("Floating panel", "140 ms slide + fade"), ("Panel follows band", "120 ms glide"), ("Menus", "110 ms"),
                  ("Analyzer release", "by Speed"), ("Frame rate", "display rate (60/120 Hz)"), ("Idle window", "no repaint")]) + '</div>')
    body = f"""<div style="flex: 1; display: flex; flex-direction: column; gap: 14px; padding: 18px">
<div style="display: flex; align-items: baseline; gap: 14px">{logo()}<span style="font: 600 22px {SANS}">Shared components</span><span style="font: 400 13px {SANS}; color: {LABEL}">one library, every plug-in · drawn by our own code · Inter + JetBrains Mono (OFL)</span></div>
<div style="display: flex; gap: 14px">{card("KNOBS", knobs + typein, grow=True)}{card("COLOURS", colours, w=420)}</div>
<div style="display: flex; gap: 14px">{card("CONTROLS", controls + typo, grow=True)}{card("MOTION", motion, w=420)}</div>
<div style="display: flex; gap: 14px; align-items: flex-start">{card("PRESET BROWSER (top bar)", presets, w=362)}{card("ANALYZER SETTINGS (hover Analyzer)", analyzer, w=332)}{card("SHAPE MENU", menu, w=222)}{card("METERS", meters, grow=True)}</div>
</div>"""
    return page("Shared components", W, H, body)


boards = {
    "Main.dc.html": (eq_board, 900, 520, "Channel EQ (Pro-Q class)"),
    "MultiBand.dc.html": (mb_board, 900, 520, "Multi-Band Compressor"),
    "Filter.dc.html": (filter_board, 900, 520, "Filter"),
    "Compressor.dc.html": (comp_board, 780, 480, "Compressor"),
    "Limiter.dc.html": (lim_board, 780, 480, "Limiter"),
    "Gate.dc.html": (gate_board, 780, 480, "Noise Gate"),
    "DeEsser.dc.html": (deess_board, 780, 480, "De-esser (new)"),
    "Reverb.dc.html": (reverb_board, 880, 540, "Space Designer"),
    "Delay.dc.html": (delay_board, 880, 540, "Tape Delay"),
    "Saturation.dc.html": (sat_board, 900, 520, "Saturation"),
    "Components.dc.html": (components_board, 1280, 900, "Shared components"),
}
only = sys.argv[2:] or list(boards)
for name in only:
    fn = boards[name][0]
    with open(os.path.join(OUT, name), "w") as fh:
        fh.write(fn())
    print(name, os.path.getsize(os.path.join(OUT, name)))
