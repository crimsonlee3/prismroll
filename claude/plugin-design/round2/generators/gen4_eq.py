"""Design round 2: Channel EQ laid out one-to-one with the Pro-Q 4 workflow, drawn in our own style.
Four states: empty, a band (analyzer on, settings popup), a dynamic band, spectral mode.
Usage: python3 gen4_eq.py <out_dir>"""
import math
import os
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403  (helpers and tokens)

OUT = sys.argv[1]

W, H = 950, 576          # same proportions as the reference window at 100 %
TOP, BOT = 44, 34        # family bars (the build already uses these)
SCALE_W = 64             # right edge: EQ scale + analyzer scale columns
METER_W = 22             # output meter strip at the far right
DW = W - SCALE_W - METER_W   # the drawing area for curves
DH = H - TOP - BOT
RNG = 12                 # display range (±dB) for the board pictures
EQ_TXT = "#cfe0ff"       # EQ scale labels (ours: pale blue; the reference uses its own gold)
AN_TXT = "#6f7b8f"       # analyzer scale labels
BAND_COL = BANDS[4]      # the selected band's colour in these boards (cyan)


def y_eq(db):
    return TOP + DH / 2 - db / RNG * (DH / 2 - 26)


def y_an(db):  # analyzer: 0 dB at the top, -90 at the bottom of the display
    return TOP + 10 + (-db / 90) * (DH - 20)


def x_f(f):
    return fx(f, 0, DW)


def right_scales():
    s = []
    for d in (9, 6, 3, 0, -3, -6, -9):
        y = y_eq(d)
        s.append(f'<text x="{DW + 30}" y="{y + 3.5:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="10" fill="{EQ_TXT}" fill-opacity="{1 if d == 0 else 0.8}">{"+" if d > 0 else ""}{d}</text>')
    for d in range(0, -91, 10):
        y = y_an(d)
        s.append(f'<text x="{DW + SCALE_W - 4}" y="{y + 3.5:.1f}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="9" fill="{AN_TXT}">{d if d else "0"}</text>')
    s.append(f'<line x1="{DW}" y1="{TOP}" x2="{DW}" y2="{H - BOT}" stroke="rgba(255,255,255,0.05)"/>')
    return "".join(s)


def out_meter(level_db=None):
    x = W - METER_W + 4
    h = DH - 20
    out = [f'<rect x="{W - METER_W}" y="{TOP}" width="{METER_W}" height="{DH}" fill="rgba(0,0,0,0.35)"/>']
    for i in range(2):
        xx = x + i * 6
        out.append(f'<rect x="{xx}" y="{TOP + 10}" width="4" height="{h}" rx="2" fill="rgba(255,255,255,0.05)"/>')
        if level_db is not None:
            lv = level_db - i * 0.6
            top = TOP + 10 + (-lv / 60) * h
            gid = uid("om")
            out.append(f'<defs><linearGradient id="{gid}" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="{OK}" stop-opacity="0.55"/><stop offset="0.8" stop-color="{OK}"/><stop offset="1" stop-color="{WARN}"/></linearGradient></defs>')
            out.append(f'<rect x="{xx}" y="{top:.1f}" width="4" height="{TOP + 10 + h - top:.1f}" rx="2" fill="url(#{gid})"/>')
            out.append(f'<rect x="{xx}" y="{top - 6:.1f}" width="4" height="1.6" fill="{TEXT}"/>')
    txt = f"{level_db:.1f}" if level_db is not None else "−INF"
    out.append(f'<text x="{W - METER_W / 2}" y="{TOP + 7}" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="7.5" fill="{LABEL}">{txt}</text>')
    return "".join(out)


def eq_grid():
    g = []
    for f in [20, 30, 40, 50, 60, 70, 80, 90, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 2000, 3000, 4000, 5000, 6000, 7000, 8000, 9000, 10000, 20000]:
        x = x_f(f)
        g.append(f'<line x1="{x:.1f}" y1="{TOP}" x2="{x:.1f}" y2="{H - BOT}" stroke="{GRID2 if f in (100, 1000, 10000) else GRID}"/>')
    for d in (9, 6, 3, 0, -3, -6, -9):
        y = y_eq(d)
        g.append(f'<line x1="0" y1="{y:.1f}" x2="{DW}" y2="{y:.1f}" stroke="{GRID2 if d == 0 else GRID}"/>')
    for f, t in [(20, "20"), (50, "50"), (100, "100"), (200, "200"), (500, "500"), (1000, "1k"), (2000, "2k"), (5000, "5k"), (10000, "10k"), (20000, "20k")]:
        g.append(f'<text x="{x_f(f):.1f}" y="{H - BOT - 9}" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="9.5" fill="{SCALE}">{t}</text>')
    return "".join(g)


