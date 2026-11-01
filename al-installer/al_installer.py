"""Analog Lab Bank Installer - install many Arturia .labx / .mtlx sound banks (and their bank pictures) in one go.

What it does (same result as importing each bank in Analog Lab, plus the known fixes):
  * A .labx/.mtlx bank is a zip of preset files laid out like /Library/Arturia/Presets. Each bank's files are
    copied there; existing presets are NEVER overwritten.
  * Bank pictures (.png named exactly like the bank) go to /Library/Arturia/Shared/images/vc8_images/packs/.
  * Writing to /Library/Arturia needs admin rights -> one macOS password prompt per install.
  * "Refresh Analog Lab database" = the known fix when new banks don't show up: the preset database
    (db.db3 + db.db3-shm + db.db3-wal) is moved to a dated backup folder and Analog Lab rebuilds it on its next
    launch. Liked presets/playlists can reset; the backup can be put back with "Restore database backup".
Logs: ~/Library/Logs/AnalogLabBankInstaller.log ; list of added files: ~/Library/Application Support/AnalogLabBankInstaller/
"""
import os
import queue
import shlex
import shutil
import subprocess
import tempfile
import threading
import time
import tkinter as tk
import zipfile
from pathlib import Path
from tkinter import filedialog, messagebox, ttk

HOME = Path.home()
PRESETS = Path("/Library/Arturia/Presets")
PACKS = Path("/Library/Arturia/Shared/images/vc8_images/packs")
SUPPORT = HOME / "Library" / "Application Support" / "AnalogLabBankInstaller"
LOG = HOME / "Library" / "Logs" / "AnalogLabBankInstaller.log"
DB_FILES = ("db.db3", "db.db3-shm", "db.db3-wal")
BANK_EXT = (".labx", ".mtlx")
APP_NAMES = ("Analog Lab V", "Analog Lab Pro", "Analog Lab", "Pigments", "Arturia Software Center")


def log(msg):
    LOG.parent.mkdir(parents=True, exist_ok=True)
    with open(LOG, "a") as f:
        f.write(time.strftime("%Y-%m-%d %H:%M:%S ") + msg + "\n")


def human(n):
    for u in ("B", "KB", "MB", "GB"):
        if n < 1024 or u == "GB":
            return f"{n:.0f} {u}" if u in ("B", "KB") else f"{n:.1f} {u}"
        n /= 1024


def safe_member(name: str) -> bool:
    p = Path(name)
    return not name.endswith("/") and not p.is_absolute() and ".." not in p.parts


def scan_bank(f: Path) -> dict:
    b = {"path": f, "name": f.stem, "files": [], "missing": [], "status": ""}
    try:
        z = zipfile.ZipFile(f)
        bad = z.testzip()
        b["files"] = [n for n in z.namelist() if safe_member(n)]
        b["missing"] = [n for n in b["files"] if not (PRESETS / n).exists()]
        if bad:
            b["status"] = "damaged"
        elif not b["files"]:
            b["status"] = "empty"
        elif not b["missing"]:
            b["status"] = "installed"
        elif len(b["missing"]) < len(b["files"]):
            b["status"] = "partly"
        else:
            b["status"] = "new"
    except (zipfile.BadZipFile, OSError):
        b["status"] = "damaged"
    return b


def scan_folder(folder: Path):
    """Return (banks, images). banks: dicts {path,name,files,missing,status}. images: dicts {path,installed}."""
    banks, images = [], []
    for f in sorted(folder.rglob("*")):
        if f.name.startswith("._") or "__MACOSX" in f.parts:
            continue
        low = f.name.lower()
        if low.endswith(BANK_EXT) and f.is_file():
            banks.append(scan_bank(f))
        elif low.endswith(".part") or low.endswith(".crdownload"):
            banks.append({"path": f, "name": f.name, "files": [], "missing": [], "status": "unfinished download"})
        elif low.endswith(".png") and f.is_file() and any(p.lower() in ("images", "image", "artwork", "png", "pngs", "covers", "bank images") for p in f.relative_to(folder).parts[:-1]):
            images.append({"path": f, "installed": (PACKS / f.name).exists()})
    return banks, images


ARCHIVE_EXT = (".zip", ".rar", ".7z")
UNPACK = HOME / "Library" / "Caches" / "AnalogLabBankInstaller" / "unpacked"


