"""Design round 2: Tape Delay (Timeless workflow, our drawing) with the stereo-field echo display,
its motion frames, and the Chorus / Phaser motion. Usage: python3 gen4_delay.py <out_dir>"""
import math
import os
import sys

sys.argv = [sys.argv[0], sys.argv[1] if len(sys.argv) > 1 else "/tmp"]
from gen3 import *  # noqa: F401,F403

OUT = sys.argv[1]
TAP_L = BANDS[4]   # cyan = left tap
TAP_R = BANDS[1]   # orange = right tap
MS_MAX = 2000.0


def field(Wd, Hd, now_ms=520, ping=True, fb=0.62, t_l=350.0, t_r=353.5, frame_label=None, show_axes=True, uidp="f", pad_t=14):
    """Echo field: x = time since the input (0 … 2 s), y = stereo position (L top, C middle, R bottom).
    Echo k of a tap sits at k*time; ping-pong alternates its side; size and brightness follow fb**k."""
    pad_l, pad_r, pad_b = 34, 14, 22
    x0, x1 = pad_l, Wd - pad_r
    y_l, y_r = pad_t + 10, Hd - pad_b - 10
    y_c = (y_l + y_r) / 2

    def X(ms):
        return x0 + (x1 - x0) * ms / MS_MAX
    s = []
    # beat grid (1/8 notes at 120 BPM = 250 ms) and stereo lanes
    for i in range(0, 9):
        ms = i * 250
        s.append(f'<line x1="{X(ms):.1f}" y1="{pad_t}" x2="{X(ms):.1f}" y2="{Hd - pad_b}" stroke="{GRID2 if i % 4 == 0 else GRID}"/>')
        if show_axes:
            s.append(f'<text x="{X(ms) + (3 if i < 8 else -3):.1f}" y="{Hd - 7}" text-anchor="{"start" if i < 8 else "end"}" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{ms} ms</text>' if i % 2 == 0 else "")
    for y, t in ((y_l, "L"), (y_c, "C"), (y_r, "R")):
        s.append(f'<line x1="{x0}" y1="{y:.1f}" x2="{x1}" y2="{y:.1f}" stroke="{GRID2 if t == "C" else GRID}" stroke-dasharray="{"" if t == "C" else "2 4"}"/>')
        if show_axes:
            s.append(f'<text x="{x0 - 10}" y="{y + 3.5:.1f}" text-anchor="end" font-family="Inter, sans-serif" font-size="10" font-weight="600" fill="{LABEL}">{t}</text>')
    # the input (dry) at t=0, centre
    s.append(f'<rect x="{X(0) - 2:.1f}" y="{y_l:.1f}" width="4" height="{y_r - y_l:.1f}" rx="2" fill="{CURVE}" fill-opacity="0.85"/>')
    # echoes
    paths = []
    for tap, (t_ms, side0, col) in enumerate(((t_l, 0, TAP_L), (t_r, 1, TAP_R))):
        prev = (X(0), y_c)
        for k in range(1, 9):
            ms = t_ms * k
            if ms > MS_MAX:
                break
            side = (side0 + (k - 1)) % 2 if ping else side0
            y = y_l if side == 0 else y_r
            amp = fb ** (k - 1)
            x = X(ms)
            heard = ms <= now_ms
            op = (0.95 if heard else 0.5) * (0.3 + 0.7 * amp)
            r = 3 + 7 * amp
            # travel path from the previous echo (shows where the sound goes in the stereo field)
            paths.append(f'<path d="M{prev[0]:.1f} {prev[1]:.1f} C{(prev[0] + x) / 2:.1f} {prev[1]:.1f} {(prev[0] + x) / 2:.1f} {y:.1f} {x:.1f} {y:.1f}" fill="none" stroke="{col}" stroke-opacity="{0.45 * op:.2f}" stroke-width="1.2" stroke-dasharray="{"" if heard else "2 3"}"/>')
            gid = uid(uidp + "e")
            s.append(f'<defs><radialGradient id="{gid}"><stop offset="0" stop-color="#fff" stop-opacity="{op:.2f}"/><stop offset="0.45" stop-color="{col}" stop-opacity="{op:.2f}"/><stop offset="1" stop-color="{col}" stop-opacity="0"/></radialGradient></defs>')
            s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r * 2.2:.1f}" fill="url(#{gid})"/>')
            s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r:.1f}" fill="none" stroke="{col}" stroke-opacity="{op:.2f}" stroke-width="1.4"/>')
            if heard and now_ms - ms < 160:   # the echo just heard: expanding ripple
                age = (now_ms - ms) / 160
                s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r + 18 * age:.1f}" fill="none" stroke="{col}" stroke-opacity="{0.8 * (1 - age):.2f}" stroke-width="2"/>')
            prev = (x, y)
        # the tap itself (draggable node) = first echo position
        side = side0
        y = y_l if side == 0 else y_r
        s.append(orb(X(t_ms), y, col, "L" if tap == 0 else "R", True, r=7))
    s.insert(1, "".join(paths))
    # the "now" wavefront
    xn = X(now_ms)
    s.append(f'<line x1="{xn:.1f}" y1="{pad_t}" x2="{xn:.1f}" y2="{Hd - pad_b}" stroke="{ACC}" stroke-width="6" stroke-opacity="0.18" filter="url(#bloom)"/>')
    s.append(f'<line x1="{xn:.1f}" y1="{pad_t}" x2="{xn:.1f}" y2="{Hd - pad_b}" stroke="{ACC}" stroke-opacity="0.85" stroke-width="1.2"/>')
    if frame_label:
        s.append(f'<text x="{x1 - 4}" y="{pad_t + 12}" text-anchor="end" font-family="JetBrains Mono, monospace" font-size="11" fill="{TEXT}">{frame_label}</text>')
    return "".join(s)