def corner_tools(sketch=False):
    """Bottom-left of the display: Sketch (brush) and the piano-roll strip toggle."""
    return (f'<div style="position: absolute; left: 10px; bottom: {BOT + 10}px; display: flex; flex-direction: column; gap: 6px; z-index: 2">'
            f'{ibtn("brush", "Sketch", active=sketch, size=24)}'
            f'<button type="button" aria-label="Piano strip" style="width: 24px; height: 24px; border: 0; border-radius: 7px; background: rgba(255,255,255,0.035); display: flex; align-items: center; justify-content: center; cursor: pointer">'
            f'<svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="3" width="12" height="10" rx="1.5" fill="none" stroke="{LABEL}" stroke-width="1.4"/><path d="M6 3v6M10 3v6" stroke="{LABEL}" stroke-width="1.4"/></svg></button></div>')


def range_chip(val="12 dB"):
    return (f'<button type="button" style="position: absolute; right: {SCALE_W + METER_W - 34}px; top: {TOP + 8}px; height: 22px; padding: 0 9px; border: 0; border-radius: 6px; '
            f'background: rgba(0,0,0,0.35); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.08); color: {EQ_TXT}; font: 500 11px {MONO}; z-index: 2; cursor: pointer">{val}</button>')


def eq_bottom(analyzer="Pre · Post", spectral=None):
    items = [bb("MIDI Learn", ic="midi"), "|", bb("Zero Latency")]
    if spectral:
        items += [bb("Spectral", spectral, True, "spec")]
    items += ["|", bb("Channel", "Stereo"), "|", bb("Out", "0.0 dB"), "|", bb("Bypass", ic="power"),
              '<div style="flex: 1"></div>', bb("Analyzer", analyzer, analyzer != "Off", "spec")]
    return bottom_bar(items)


# ---- the band panel (Pro-Q layout, our shape) -----------------------------
def panel_shape(w, h, la, lb, lip_h):
    """Glass panel with a raised lip from x=la to x=lb over the gain knob (our curvature)."""
    x0, x1 = 0, w
    r = 14
    d = (f"M{x0 + r},{lip_h} L{la - 26},{lip_h} C{la - 8},{lip_h} {la + 4},0 {la + 24},0 L{lb - 24},0 C{lb - 4},0 {lb + 8},{lip_h} {lb + 26},{lip_h} "
         f"L{x1 - r},{lip_h} Q{x1},{lip_h} {x1},{lip_h + r} L{x1},{h - r} Q{x1},{h} {x1 - r},{h} L{x0 + r},{h} Q{x0},{h} {x0},{h - r} L{x0},{lip_h + r} Q{x0},{lip_h} {x0 + r},{lip_h} Z")
    gid, fid = uid("pg"), uid("pf")
    return (f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" aria-hidden="true" style="position: absolute; left: 0; top: 0; overflow: visible">'
            f'<defs><linearGradient id="{gid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1d2533" stop-opacity="0.95"/><stop offset="1" stop-color="#121822" stop-opacity="0.95"/></linearGradient>'
            f'<filter id="{fid}" x="-10%" y="-20%" width="120%" height="160%"><feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="#000" flood-opacity="0.5"/></filter></defs>'
            f'<path d="{d}" fill="url(#{gid})" stroke="rgba(255,255,255,0.09)" filter="url(#{fid})"/>'
            f'<path d="{d}" fill="none" stroke="{BAND_COL}" stroke-opacity="0.22" stroke-width="1" transform="translate(0,0.5)"/></svg>')


