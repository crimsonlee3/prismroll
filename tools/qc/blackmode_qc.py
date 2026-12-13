#!/usr/bin/env python3
"""Pro Wave Black Mode quality check: run before every build that goes to Traven.

    python3 tools/qc/blackmode_qc.py            # code checks only (seconds)
    python3 tools/qc/blackmode_qc.py --ui       # plus the driven UI checks (Linux, Xvfb)

The code checks guard the fixes that made the UI smooth and wired (see
claude/BLACKMODE-QC-CHECKLIST.md: every line here is a line there). The UI checks start the
debug build in a virtual screen at 1344x756 with the demo project, drive it with xdotool the way
Traven does (hover first, then press: a real mouse always hovers) and compare pictures before
and after. Pictures go to qc-out/ so a person can look at them too.

Needs for --ui: Xvfb, xdotool, ImageMagick `import`, python3-pil, a debug build at
$CARGO_TARGET_DIR/debug/prowave (default target/debug/prowave) built with --features slint-ui.
Exit status 0 when everything passed.
"""
import os, re, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
APP = os.path.join(ROOT, "crates/prowave-app")
UI = os.path.join(APP, "src/slint_ui.rs")
SLINT = os.path.join(APP, "ui/slint/main.slint")
EMBED = os.path.join(APP, "src/embed.rs")
results = []