def filter_disp(Wd, Hd):
    units = [{"kind": "hp", "f": 180, "q": 0.9, "slope": 12}, {"kind": "lp", "f": 6500, "q": 1.2, "slope": 12}]
    spec = spectrum(8, [(250, 10, 0.25), (1500, 6, 0.3), (4000, 5, 0.3)], base=-60, tilt=3)
    s = []
    for f in (100, 1000, 10000):
        s.append(f'<line x1="{fx(f, 0, Wd):.1f}" y1="0" x2="{fx(f, 0, Wd):.1f}" y2="{Hd}" stroke="{GRID2}"/>')
    tot = [sum(band_db(u, f) for u in units) for f in FREQS]
    sp = [(fx(f, 0, Wd), Hd * (-(v + t) / 80)) for f, v, t in zip(FREQS, spec, tot)]
    s.append(f'<path d="{P(sp)}L{Wd} {Hd}L0 {Hd}Z" fill="url(#specfill)"/>')
    pts = [(fx(f, 0, Wd), Hd * 0.35 - max(-40, t) / 30 * Hd * 0.4) for f, t in zip(FREQS, tot) if f < 18000]
    s.append(f'<path d="{P(pts)}L{Wd} {Hd}L0 {Hd}Z" fill="{ACC}" fill-opacity="0.08"/>')
    s.append(glow_curve(pts, w=2))
    for i, u in enumerate(units):
        x = fx(u["f"], 0, Wd)
        y = Hd * 0.35 - band_db(u, u["f"]) / 30 * Hd * 0.4
        s.append(orb(x, y, [TAP_L, TAP_R][i], i + 1, i == 1, r=6))
    for f, t in [(100, "100"), (1000, "1k"), (10000, "10k")]:
        s.append(f'<text x="{fx(f, 0, Wd) + 3:.1f}" y="{Hd - 6}" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{t}</text>')
    return "".join(s)


def fx_knob(label, on, frac, col=ACC):
    k = knob(label, "", frac, col if on else "#4a5568", 30, dim=not on)
    return (f'<div style="display: flex; flex-direction: column; align-items: center; gap: 0">'
            f'<div style="height: 18px">{ibtn("power", label + " on/off", active=on, size=18, color=col if on else LABEL)}</div>{k}</div>')


