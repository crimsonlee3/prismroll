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
    ("Acustica", "move", "Acustica plugin data - keep the link so the plugins still find it"),
    ("Music/Logic", "move", "Logic projects"),
    ("Music/Audio Music Apps", "move", "Logic user presets/patches - keep the link"),
    ("Library/Audio/Apple Loops", "move", "Apple Loops - better: Logic > Sound Library > Relocate"),
    ("Movies", "move", "Videos"),
    ("Downloads", "move", "Downloads - installers (.dmg/.pkg/.zip) can usually be deleted"),
    ("Desktop", "move", "Desktop files"),
    ("Documents", "move", "Documents"),
    ("Library/Application Support/MobileSync/Backup", "move", "iPhone/iPad backups"),
]
INSTALLER_EXT = {".dmg", ".pkg", ".iso", ".zip", ".rar", ".7z"}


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
    target = dest_root / "From Mac" / rel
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
        if p.resolve() in seen or p.name in ("Library", "Music", ".Trash") or p.is_symlink():
            continue
        report(f"Measuring {p.name}...")
        s = du(p)
        if s > 500 * 1024**2:
            yield p, s, "move", "Other big folder in your home"
    dl = HOME / "Downloads"
    if dl.is_dir():
        for f in dl.iterdir():
            if f.suffix.lower() in INSTALLER_EXT and f.is_file() and f.stat().st_size > 50 * 1024**2:
                yield f, f.stat().st_size, "clean", "Installer/archive in Downloads (usually safe to delete)"
    logic = HOME / "Music" / "Logic"
    if logic.is_dir():
        for f in logic.iterdir():
            if f.suffix == ".logicx" or f.is_dir():
                s = du(f)
                if s > 300 * 1024**2:
                    yield f, s, "move", "Logic project"
    for sub in ("Application Support",):
        base = HOME / "Library" / sub
        if base.is_dir():
            for f in base.iterdir():
                s = du(f)
                if s > 1024**3:
                    yield f, s, "move", "App data (check what it is before moving; keep the link)"