def gain_knob(value, frac, dyn=None, size=72, label="GAIN"):
    """The big gain knob with its outer dynamic ring. dyn = range in -1..1 (fraction of the ring) or None."""
    s = size + 30
    c = s / 2
    r_val = size / 2 + 3          # value arc
    r_dyn = size / 2 + 11         # dynamic-range ring
    a_v = -135 + 270 * frac
    g1, fl = uid("gk"), uid("gf")
    cr = size / 2 - 5
    rad = math.radians(a_v)
    ix0, iy0 = c + (cr - 12) * math.sin(rad), c - (cr - 12) * math.cos(rad)
    ix1, iy1 = c + (cr - 3) * math.sin(rad), c - (cr - 3) * math.cos(rad)
    ring = (f'<path d="{arc(c, c, r_dyn, -135, 135)}" fill="none" stroke="rgba(255,255,255,0.07)" stroke-width="5" stroke-linecap="round"/>')
    if dyn is not None:
        a_d = a_v + 270 * dyn
        ring += (f'<path d="{arc(c, c, r_dyn, a_v, a_d)}" fill="none" stroke="{RED}" stroke-width="7" stroke-opacity="0.35" stroke-linecap="round" filter="url(#{fl})"/>'
                 f'<path d="{arc(c, c, r_dyn, a_v, a_d)}" fill="none" stroke="{RED}" stroke-width="5" stroke-linecap="round"/>')
        rd = math.radians(a_d)
        ring += f'<circle cx="{c + r_dyn * math.sin(rd):.1f}" cy="{c - r_dyn * math.cos(rd):.1f}" r="3.5" fill="#fff"/>'
    else:
        ring += f'<text x="{c}" y="9" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="8.5" fill="{LABEL}">0 dB</text>'
    return f"""<div style="display: flex; flex-direction: column; align-items: center; gap: 0; width: {s}px">
<svg width="{s}" height="{s}" viewBox="0 0 {s} {s}" role="img" aria-label="{label} {value}">
<defs><radialGradient id="{g1}" cx="38%" cy="28%" r="85%"><stop offset="0" stop-color="#4a5468"/><stop offset="0.45" stop-color="#2a3140"/><stop offset="1" stop-color="#151a23"/></radialGradient>
<filter id="{fl}" x="-40%" y="-40%" width="180%" height="180%"><feGaussianBlur stdDeviation="2.4"/></filter></defs>
{ring}
<path d="{arc(c, c, r_val, -135, 135)}" fill="none" stroke="rgba(255,255,255,0.08)" stroke-width="3" stroke-linecap="round"/>
<path d="{arc(c, c, r_val, 0, a_v)}" fill="none" stroke="{BAND_COL}" stroke-width="5" stroke-opacity="0.5" stroke-linecap="round" filter="url(#{fl})"/>
<path d="{arc(c, c, r_val, 0, a_v)}" fill="none" stroke="{BAND_COL}" stroke-width="3" stroke-linecap="round"/>
<circle cx="{c}" cy="{c + 2}" r="{cr}" fill="rgba(0,0,0,0.55)" filter="url(#{fl})"/>
<circle cx="{c}" cy="{c}" r="{cr}" fill="url(#{g1})"/>
<line x1="{ix0:.1f}" y1="{iy0:.1f}" x2="{ix1:.1f}" y2="{iy1:.1f}" stroke="{TEXT}" stroke-width="2.6" stroke-linecap="round"/>
</svg>
<span style="margin-top: -8px; font: 600 9px {SANS}; letter-spacing: 0.14em; color: {LABEL}">{label}</span>
<span style="font: 500 12px {MONO}; color: {TEXT}">{value}</span></div>"""


def small_knob(label, frac, size=30):
    return knob(label, "", frac, BAND_COL, size)