def board_delay():
    W, H = 860, 540
    TOP, BOT = 44, 34
    FH = 200                     # field/filter height
    FW = 520                     # field width
    s = [defs_common()]
    fld = field(FW, FH, now_ms=760, pad_t=40)
    flt = filter_disp(W - FW, FH)
    disp = (f'<svg width="{W}" height="{FH}" viewBox="0 0 {W} {FH}" role="img" aria-label="Echoes in time and stereo, and the feedback filter" style="position: absolute; left: 0; top: {TOP}px">'
            f'{defs_common()}<g>{fld}</g><line x1="{FW}" y1="0" x2="{FW}" y2="{FH}" stroke="rgba(255,255,255,0.08)"/><g transform="translate({FW},0)">{flt}</g></svg>')
    view = (f'<div style="position: absolute; left: 40px; top: {TOP + 8}px; display: flex; gap: 8px; align-items: center; z-index: 2">{seg(["Stereo field", "Time", "Pan"], 0, small=True)}'
            f'{toggle("Ping-pong", True)}</div>')
    serial = f'<div style="position: absolute; left: {FW + 140}px; top: {TOP + 70}px; z-index: 2">{dd("Serial", 90)}</div>'
    # controls row
    row_y = TOP + FH + 10
    big = f"""<div style="display: flex; flex-direction: column; align-items: center; gap: 4px">
{knob("DELAY", "", 0.42, ACC, 66, hover=True)}
<div style="display: flex; align-items: center; gap: 6px; margin-top: -8px">
<span style="padding: 2px 6px; border-radius: 5px; background: rgba(0,0,0,0.4); box-shadow: inset 0 0 0 1px {TAP_L}; font: 500 11px {MONO}; color: {TEXT}; white-space: nowrap">L 1/8·</span>
{icon("split", 12, ACC)}
<span style="padding: 2px 6px; border-radius: 5px; background: rgba(0,0,0,0.4); box-shadow: inset 0 0 0 1px {TAP_R}; font: 500 11px {MONO}; color: {TEXT}; white-space: nowrap">R 1/8·</span></div></div>"""
    controls = f"""<div style="position: absolute; left: 14px; right: 14px; top: {row_y}px; height: 138px; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; box-sizing: border-box;
background: {GLASS}; border: 1px solid {GLASS_BD}; border-radius: 16px; box-shadow: inset 0 1px 0 rgba(255,255,255,0.06); z-index: 2">
<div style="display: flex; gap: 2px">{fx_knob("DRIVE", True, 0.35, BANDS[1])}{fx_knob("LO-FI", False, 0.0)}{fx_knob("DIFFUSE", True, 0.4, BANDS[5])}{fx_knob("DYNAMICS", False, 0.5)}{fx_knob("PITCH", False, 0.5)}</div>
<div style="display: flex; flex-direction: column; gap: 6px">{ibtn("sc", "Tap tempo", size=22)}{toggle("Sync", True)}</div>
{big}
<div style="display: flex; align-items: flex-end; gap: 0">{knob("FEEDBACK", "62 %", 0.62, ACC, 46)}{knob("CROSS", "20 %", 0.2, ACC, 30)}</div>
<div style="display: flex; align-items: flex-end; gap: 0">{knob("WIDTH", "100 %", 0.75, ACC, 36, bipolar=True)}{knob("MIX", "30 %", 0.3, ACC, 36)}{knob("OUT", "0 dB", 0.5, ACC, 36, bipolar=True)}</div></div>"""
    # modulation row
    mod_y = row_y + 148
    tile = lambda name, inner, col: (  # noqa: E731
        f'<div style="display: flex; flex-direction: column; align-items: center; gap: 6px"><div style="width: 9px; height: 9px; border-radius: 5px; background: {col}; box-shadow: 0 0 8px {col}"></div>'
        f'<div style="width: 92px; height: 70px; border-radius: 12px; background: rgba(0,0,0,0.35); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.07); overflow: hidden">{inner}</div>'
        f'<span style="font: 500 11px {SANS}; color: {TEXT}; display: flex; gap: 4px; align-items: center">{name}{icon("chev", 10)}</span></div>')
    lfo = lambda d: f'<svg width="92" height="70" viewBox="0 0 92 70" aria-hidden="true"><path d="{d}" fill="none" stroke="{ACC}" stroke-width="2"/></svg>'  # noqa: E731
    mods = f"""<div style="position: absolute; left: 14px; right: 14px; top: {mod_y}px; display: flex; gap: 16px; align-items: flex-start; z-index: 2">
{tile("Ducking", f'<div style="margin: 16px auto 0; width: 14px; height: 46px; border-radius: 4px; background: rgba(255,255,255,0.06); position: relative"><div style="position: absolute; bottom: 0; left: 0; right: 0; height: 40%; border-radius: 4px; background: {OK}"></div></div>', OK)}
{tile("LFO 1 · 1/4", lfo("M6 35 C 18 5, 30 5, 40 35 S 64 65, 76 35 S 86 15, 88 20"), ACC)}
{tile("Random", lfo("M6 50 L18 50 L18 22 L32 22 L32 40 L46 40 L46 14 L60 14 L60 46 L74 46 L74 30 L88 30"), BANDS[5])}
{tile("Envelope", lfo("M6 60 L20 12 L40 30 L70 30 L86 60"), BANDS[3])}
<div style="width: 92px; height: 70px; margin-top: 15px; border-radius: 12px; border: 1px dashed rgba(255,255,255,0.15); display: flex; align-items: center; justify-content: center; font: 400 22px {SANS}; color: {LABEL}">+</div>
<div style="flex: 1; display: flex; flex-direction: column; gap: 6px; padding-top: 18px; font: 400 11px {SANS}; color: {LABEL}">Drag a source dot onto any knob to modulate it; the knob shows the depth as a second arc.</div></div>"""
    bbar = bottom_bar([bb("MIDI Learn", ic="midi"), "|", bb("Channel", "Left/Right"), "|", bb("Tempo", "Host 120 BPM"), "|", bb("Auto mute self-osc", "On", True),
                       '<div style="flex: 1"></div>', bb("In", "0.0"), bb("Out", "0.0")])
    body = disp + view + serial + controls + mods + top_bar("Tape Delay", "Default") + bbar
    return page("Tape Delay · stereo field", W, H, body)


