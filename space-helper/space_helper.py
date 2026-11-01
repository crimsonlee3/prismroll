"""Mac Space Helper - find what fills the Mac drive, move big folders to an external drive, clean caches.

Safety rules (enforced in code):
  * Only items inside the user's home folder are ever touched (never /System, /Applications, /Library).
  * "Clean" = move to the macOS Trash via Finder (recoverable until the Trash is emptied).
  * "Move to external" = copy -> verify (file count + total bytes) -> only then remove the original.
    Optionally leaves a symbolic link at the old place so apps still find their files (drive must be plugged in).
  * Every move is logged (~/Library/Logs/MacSpaceHelper.log + moves.json) and can be moved back.
"""
import json
import os
import queue
import shutil
import subprocess
import threading
import time
import tkinter as tk
from pathlib import Path
from tkinter import filedialog, messagebox, ttk

HOME = Path.home()
SUPPORT = HOME / "Library" / "Application Support" / "MacSpaceHelper"
LOG = HOME / "Library" / "Logs" / "MacSpaceHelper.log"
MOVES = SUPPORT / "moves.json"

# (path relative to home, category, note). Categories: clean = safe to Trash; move = offload to external.
KNOWN = [
    (".Trash", "info", "Your Trash - right-click the Trash in the Dock > Empty Trash to free this"),
    ("Library/Caches", "clean", "App caches - apps rebuild them when needed"),
    (".cache", "clean", "Developer/tool caches"),
    (".npm", "clean", "Node package cache"),
    (".gradle", "clean", "Gradle build cache"),
    ("Library/Logs", "clean", "Old log files"),
    ("Library/Developer/Xcode/DerivedData", "clean", "Xcode build files"),
    ("Library/Developer/CoreSimulator", "move", "iPhone simulators (Xcode)"),
    (".ollama", "move", "Local AI models (Ollama)"),
    ("Splice", "move", "Splice samples - after moving, point Splice to the new folder (or keep the link)"),
    ("Acustica", "move", "Acustica plugin data - move only with the link on and the drive always plugged in"),
    ("Music/Logic", "move", "Logic projects"),
    ("Music/Audio Music Apps", "move", "Logic user presets/patches - keep the link"),
    ("Library/Audio/Apple Loops", "move", "Apple Loops - better: Logic > Sound Library > Relocate"),
    ("Movies", "move", "Videos"),
    ("Downloads", "info", "Whole Downloads folder - see the items below for what to clean or move"),
    ("Desktop", "info", "Whole Desktop - see the items below"),
    ("Documents", "info", "Whole Documents folder - see the items below"),
    ("Library/Application Support/MobileSync/Backup", "move", "iPhone/iPad backups"),
]
INSTALLER_EXT = {".dmg", ".pkg", ".iso", ".zip", ".rar", ".7z", ".exe", ".msi"}
DEFAULT_DEST = "/Volumes/Ultimate Powerful/MacBook"
BAD_WIN_CHARS = set(':*?"<>|\\')
MAC_ONLY = (".photoslibrary", ".musiclibrary", ".tvlibrary", ".backupbundle", ".sparsebundle", "Time Machine")


def recommend(p: Path, siblings: set) -> tuple[str, str]:
    """(category, plain-English advice) for one item in Downloads/Desktop/Documents."""
    n, low = p.name, p.name.lower()
    stem = n[:-len(p.suffix)] if p.suffix else n
    if p.is_file() and p.suffix.lower() in INSTALLER_EXT:
        if stem in siblings or stem.rstrip(" 0123456789") in siblings:
            return "clean", "Archive of a folder you already unpacked - the archive can go"
        return "clean", "Installer/archive - delete if you already installed it (or move it to the drive to keep it)"
    if n.endswith(" 2") and n[:-2] in siblings:
        return "clean", "Looks like a second copy of '" + n[:-2] + "' - check, then Trash one"
    if p.is_dir() and (p / "Info.plist").exists() and (p / "MacOS").exists():
        return "clean", "Leftover unpacked installer/app contents - safe to Trash if the app is installed"
    import re
    if any(k in low for k in ("installer", "setup", "r2r", "patch", "v.r", "u2b")) or re.search(r"\bv\d+\.\d", low):
        return "clean", "Installer files - delete if already installed (move to the drive to keep a copy)"
    if any(k in low for k in ("sample", "loops", "kit", "bank", "cymatics", "splice", "pack", "drum", "vocal")):
        return "move", "Samples/sound banks - move to the drive (point your apps there if they use them)"
    if low == "acustica" or "acustica" in low:
        return "move", "Acustica plugin library - plugins need it: move only with the link on and the drive always plugged in"
    if p.is_dir() and any(f.suffix.lower() in (".mp4", ".mov", ".mts") for f in list(p.iterdir())[:40]):
        return "move", "Videos - move to the drive"
    if p.suffix.lower() in (".mp4", ".mov", ".wav", ".aif", ".aiff", ".mp3", ".m4a"):
        return "move", "Media file - move to the drive"
    return "move", "Big item - move to the drive if you don't use it every day"