def band_panel(cx, dyn=False, expanded=False, spectral=False, shape="Bell", slope="12 dB/oct", gain="+5.3 dB", gain_frac=0.588,
               freq="778 Hz", q="1.10"):
    """Compact band panel under the selected node. Columns (px from the panel's left edge):
    12 power/shape · 122 FREQ (48) · 202 GAIN (72 + dyn ring) · 312 dynamics (150, when open) · Q · right column."""
    exp_w = 150 if expanded else 0
    pw, ph, lip_h = 540 + exp_w, 146, 30
    gx = 253                                   # gain knob centre
    la, lb = gx - 70, gx + 70 + exp_w
    left = max(10, min(DW - pw - 10, cx - gx))
    top = H - BOT - 16 - ph
    col = BAND_COL
    lip_items = ""
    if dyn:
        lip_items = (f'<div style="position: absolute; left: {gx - 56}px; top: 5px; width: 112px; display: flex; justify-content: space-between; align-items: center">'
                     f'{ibtn("close", "Turn dynamics off", size=18)}{ibtn("power", "Bypass dynamics", size=18, color=col)}'
                     f'<button type="button" aria-label="Spectral mode" style="width: 18px; height: 18px; border: 0; border-radius: 5px; background: {"rgba(91,155,255,0.30)" if spectral else "transparent"}; display: flex; align-items: center; justify-content: center; cursor: pointer">'
                     f'<svg width="14" height="12" viewBox="0 0 14 12" aria-hidden="true">{"".join(f"<rect x=\"{1 + i * 2.4:.1f}\" y=\"{12 - hgt}\" width=\"1.4\" height=\"{hgt}\" rx=\"0.7\" fill=\"{TEXT if spectral else LABEL}\"/>" for i, hgt in enumerate([4, 7, 10, 7, 9, 5]))}</svg></button>'
                     f'{ibtn("left" if expanded else "right", "Hide dynamics settings" if expanded else "Show dynamics settings", size=18)}</div>')
    dyn_sec = ""
    if expanded:
        src = (f'<div style="display: flex; flex-direction: column; gap: 4px; width: 84px">{cap("RESOLUTION")}'
               f'<div style="position: relative; height: 6px; border-radius: 3px; background: rgba(0,0,0,0.45)"><div style="position: absolute; left: 0; width: 55%; top: 0; bottom: 0; border-radius: 3px; background: linear-gradient(90deg, {ACC_D}, {ACC})"></div>'
               f'<div style="position: absolute; left: calc(55% - 5px); top: -4px; width: 10px; height: 14px; border-radius: 4px; background: #e9eef7"></div></div>'
               f'<span style="font: 500 10px {MONO}; color: {TEXT}">Medium</span></div>') if spectral else dd("Band", 84)
        dyn_sec = f"""<div style="position: absolute; left: 312px; top: {lip_h + 6}px; width: {exp_w}px; height: {ph - lip_h - 14}px; display: flex; gap: 10px; align-items: flex-start; padding-left: 8px; box-sizing: border-box; border-left: 1px solid rgba(255,255,255,0.07)">
<div style="display: flex; flex-direction: column; align-items: center; gap: 4px">
<span style="padding: 1px 5px; border-radius: 4px; background: rgba(91,155,255,0.25); font: 600 9px {SANS}; color: {TEXT}">AUTO</span>
<div style="position: relative; width: 8px; height: 62px; border-radius: 4px; background: rgba(0,0,0,0.5)">
<div style="position: absolute; left: 1px; right: 1px; bottom: 1px; height: 58%; border-radius: 3px; background: linear-gradient(0deg, {OK}66, {OK})"></div>
<div style="position: absolute; left: -4px; right: -4px; top: 30%; height: 2px; border-radius: 1px; background: {TEXT}"></div></div>
{cap("THR")}</div>
<div style="display: flex; flex-direction: column; gap: 6px; align-items: flex-start">
<div style="display: flex; gap: 4px">{ibtn("sc", "Side chain input", size=20)}{ibtn("solo", "Listen to the detector", size=20)}</div>
{src}
<div style="display: flex; gap: 0; margin-top: -4px; margin-left: -10px">{small_knob("ATK", 0.35, 24)}{small_knob("REL", 0.5, 24)}</div></div></div>"""
    q_left = 312 + exp_w + 6
    inner = f"""{panel_shape(pw, ph, la, lb, lip_h)}
<div style="position: absolute; left: 0; top: 0; width: {pw}px; height: {ph}px">{lip_items}
<div style="position: absolute; left: 12px; top: {lip_h + 8}px">{ibtn("power", "Band on/off", size=22, color=col)}</div>
<div style="position: absolute; left: 12px; top: {lip_h + 44}px; display: flex; flex-direction: column; gap: 6px; align-items: center; width: 96px">
<button type="button" style="width: 96px; height: 26px; border: 0; border-radius: 8px; background: rgba(0,0,0,0.3); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.07); display: flex; align-items: center; justify-content: center; gap: 6px; color: {TEXT}; font: 500 12px {SANS}; cursor: pointer">
<svg width="16" height="10" viewBox="0 0 16 10" aria-hidden="true"><path d="M1 9 C5 9 6 1 8 1 C10 1 11 9 15 9" fill="none" stroke="{col}" stroke-width="1.6"/></svg>{shape}</button>
<span style="font: 500 11px {MONO}; color: {LABEL}">{slope}</span></div>
<div style="position: absolute; left: 122px; top: {lip_h + 8}px">{knob("FREQ", freq, 0.52, col, 46)}</div>
<div style="position: absolute; left: {gx - 51}px; top: {lip_h - 12}px">{gain_knob(gain, gain_frac, dyn=-0.11 if dyn else None)}</div>
{dyn_sec}
<div style="position: absolute; left: {q_left}px; top: {lip_h + 8}px">{knob("Q", q, 0.45, col, 46)}</div>
<div style="position: absolute; right: 12px; top: {lip_h + 8}px; display: flex; align-items: center; gap: 2px">{ibtn("left", "Previous band", size=20)}<span style="width: 18px; text-align: center; font: 600 12px {MONO}; color: {col}">1</span>{ibtn("right", "Next band", size=20)}<span style="width: 6px"></span>{ibtn("close", "Delete band", size=22, color=RED)}</div>
<div style="position: absolute; right: 12px; top: {lip_h + 44}px; display: flex; flex-direction: column; gap: 8px; align-items: center">{dd("Stereo", 96)}{ibtn("split", "Split into L/R or M/S bands", size=22)}</div>
</div>"""
    return f'<div style="position: absolute; left: {left:.0f}px; top: {top:.0f}px; width: {pw}px; height: {ph}px; z-index: 3">{inner}</div>'


