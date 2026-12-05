"""FL2Logic v1 — batch FL Studio -> Logic Pro converter (macOS app entry point).

Double-click: pick .flp files (or a folder of them), pick where the Logic projects go, and it
packages each project (finds its samples on your drives, like FL's zipped loop package) and
converts it to a .logicx with a "what didn't load" report next to it.

The same executable is reused for the converter's helper steps:
  FL2Logic -m module args...   -> runs a Python module (daw2logic.cli)
  FL2Logic script.py args...   -> runs a bundled script
"""
import os
import sys
import runpy
from pathlib import Path

# Make sure every stdlib module the converter scripts use is bundled (they are loaded from source at runtime).
import hidden_stdlib  # noqa: F401
import shutil as _shutil

# NTFS-for-Mac (and some exFAT) drives refuse to copy file flags/permissions. Copying the data is
# what matters, so attribute copy failures must never stop a conversion. Applies to helper steps too.
_orig_copystat = _shutil.copystat
def _safe_copystat(src, dst, *, follow_symlinks=True):
    try:
        _orig_copystat(src, dst, follow_symlinks=follow_symlinks)
    except OSError:
        pass
_shutil.copystat = _safe_copystat

FROZEN = getattr(sys, "frozen", False)
BASE = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent.parent))
CODE = BASE / "fl2logic" / "fl-logic-tests" if FROZEN else Path(__file__).resolve().parent.parent / "fl-logic-tests"
FLPACK = (BASE / "fl2logic" / "flpack" / "flpack.py") if FROZEN else Path(__file__).resolve().parent.parent / "flpack" / "flpack.py"
SUPPORT = Path.home() / "Library" / "Application Support" / "FL2Logic"
LOG = Path.home() / "Library" / "Logs" / "FL2Logic.log"


def _paths():
    bin_dir = BASE / "bin"
    if bin_dir.is_dir():
        os.environ["PATH"] = f"{bin_dir}{os.pathsep}{os.environ.get('PATH', '')}"
    for p in (CODE, CODE / "daw2logic", CODE / "DawVert",
              CODE / "daw2logic" / "third_party" / "LogicProFormatWriter"):
        if str(p) not in sys.path:
            sys.path.insert(0, str(p))


def _dispatch_helper(argv):
    """Child-process mode used by the converter (it calls sys.executable)."""
    if argv[1] == "-m":
        sys.argv = [argv[2]] + argv[3:]
        sys.path.insert(0, os.getcwd())
        runpy.run_module(argv[2], run_name="__main__", alter_sys=True)
        return True
    if argv[1].endswith(".py"):
        script = Path(argv[1])
        sys.argv = [str(script)] + argv[2:]
        sys.path.insert(0, str(script.parent))
        runpy.run_path(str(script), run_name="__main__")
        return True
    return False


SETTINGS = SUPPORT / "settings.json"


def load_settings() -> dict:
    import json
    try:
        return json.loads(SETTINGS.read_text())
    except (OSError, ValueError):
        return {}


def save_settings(d: dict):
    import json
    SETTINGS.parent.mkdir(parents=True, exist_ok=True)
    SETTINGS.write_text(json.dumps(d, indent=2))


def choose_folder(prompt: str, default: str | None) -> Path:
    if default and Path(default).is_dir():
        ans = osa(f'button returned of (display dialog {json_str(prompt + chr(10) + chr(10) + "Last time: " + default)} '
                  'buttons {"Cancel", "Choose another", "Use this"} default button "Use this" with title "FL2Logic")')
        if ans == "Use this":
            return Path(default)
    return Path(osa(f'POSIX path of (choose folder with prompt {json_str(prompt)})'))


