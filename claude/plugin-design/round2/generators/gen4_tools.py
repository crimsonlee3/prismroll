"""Design round 2, screen 6: tracks-area tools — 14 tool icons + cursors, the two tool menus,
Smart Tool handles on hovered audio, MIDI and step-sequencer regions. Usage: python3 gen4_tools.py <out_dir>"""
import os
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
import gen4_main as M
from gen3 import page, MONO, SANS
from icons2 import ic, IC, TOOLS

OUT = sys.argv[1]
T = M.PAL["Dark"]


def cursor(kind, size=22):
    """A cursor = the tool glyph drawn white with a 1.5 px dark halo; hotspot marked as a 2 px accent dot (design aid only)."""
    path = IC[kind]
    hot = {"tool_pointer": (4, 2.5), "tool_autosel": (3.5, 2.5), "tool_pencil": (3, 13), "tool_eraser": (5.4, 13), "tool_text": (8, 8),
           "tool_scissors": (8, 2.5), "tool_glue": (8, 2.5), "tool_zoom": (7, 7), "tool_marquee": (8, 8)}.get(kind, (8, 8))
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 16 16" aria-hidden="true" style="display: block; overflow: visible">'
            f'<g fill="none" stroke="#000" stroke-opacity="0.85" stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round">{path}</g>'
            f'<g fill="none" stroke="#fff" color="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{path}</g>'
            f'<circle cx="{hot[0]}" cy="{hot[1]}" r="1.1" fill="{T["acc"]}"/></svg>')


def tool_grid():
    cells = []
    for k, name, key in TOOLS:
        cells.append(
            f'<div style="width: 152px; height: 92px; border-radius: 10px; background: {T["raise_"]}; box-shadow: inset 0 0 0 1px {T["hair"]}; '
            f'display: flex; flex-direction: column; justify-content: space-between; padding: 10px 12px; box-sizing: border-box">'
            f'<div style="display: flex; align-items: center; justify-content: space-between">'
            f'<span style="width: 30px; height: 30px; border-radius: 8px; background: {T["ctrl"]}; display: flex; align-items: center; justify-content: center">{ic(k, 16, T["text"])}</span>'
            f'<span style="width: 34px; height: 34px; border-radius: 8px; background: repeating-conic-gradient(#202836 0 25%, #171d28 0 50%) 0 0/10px 10px; display: flex; align-items: center; justify-content: center">{cursor(k)}</span></div>'
            f'<div style="display: flex; align-items: baseline; justify-content: space-between">'
            f'<span style="font: 500 11.5px {SANS}; color: {T["text"]}">{name.replace(" Tool", "")}</span>'
            f'<span style="font: 500 10px {MONO}; color: {T["label"]}; padding: 1px 5px; border-radius: 4px; background: {T["ctrl"]}">{key}</span></div></div>')
    return f'<div style="display: grid; grid-template-columns: repeat(7, 152px); gap: 10px">{"".join(cells)}</div>'


def tool_menu(title, lit, x, y, sub):
    rows = "".join(
        f'<div style="height: 24px; display: flex; align-items: center; gap: 9px; padding: 0 10px 0 8px; border-radius: 6px; '
        f'background: {T["acc"] if k == lit else "transparent"}">'
        f'<span style="width: 10px; font: 600 10px {SANS}; color: #fff">{"✓" if k == lit else ""}</span>'
        f'{ic(k, 15, "#fff" if k == lit else T["text"])}<span style="flex: 1; font: 500 12px {SANS}; color: {"#fff" if k == lit else T["text"]}">{name}</span>'
        f'<span style="font: 500 11px {MONO}; color: {"#e6efff" if k == lit else T["dim"]}">{key}</span></div>'
        for k, name, key in TOOLS)
    trig = (f'<div style="display: inline-flex; align-items: center; gap: 2px; padding: 0 5px; height: 24px; border-radius: 6px; background: {T["sel"]}; '
            f'box-shadow: inset 0 0 0 1px {M.hexa(T["acc"], 0.45)}">{ic(lit, 15, T["text"])}{ic("chev", 10, T["label"])}</div>')
    return (f'<div style="position: absolute; left: {x}px; top: {y}px; width: 280px">'
            f'<div style="font: 600 13px {SANS}; color: {T["text"]}; margin-bottom: 3px">{title}</div>'
            f'<div style="font: 400 11px {SANS}; color: {T["label"]}; margin-bottom: 10px; line-height: 1.45">{sub}</div>{trig}'
            f'<div style="margin-top: 6px; width: 260px; padding: 5px; border-radius: 10px; background: rgba(24,30,42,0.96); backdrop-filter: blur(20px); '
            f'box-shadow: 0 0 0 1px rgba(255,255,255,0.10), 0 18px 40px rgba(0,0,0,0.55)">{rows}</div></div>')