def _wanted(name: str) -> bool:
    low = name.lower()
    return (low.endswith(BANK_EXT) or low.endswith(".png") or low.endswith(ARCHIVE_EXT)) and "__macosx" not in low \
        and not Path(name).name.startswith("._")


def unpack_archive(arc: Path, report=lambda s: None) -> Path:
    """Unpack only banks, pictures and inner archives from a .zip/.rar/.7z into a private cache folder."""
    dest = UNPACK / f"{arc.stem}-{abs(hash((str(arc), arc.stat().st_size))) % 10**8}"
    done = dest / ".done"
    if done.exists():
        return dest
    shutil.rmtree(dest, ignore_errors=True); dest.mkdir(parents=True)
    report(f"Unpacking {arc.name}...")
    if arc.suffix.lower() == ".zip":
        with zipfile.ZipFile(arc) as z:
            for n in z.namelist():
                if safe_member(n) and _wanted(n):
                    out = dest / n
                    out.parent.mkdir(parents=True, exist_ok=True)
                    with z.open(n) as src, open(out, "wb") as o:
                        shutil.copyfileobj(src, o)
    else:
        # macOS's built-in tar (libarchive) reads .rar and .7z
        r = subprocess.run(["/usr/bin/tar", "-xf", str(arc), "-C", str(dest)], capture_output=True, text=True)
        if r.returncode != 0:
            raise RuntimeError(f"could not unpack {arc.name}: {r.stderr.strip()[:300]}")
    done.write_text("ok")
    return dest


def expand_sources(sources, report=lambda s: None):
    """Folders / bank files / archives -> list of (label, folder-or-file) to scan. Archives (also ones inside
    folders or inside other archives) are unpacked first."""
    out, seen = [], set()

    def add(label, path, depth=0):
        key = str(path)
        if key in seen or depth > 3:
            return
        seen.add(key)
        if path.is_file() and path.name.lower().endswith(ARCHIVE_EXT):
            d = unpack_archive(path, report)
            add(f"{label}", d, depth + 1)
        elif path.is_dir():
            out.append((label, path))
            for inner in path.rglob("*"):
                if inner.is_file() and inner.name.lower().endswith(ARCHIVE_EXT) and not inner.name.startswith("._"):
                    add(f"{label} > {inner.name}", inner, depth + 1)
        elif path.is_file() and path.name.lower().endswith(BANK_EXT):
            out.append((label, path))

    for s in sources:
        p = Path(s)
        if p.exists():
            add(p.name, p)
    return out


def scan_sources(sources, report=lambda s: None):
    banks, images, seen_img = [], [], set()
    for label, path in expand_sources(sources, report):
        report(f"Checking {label}...")
        if path.is_file():
            b, i = [scan_bank(path)], []
        else:
            b, i = scan_folder(path)
        for x in b:
            x["source"] = label
        banks += b
        for im in i:
            if im["path"].name not in seen_img:
                seen_img.add(im["path"].name); images.append(im)
    # the same bank found in several sources: keep one copy
    uniq, names = [], set()
    for b in banks:
        k = (b["name"].lower(), len(b["files"]))
        if k in names and b["status"] != "damaged":
            continue
        names.add(k); uniq.append(b)
    return uniq, images


def analog_lab_running() -> bool:
    for n in APP_NAMES:
        if subprocess.run(["pgrep", "-x", n], capture_output=True).returncode == 0:
            return True
    return False


def run_as_admin(script: str):
    """One macOS password prompt; runs a shell script as root."""
    osa = f'do shell script {applescript_quote(script)} with administrator privileges'
    r = subprocess.run(["osascript", "-e", osa], capture_output=True, text=True)
    if r.returncode != 0:
        err = r.stderr.strip()
        if "-128" in err:
            raise RuntimeError("Cancelled - nothing was installed.")
        raise RuntimeError(err or "the admin step failed")
    return r.stdout