def osa(script: str) -> str:
    import subprocess
    r = subprocess.run(["osascript", "-e", script], capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(0)  # user pressed Cancel
    return r.stdout.strip()


def notify(text: str):
    import subprocess
    subprocess.run(["osascript", "-e", f'display dialog {json_str(text)} buttons {{"OK"}} default button "OK" with title "FL2Logic"'])


def json_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def pick_inputs() -> list[Path]:
    choice = osa('button returned of (display dialog "Convert FL Studio projects to Logic.\\n\\nPick individual .flp files, or a whole folder (every .flp directly inside it)." '
                 'buttons {"Cancel", "Pick a folder", "Pick .flp files"} default button "Pick .flp files" with title "FL2Logic")')
    if choice == "Pick a folder":
        folder = Path(osa('POSIX path of (choose folder with prompt "Folder with FL projects (.flp)")'))
        return sorted(p for p in folder.iterdir() if p.suffix.lower() == ".flp" and not p.name.startswith("."))
    out = osa('set fs to choose file with prompt "Pick FL projects (.flp)" with multiple selections allowed\n'
              'set r to ""\nrepeat with f in fs\nset r to r & POSIX path of f & linefeed\nend repeat\nreturn r')
    return [Path(x) for x in out.splitlines() if x.strip().lower().endswith(".flp")]


def search_roots() -> list[Path]:
    """Real drives only: skip installer/disk-image volumes (small) and system volumes."""
    roots = []
    for p in Path("/Volumes").iterdir():
        if not p.is_dir() or p.name.startswith(".") or p.name in ("Macintosh HD", "Recovery", "Preboot", "VM", "Update"):
            continue
        if p.name.lower().endswith(".dmg") or p.name.startswith("Preboot"):
            continue
        try:
            st = os.statvfs(p)
            if st.f_blocks * st.f_frsize < 8 * 1024**3:  # < 8 GB: installer/disk image, not a library drive
                continue
        except OSError:
            continue
        roots.append(p)
    return roots + [Path.home()]


def priority_dirs(flp: Path, roots: list[Path], configured: list[Path] | None = None) -> list[Path]:
    """Where to look by file name when a stored sample path is stale: the project's own folder
    first, then the user's chosen FL/sample folders, then common FL locations on every drive."""
    dirs = [flp.parent]
    for d in configured or []:
        if d.is_dir() and d not in dirs:
            dirs.append(d)
    for r in roots:
        for rel in ("Image-Line", "FL Studio", "Documents/Image-Line", "C Drive DownLoads", "Downloads",
                    "More Downloads", "Google Downloads", "ALL POWERFUL", "Samples", "Sample Packs", "Drum Kits"):
            d = r / rel
            if d.is_dir():
                dirs.append(d)
    return dirs


def find_flps(folder: Path) -> list[Path]:
    """Every .flp in the folder and its subfolders (song folders), skipping FL autosave backups."""
    out = []
    for p in folder.rglob("*.flp"):
        rel = p.relative_to(folder).parts
        if p.name.startswith(".") or any(x.lower() == "backup" for x in rel[:-1]):
            continue
        if "(autosaved at" in p.name or "(overwritten at" in p.name:
            continue
        out.append(p)
    return sorted(out)


def au_inventory_file() -> Path:
    """Installed Audio Units (scanned once per app launch, ~2 s) for the plugin matcher."""
    import json
    f = SUPPORT / "au_inventory.json"
    if not getattr(au_inventory_file, "_done", False):
        try:
            sys.path.insert(0, str(CODE))
            from plugin_matcher import scan_au_components
            SUPPORT.mkdir(parents=True, exist_ok=True)
            f.write_text(json.dumps(scan_au_components()))
        except Exception:
            pass
        au_inventory_file._done = True
    return f


def convert_one(flp: Path, out_dir: Path, pkg_dir: Path, log, progress=lambda stage, detail="", pct=None: None) -> tuple[bool, str]:
    import subprocess, zipfile, shutil, json, hashlib
    pkg_dir.mkdir(parents=True, exist_ok=True)
    # Scratch work on the Mac's internal SSD (much faster than NTFS-for-Mac drives); deleted after each song.
    work_root = Path.home() / "Library" / "Caches" / "FL2Logic"
    roots = search_roots()
    configured = [d for p in load_settings().get("search_dirs", [])
                  if (d := Path(p).expanduser()).is_dir()]
    cmd = [sys.executable, str(FLPACK), str(flp), "--out", str(pkg_dir)]
    for r in roots:
        cmd += ["--root", str(r)]
    for r in roots:
        if r.name == "My Book":
            cmd += ["--letter", f"F={r.name}"]
        if r.name == "Ultimate Powerful":
            cmd += ["--letter", f"A={r.name}"]
    for d in priority_dirs(flp, roots, configured):
        cmd += ["--priority", str(d)]
    # A folder-specific cache prevents an old index from hiding newly selected search folders.
    cache_key = hashlib.sha1("\n".join(map(str, configured)).encode()).hexdigest()[:10]
    cmd += ["--index-cache", str(Path.home() / "Library" / "Caches" / "FL2Logic" / f"sample-index-{cache_key}.json")]
    log.write(f"\n== {flp}\n$ {' '.join(cmd)}\n"); log.flush()
    progress("Gathering samples", "reading the project and finding its samples on your drives", 2)
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    for line in proc.stdout:
        log.write(line); log.flush()
        if "found," in line:
            progress("Gathering samples", line.strip().split(" -> ")[0], 25)
        elif "building drive index" in line:
            progress("Gathering samples", "searching your drives for missing samples (can take a few minutes)", 10)
    if proc.wait() != 0:
        return False, "packaging failed (see log)"
    pkgs = sorted(pkg_dir.glob(flp.stem + "*"), key=lambda p: p.stat().st_mtime)
    pkgs = [p for p in pkgs if p.is_dir()]
    if not pkgs:
        return False, "package folder not created"
    pkg = pkgs[-1]
    env = dict(os.environ, FL2LOGIC_WORK=str(work_root / "runs"), FL2LOGIC_APP="1",
               FL2LOGIC_AU_INVENTORY=str(au_inventory_file()),
               FL2LOGIC_SAMPLE_RATE=str(load_settings().get("sample_rate", "48000")),
               FL2LOGIC_NO_SETTINGS="0" if load_settings().get("copy_plugin_settings", True) else "1")
    cmd = [sys.executable, str(CODE / "test_fl_project.py"), str(pkg), "--allow-partial", "--allow-audio-approximation"]
    log.write(f"$ {' '.join(cmd)}\n"); log.flush()
    progress("Converting", "starting the converter", 28)
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=log, text=True, env=env)
    out_lines = []
    for line in proc.stdout:
        if line.startswith("@@STAGE "):
            _, pct, label = line.rstrip("\n").split(" ", 2)
            progress("Converting", label, int(pct))
            continue
        out_lines.append(line)
    proc.wait()
    out_text = "".join(out_lines)
    log.write(out_text); log.flush()
    try:
        result = json.loads(out_text[out_text.index("{"):])
    except ValueError:
        return False, "converter crashed (see log)"
    if "bundle" not in result and "package" not in result:
        # Keep only the small diagnosis files of a failed run (audio copies can be GBs on the Mac drive).
        run = Path(result.get("run", ""))
        if run.is_dir():
            for item in run.iterdir():
                if item.suffix not in (".json", ".log", ".txt"):
                    shutil.rmtree(item, ignore_errors=True) if item.is_dir() else item.unlink(missing_ok=True)
        log.write(f"(failed run logs kept: {run})\n")
        return False, result.get("error", result.get("status", "blocked"))
    progress("Saving", "moving the Logic project to your folder", 96)
    # One shareable folder per song: <Song>/<Song>.logicx (audio is inside it) + the reports.
    name = flp.stem
    song_dir = out_dir / name
    n = 2
    while song_dir.exists():
        song_dir = out_dir / f"{name} ({n})"; n += 1
    song_dir.mkdir(parents=True)
    target = song_dir / f"{name}.logicx"
    shutil.move(result["bundle"], target)
    rep = Path(result.get("conversion_report", ""))
    if rep.is_file():
        shutil.copy2(rep, song_dir / f"{name} - Conversion Report.txt")
    pr = pkg / "PACKAGE-REPORT.txt"
    if pr.exists():
        shutil.copy2(pr, song_dir / f"{name} - Samples found.txt")
    shutil.rmtree(Path(result["run"]), ignore_errors=True)  # converter scratch copy; the FL package is kept
    return True, f"{result['status']} -> {song_dir.name}/ (FL package kept in {pkg.parent})"


def main():
    _paths()
    if len(sys.argv) > 1 and _dispatch_helper(sys.argv):
        return
    import gui
    gui.run(sys.modules[__name__])


if __name__ == "__main__":
    main()