def smart_region(kind, name, col, w=460, h=96, zones=True):
    """Hovered region with every Smart Tool zone drawn and labelled."""
    svg = [M.region_svg(T, 0, 0, w, h, col, kind, name, False, 11 if kind == "audio" else 5)]
    if kind == "step":
        svg = [f'<rect x="0.5" y="0.5" width="{w - 1}" height="{h - 1}" rx="5" fill="{M.hexa(col, 0.26)}" stroke="{col}" stroke-opacity="0.6"/>'
               f'<path d="M5.5 .5h{w - 11}a5 5 0 0 1 5 5v8.5h-{w - 1}v-8.5a5 5 0 0 1 5-5z" fill="{M.hexa(col, 0.62)}"/>'
               f'<text x="6" y="10.5" font-family="Inter, sans-serif" font-size="9.5" font-weight="600" fill="#0b0f15">{name}</text>']
        for r in range(4):
            for c in range(16):
                on = (r == 0 and c % 4 == 0) or (r == 1 and c % 8 == 4) or (r == 2 and c % 2 == 0) or (r == 3 and c in (3, 11, 14))
                svg.append(f'<rect x="{8 + c * (w - 16) / 16 + 1:.1f}" y="{20 + r * 17}" width="{(w - 16) / 16 - 3:.1f}" height="13" rx="3" '
                           f'fill="{col if on else "rgba(255,255,255,0.05)"}" fill-opacity="{0.9 if on else 1}"/>')
    hov = f'<rect x="0.5" y="0.5" width="{w - 1}" height="{h - 1}" rx="5" fill="none" stroke="#fff" stroke-opacity="0.85" stroke-width="1.5"/>'
    z = []
    if zones:
        a = M.hexa("#ffffff", 0.10)
        # fade corners (audio only), loop zone (upper-right edge), trim brackets (lower corners), move highlight (lower half body)
        if kind == "audio":
            z.append(f'<path d="M0 0h22v22z" fill="{M.hexa("#ffb547", 0.45)}"/><path d="M{w} 0h-22v22z" fill="{M.hexa("#ffb547", 0.45)}"/>'
                     f'<path d="M2 {h - 2} Q{60} {h - 2} {110} 2" fill="none" stroke="#ffb547" stroke-width="1.6" stroke-dasharray="4 3"/>')
        z.append(f'<rect x="{w - 10}" y="14" width="10" height="{h / 2 - 14:.0f}" fill="{M.hexa("#45c9ff", 0.45)}"/>')
        z.append(f'<rect x="0" y="{h / 2:.0f}" width="9" height="{h / 2:.0f}" fill="{M.hexa("#a88bff", 0.5)}"/><rect x="{w - 9}" y="{h / 2:.0f}" width="9" height="{h / 2:.0f}" fill="{M.hexa("#a88bff", 0.5)}"/>')
        z.append(f'<path d="M3 {h / 2 + 8:.0f}v{h / 2 - 16:.0f}M3 {h / 2 + 8:.0f}h4M3 {h - 8}h4" stroke="#fff" stroke-width="1.6" fill="none"/>'
                 f'<path d="M{w - 3} {h / 2 + 8:.0f}v{h / 2 - 16:.0f}M{w - 3} {h / 2 + 8:.0f}h-4M{w - 3} {h - 8}h-4" stroke="#fff" stroke-width="1.6" fill="none"/>')
        z.append(f'<rect x="10" y="{h / 2:.0f}" width="{w - 20}" height="{h / 2 - 1:.0f}" fill="{a}"/>')
        if kind != "step":
            z.append(f'<rect x="10" y="14" width="{w - 22}" height="{h / 2 - 14:.0f}" fill="none" stroke="{M.hexa("#5fe39a", 0.6)}" stroke-dasharray="3 3"/>')
    return f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}" aria-label="{name} region with Smart Tool zones" style="display: block; overflow: visible">{"".join(svg)}{"".join(z)}{hov}</svg>'