def read(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


def check(name, ok, detail=""):
    results.append((name, bool(ok), detail))


def code_checks():
    ui, sl, em = read(UI), read(SLINT), read(EMBED)
    tr = read(os.path.join(APP, "src/transport.rs"))
    pal = read(os.path.join(APP, "src/palette.rs"))
    pick = read(os.path.join(APP, "src/plugin_picker.rs"))
    menus = read(os.path.join(APP, "src/menus.rs"))
    # Q1 smoothness: no model is replaced every frame.
    check("Q1 strips written in place (strip_update/reuse_rows)", "fn reuse_rows" in ui and "strip_update(strips.row_data" in ui)
    check("Q1 inspector strips keep one model", "set_insp_strips(ModelRc::new" not in ui and "insp.set_row_data" in ui)
    check("Q1 egui hit areas keep one model", "downcast_ref::<VecModel<EguiRect>>" in ui)
    # Q2 a strip's controls reach only their own track.
    check("Q2 no master->track 0 fall-through", not re.search(r"tracks\.get(_mut)?\((strip|i)\.max\(0\) as usize\)(?!\.filter)", ui))
    # Q3 the Library and Inspector take the pointer.
    check("Q3 hit_rects include the side panels", "if let Some(side) = lay.side" in em)
    # Q4 plug-in windows: children of the main window, placed, shape kept.
    check("Q4 child windows (winit attributes hook)", "with_winit_window_attributes_hook(child_hook)" in ui)
    check("Q4 faces placed sharp over the DAW", "fn place_face" in ui and "place_face(k.window.window()" in ui)
    check("Q4 face aspect lock", "The face keeps the picture's shape" in ui)
    # Q5 renderer and start-up.
    check("Q5 FemtoVG first while egui shares GL", ui.find('("femtovg"') < ui.find('("skia"'))
    check("Q5 empty project at launch unless PROWAVE_DEMO", "PROWAVE_DEMO" in ui and "Project::empty()" in ui)
    # Q6 inserts, sends, pan, buses.
    check("Q6 inserts scroll up to 50", "ins.n < 50" in sl and "scroll-event(e)" in sl)
    check("Q6 send bus menu", "on_send_pick" in ui)
    check("Q6 every used bus gets an Aux strip", "ensure_aux_strips(&mut s.project)" in ui)
    check("Q6 pan read-out while panning", 'round(abs(d.pan) * 100) + "%"' in sl)
    check("Q6 output slot on strips", "out-ta := TouchArea" in sl)
    check("Q6 strip right-click: new bus", "Route to New Bus" in ui)
    # Q7 keyboard.
    check("Q7 Space/Return handled before egui", "root.rewind(); root.play();" in sl and "egui-typing" in sl)
    check("Q7 keyboard back to window on egui clicks/menus", "keys.focus()" in sl and "invoke_grab_keys" in ui)
    check("Q7 plug-in search takes typing", "field.request_focus()" in pick)
    check("Q7 tempo field does not draw under itself", ".hint_text(format!(\"{:.2}\", p.tempo_at" in tr)
    check("Q7 key picker", "\"control_bar\", \"key\"" in tr)
    check("Q7 Pro Wave app menu has Settings", 'entries(ui, &["Settings…"], p, s)' in menus)
    # Q8 look.
    light = pal[pal.find("pub const LIGHT"):pal.find("};", pal.find("pub const LIGHT"))]
    check("Q8 Light look has no pure white", "0xff, 0xff, 0xff" not in light)
    check("Q8 COMP | EQ one segmented pill", "ce-row := Rectangle" in sl)
    check("Q8 power dot on the plate's left", "x: 3px; y: big ? 2px" in sl)
    check("Q8 inspector compact strips", "compact: true;" in sl)
    # Q10 moving things in.
    check("Q10 plug-ins move under the mouse while dragged (live gap, edge scroll)", "ins.drag-k" in sl and "fn edge-nudge" in sl.replace("function edge-nudge", "fn edge-nudge"))
    check("Q10 plug-in drag measured in window coordinates", "start-y = self.absolute-position.y + self.mouse-y" in sl)
    check("Q10 Finder / Explorer drops reach the egui layer", "E::DroppedFile(p)" in ui and "host.dropped_files.extend" in ui)
    tracks = read(os.path.join(APP, "src/tracks_area.rs"))
    check("Q10 file drop ghost glides and marks the bar", "drop_ghost_x" in tracks)
    # Q11 the scopes.
    check("Q11 scope width is a goniometer angle (atan side/mid), not linear", "atan(sqrt(self.w / max(0.05, 2 - self.w)))" in sl)
    check("Q11 the rest of the mix in grey on every scope", "o.index != d.index && o.energy > 0.01" in sl)
    check("Q11 Stereo Out scope shows the whole mix", "The Stereo Out's scope: the whole mix's image" in ui)
    # Own art only: no original brand names in the minis' file names.
    minis = os.listdir(os.path.join(APP, "ui/slint/img/blackmode/mini_faceplates"))
    check("Q9 no original product names on minis", not any("1176" in m or "la-2a" in m.lower() for m in minis))


# ---------------------------------------------------------------- driven UI checks
def ui_checks():
    from PIL import Image, ImageChops
    target = os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "target"))
    exe = os.path.join(target, "debug/prowave")
    out = os.path.join(ROOT, "qc-out")
    os.makedirs(out, exist_ok=True)
    disp = ":77"

    def x(*a):
        subprocess.run(["xdotool", *map(str, a)], env={**os.environ, "DISPLAY": disp}, check=False)

    def shot(name):
        p = os.path.join(out, name + ".png")
        subprocess.run(["import", "-window", "root", p], env={**os.environ, "DISPLAY": disp}, check=False)
        return Image.open(p).convert("RGB")

    def differs(a, b, box, min_px=40):
        d = ImageChops.difference(a.crop(box), b.crop(box)).convert("L").point(lambda v: 255 if v > 24 else 0)
        return sum(1 for v in d.tobytes() if v) >= min_px

    def click(px, py, button=1):
        x("mousemove", px, py); time.sleep(0.4); x("mousemove", px + 1, py); time.sleep(0.3); x("click", button)

    def drag(x0, y0, x1, y1, steps=5):
        x("mousemove", x0, y0); time.sleep(0.3); x("mousedown", 1)
        for k in range(1, steps + 1):
            x("mousemove", int(x0 + (x1 - x0) * k / steps), int(y0 + (y1 - y0) * k / steps)); time.sleep(0.15)
        return lambda: x("mouseup", 1)

    def session(env, body, wait=18):
        xv = subprocess.Popen(["Xvfb", disp, "-screen", "0", "1344x756x24"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(1)
        app = subprocess.Popen([exe, "--slint"], env={**os.environ, "DISPLAY": disp, "PROWAVE_DEMO": "1",
                               "PROWAVE_PALETTE": "black", **env}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            time.sleep(wait)
            w = subprocess.run(["xdotool", "search", "--name", "^Pro Wave$"], env={**os.environ, "DISPLAY": disp},
                               capture_output=True, text=True).stdout.split()
            if w:
                x("windowfocus", "--sync", w[0]); time.sleep(0.3)
            body()
        finally:
            app.terminate(); time.sleep(1); app.kill(); xv.terminate()

    full = {"PROWAVE_SLINT_MIXER_FULL": "1"}

    def mixer():
        a = shot("mixer-start")
        up = drag(69, 576, 69, 650); b = shot("fader-mid-drag"); up()
        check("U1 fader follows a drag (no dropped drag)", differs(a, b, (25, 470, 190, 500)))
        a = shot("send-before"); up = drag(148, 348, 148, 300); up(); time.sleep(0.6); b = shot("send-after")
        check("U2 send knob turns with a left drag", differs(a, b, (130, 330, 168, 366), 20))
        up = drag(108, 445, 135, 445); b = shot("pan-mid-drag"); up(); time.sleep(1.2); c = shot("pan-after")
        check("U3 pan read-out shows while panning, then the levels", differs(b, c, (25, 470, 190, 500)))
        a = shot("key-before"); click(900, 50); time.sleep(2); click(952, 136); time.sleep(1.5); b = shot("key-after")
        check("U4 key picker changes the key", differs(a, b, (870, 38, 930, 62), 15))
        a = shot("play-before"); x("key", "space"); time.sleep(2); b = shot("play-on"); x("key", "space")
        check("U5 Space plays", differs(a, b, (310, 42, 345, 75), 30))
        click(92, 253); time.sleep(2.5); x("type", "comp"); time.sleep(1.5); b = shot("insert-search")
        check("U6 plug-in search takes typing", differs(a, b, (30, 260, 300, 300)))
        x("key", "Escape")
    session(full, mixer)

    def many():
        a = shot("inserts-50")
        x("mousemove", 107, 220); time.sleep(0.4)
        for _ in range(3):
            x("click", 5); time.sleep(0.3)
        time.sleep(1); b = shot("inserts-50-scrolled")
        check("U7 50 inserts scroll", differs(a, b, (25, 170, 190, 290)))
    session({**full, "PROWAVE_SLINT_MANY": "50"}, many)

    def reorder():
        a = shot("reorder-before")
        up = drag(107, 189, 107, 235, 6); time.sleep(0.4); b = shot("reorder-mid-drag"); up(); time.sleep(1.2); c = shot("reorder-after")
        check("U10 a held plug-in moves with the mouse", differs(a, b, (25, 170, 190, 290)))
        check("U10 the drop reorders the inserts", differs(a, c, (25, 170, 190, 210)))
    session({**full, "PROWAVE_SLINT_MANY": "12"}, reorder)

    def inspector():
        a = shot("inspector")
        click(252, 105); time.sleep(2); b = shot("inspector-region-closed")
        check("U8 Inspector Region arrow collapses", differs(a, b, (240, 120, 430, 300)))
    session({}, inspector)

    def face():
        click(107, 189); time.sleep(15)
        tree = subprocess.run(["xwininfo", "-root", "-tree"], env={**os.environ, "DISPLAY": disp}, capture_output=True, text=True).stdout
        lines = tree.splitlines()
        main = next((i for i, l in enumerate(lines) if '"Pro Wave"' in l), None)
        child = main is not None and any(l.startswith(" " * 8) and "0x" in l for l in lines[main + 1:main + 4])
        check("U9 plug-in face opens as a child of the main window", child)
        shot("face-open")
    session({**full, "PROWAVE_SLINT_KARDEAA": "1"}, face, wait=16)


def main():
    code_checks()
    if "--ui" in sys.argv:
        ui_checks()
    bad = [r for r in results if not r[1]]
    for name, ok, detail in results:
        print(("PASS " if ok else "FAIL ") + name + (f"  ({detail})" if detail else ""))
    print(f"\n{len(results) - len(bad)}/{len(results)} passed")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