def hover_label(x, y, col, freq, gain, q):
    return (f'<div style="position: absolute; left: {x - 72:.0f}px; top: {y - 80:.0f}px; width: 144px; padding: 6px 8px; box-sizing: border-box; display: flex; flex-direction: column; gap: 3px; '
            f'background: rgba(10,13,19,0.9); backdrop-filter: blur(8px); box-shadow: 0 0 0 1px rgba(255,255,255,0.08), 0 10px 24px rgba(0,0,0,0.5); border-radius: 9px; z-index: 3">'
            f'<div style="display: flex; align-items: center; justify-content: space-between">{icon("power", 12, col)}<span style="font: 500 11px {MONO}; color: {TEXT}">{freq}</span>{icon("solo", 12)}{icon("close", 11)}</div>'
            f'<div style="text-align: center; font: 500 11px {MONO}; color: {col}">{gain}</div>'
            f'<div style="display: flex; align-items: center; justify-content: space-between"><svg width="14" height="9" viewBox="0 0 16 10" aria-hidden="true"><path d="M1 9 C5 9 6 1 8 1 C10 1 11 9 15 9" fill="none" stroke="{LABEL}" stroke-width="1.6"/></svg>'
            f'<span style="font: 500 11px {MONO}; color: {TEXT}">Q {q}</span>{icon("chev", 11)}</div>'
            f'<div style="position: absolute; left: 66px; bottom: -6px; width: 12px; height: 12px; transform: rotate(45deg); background: rgba(10,13,19,0.9); box-shadow: 1px 1px 0 rgba(255,255,255,0.08)"></div></div>')


def analyzer_popup():
    rows = [("Range", "60 dB"), ("Resolution", "High"), ("Speed", "Medium"), ("Tilt", "4.5 dB/oct")]
    r = "".join(f'<div style="display: flex; justify-content: space-between"><span style="font: 500 11px {SANS}; color: {LABEL}">{k}</span><span style="font: 500 11px {MONO}; color: {TEXT}">{v}</span></div>' for k, v in rows)
    return (f'<div style="position: absolute; right: 132px; bottom: {BOT + 6}px; width: 196px; padding: 10px; box-sizing: border-box; display: flex; flex-direction: column; gap: 8px; '
            f'background: rgba(16,21,30,0.97); box-shadow: 0 0 0 1px {GLASS_BD}, 0 18px 40px rgba(0,0,0,0.6); border-radius: 12px; z-index: 4">'
            f'<div style="display: flex; gap: 4px">{tbtn("Pre", True, h=22, pad=9)}{tbtn("Post", True, h=22, pad=9)}{tbtn("SC", h=22, pad=9)}</div>{r}'
            f'<div style="display: flex; gap: 4px">{ibtn("spec", "Spectrum grab", True, size=24)}{ibtn("sc", "Collision detection", size=24)}{tbtn("Freeze", h=24, pad=10)}</div></div>')