def legend_row(col, title, desc, cur):
    return (f'<div style="display: flex; gap: 10px; align-items: flex-start">'
            f'<span style="width: 14px; height: 14px; border-radius: 4px; background: {col}; flex: none; margin-top: 2px"></span>'
            f'<span style="flex: none; width: 24px">{cursor(cur, 18)}</span>'
            f'<span style="font: 400 11.5px {SANS}; color: {T["label"]}; line-height: 1.45"><b style="color: {T["text"]}">{title}</b> {desc}</span></div>')


def board():
    Wb, Hb = 1400, 1080
    regions = (f'<div style="position: absolute; left: 600px; top: 420px; display: flex; flex-direction: column; gap: 26px">'
               f'<div>{M.txt("Audio region · hovered", 11, 600, T["label"], extra="letter-spacing: .06em; text-transform: uppercase")}<div style="height: 8px"></div>{smart_region("audio", "Lead Vocal", "#ff6b8a")}</div>'
               f'<div>{M.txt("MIDI region · hovered", 11, 600, T["label"], extra="letter-spacing: .06em; text-transform: uppercase")}<div style="height: 8px"></div>{smart_region("midi", "Steinway Grand Piano", "#4fd17f")}</div>'
               f'<div>{M.txt("Step Sequencer region · hovered", 11, 600, T["label"], extra="letter-spacing: .06em; text-transform: uppercase")}<div style="height: 8px"></div>{smart_region("step", "Pattern 1", "#f2c14e", h=94)}</div></div>')
    legend = (f'<div style="position: absolute; left: 1090px; top: 448px; width: 290px; display: flex; flex-direction: column; gap: 14px">'
              + legend_row(M.hexa("#ffb547", 0.8), "Fade", "Upper-left / upper-right 22 × 22 px triangle (audio only). Drag in = fade length; Ctrl-drag on the fade = curve. Fade drawn as dashed amber curve.", "tool_fade")
              + legend_row(M.hexa("#45c9ff", 0.8), "Loop", "Right edge, upper half, 10 px wide. Drag right to loop; loops draw as 50 % alpha copies.", "loops")
              + legend_row(M.hexa("#a88bff", 0.8), "Trim", "Left / right edge, lower half, 9 px wide. Bracket drawn white 1.6 px.", "tool_pointer")
              + legend_row("rgba(255,255,255,0.25)", "Move", "Lower half of the body, 10 % white wash on hover; drag = move, Opt-drag = copy.", "tool_pointer")
              + legend_row(M.hexa("#5fe39a", 0.8), "Marquee", "Upper half of the body when the Marquee is the Cmd-click tool (audio and MIDI; the step region keeps its cells clickable).", "tool_marquee")
              + f'<div style="font: 400 11.5px {SANS}; color: {T["label"]}; line-height: 1.5"><b style="color: {T["text"]}">Hover outline</b> 1.5 px white at 85 %. Zones change cursor only; colours above are for this sheet, the app shows only the outline, the bracket and the fade curve.</div></div>')
    body = (f'<div style="position: absolute; inset: 0; background: {T["app"]}"></div>'
            f'<div style="position: absolute; left: 30px; top: 22px; display: flex; align-items: baseline; gap: 14px">{M.txt("Tracks-area tools", 20, 600, T["text"])}'
            f'{M.txt("16 px grid, 1.5 px stroke, round caps · cursor = glyph in white over a 3.6 px black halo, 22 px, accent dot = hotspot (sheet only)", 12, 400, T["label"])}</div>'
            f'<div style="position: absolute; left: 30px; top: 68px">{tool_grid()}</div>'
            + tool_menu("Left-click tool menu", "tool_pointer", 30, 300,
                        "Opens from the first tool button in the tracks toolbar or with T. Keys are the in-menu shortcuts.")
            + tool_menu("Cmd-click tool menu", "tool_pencil", 320, 300,
                        "Second button. The tool used while holding Cmd. Marquee here turns on the Smart Tool marquee zone.")
            + regions + legend)
    return page("Tracks-area tools", Wb, Hb, body, bg=False)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    open(os.path.join(OUT, "Tools.dc.html"), "w").write(board())
    print("ok")
