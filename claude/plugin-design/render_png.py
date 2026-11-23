"""Render mockup artboards (.dc.html, static) to 2x PNG pictures with headless Chrome.

Usage: python3 render_png.py <dir with .dc.html files> <out dir> [Name.dc.html ...]

Needs google-chrome (or chromium) and npm (fetches the Inter and JetBrains Mono font files,
both OFL, from the @fontsource packages the first time). The artboard size comes from the
`$preview` width/height in each file's data-props.
"""
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

SRC, OUT = sys.argv[1], sys.argv[2]
SCALE = os.environ.get("PW_SCALE", "2")  # PW_SCALE=1 renders 1x pictures
ONLY = sys.argv[3:]
HERE = os.path.dirname(os.path.abspath(__file__))
FONTS = os.path.join(HERE, ".fonts")
FILES = {
    ("@fontsource/inter", "Inter"): [400, 500, 600, 700],
    ("@fontsource/jetbrains-mono", "JetBrains Mono"): [400, 500],
}


def fetch_fonts():
    os.makedirs(FONTS, exist_ok=True)
    for (pkg, _fam), weights in FILES.items():
        slug = pkg.split("/")[1]
        if all(os.path.exists(os.path.join(FONTS, f"{slug}-latin-{w}-normal.woff2")) for w in weights):
            continue
        tmp = tempfile.mkdtemp()
        subprocess.run(["npm", "pack", "-s", pkg], cwd=tmp, check=True, stdout=subprocess.DEVNULL)
        tgz = glob.glob(os.path.join(tmp, "*.tgz"))[0]
        with tarfile.open(tgz) as t:
            t.extractall(tmp, filter="data")
        for w in weights:
            name = f"{slug}-latin-{w}-normal.woff2"
            shutil.copy(os.path.join(tmp, "package", "files", name), os.path.join(FONTS, name))


def chrome():
    for c in ("google-chrome", "chromium", "chromium-browser"):
        if shutil.which(c):
            return c
    sys.exit("no chrome/chromium found")


def main():
    fetch_fonts()
    os.makedirs(OUT, exist_ok=True)
    face = "".join(
        f"@font-face{{font-family:'{fam}';font-weight:{w};src:url('file://{FONTS}/{pkg.split('/')[1]}-latin-{w}-normal.woff2') format('woff2')}}"
        for (pkg, fam), ws in FILES.items() for w in ws)
    work = tempfile.mkdtemp()
    for path in sorted(glob.glob(os.path.join(SRC, "*.dc.html"))):
        base = os.path.basename(path)
        if ONLY and base not in ONLY:
            continue
        text = open(path, encoding="utf-8").read()
        inner = text[text.index("<x-dc>") + 6: text.index("</x-dc>")]
        helmet = re.search(r"<helmet>(.*?)</helmet>", inner, re.S)
        head = re.sub(r"<link[^>]*>", "", helmet.group(1)) if helmet else ""
        body = inner.replace(helmet.group(0), "") if helmet else inner
        props = json.loads(re.search(r"data-props='(.*?)'", text, re.S).group(1))
        w, h = props["$preview"]["width"], props["$preview"]["height"]
        html = os.path.join(work, base.replace(".dc.html", ".html"))
        with open(html, "w", encoding="utf-8") as fh:
            fh.write(f"<!doctype html><html><head><meta charset='utf-8'><style>{face} body{{margin:0;background:#05070a}}</style>"
                     f"{head}</head><body>{body}</body></html>")
        png = os.path.join(OUT, base.replace(".dc.html", ".png"))
        subprocess.run([chrome(), "--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars",
                        f"--force-device-scale-factor={SCALE}", "--virtual-time-budget=3000", "--allow-file-access-from-files",
                        f"--window-size={w},{h}", f"--screenshot={png}", f"file://{html}"],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        print(png)


main()
