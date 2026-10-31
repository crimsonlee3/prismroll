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
    roots = [p for p in Path("/Volumes").iterdir() if p.is_dir() and not p.name.startswith(".")
             and p.name not in ("Macintosh HD", "Recovery", "Preboot", "VM", "Update")]
    return roots + [Path.home()]


def convert_one(flp: Path, out_dir: Path, pkg_dir: Path, log) -> tuple[bool, str]:
    import subprocess, zipfile, shutil, json
    pkg_dir.mkdir(parents=True, exist_ok=True)
    work_root = pkg_dir / ".FL2Logic-work"  # big temp files live on the same (external) drive
    roots = search_roots()
    cmd = [sys.executable, str(FLPACK), str(flp), "--out", str(pkg_dir)]
    for r in roots:
        cmd += ["--root", str(r)]
    for r in roots:
        if r.name == "My Book":
            cmd += ["--letter", f"F={r.name}"]
        if r.name == "Ultimate Powerful":
            cmd += ["--letter", f"A={r.name}"]
    cmd += ["--priority", str(flp.parent)]
    log.write(f"\n== {flp}\n$ {' '.join(cmd)}\n"); log.flush()
    r = subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT)
    if r.returncode != 0:
        return False, "packaging failed (see log)"
    pkgs = sorted(pkg_dir.glob(flp.stem + "*"), key=lambda p: p.stat().st_mtime)
    pkgs = [p for p in pkgs if p.is_dir()]
    if not pkgs:
        return False, "package folder not created"
    pkg = pkgs[-1]
    env = dict(os.environ, FL2LOGIC_WORK=str(work_root / "runs"))
    cmd = [sys.executable, str(CODE / "test_fl_project.py"), str(pkg), "--allow-partial", "--allow-audio-approximation"]
    log.write(f"$ {' '.join(cmd)}\n"); log.flush()
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=log, text=True, env=env)
    log.write(r.stdout); log.flush()
    try:
        result = json.loads(r.stdout[r.stdout.index("{"):])
    except ValueError:
        return False, "converter crashed (see log)"
    if "package" not in result:
        return False, result.get("error", result.get("status", "blocked"))
    # One shareable folder per song: <Song>/<Song>.logicx (audio is inside it) + the report.
    name = flp.stem
    song_dir = out_dir / name
    n = 2
    while song_dir.exists():
        song_dir = out_dir / f"{name} ({n})"; n += 1
    song_dir.mkdir(parents=True)
    tmp = work_root / "unpack"
    shutil.rmtree(tmp, ignore_errors=True)
    with zipfile.ZipFile(result["package"]) as z:
        z.extractall(tmp)
    bundle = next(tmp.glob("*.logicx"))
    target = song_dir / f"{name}.logicx"
    shutil.move(str(bundle), target)
    rep = tmp / "Conversion Report.txt"
    if rep.exists():
        shutil.move(str(rep), song_dir / f"{name} - Conversion Report.txt")
    pr = pkg / "PACKAGE-REPORT.txt"
    if pr.exists():
        shutil.copy2(pr, song_dir / f"{name} - Samples found.txt")
    shutil.rmtree(tmp, ignore_errors=True)
    shutil.rmtree(Path(result["run"]), ignore_errors=True)  # converter scratch copy; the FL package is kept
    return True, f"{result['status']} -> {song_dir.name}/ (FL package kept in {pkg.parent})"


def main():
    _paths()
    if len(sys.argv) > 1 and _dispatch_helper(sys.argv):
        return
    flps = pick_inputs()
    if not flps:
        notify("No .flp files picked.")
        return
    st = load_settings()
    pkg_dir = choose_folder("Where should the FL packages (samples gathered per project) be kept? "
                            "Pick a folder on your external drive to save space.", st.get("packages_dir"))
    out_dir = choose_folder("Where should the Logic projects go? Each song gets its own folder.", st.get("output_dir"))
    st.update(packages_dir=str(pkg_dir), output_dir=str(out_dir)); save_settings(st)
    LOG.parent.mkdir(parents=True, exist_ok=True)
    results = []
    with open(LOG, "a") as log:
        for i, flp in enumerate(flps, 1):
            try:
                ok, msg = convert_one(flp, out_dir, pkg_dir, log)
            except Exception as exc:  # keep the batch going
                ok, msg = False, f"error: {exc}"
                log.write(f"ERROR {exc!r}\n")
            results.append(("OK  " if ok else "FAIL") + f"  {flp.name}: {msg}")
    summary = "\n".join(results)
    (out_dir / "FL2Logic batch summary.txt").write_text(summary + f"\n\nFull log: {LOG}\n")
    notify(f"Done: {sum(r.startswith('OK') for r in results)} of {len(results)} converted.\n\n{summary[:1500]}\n\nLog: {LOG}")


if __name__ == "__main__":
    main()