def run():
    root = tk.Tk(); root.title("Mac Space Helper"); root.geometry("1000x620")
    q: "queue.Queue" = queue.Queue()
    rows: dict[str, tuple] = {}
    status = tk.StringVar(value="Press Scan to see what is using space on your Mac.")
    free_var = tk.StringVar()
    dest_var = tk.StringVar(value=next((str(p / "Mac Offload") for p in Path("/Volumes").glob("Ultimate Powerful")), ""))
    link_var = tk.BooleanVar(value=True)

    def refresh_free():
        f, t = free_space("/")
        free_var.set(f"Mac drive: {human(f)} free of {human(t)}")
    refresh_free()

    top = ttk.Frame(root, padding=8); top.pack(fill="x")
    ttk.Label(top, textvariable=free_var, font=("Helvetica", 14, "bold")).pack(side="left")
    scan_btn = ttk.Button(top, text="Scan"); scan_btn.pack(side="right")

    cols = ("item", "size", "kind", "note")
    tree = ttk.Treeview(root, columns=cols, show="headings", selectmode="extended")
    for c, w in zip(cols, (360, 90, 130, 400)):
        tree.heading(c, text=c.capitalize()); tree.column(c, width=w, anchor="w")
    tree.tag_configure("clean", foreground="#1a7f37"); tree.tag_configure("info", foreground="#888888"); tree.tag_configure("move", foreground="#0969da")
    tree.pack(fill="both", expand=True, padx=8)

    ff = ttk.Frame(root, padding=8); ff.pack(fill="x")
    ttk.Label(ff, text="Move to (external drive folder):").pack(side="left")
    ttk.Entry(ff, textvariable=dest_var, width=60).pack(side="left", padx=6)
    ttk.Button(ff, text="Change...", command=lambda: dest_var.set(filedialog.askdirectory(initialdir="/Volumes") or dest_var.get())).pack(side="left")
    ttk.Checkbutton(ff, text="Leave a link so apps still find moved files", variable=link_var).pack(side="left", padx=10)

    bf = ttk.Frame(root, padding=8); bf.pack(fill="x")
    clean_btn = ttk.Button(bf, text="Move selected to Trash"); clean_btn.pack(side="left")
    move_btn = ttk.Button(bf, text="Move selected to external drive"); move_btn.pack(side="left", padx=6)
    ttk.Button(bf, text="Moved items / Move back...", command=lambda: moved_window()).pack(side="left")
    ttk.Button(bf, text="Show in Finder", command=lambda: [subprocess.run(["open", "-R", rows[i][0]]) for i in tree.selection()]).pack(side="left", padx=6)
    ttk.Button(bf, text="Open Trash", command=lambda: subprocess.run(["open", str(HOME / ".Trash")])).pack(side="right")
    ttk.Label(root, textvariable=status, padding=(8, 0, 8, 8)).pack(anchor="w")

    def busy(on: bool):
        for b in (scan_btn, clean_btn, move_btn):
            b.state(["disabled"] if on else ["!disabled"])

    def do_scan():
        tree.delete(*tree.get_children()); rows.clear(); busy(True)
        def work():
            items = list(scan(lambda s: q.put(("status", s))))
            items.sort(key=lambda r: -r[1])
            q.put(("rows", items)); q.put(("done", "Scan finished. Green = safe to clean (Trash), blue = move to the external drive."))
        threading.Thread(target=work, daemon=True).start()
    scan_btn.configure(command=do_scan)

    def selected():
        return [rows[i] for i in tree.selection()]

    def do_clean():
        sel = [r for r in selected()]
        if not sel:
            status.set("Select one or more items first."); return
        total = sum(r[1] for r in sel)
        names = "\n".join(f"- {r[0]} ({human(r[1])})" for r in sel[:12])
        if not messagebox.askyesno("Move to Trash", f"Move these to the Trash ({human(total)})?\n\n{names}\n\nYou can restore them from the Trash until you empty it."):
            return
        busy(True)
        def work():
            for r in sel:
                try:
                    q.put(("status", f"Moving {r[0]} to the Trash..."))
                    if r[2] == "info":
                        continue
                    skipped = clean_item(Path(r[0])); q.put(("gone", r[0]))
                    if skipped:
                        log(f"{r[0]}: {skipped} items in use were skipped")
                except Exception as e:
                    q.put(("error", f"{r[0]}: {e}"))
            q.put(("done", "Done. Empty the Trash in Finder to actually free the space."))
        threading.Thread(target=work, daemon=True).start()
    clean_btn.configure(command=do_clean)

    def do_move():
        sel = selected(); dest = Path(dest_var.get())
        if not sel:
            status.set("Select one or more items first."); return
        if not str(dest).startswith("/Volumes/") or not Path("/Volumes", Path(dest).parts[2]).exists():
            status.set("Choose a folder on your external drive first (it must be plugged in)."); return
        total = sum(r[1] for r in sel)
        names = "\n".join(f"- {r[0]} ({human(r[1])})" for r in sel[:12])
        if not messagebox.askyesno("Move to external drive", f"Move these to {dest}/From Mac ({human(total)})?\n\n{names}\n\n"
                                   f"Each item is copied and checked before the original is removed." +
                                   ("\nA link is left behind so apps still find the files (keep the drive plugged in)." if link_var.get() else "")):
            return
        busy(True)
        def work():
            for r in sel:
                try:
                    move_to_external(Path(r[0]), dest, link_var.get(), lambda s: q.put(("status", s))); q.put(("gone", r[0]))
                except Exception as e:
                    q.put(("error", f"{r[0]}: {e}"))
            q.put(("done", "Move finished. See 'Moved items' to move anything back."))
        threading.Thread(target=work, daemon=True).start()
    move_btn.configure(command=do_move)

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
            refresh_free()
        ttk.Button(w, text="Move selected back to the Mac", command=back).pack(pady=6)

    def poll():
        try:
            while True:
                kind, val = q.get_nowait()
                if kind == "status":
                    status.set(val)
                elif kind == "rows":
                    for p, s, cat, note in val:
                        iid = tree.insert("", "end", values=(str(p).replace(str(HOME), "~"), human(s),
                                          {"clean": "Safe to clean", "move": "Move to drive", "info": "Info"}[cat], note), tags=(cat,))
                        rows[iid] = (str(p), s, cat, note)
                elif kind == "gone":
                    for iid, r in list(rows.items()):
                        if r[0] == val:
                            tree.delete(iid); rows.pop(iid)
                    refresh_free()
                elif kind == "error":
                    messagebox.showerror("Problem", val); log("ERROR " + val)
                elif kind == "done":
                    status.set(val); busy(False); refresh_free()
        except queue.Empty:
            pass
        root.after(300, poll)
    poll()
    root.mainloop()


if __name__ == "__main__":
    run()