def applescript_quote(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def install(banks, images, refresh_db: bool, progress):
    stage = Path(tempfile.mkdtemp(prefix="albank-", dir=str(HOME / "Library" / "Caches")))
    added = []
    try:
        pres = stage / "Presets"; packs = stage / "packs"
        for i, b in enumerate(banks, 1):
            progress(f"Preparing {i}/{len(banks)}: {b['name']}", i / max(len(banks), 1) * 70)
            z = zipfile.ZipFile(b["path"])
            for n in b["missing"]:
                dst = pres / n
                if dst.exists():
                    continue
                dst.parent.mkdir(parents=True, exist_ok=True)
                with z.open(n) as src, open(dst, "wb") as out:
                    shutil.copyfileobj(src, out)
                added.append(str(PRESETS / n))
        for im in images:
            if not im["installed"]:
                packs.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(im["path"], packs / im["path"].name)
                added.append(str(PACKS / im["path"].name))
        if not added and not refresh_db:
            return [], None
        progress("Installing (enter your Mac password)...", 75)
        backup = None
        cmds = ["set -e"]
        if pres.exists():
            cmds.append(f"mkdir -p {shlex.quote(str(PRESETS))}")
            cmds.append(f"cp -Rn {shlex.quote(str(pres))}/. {shlex.quote(str(PRESETS))}/")
            tops = sorted({"/".join(Path(a).relative_to(PRESETS).parts[:3]) for a in added if a.startswith(str(PRESETS))})
            for t in tops:
                cmds.append(f"chmod -R a+rX {shlex.quote(str(PRESETS / t))}")
        if packs.exists():
            cmds.append(f"mkdir -p {shlex.quote(str(PACKS))}")
            cmds.append(f"cp -n {shlex.quote(str(packs))}/*.png {shlex.quote(str(PACKS))}/")
            cmds.append(f"chmod a+r {shlex.quote(str(PACKS))}/*.png")
        if refresh_db:
            backup = PRESETS.parent / f"db-backup-{time.strftime('%Y%m%d-%H%M%S')}"
            cmds.append(f"mkdir -p {shlex.quote(str(backup))}")
            for f in DB_FILES:
                p = PRESETS / f
                cmds.append(f"if [ -e {shlex.quote(str(p))} ]; then mv {shlex.quote(str(p))} {shlex.quote(str(backup))}/; fi")
        run_as_admin("; ".join(cmds))
        progress("Checking...", 95)
        added = sorted(set(added))
        not_there = [a for a in added if not Path(a).exists()]
        if not_there:
            raise RuntimeError(f"{len(not_there)} files did not arrive (first: {not_there[0]})")
        SUPPORT.mkdir(parents=True, exist_ok=True)
        rec = SUPPORT / f"installed-{time.strftime('%Y%m%d-%H%M%S')}.txt"
        rec.write_text("\n".join(added) + ("\n" if added else ""))
        log(f"INSTALLED {len(banks)} banks, {len(added)} files, refresh_db={refresh_db}, backup={backup}, list={rec}")
        return added, backup
    finally:
        shutil.rmtree(stage, ignore_errors=True)


def refresh_database():
    backup = PRESETS.parent / f"db-backup-{time.strftime('%Y%m%d-%H%M%S')}"
    cmds = ["set -e", f"mkdir -p {shlex.quote(str(backup))}"]
    for f in DB_FILES:
        p = PRESETS / f
        cmds.append(f"if [ -e {shlex.quote(str(p))} ]; then mv {shlex.quote(str(p))} {shlex.quote(str(backup))}/; fi")
    run_as_admin("; ".join(cmds))
    log(f"DB REFRESH backup={backup}")
    return backup


def restore_database(backup: Path):
    cmds = ["set -e"]
    for f in DB_FILES:
        if (backup / f).exists():
            cmds.append(f"rm -f {shlex.quote(str(PRESETS / f))}")
            cmds.append(f"cp -p {shlex.quote(str(backup / f))} {shlex.quote(str(PRESETS / f))}")
    run_as_admin("; ".join(cmds))
    log(f"DB RESTORE from {backup}")


def run():
    root = tk.Tk(); root.title("Analog Lab Bank Installer"); root.geometry("980x640")
    q = queue.Queue()
    sources: list[str] = []
    default = HOME / "Downloads" / "Analog Lab Banks 2 (not installed yet)"
    if default.is_dir():
        sources.append(str(default))
    refresh = tk.BooleanVar(value=False)
    status = tk.StringVar(value="Add folders, .zip/.rar files or .labx banks (as many as you like), then Scan.")
    state = {"banks": [], "images": []}

    top = ttk.Frame(root, padding=8); top.pack(fill="x")
    ttk.Label(top, text="Sources (folders, .zip, .rar, .labx):").pack(anchor="w")
    srcbox = tk.Listbox(top, height=5, selectmode="extended"); srcbox.pack(fill="x", pady=4)
    def refresh_src():
        srcbox.delete(0, "end")
        for s_ in sources:
            srcbox.insert("end", s_)
    refresh_src()
    sb = ttk.Frame(top); sb.pack(fill="x")
    def add_folder():
        d = filedialog.askdirectory(initialdir=str(HOME / "Downloads"))
        if d and d not in sources:
            sources.append(d); refresh_src()
    def add_files():
        fs = filedialog.askopenfilenames(initialdir=str(HOME / "Downloads"), title="Choose .zip / .rar / .labx files",
                                         filetypes=[("Banks and archives", "*.zip *.rar *.7z *.labx *.mtlx"), ("All files", "*.*")])
        for f_ in fs:
            if f_ not in sources:
                sources.append(f_)
        refresh_src()
    def remove_src():
        for i_ in reversed(srcbox.curselection()):
            sources.pop(i_)
        refresh_src()
    ttk.Button(sb, text="Add folder...", command=add_folder).pack(side="left")
    ttk.Button(sb, text="Add zip / rar / bank files...", command=add_files).pack(side="left", padx=6)
    ttk.Button(sb, text="Remove selected", command=remove_src).pack(side="left")
    scan_btn = ttk.Button(sb, text="Scan all"); scan_btn.pack(side="right")

    summary = tk.StringVar()
    ttk.Label(root, textvariable=summary, font=("Helvetica", 13, "bold"), padding=(8, 0)).pack(anchor="w")
    cols = ("bank", "status", "presets", "source")
    tree = ttk.Treeview(root, columns=cols, show="headings", selectmode="extended")
    for c, t, w in (("bank", "Bank", 380), ("status", "Status", 170), ("presets", "Presets", 80), ("source", "From", 330)):
        tree.heading(c, text=t); tree.column(c, width=w, anchor="w")
    for tag, col in (("new", "#0969da"), ("partly", "#9a6700"), ("installed", "#1a7f37"), ("bad", "#cf222e"), ("img", "#555555")):
        tree.tag_configure(tag, foreground=col)
    tree.pack(fill="both", expand=True, padx=8)

    pf = ttk.Frame(root, padding=8); pf.pack(fill="x")
    bar = ttk.Progressbar(pf, maximum=100); bar.pack(fill="x")
    bf = ttk.Frame(root, padding=8); bf.pack(fill="x")
    inst_btn = ttk.Button(bf, text="Install all new banks"); inst_btn.pack(side="left")
    ttk.Checkbutton(bf, text="Also refresh Analog Lab's database (fix for banks not showing)", variable=refresh).pack(side="left", padx=10)
    db_btn = ttk.Button(bf, text="Banks not showing? Refresh database..."); db_btn.pack(side="right")
    rs_btn = ttk.Button(bf, text="Restore database backup..."); rs_btn.pack(side="right", padx=6)
    ttk.Label(root, textvariable=status, padding=(8, 0, 8, 8), wraplength=950, justify="left").pack(anchor="w")
    buttons = [scan_btn, inst_btn, db_btn, rs_btn]

    def busy(on):
        for b in buttons:
            b.state(["disabled"] if on else ["!disabled"])

    def do_scan():
        if not sources:
            status.set("Add at least one folder or file first."); return
        tree.delete(*tree.get_children()); busy(True); status.set("Scanning...")
        def work():
            try:
                q.put(("scan", scan_sources(list(sources), lambda m: q.put(("prog", (m, 0))))))
            except Exception as e:
                q.put(("error", str(e)))
        threading.Thread(target=work, daemon=True).start()
    scan_btn.configure(command=do_scan)

    def show(banks, images, keep_status=False):
        state["banks"], state["images"] = banks, images
        tree.delete(*tree.get_children())
        label = {"new": "Not installed", "partly": "Partly installed", "installed": "Already installed",
                 "damaged": "Damaged - re-download", "empty": "Empty file", "unfinished download": "Unfinished download - skip"}
        for b in sorted(banks, key=lambda b: (b["status"] == "installed", b["name"].lower())):
            tag = b["status"] if b["status"] in ("new", "partly", "installed") else "bad"
            n = f"{len(b['files']) - len(b['missing'])}/{len(b['files'])}" if b["files"] else ""
            tree.insert("", "end", values=(b["name"], label.get(b["status"], b["status"]), n, b.get("source", "")), tags=(tag,))
        newimg = [i for i in images if not i["installed"]]
        if images:
            tree.insert("", "end", values=(f"Bank pictures found: {len(images)}", f"{len(newimg)} to add", "", ""), tags=("img",))
        todo = [b for b in banks if b["status"] in ("new", "partly")]
        summary.set(f"{len(banks)} banks: {len(todo)} to install, {sum(b['status'] == 'installed' for b in banks)} already installed"
                    + (f", {sum(b['status'] not in ('new','partly','installed') for b in banks)} damaged/unfinished" if any(b['status'] not in ('new','partly','installed') for b in banks) else "")
                    + (f"  |  {len(newimg)} pictures to add" if images else ""))
        if not keep_status:
            status.set("Ready. Close Analog Lab (and Logic) before installing.")

    def do_install():
        todo = [b for b in state["banks"] if b["status"] in ("new", "partly")]
        imgs = [i for i in state["images"] if not i["installed"]]
        if not todo and not imgs and not refresh.get():
            status.set("Nothing to install - everything here is already installed."); return
        if analog_lab_running():
            messagebox.showwarning("Close Analog Lab", "Please quit Analog Lab (and Logic / any DAW using it) first, then press Install again."); return
        msg = f"Install {len(todo)} banks ({sum(len(b['missing']) for b in todo)} presets)" + (f" and {len(imgs)} bank pictures" if imgs else "") + "?\n\n"
        msg += "Existing presets are never overwritten. macOS will ask for your password once."
        if refresh.get():
            msg += "\n\nThe preset database will also be refreshed (backed up first). Liked presets/playlists may reset; you can restore the backup."
        if not messagebox.askyesno("Install banks", msg):
            return
        busy(True)
        def work():
            try:
                added, backup = install(todo, imgs, refresh.get(), lambda s, p: q.put(("prog", (s, p))))
                q.put(("done", f"Installed {len(todo)} banks ({len(added)} files)." + (f" Database backed up to {backup}." if backup else "")
                       + " Open Analog Lab - new banks are under the User / bank filters. If they don't show, use 'Refresh database'."))
            except Exception as e:
                q.put(("error", str(e)))
        threading.Thread(target=work, daemon=True).start()
    inst_btn.configure(command=do_install)

    def do_refresh():
        if analog_lab_running():
            messagebox.showwarning("Close Analog Lab", "Quit Analog Lab (and Logic / any DAW using it) first."); return
        if not messagebox.askyesno("Refresh database", "Move Analog Lab's preset database to a backup folder so it rebuilds on next launch?\n\n"
                                   "This is the usual fix when installed banks don't show. Liked presets/playlists may reset; the backup can be restored. "
                                   "macOS will ask for your password."):
            return
        busy(True)
        def work():
            try:
                b = refresh_database(); q.put(("done", f"Done. Backup: {b}. Open Analog Lab - the first start takes a little longer while it rebuilds."))
            except Exception as e:
                q.put(("error", str(e)))
        threading.Thread(target=work, daemon=True).start()
    db_btn.configure(command=do_refresh)

    def do_restore():
        d = filedialog.askdirectory(initialdir=str(PRESETS.parent), title="Choose a db-backup-... folder")
        if not d:
            return
        d = Path(d)
        if not (d / "db.db3").exists():
            messagebox.showerror("Restore", "That folder has no db.db3 backup."); return
        if analog_lab_running():
            messagebox.showwarning("Close Analog Lab", "Quit Analog Lab first."); return
        if messagebox.askyesno("Restore", f"Put the database from {d.name} back?"):
            try:
                restore_database(d); status.set("Database restored.")
            except Exception as e:
                messagebox.showerror("Restore", str(e))
    rs_btn.configure(command=do_restore)

    def poll():
        try:
            while True:
                k, v = q.get_nowait()
                if k in ("scan", "rescan"):
                    show(*v, keep_status=(k == "rescan")); busy(False)
                elif k == "prog":
                    status.set(v[0]); bar["value"] = v[1]
                elif k == "done":
                    bar["value"] = 100; status.set(v); busy(False); log(v)
                    if sources:
                        threading.Thread(target=lambda: q.put(("rescan", scan_sources(list(sources)))), daemon=True).start()
                elif k == "error":
                    bar["value"] = 0; busy(False); status.set("Problem: " + v); log("ERROR " + v)
                    messagebox.showerror("Problem", v)
        except queue.Empty:
            pass
        root.after(200, poll)
    poll()
    if sources:
        root.after(300, do_scan)
    root.mainloop()


if __name__ == "__main__":
    run()