def spectrum_layers(spec, total=None, post=True):
    s = []
    pre = [(x_f(f), y_an(v)) for f, v in zip(FREQS, spec)]
    s.append(f'<path d="{P(pre)}L{DW} {H - BOT}L0 {H - BOT}Z" fill="url(#specfill)"/>')
    if post and total is not None:
        pts = [(x_f(f), y_an(v + t)) for f, v, t in zip(FREQS, spec, total)]
        s.append(f'<path d="{P(pts)}L{DW} {H - BOT}L0 {H - BOT}Z" fill="url(#postfill)"/>')
        s.append(f'<path d="{P(pts)}" fill="none" stroke="#e7eeff" stroke-opacity="0.75" stroke-width="1.1"/>')
    return "".join(s)


def node_marks(x, y, dyn_dir=None):
    if dyn_dir is None:
        return ""
    return (f'<path d="M{x - 4:.1f} {y + 14:.1f} L{x + 4:.1f} {y + 14:.1f} L{x:.1f} {y + 20:.1f} Z" fill="{TEXT}" fill-opacity="0.7"/>'
            f'<path d="M{x - 4:.1f} {y + 13:.1f} L{x + 4:.1f} {y + 13:.1f} L{x:.1f} {y + 7:.1f} Z" fill="{TEXT}" fill-opacity="0.35"/>')


def eq_svg(content):
    return (f'<svg width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Equalizer display" style="position: absolute; left: 0; top: 0; display: block">'
            f'{defs_common()}{eq_grid()}{content}{right_scales()}{out_meter_cache[0]}<rect width="{DW}" height="{H}" fill="url(#vign)"/></svg>')


out_meter_cache = [""]
BAND = {"kind": "bell", "f": 778, "g": 5.3, "q": 1.1}
SPEC = spectrum(21, [(110, 16, 0.12), (220, 12, 0.08), (330, 10, 0.07), (660, 12, 0.06), (990, 9, 0.05), (1320, 8, 0.05), (2600, 7, 0.08), (5200, 5, 0.1)], base=-70, tilt=2)


def curve_pts(gfun):
    return [(x_f(f), y_eq(max(-RNG * 1.4, min(RNG * 1.4, gfun(f))))) for f in FREQS]


def board_empty():
    out_meter_cache[0] = out_meter(-9.1)
    flat = [(x_f(f), y_eq(0)) for f in FREQS]
    content = spectrum_layers(SPEC, [0.0] * len(FREQS)) + glow_curve(flat, w=2.2)
    hint = (f'<div style="position: absolute; left: 0; width: {DW}px; top: {TOP + DH / 2 + 26}px; text-align: center; font: 400 12px {SANS}; color: {LABEL}; opacity: 0.55">'
            f'Click to add a band · drag the curve · double-click for a band at that frequency</div>')
    body = eq_svg(content) + hint + range_chip() + corner_tools() + analyzer_popup() + top_bar("Channel EQ", "Default") + eq_bottom()
    return page("Channel EQ · empty, analyzer settings", W, H, body)


def board_band():
    out_meter_cache[0] = out_meter(-7.4)
    g = lambda f: band_db(BAND, f)  # noqa: E731
    total = [g(f) for f in FREQS]
    pts = curve_pts(g)
    zero = y_eq(0)
    content = spectrum_layers(SPEC, total) + band_fill(pts, zero, BAND_COL, True) + glow_curve(pts, w=2.4)
    nx, ny = x_f(BAND["f"]), y_eq(BAND["g"])
    content += orb(nx, ny, BAND_COL, 1, True)
    # crosshair readout of the mouse frequency (bottom of the display)
    readout = ''
    body = (eq_svg(content) + hover_label(nx, ny, BAND_COL, "778 Hz", "+5.3 dB", "1.10") + readout + range_chip() + corner_tools()
            + band_panel(nx) + top_bar("Channel EQ", "Default") + eq_bottom())
    return page("Channel EQ · band, analyzer settings", W, H, body)