def board_delay_motion():
    W, H = 1180, 740
    FW, FH = 540, 190
    frames = [(180, "t = 180 ms"), (360, "t = 360 ms · first echoes: L tap left, R tap right"), (720, "t = 720 ms · second echoes swap sides (ping-pong)"), (1250, "t = 1.25 s · tail")]
    cells = []
    for i, (t, lab) in enumerate(frames):
        x = 30 + (i % 2) * (FW + 40)
        y = 92 + (i // 2) * (FH + 70)
        svg = (f'<svg width="{FW}" height="{FH}" viewBox="0 0 {FW} {FH}" role="img" aria-label="Echo field at {lab}" style="display: block; border-radius: 12px; background: linear-gradient(180deg, #0c111a, #07090d); box-shadow: inset 0 0 0 1px rgba(255,255,255,0.06)">'
               f'{defs_common()}{field(FW, FH, now_ms=t, uidp="m" + str(i))}</svg>')
        cells.append(f'<div style="position: absolute; left: {x}px; top: {y}px; display: flex; flex-direction: column; gap: 8px">{svg}<span style="font: 500 12px {MONO}; color: {TEXT}">{lab}</span></div>')
    spec = f"""<div style="position: absolute; left: 30px; top: 20px; right: 30px; display: flex; align-items: baseline; gap: 14px">
<span style="font: 600 20px {SANS}; color: {TEXT}">Tape Delay · how the echo field moves</span>
<span style="font: 400 12px {SANS}; color: {LABEL}">1/8 dotted (350 ms) L, 353.5 ms R, feedback 62 %, ping-pong on · four frames of one input hit</span></div>
<div style="position: absolute; left: 30px; top: 620px; right: 30px; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 18px; font: 400 11.5px {SANS}; color: {LABEL}">
<div><b style="color: {TEXT}">Driven by</b> engine values published wait-free each block: smoothed delay time L/R (ms), feedback, ping-pong, per-side output level (dB). Nothing is simulated in the GUI.</div>
<div><b style="color: {TEXT}">Now line</b> sweeps left→right at real time since the last onset (onset from the analyzer tap, −30 dB threshold, 80 ms hold). Wraps when it passes 2 s or a new onset arrives.</div>
<div><b style="color: {TEXT}">Echo k</b> sits at k × time, side alternates when ping-pong is on. Radius 3 + 7·fb<sup>k−1</sup> px; brightness = measured level of that side when the now line crosses it. Ripple: 0 → 18 px, 160 ms, ease-out cubic.</div>
<div><b style="color: {TEXT}">At rest</b> (no audio for 1.5 s): the pattern stays, dimmed to 35 % over 600 ms, no movement, no repaint. 60/120 Hz while audio plays.</div></div>"""
    return page("Tape Delay · motion frames", W, H, spec + "".join(cells))


def board_mod_motion():
    W, H = 1180, 620
    # chorus: voices as dots orbiting on delay(x) × pan(y); phaser: notches sliding over a spectrum
    CW, CH = 540, 260

    def chorus_svg(phase):
        s = [defs_common()]
        cx, cy = CW / 2, CH / 2
        for d in (5, 10, 15, 20, 25):
            x = 30 + (CW - 60) * d / 30
            s.append(f'<line x1="{x:.1f}" y1="20" x2="{x:.1f}" y2="{CH - 30}" stroke="{GRID}"/><text x="{x + 3:.1f}" y="{CH - 12}" font-family="JetBrains Mono, monospace" font-size="9" fill="{SCALE}">{d} ms</text>')
        for y, t in ((30, "L"), (cy, "C"), (CH - 40, "R")):
            s.append(f'<line x1="30" y1="{y:.1f}" x2="{CW - 30}" y2="{y:.1f}" stroke="{GRID2 if t == "C" else GRID}"/><text x="16" y="{y + 3.5:.1f}" font-family="Inter, sans-serif" font-size="10" font-weight="600" fill="{LABEL}">{t}</text>')
        voices = 4
        for v in range(voices):
            ph = phase + v * 2 * math.pi / voices
            base_ms = 12 + v * 2.5
            ms = base_ms + 6 * math.sin(ph)
            pan = math.cos(ph * 0.5 + v) * 0.85
            x = 30 + (CW - 60) * ms / 30
            y = cy + pan * (CH / 2 - 50)
            col = [BANDS[4], BANDS[5], BANDS[3], BANDS[1]][v]
            # trail: last 300 ms of the LFO path
            tr = []
            for k in range(24):
                p2 = ph - k * 0.06
                tr.append((30 + (CW - 60) * (base_ms + 6 * math.sin(p2)) / 30, cy + math.cos(p2 * 0.5 + v) * 0.85 * (CH / 2 - 50)))
            s.append(f'<path d="{P(tr)}" fill="none" stroke="{col}" stroke-opacity="0.35" stroke-width="2" stroke-linecap="round"/>')
            s.append(orb(x, y, col, v + 1, v == 0, r=6))
        return f'<svg width="{CW}" height="{CH}" viewBox="0 0 {CW} {CH}" role="img" aria-label="Chorus voices" style="display: block; border-radius: 12px; background: linear-gradient(180deg, #0c111a, #07090d)">{"".join(s)}</svg>'

    def phaser_svg(phase):
        s = [defs_common()]
        spec = spectrum(3, [(200, 10, 0.3), (1200, 8, 0.3), (5000, 6, 0.3)], base=-56, tilt=3)
        center = 900 * 2 ** (1.6 * math.sin(phase))
        notches = [center * (2 ** (i * 0.9)) for i in range(-2, 3)]

        def notch_db(f):
            return sum(-18 * math.exp(-((math.log2(f / n)) ** 2) / (2 * 0.06)) for n in notches)
        sp = [(fx(f, 0, CW), CH * (-(v + 0.4 * notch_db(f)) / 80)) for f, v in zip(FREQS, spec)]
        s.append(f'<path d="{P(sp)}L{CW} {CH}L0 {CH}Z" fill="url(#specfill)"/>')
        pts = [(fx(f, 0, CW), CH * 0.32 - notch_db(f) / 20 * CH * 0.3) for f in FREQS]
        s.append(glow_curve(pts, w=2))
        for n in notches:
            x = fx(n, 0, CW)
            s.append(f'<line x1="{x:.1f}" y1="{CH * 0.32:.1f}" x2="{x:.1f}" y2="{CH * 0.62:.1f}" stroke="{BANDS[5]}" stroke-opacity="0.5" stroke-dasharray="2 3"/>')
        lfo_x = 30 + (CW - 60) * (0.5 + 0.5 * math.sin(phase))
        s.append(f'<line x1="30" y1="{CH - 22}" x2="{CW - 30}" y2="{CH - 22}" stroke="{GRID2}" stroke-width="3" stroke-linecap="round"/><circle cx="{lfo_x:.1f}" cy="{CH - 22}" r="5" fill="{BANDS[5]}"/>')
        s.append(f'<text x="30" y="{CH - 32}" font-family="Inter, sans-serif" font-size="9" font-weight="600" letter-spacing="1.2" fill="{LABEL}">LFO</text>')
        return f'<svg width="{CW}" height="{CH}" viewBox="0 0 {CW} {CH}" role="img" aria-label="Phaser notches" style="display: block; border-radius: 12px; background: linear-gradient(180deg, #0c111a, #07090d)">{"".join(s)}</svg>'

    body = f"""<div style="position: absolute; left: 30px; top: 20px; font: 600 20px {SANS}; color: {TEXT}">Chorus and Phaser · what moves</div>
<div style="position: absolute; left: 30px; top: 70px; display: flex; flex-direction: column; gap: 8px">{chorus_svg(0.4)}<span style="font: 500 12px {MONO}; color: {TEXT}">Chorus · 4 voices · LFO phase 0.4 rad</span></div>
<div style="position: absolute; left: 610px; top: 70px; display: flex; flex-direction: column; gap: 8px">{phaser_svg(0.9)}<span style="font: 500 12px {MONO}; color: {TEXT}">Phaser · 8 stages · 5 notches · LFO phase 0.9 rad</span></div>
<div style="position: absolute; left: 30px; top: 380px; width: 540px; font: 400 12px {SANS}; color: {LABEL}; line-height: 1.55">
<b style="color: {TEXT}">Chorus.</b> Each voice is a dot at (its current delay, its pan). The engine publishes per block, wait-free: LFO phase (0…2π), rate, depth, voice count, per-voice delay offset and pan. The GUI places voice <i>v</i> at delay = base<sub>v</sub> + depth·sin(phase + 2πv/N), pan from the voice's spread. A 300 ms trail (24 samples of the path, alpha 0.35 → 0) shows the motion. Animate at the display rate; when bypassed, voices sit still at their base positions at 40 % alpha.</div>
<div style="position: absolute; left: 610px; top: 380px; width: 540px; font: 400 12px {SANS}; color: {LABEL}; line-height: 1.55">
<b style="color: {TEXT}">Phaser.</b> The curve is the phaser's real magnitude response at the current LFO phase (all-pass stages, centre, feedback), redrawn each frame; the spectrum under it is the analyzer's post signal so the notches visibly carve it. The LFO strip at the bottom shows the phase as a dot. Engine publishes: LFO phase, centre, depth, stages, feedback. Static when bypassed.</div>
<div style="position: absolute; left: 30px; top: 540px; right: 30px; font: 400 12px {SANS}; color: {LABEL}">Both: time-based (no per-frame steps), 60/120 Hz while audio or the transport runs, no repaint at rest.</div>"""
    return page("Chorus and Phaser · motion", W, H, body)


BOARDS4 = {"Delay-2.dc.html": board_delay, "Delay-Motion.dc.html": board_delay_motion, "ChorusPhaser-Motion.dc.html": board_mod_motion}
if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, fn in BOARDS4.items():
        html = fn()
        open(os.path.join(OUT, n), "w").write(html)
        print(n, len(html))