def ntfs_check(p: Path) -> dict:
    """Problems this item would have on an NTFS (Windows) drive."""
    bad, links, mac_only = [], 0, None
    for part in (p.name,):
        if any(k in part for k in MAC_ONLY):
            mac_only = part
    items = [(str(p.parent), [], [p.name])] if p.is_file() else os.walk(p)
    for root, dirs, files in items:
        for name in list(dirs) + list(files):
            if any(k in name for k in MAC_ONLY):
                mac_only = mac_only or name
            if any(c in BAD_WIN_CHARS for c in name) or name.endswith((" ", ".")):
                bad.append(os.path.join(root, name))
            if os.path.islink(os.path.join(root, name)):
                links += 1
    return {"bad_names": bad, "links": links, "mac_only": mac_only}


def drive_can_link(dest_root: Path) -> bool:
    probe = dest_root / ".msh_link_probe"
    try:
        dest_root.mkdir(parents=True, exist_ok=True)
        if probe.is_symlink():
            probe.unlink()
        os.symlink("nowhere", probe); probe.unlink()
        return True
    except OSError:
        return False


def human(n: float) -> str:
    for unit in ("B", "KB", "MB", "GB", "TB"):
        if n < 1024 or unit == "TB":
            return f"{n:.1f} {unit}" if unit not in ("B", "KB") else f"{n:.0f} {unit}"
        n /= 1024


def du(path: Path) -> int:
    """Disk usage in bytes (du -sk is much faster than walking in Python)."""
    try:
        out = subprocess.run(["du", "-sk", str(path)], capture_output=True, text=True, timeout=900).stdout
        return int(out.split()[0]) * 1024 if out else 0
    except Exception:
        return 0


def free_space(path="/") -> tuple[int, int]:
    st = os.statvfs(path)
    return st.f_bavail * st.f_frsize, st.f_blocks * st.f_frsize


def inside_home(p: Path) -> bool:
    try:
        p.resolve().relative_to(HOME.resolve())
        return p.resolve() != HOME.resolve()
    except ValueError:
        return False


def log(msg: str):
    LOG.parent.mkdir(parents=True, exist_ok=True)
    with open(LOG, "a") as f:
        f.write(time.strftime("%Y-%m-%d %H:%M:%S ") + msg + "\n")