def board_dynamic():
    out_meter_cache[0] = out_meter(-7.7)
    dyn_now = -2.9   # how far the band has moved right now (dB)
    gs = lambda f: band_db(BAND, f)  # noqa: E731
    gd = lambda f: band_db(dict(BAND, g=BAND["g"] + dyn_now), f)  # noqa: E731
    gt = lambda f: band_db(dict(BAND, g=BAND["g"] - 3.0), f)  # noqa: E731  (range end)
    ps, pd, pt = curve_pts(gs), curve_pts(gd), curve_pts(gt)
    gid = uid("dr")
    content = spectrum_layers(SPEC, [gd(f) for f in FREQS])
    content += (f'<defs><linearGradient id="{gid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{BAND_COL}" stop-opacity="0.45"/><stop offset="1" stop-color="{BAND_COL}" stop-opacity="0.12"/></linearGradient></defs>'
                f'<path d="{P(ps)}L{pt[-1][0]:.1f} {pt[-1][1]:.1f}{"".join(f"L{x:.1f} {y:.1f}" for x, y in reversed(pt))}Z" fill="url(#{gid})"/>'
                f'<path d="{P(pt)}" fill="none" stroke="{BAND_COL}" stroke-opacity="0.7" stroke-width="1" stroke-dasharray="3 3"/>'
                f'<path d="{P(ps)}" fill="none" stroke="{BAND_COL}" stroke-opacity="0.8" stroke-width="1.2"/>')
    content += band_fill(pd, y_eq(0), BAND_COL, False) + glow_curve(pd, w=2.4)
    nx, ny = x_f(BAND["f"]), y_eq(BAND["g"])
    content += orb(nx, ny, BAND_COL, 1, True) + node_marks(nx, ny, -1)
    tip = (f'<div style="position: absolute; left: {nx - 70:.0f}px; top: {H - BOT - 16 - 146 - 46:.0f}px; width: 140px; padding: 4px 8px; box-sizing: border-box; text-align: center; '
           f'background: rgba(233,238,247,0.95); border-radius: 6px; font: 600 10px {SANS}; color: #0b0f16; z-index: 4">Band 1 dynamic range<br><span style="font: 500 11px {MONO}">−3.0 dB</span></div>')
    body = (eq_svg(content) + range_chip() + corner_tools() + band_panel(nx, dyn=True, expanded=True, gain_frac=0.588) + tip
            + top_bar("Channel EQ", "Default") + eq_bottom())
    return page("Channel EQ · dynamic band", W, H, body)


def board_spectral():
    out_meter_cache[0] = out_meter(-7.7)
    # spectral dynamics: inside the band, each FFT bin is pulled down by how far it pokes above its neighbours
    import random as _r
    rnd = _r.Random(5)
    prom = {}
    for f, v in zip(FREQS, SPEC):
        prom[f] = v
    vals = list(SPEC)
    smooth = [sum(vals[max(0, i - 25): i + 26]) / len(vals[max(0, i - 25): i + 26]) for i in range(len(vals))]
    peak = {f: max(0.0, v - s) / 14 for f, v, s in zip(FREQS, vals, smooth)}

    def g(f):
        base = band_db(BAND, f)
        w = band_db(dict(BAND, g=1.0), f)  # 0..1 band weight
        return base - 5.5 * w * min(1.0, peak[f] * 1.6)
    total = [g(f) for f in FREQS]
    pts = curve_pts(g)
    ps = curve_pts(lambda f: band_db(BAND, f))
    content = spectrum_layers(SPEC, total)
    content += f'<path d="{P(ps)}" fill="none" stroke="{BAND_COL}" stroke-opacity="0.6" stroke-width="1" stroke-dasharray="3 3"/>'
    content += band_fill(pts, y_eq(0), BAND_COL, True) + glow_curve(pts, w=2.2)
    nx, ny = x_f(BAND["f"]), y_eq(BAND["g"])
    content += orb(nx, ny, BAND_COL, 1, True) + node_marks(nx, ny, -1)
    body = (eq_svg(content) + range_chip() + corner_tools() + band_panel(nx, dyn=True, expanded=True, spectral=True, gain_frac=0.588)
            + top_bar("Channel EQ", "Default") + eq_bottom(spectral="Medium"))
    return page("Channel EQ · spectral mode", W, H, body)


BOARDS4 = {
    "EQ-1-Empty.dc.html": board_empty,
    "EQ-2-Band.dc.html": board_band,
    "EQ-3-Dynamic.dc.html": board_dynamic,
    "EQ-4-Spectral.dc.html": board_spectral,
}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS4.items():
        html = fn()
        open(os.path.join(OUT, n), "w").write(html)
        print(n, len(html))