def to_trash(p: Path):
    if not inside_home(p):
        raise RuntimeError(f"refusing to touch {p} (outside your home folder)")
    script = f'tell application "Finder" to delete POSIX file "{str(p)}"'
    r = subprocess.run(["osascript", "-e", script], capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(r.stderr.strip() or "Finder could not move it to the Trash")
    log(f"TRASH {p}")


# For these folders "clean" empties what is inside (to the Trash) but keeps the folder itself.
EMPTY_INSIDE = {"Library/Caches", ".cache", ".npm", ".gradle", "Library/Logs", "Library/Developer/Xcode/DerivedData"}


def clean_item(p: Path):
    rel = str(p.relative_to(HOME)) if inside_home(p) else ""
    if rel in EMPTY_INSIDE and p.is_dir():
        errors = 0
        for child in p.iterdir():
            try:
                to_trash(child)
            except Exception:
                errors += 1  # in use by a running app; skip it
        return errors
    to_trash(p)
    return 0


def tree_stats(p: Path) -> tuple[int, int]:
    files = size = 0
    if p.is_file():
        return 1, p.stat().st_size
    for root, _, fs in os.walk(p):
        for f in fs:
            try:
                size += os.lstat(os.path.join(root, f)).st_size
                files += 1
            except OSError:
                pass
    return files, size


def move_to_external(p: Path, dest_root: Path, make_link: bool, progress=lambda s: None):
    if not inside_home(p):
        raise RuntimeError(f"refusing to move {p} (outside your home folder)")
    if p.is_symlink():
        raise RuntimeError(f"{p} is already a link (probably moved before)")
    rel = p.resolve().relative_to(HOME.resolve())
    dest_root.mkdir(parents=True, exist_ok=True)
    target = dest_root / rel
    chk = ntfs_check(p)
    if chk["mac_only"]:
        raise RuntimeError(f"{p.name} contains '{chk['mac_only']}', which only works on a Mac-formatted drive - not moved")
    if chk["links"] and not drive_can_link(dest_root):
        raise RuntimeError(f"{p.name} contains {chk['links']} macOS shortcut files this drive can't store - not moved")
    if target.exists():
        raise RuntimeError(f"{target} already exists on the drive - not overwriting")
    need = du(p)
    free, _ = free_space(str(dest_root))
    if need > free * 0.95:
        raise RuntimeError(f"not enough space on the drive ({human(free)} free, {human(need)} needed)")
    target.parent.mkdir(parents=True, exist_ok=True)
    progress(f"Copying {p.name} ({human(need)}) to the drive...")
    if p.is_dir():
        # copy without trying to copy macOS permissions/flags (NTFS-for-Mac drives refuse them)
        shutil.copytree(p, target, symlinks=True, copy_function=shutil.copyfile)
    else:
        shutil.copyfile(p, target)
    progress("Verifying the copy...")
    a, b = tree_stats(p), tree_stats(target)
    if a != b:
        shutil.rmtree(target, ignore_errors=True) if target.is_dir() else target.unlink(missing_ok=True)
        raise RuntimeError(f"copy check failed ({a} vs {b}); original kept, copy removed")
    progress("Removing the original...")
    shutil.rmtree(p) if p.is_dir() else p.unlink()
    if make_link:
        p.symlink_to(target, target_is_directory=target.is_dir())
    rec = {"original": str(p), "moved_to": str(target), "link": make_link, "bytes": need, "when": time.time()}
    moves = load_moves(); moves.append(rec); save_moves(moves)
    log(f"MOVE {p} -> {target} (link={make_link}, {human(need)})")
    if chk["bad_names"]:
        with open(dest_root / "Names Windows can't open.txt", "a") as fh:
            fh.write("\n".join(chk["bad_names"]) + "\n")
        log(f"{len(chk['bad_names'])} names in {p.name} won't open on Windows (fine on the Mac)")
    try:
        with open(dest_root / "Moved from Mac.txt", "a") as fh:
            fh.write(f"{time.strftime('%Y-%m-%d %H:%M')}\t{human(need)}\t~/{rel}\t-> {target}\n")
    except OSError:
        pass
    return target


def move_back(rec: dict, progress=lambda s: None):
    orig, target = Path(rec["original"]), Path(rec["moved_to"])
    if not target.exists():
        raise RuntimeError(f"{target} is not there (is the drive plugged in?)")
    if orig.is_symlink():
        orig.unlink()
    if orig.exists():
        raise RuntimeError(f"{orig} exists again - not overwriting")
    need = du(target); free, _ = free_space(str(HOME))
    if need > free * 0.95:
        raise RuntimeError(f"not enough space on the Mac ({human(free)} free, {human(need)} needed)")
    progress(f"Copying {orig.name} back to the Mac...")
    shutil.copytree(target, orig, symlinks=True) if target.is_dir() else shutil.copy2(target, orig)
    if tree_stats(orig) != tree_stats(target):
        raise RuntimeError("copy-back check failed; drive copy kept")
    shutil.rmtree(target) if target.is_dir() else target.unlink()
    moves = [m for m in load_moves() if m != rec]; save_moves(moves)
    log(f"MOVE BACK {target} -> {orig}")


def load_moves() -> list:
    try:
        return json.loads(MOVES.read_text())
    except (OSError, ValueError):
        return []


def save_moves(m: list):
    SUPPORT.mkdir(parents=True, exist_ok=True)
    MOVES.write_text(json.dumps(m, indent=2))


def scan(report):
    """Yields rows: (path, size, category, note). Known spots, the biggest other home folders,
    big installer files in Downloads, and the biggest Logic projects."""
    seen = set()
    for rel, cat, note in KNOWN:
        p = HOME / rel
        if p.exists() and not p.is_symlink():
            report(f"Measuring {rel}...")
            yield p, du(p), cat, note
            seen.add(p.resolve())
    for p in sorted(HOME.iterdir()):
        if p.resolve() in seen or p.name in ("Library", "Music", ".Trash", "Downloads", "Desktop", "Documents") or p.is_symlink():
            continue
        report(f"Measuring {p.name}...")
        s = du(p)
        if s > 500 * 1024**2:
            yield p, s, "move", "Other big folder in your home"
    for folder in ("Downloads", "Desktop", "Documents"):
        base = HOME / folder
        if not base.is_dir():
            continue
        kids = [k for k in base.iterdir() if not k.name.startswith(".") and not k.is_symlink()]
        names = {k.name for k in kids}
        for k in kids:
            report(f"Measuring {folder}/{k.name}...")
            try:
                size = k.stat().st_size if k.is_file() else du(k)
            except OSError:
                continue
            if size >= (200 * 1024**2 if k.is_file() else 500 * 1024**2):
                cat, note = recommend(k, names)
                yield k, size, cat, note
    for sub in ("Application Support",):
        base = HOME / "Library" / sub
        if base.is_dir():
            for f in base.iterdir():
                s = du(f)
                if s > 1024**3:
                    yield f, s, "move", "App data (check what it is before moving; keep the link)"


def drives():
    """(name, mount, free, total) for the Mac drive and every plugged-in drive (skips disk images / tiny volumes)."""
    out = []
    f, t = free_space("/")
    out.append(("Mac drive (internal)", "/", f, t))
    for v in sorted(Path("/Volumes").iterdir()) if Path("/Volumes").is_dir() else []:
        try:
            if v.is_symlink() or not v.is_dir():
                continue
            f, t = free_space(str(v))
            if t < 8 * 1024**3:
                continue
            out.append((v.name, str(v), f, t))
        except OSError:
            pass
    return out


def trash_size() -> int:
    total = du(HOME / ".Trash")
    for v in Path("/Volumes").iterdir() if Path("/Volumes").is_dir() else []:
        t = v / ".Trashes" / str(os.getuid())
        try:
            if t.is_dir():
                total += du(t)
        except OSError:
            pass
    return total


def empty_trash():
    r = subprocess.run(["osascript", "-e", 'tell application "Finder" to empty trash'], capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(r.stderr.strip() or "Finder could not empty the Trash")
    log("EMPTY TRASH")


# ---------------- Logic projects ----------------
LOGIC_ROOTS = [HOME / "Music" / "Logic", HOME / "Desktop", HOME / "Documents", HOME / "Downloads", HOME / "Music"]


def last_used(bundle: Path) -> float:
    """When the project was last saved: newest file in its Alternatives folder (falls back to the bundle)."""
    newest = 0.0
    alt = bundle / "Alternatives"
    for root, dirs, files in os.walk(alt if alt.is_dir() else bundle):
        dirs[:] = [d for d in dirs if d not in ("Media", "Audio Files", "Samples", "Bounces")]
        for f in files:
            try:
                newest = max(newest, os.lstat(os.path.join(root, f)).st_mtime)
            except OSError:
                pass
    return newest or bundle.stat().st_mtime


def find_logic_projects(report=lambda s: None):
    seen, found = set(), []
    for base in LOGIC_ROOTS:
        if not base.is_dir():
            continue
        for root, dirs, _ in os.walk(base):
            depth = Path(root).relative_to(base).parts
            if len(depth) > 4:
                dirs[:] = []; continue
            for d in list(dirs):
                if d.endswith(".logicx"):
                    p = Path(root) / d
                    dirs.remove(d)
                    if p.resolve() in seen or p.is_symlink():
                        continue
                    seen.add(p.resolve())
                    report(f"Measuring {d}...")
                    found.append((p, du(p), last_used(p)))
            dirs[:] = [d for d in dirs if not d.startswith(".") and not d.endswith((".app", ".band"))
                       and d not in ("Library", "Audio Music Apps")]
    return found


def advice(size: int, used: float, mac_free: int):
    days = (time.time() - used) / 86400
    tight = mac_free < 30 * 1024**3
    if days >= 90:
        return "move", f"Move - not opened in {int(days // 30)} months"
    if days >= 30 and (tight or size > 500 * 1024**2):
        return "move", f"Move - not opened in {int(days)} days"
    if days >= 30:
        return "maybe", f"Your call - opened {int(days)} days ago"
    return "keep", f"Keep - opened {int(days)} days ago (still working on it)"


# ---------------- duplicates ----------------
SKIP_BUNDLES = (".logicx", ".app", ".band", ".photoslibrary", ".fcpbundle", ".component", ".vst3", ".vst", ".bundle")


def find_duplicates(folders, min_size=1024**2, report=lambda s: None):
    """Groups of identical files (size, then quick hash, then full hash). Files inside projects/apps are left out
    so removing a 'duplicate' never breaks a Logic project or plugin."""
    import hashlib
    by_size: dict[int, list] = {}
    n = 0
    for base in folders:
        for root, dirs, files in os.walk(base):
            dirs[:] = [d for d in dirs if not d.startswith(".") and not d.endswith(SKIP_BUNDLES) and d != "Library"]
            for f in files:
                p = os.path.join(root, f)
                try:
                    st = os.lstat(p)
                except OSError:
                    continue
                if st.st_size >= min_size and os.path.isfile(p) and not os.path.islink(p):
                    by_size.setdefault(st.st_size, []).append(p); n += 1
                    if n % 2000 == 0:
                        report(f"Looked at {n} files...")

    def h(p, quick):
        d = hashlib.blake2b(digest_size=16)
        with open(p, "rb") as fh:
            if quick:
                d.update(fh.read(65536)); fh.seek(max(0, os.path.getsize(p) - 65536)); d.update(fh.read(65536))
            else:
                for chunk in iter(lambda: fh.read(1 << 20), b""):
                    d.update(chunk)
        return d.hexdigest()

    groups = []
    cands = [v for v in by_size.values() if len(v) > 1]
    for i, paths in enumerate(cands):
        report(f"Comparing possible duplicates {i + 1}/{len(cands)}...")
        buckets: dict[str, list] = {}
        for stage in (True, False):
            buckets = {}
            for p in paths:
                try:
                    buckets.setdefault(h(p, stage), []).append(p)
                except OSError:
                    pass
            paths = [p for b in buckets.values() if len(b) > 1 for p in b]
            if not paths:
                buckets = {}
                break
        if True:
            for b in buckets.values():
                if len(b) > 1:
                    b.sort(key=lambda p: (os.path.getmtime(p), len(p)))  # keep the oldest copy
                    groups.append((os.path.getsize(b[0]), b))
    groups.sort(key=lambda g: -g[0] * (len(g[1]) - 1))
    return groups


# ---------------- window ----------------
def run():
    root = tk.Tk(); root.title("Mac Space Helper"); root.geometry("1100x700")
    q: "queue.Queue" = queue.Queue()
    status = tk.StringVar(value="Start with Overview, then Scan.")
    dest_var = tk.StringVar(value=DEFAULT_DEST if Path("/Volumes/Ultimate Powerful").exists() else "")
    link_var = tk.BooleanVar(value=True)
    busy_buttons = []

    def bg(fn, done_msg):
        for b in busy_buttons:
            b.state(["disabled"])
        def work():
            try:
                fn()
            except Exception as e:
                q.put(("error", str(e)))
            q.put(("done", done_msg))
        threading.Thread(target=work, daemon=True).start()

    def confirm_list(title, head, items, tail=""):
        total = sum(s for _, s in items)
        names = "\n".join(f"- {str(p).replace(str(HOME), '~')} ({human(s)})" for p, s in items[:12])
        more = f"\n...and {len(items) - 12} more" if len(items) > 12 else ""
        return messagebox.askyesno(title, f"{head} ({human(total)} total)?\n\n{names}{more}\n\n{tail}")

    def check_dest():
        d = Path(dest_var.get())
        if len(d.parts) < 3 or d.parts[1] != "Volumes" or not Path("/Volumes", d.parts[2]).exists():
            messagebox.showwarning("Pick a drive", "Choose a folder on your external drive first (it must be plugged in)."); return None
        return d

    nb = ttk.Notebook(root); nb.pack(fill="both", expand=True, padx=8, pady=8)

    # ---- Overview: drives + Trash
    ov = ttk.Frame(nb, padding=10); nb.add(ov, text="Overview")
    dtree = ttk.Treeview(ov, columns=("drive", "free", "used", "total", "pct"), show="headings", height=6)
    for c, t, w in (("drive", "Drive", 300), ("free", "Free", 110), ("used", "Used", 110), ("total", "Size", 110), ("pct", "Full", 80)):
        dtree.heading(c, text=t); dtree.column(c, width=w)
    dtree.tag_configure("low", foreground="#cf222e")
    dtree.pack(fill="x")
    trash_var = tk.StringVar(value="Trash: measuring...")
    tf = ttk.Frame(ov, padding=(0, 14)); tf.pack(fill="x")
    ttk.Label(tf, textvariable=trash_var, font=("Helvetica", 14, "bold")).pack(side="left")
    empty_btn = ttk.Button(tf, text="Empty Trash..."); empty_btn.pack(side="left", padx=10)
    ttk.Button(tf, text="Open Trash", command=lambda: subprocess.run(["open", str(HOME / ".Trash")])).pack(side="left")
    ttk.Button(tf, text="Refresh", command=lambda: refresh_overview()).pack(side="right")
    ttk.Label(ov, wraplength=1000, justify="left", text=(
        "Tips: keep at least 20-30 GB free on the Mac drive (Logic and macOS need room to work).\n"
        "Green tab items are safe to clean. Moving to an external drive = copy, check, then remove the original.\n"
        "If some folders show as 0 or are missing, give this app Full Disk Access: System Settings > Privacy & Security > "
        "Full Disk Access > + > Mac Space Helper.")).pack(anchor="w")
    trash_bytes = [0]

    def refresh_overview():
        dtree.delete(*dtree.get_children())
        for name, mount, f, t in drives():
            pct = 100 - f * 100 // max(t, 1)
            dtree.insert("", "end", values=(name, human(f), human(t - f), human(t), f"{pct}%"),
                         tags=("low",) if f < 30 * 1024**3 or pct >= 95 else ())
        trash_var.set("Trash: measuring...")
        threading.Thread(target=lambda: q.put(("trash", trash_size())), daemon=True).start()

    def do_empty():
        if not trash_bytes[0]:
            messagebox.showinfo("Trash", "The Trash is already empty."); return
        if messagebox.askyesno("Empty Trash", f"Permanently delete everything in the Trash ({human(trash_bytes[0])})?\n\n"
                               "This cannot be undone. Look in the Trash first if you are not sure.", icon="warning"):
            bg(lambda: (empty_trash(), q.put(("trash", trash_size()))), "Trash emptied.")
    empty_btn.configure(command=do_empty)

    # ---- shared destination bar
    ff = ttk.Frame(root, padding=(8, 0)); ff.pack(fill="x")
    ttk.Label(ff, text="Move to (external drive folder):").pack(side="left")
    ttk.Entry(ff, textvariable=dest_var, width=55).pack(side="left", padx=6)
    ttk.Button(ff, text="Change...", command=lambda: dest_var.set(filedialog.askdirectory(initialdir="/Volumes") or dest_var.get())).pack(side="left")
    ttk.Checkbutton(ff, text="Leave a link so apps still find moved files", variable=link_var).pack(side="left", padx=10)
    ttk.Label(root, textvariable=status, padding=(8, 4, 8, 8)).pack(anchor="w")

    def make_table(parent, cols):
        t = ttk.Treeview(parent, columns=[c for c, _, _ in cols], show="headings", selectmode="extended")
        for c, txt, w in cols:
            t.heading(c, text=txt); t.column(c, width=w, anchor="w")
        sb = ttk.Scrollbar(parent, orient="vertical", command=t.yview); t.configure(yscrollcommand=sb.set)
        for tag, col in (("clean", "#1a7f37"), ("move", "#0969da"), ("info", "#888888"), ("keep", "#1a7f37"), ("maybe", "#9a6700"), ("dupe", "#cf222e")):
            t.tag_configure(tag, foreground=col)
        return t, sb

    def move_rows(items):
        dest = check_dest()
        if not dest or not items:
            return
        if not confirm_list("Move to external drive", f"Move these to {dest} (same folders as on the Mac)", items,
                            "Each item is copied and checked before the original is removed." +
                            ("\nA link is left behind (keep the drive plugged in)." if link_var.get() else "")):
            return
        def work():
            for p, _ in items:
                try:
                    move_to_external(Path(p), dest, link_var.get(), lambda s: q.put(("status", s))); q.put(("gone", str(p)))
                except Exception as e:
                    q.put(("error", f"{p}: {e}"))
        bg(work, "Move finished. 'Moved items' can bring anything back.")

    def trash_rows(items, empty_inside=True):
        if not items:
            return
        if not confirm_list("Move to Trash", "Move these to the Trash", items, "You can restore them from the Trash until you empty it."):
            return
        def work():
            for p, _ in items:
                try:
                    q.put(("status", f"Moving {Path(p).name} to the Trash..."))
                    skipped = clean_item(Path(p)) if empty_inside else (to_trash(Path(p)) or 0)
                    if skipped:
                        log(f"{p}: {skipped} items in use were skipped")
                    q.put(("gone", str(p)))
                except Exception as e:
                    q.put(("error", f"{p}: {e}"))
            q.put(("trash", trash_size()))
        bg(work, "Done. Empty the Trash (Overview tab) to actually free the space.")

    # ---- Space hogs
    sh = ttk.Frame(nb, padding=6); nb.add(sh, text="Space hogs")
    hsum = tk.StringVar(value="Press Scan. The app then recommends what to clean (green) and what to move (blue).")
    ttk.Label(sh, textvariable=hsum, font=("Helvetica", 13, "bold"), wraplength=1000, justify="left").pack(anchor="w", pady=(0, 6))
    hog, hsb = make_table(sh, (("item", "Item", 380), ("size", "Size", 90), ("kind", "What to do", 130), ("note", "Note", 430)))
    hrow: dict[str, tuple] = {}
    hb = ttk.Frame(sh); hb.pack(fill="x", side="bottom", pady=4)
    hog.pack(side="left", fill="both", expand=True); hsb.pack(side="right", fill="y")
    scan_btn = ttk.Button(hb, text="Scan"); scan_btn.pack(side="left")
    c_btn = ttk.Button(hb, text="Move selected to Trash"); c_btn.pack(side="left", padx=6)
    m_btn = ttk.Button(hb, text="Move selected to external drive"); m_btn.pack(side="left")
    ttk.Button(hb, text="Show in Finder", command=lambda: [subprocess.run(["open", "-R", hrow[i][0]]) for i in hog.selection()]).pack(side="left", padx=6)
    ttk.Button(hb, text="Moved items / Move back...", command=lambda: moved_window()).pack(side="right")
    busy_buttons += [scan_btn, c_btn, m_btn]

    def do_scan():
        hog.delete(*hog.get_children()); hrow.clear()
        def work():
            items = sorted(scan(lambda s: q.put(("status", s))), key=lambda r: -r[1]); q.put(("hogs", items))
        bg(work, "Scan finished. Green = safe to clean, blue = move to the external drive.")
    scan_btn.configure(command=do_scan)
    c_btn.configure(command=lambda: trash_rows([(hrow[i][0], hrow[i][1]) for i in hog.selection() if hrow[i][2] == "clean"]))
    m_btn.configure(command=lambda: move_rows([(hrow[i][0], hrow[i][1]) for i in hog.selection() if hrow[i][2] != "info"]))

    # ---- Logic projects
    lp = ttk.Frame(nb, padding=6); nb.add(lp, text="Logic projects")
    lsum = tk.StringVar(value="Press 'Find Logic projects'.")
    ttk.Label(lp, textvariable=lsum, font=("Helvetica", 13, "bold"), wraplength=1000, justify="left").pack(anchor="w", pady=(0, 6))
    lt, lsb = make_table(lp, (("name", "Project", 330), ("size", "Size", 80), ("used", "Last saved", 100), ("adv", "Advice", 260), ("where", "Folder", 300)))
    lrow: dict[str, tuple] = {}
    lb = ttk.Frame(lp); lb.pack(fill="x", side="bottom", pady=4)
    lt.pack(side="left", fill="both", expand=True); lsb.pack(side="right", fill="y")
    lfind = ttk.Button(lb, text="Find Logic projects"); lfind.pack(side="left")
    lsel = ttk.Button(lb, text="Select all 'Move' ones", command=lambda: lt.selection_set([i for i, r in lrow.items() if r[3] == "move"])); lsel.pack(side="left", padx=6)
    lmove = ttk.Button(lb, text="Move selected to external drive", command=lambda: move_rows([(lrow[i][0], lrow[i][1]) for i in lt.selection()])); lmove.pack(side="left")
    ttk.Button(lb, text="Show in Finder", command=lambda: [subprocess.run(["open", "-R", lrow[i][0]]) for i in lt.selection()]).pack(side="left", padx=6)
    busy_buttons += [lfind, lmove]

    def do_logic():
        lt.delete(*lt.get_children()); lrow.clear()
        bg(lambda: q.put(("logic", find_logic_projects(lambda s: q.put(("status", s))))), "Logic projects listed.")
    lfind.configure(command=do_logic)

    # ---- Duplicates
    dp = ttk.Frame(nb, padding=6); nb.add(dp, text="Duplicates")
    dfolders = [str(HOME / x) for x in ("Downloads", "Desktop", "Documents", "Music", "Movies", "Splice") if (HOME / x).is_dir()]
    dvar = tk.StringVar(value="; ".join(dfolders))
    dtop = ttk.Frame(dp); dtop.pack(fill="x")
    ttk.Label(dtop, text="Look in:").pack(side="left")
    ttk.Entry(dtop, textvariable=dvar, width=90).pack(side="left", padx=6)
    ttk.Button(dtop, text="Add folder...", command=lambda: dvar.set("; ".join(x for x in (dvar.get(), filedialog.askdirectory()) if x))).pack(side="left")
    ttk.Label(dp, foreground="#555", text="Only identical files (same content) over 1 MB. The oldest copy is marked KEEP; red ones are extra copies. "
              "Files inside Logic projects, apps and plugins are never touched.").pack(anchor="w", pady=4)
    dt, dsb = make_table(dp, (("file", "File", 520), ("size", "Size", 90), ("role", "", 90), ("folder", "Folder", 380)))
    drow: dict[str, tuple] = {}
    db = ttk.Frame(dp); db.pack(fill="x", side="bottom", pady=4)
    dt.pack(side="left", fill="both", expand=True); dsb.pack(side="right", fill="y")
    dfind = ttk.Button(db, text="Find duplicates"); dfind.pack(side="left")
    ttk.Button(db, text="Select all extra copies", command=lambda: dt.selection_set([i for i, r in drow.items() if r[2] == "extra"])).pack(side="left", padx=6)
    dtrash = ttk.Button(db, text="Move selected to Trash"); dtrash.pack(side="left")
    ttk.Button(db, text="Show in Finder", command=lambda: [subprocess.run(["open", "-R", drow[i][0]]) for i in dt.selection() if i in drow]).pack(side="left", padx=6)
    dsum = tk.StringVar(); ttk.Label(db, textvariable=dsum).pack(side="right")
    busy_buttons += [dfind, dtrash]

    def do_dupes():
        dt.delete(*dt.get_children()); drow.clear()
        folders = [f.strip() for f in dvar.get().split(";") if f.strip() and Path(f.strip()).is_dir()]
        bg(lambda: q.put(("dupes", find_duplicates(folders, report=lambda s: q.put(("status", s))))), "Duplicate search finished.")
    dfind.configure(command=do_dupes)

    def trash_dupes():
        sel = [drow[i] for i in dt.selection() if i in drow]
        keeps = [r for r in sel if r[2] == "keep"]
        if keeps and not messagebox.askyesno("Careful", f"{len(keeps)} selected file(s) are the copy marked KEEP. Trash them too?"):
            sel = [r for r in sel if r[2] != "keep"]
        # never trash every copy of a file
        for g in {r[3] for r in sel}:
            members = [r for r in drow.values() if r[3] == g]
            if all(r in sel for r in members):
                sel.remove(next(r for r in members if r[2] == "keep"))
        trash_rows([(r[0], r[1]) for r in sel], empty_inside=False)
    dtrash.configure(command=trash_dupes)

    # ---- moved items window
    def moved_window():
        w = tk.Toplevel(root); w.title("Moved items"); w.geometry("900x300")
        t = ttk.Treeview(w, columns=("orig", "to", "size"), show="headings")
        for c, txt, wd in (("orig", "Was at", 380), ("to", "Now on drive", 380), ("size", "Size", 90)):
            t.heading(c, text=txt); t.column(c, width=wd)
        recs = load_moves()
        for i, m in enumerate(recs):
            t.insert("", "end", iid=str(i), values=(m["original"], m["moved_to"], human(m["bytes"])))
        t.pack(fill="both", expand=True)
        def back():
            for iid in t.selection():
                m = recs[int(iid)]
                if messagebox.askyesno("Move back", f"Copy {m['original']} back to the Mac?"):
                    try:
                        move_back(m); t.delete(iid)
                    except Exception as e:
                        messagebox.showerror("Move back", str(e))
            refresh_overview()
        ttk.Button(w, text="Move selected back to the Mac", command=back).pack(pady=6)

    def poll():
        try:
            while True:
                kind, val = q.get_nowait()
                if kind == "status":
                    status.set(val)
                elif kind == "trash":
                    trash_bytes[0] = val; trash_var.set(f"Trash: {human(val)}")
                elif kind == "hogs":
                    for p, s, cat, note in val:
                        iid = hog.insert("", "end", values=(str(p).replace(str(HOME), "~"), human(s),
                                         {"clean": "Safe to clean", "move": "Move to drive", "info": "Info"}[cat], note), tags=(cat,))
                        hrow[iid] = (str(p), s, cat, note)
                    cl = [r for r in val if r[2] == "clean"]; mv = [r for r in val if r[2] == "move"]
                    hsum.set(f"Recommended: clean {len(cl)} items ({human(sum(r[1] for r in cl))}) and move {len(mv)} items "
                             f"({human(sum(r[1] for r in mv))}) to the drive. Select rows, then use the buttons below. "
                             "Biggest first.")
                elif kind == "logic":
                    mac_free = free_space("/")[0]
                    val.sort(key=lambda r: r[2])
                    counts = {"move": [0, 0], "maybe": [0, 0], "keep": [0, 0]}
                    for p, s, used in val:
                        tag, txt = advice(s, used, mac_free)
                        counts[tag][0] += 1; counts[tag][1] += s
                        iid = lt.insert("", "end", values=(p.name, human(s), time.strftime("%Y-%m-%d", time.localtime(used)), txt,
                                        str(p.parent).replace(str(HOME), "~")), tags=(tag,))
                        lrow[iid] = (str(p), s, used, tag)
                    total = sum(r[1] for r in val)
                    lsum.set(f"{len(val)} Logic projects, {human(total)} in total.  "
                             f"Suggest moving {counts['move'][0]} ({human(counts['move'][1])}) that you haven't opened in a while; "
                             f"{counts['maybe'][0]} are your call ({human(counts['maybe'][1])}); keep {counts['keep'][0]} recent ones. "
                             + ("Your Mac drive is low, so moving is a good idea." if mac_free < 30 * 1024**3 else ""))
                elif kind == "dupes":
                    extra = 0
                    for gi, (size, paths) in enumerate(val):
                        parent = dt.insert("", "end", values=(f"{Path(paths[0]).name}  ({len(paths)} copies)", human(size), "", ""), open=True)
                        for j, p in enumerate(paths):
                            role = "keep" if j == 0 else "extra"
                            iid = dt.insert(parent, "end", values=("    " + Path(p).name, human(size), "KEEP" if j == 0 else "extra copy",
                                            str(Path(p).parent).replace(str(HOME), "~")), tags=("keep" if j == 0 else "dupe",))
                            drow[iid] = (p, size, role, gi)
                        extra += size * (len(paths) - 1)
                    dsum.set(f"{len(val)} files with copies - {human(extra)} could be freed")
                elif kind == "gone":
                    for rows_, tree_ in ((hrow, hog), (lrow, lt), (drow, dt)):
                        for iid, r in list(rows_.items()):
                            if r[0] == val:
                                tree_.delete(iid); rows_.pop(iid)
                elif kind == "error":
                    log("ERROR " + val); messagebox.showerror("Problem", val)
                elif kind == "done":
                    status.set(val)
                    for b in busy_buttons:
                        b.state(["!disabled"])
                    refresh_overview()
        except queue.Empty:
            pass
        root.after(300, poll)

    refresh_overview()
    poll()
    root.mainloop()


if __name__ == "__main__":
    run()
