"""FL2Logic window: batch list, live step/progress, folders, open results."""
import queue
import subprocess
import threading
import time
import tkinter as tk
from pathlib import Path
from tkinter import filedialog, ttk


def run(app):
    root = tk.Tk()
    root.title("FL2Logic — FL Studio → Logic Pro")
    root.geometry("900x620")
    st = app.load_settings()
    pkg_var = tk.StringVar(value=st.get("packages_dir", ""))
    out_var = tk.StringVar(value=st.get("output_dir", ""))
    search_dirs = list(dict.fromkeys(str(Path(p).expanduser()) for p in st.get("search_dirs", [])))
    search_var = tk.StringVar()
    step_var = tk.StringVar(value="Add FL projects, choose folders, then press Start.")
    q: "queue.Queue" = queue.Queue()
    items: dict[str, Path] = {}
    state = {"running": False, "started": 0.0, "current": None, "done": 0, "total": 0}
    pending: list = []                      # (iid, flp) waiting; Start while running appends here
    plock = threading.Lock()

    # --- top: add projects
    top = ttk.Frame(root, padding=8); top.pack(fill="x")
    def add_paths(paths):
        for p in paths:
            p = Path(p)
            if p in items.values() or p.suffix.lower() != ".flp":
                continue
            iid = tree.insert("", "end", values=(p.stem, "Waiting", "", str(p.parent)))
            items[iid] = p
        count_var.set(f"{len(items)} project(s)")
    def add_files():
        add_paths(filedialog.askopenfilenames(title="Pick FL projects", filetypes=[("FL Studio project", "*.flp")]))
    def add_folder():
        d = filedialog.askdirectory(title="Folder with FL projects (subfolders included)")
        if d:
            step_var.set("Scanning folder for .flp files…"); root.update_idletasks()
            add_paths(app.find_flps(Path(d)))
            step_var.set(f"Found {len(items)} project(s). Press Start when ready.")
    def remove_selected():
        for iid in tree.selection():
            if tree.set(iid, "status") in ("Waiting", "Failed", "Done", "Done (notes)"):
                tree.delete(iid); items.pop(iid, None)
        count_var.set(f"{len(items)} project(s)")
    ttk.Button(top, text="Add .flp files…", command=add_files).pack(side="left")
    ttk.Button(top, text="Add folder…", command=add_folder).pack(side="left", padx=6)
    ttk.Button(top, text="Remove selected", command=remove_selected).pack(side="left")
    count_var = tk.StringVar(value="0 project(s)")
    ttk.Label(top, textvariable=count_var).pack(side="right")

    # --- list
    cols = ("project", "status", "detail", "folder")
    tree = ttk.Treeview(root, columns=cols, show="headings", height=12, selectmode="extended")
    for c, w in zip(cols, (220, 110, 330, 220)):
        tree.heading(c, text=c.capitalize()); tree.column(c, width=w, anchor="w")
    tree.pack(fill="both", expand=True, padx=8)
    tree.tag_configure("ok", foreground="#1a7f37"); tree.tag_configure("warn", foreground="#9a6700")
    tree.tag_configure("fail", foreground="#cf222e"); tree.tag_configure("run", foreground="#0969da")

    # --- folders
    ff = ttk.Frame(root, padding=8); ff.pack(fill="x")
    def folder_row(r, label, var, title):
        ttk.Label(ff, text=label).grid(row=r, column=0, sticky="w")
        ttk.Entry(ff, textvariable=var, width=80).grid(row=r, column=1, sticky="we", padx=6)
        ttk.Button(ff, text="Change…", command=lambda: var.set(filedialog.askdirectory(title=title) or var.get())).grid(row=r, column=2)
    folder_row(0, "FL packages (keep on external drive):", pkg_var, "Where to keep FL packages")
    folder_row(1, "Logic projects go to:", out_var, "Where the Logic projects go")
    def refresh_search_summary():
        if not search_dirs:
            search_var.set("Not set — automatic common locations only")
        elif len(search_dirs) == 1:
            search_var.set(search_dirs[0])
        else:
            search_var.set(f"{len(search_dirs)} folders — " + "; ".join(search_dirs))

    def edit_search_folders(first_run=False):
        w = tk.Toplevel(root)
        w.title("FL Studio file locations")
        w.geometry("720x390")
        w.transient(root)
        w.grab_set()
        intro = ("Tell FL2Logic where you keep FL Studio projects, samples, recordings, and sample packs.\n"
                 "Every folder listed here is searched recursively when an FL project refers to a missing file.")
        if first_run:
            intro = "First-time setup\n\n" + intro
        ttk.Label(w, text=intro, padding=10, justify="left").pack(anchor="w")
        box = tk.Listbox(w, height=10, selectmode="extended")
        box.pack(fill="both", expand=True, padx=10)
        for p in search_dirs:
            box.insert("end", p)

        buttons = ttk.Frame(w, padding=10); buttons.pack(fill="x")
        def add_folder():
            p = filedialog.askdirectory(parent=w, title="Choose a folder containing FL Studio files or samples")
            if p and p not in box.get(0, "end"):
                box.insert("end", p)
        def remove_selected():
            for i in reversed(box.curselection()):
                box.delete(i)
        def save_and_close():
            search_dirs[:] = list(box.get(0, "end"))
            st["search_dirs"] = search_dirs
            app.save_settings(st)
            refresh_search_summary()
            w.destroy()
        ttk.Button(buttons, text="Add folder…", command=add_folder).pack(side="left")
        ttk.Button(buttons, text="Remove selected", command=remove_selected).pack(side="left", padx=6)
        ttk.Button(buttons, text="Save", command=save_and_close).pack(side="right")
        if first_run:
            ttk.Button(buttons, text="Not now", command=w.destroy).pack(side="right", padx=6)
            w.after(100, add_folder)

    ttk.Label(ff, text="Folders to search for FL files:").grid(row=2, column=0, sticky="w", pady=(4, 0))
    ttk.Entry(ff, textvariable=search_var, width=80, state="readonly").grid(row=2, column=1, sticky="we", padx=6, pady=(4, 0))
    ttk.Button(ff, text="Set folders…", command=edit_search_folders).grid(row=2, column=2, pady=(4, 0))
    refresh_search_summary()
    RATES = {"48 kHz (recommended for mixing)": "48000", "44.1 kHz": "44100", "Match the song (most-used rate)": "auto"}
    rate_var = tk.StringVar(value=next((k for k, v in RATES.items() if v == str(st.get("sample_rate", "48000"))), "48 kHz (recommended for mixing)"))
    ttk.Label(ff, text="Logic project sample rate:").grid(row=3, column=0, sticky="w", pady=(4, 0))
    rate_box = ttk.Combobox(ff, textvariable=rate_var, values=list(RATES), state="readonly", width=34)
    rate_box.grid(row=3, column=1, sticky="w", padx=6, pady=(4, 0))
    def save_rate(_e=None):
        st.update(sample_rate=RATES[rate_var.get()]); app.save_settings(st)
    rate_box.bind("<<ComboboxSelected>>", save_rate)
    copy_var = tk.BooleanVar(value=bool(st.get("copy_plugin_settings", True)))
    def save_copy():
        st.update(copy_plugin_settings=bool(copy_var.get())); app.save_settings(st)
    ttk.Checkbutton(ff, text="Copy my FL plugin settings into Logic (off = plugins load at default settings)",
                    variable=copy_var, command=save_copy).grid(row=4, column=1, sticky="w", padx=6, pady=(4, 0))
    ff.columnconfigure(1, weight=1)
    if "search_dirs" not in st:
        root.after(200, lambda: edit_search_folders(first_run=True))

    # --- progress
    pf = ttk.Frame(root, padding=(8, 0, 8, 8)); pf.pack(fill="x")
    pct_var = tk.StringVar(value="")
    ttk.Label(pf, text="This project:").pack(anchor="w")
    proj_bar = ttk.Progressbar(pf, mode="determinate", maximum=100); proj_bar.pack(fill="x")
    ttk.Label(pf, text="Whole batch:").pack(anchor="w", pady=(4, 0))
    overall = ttk.Progressbar(pf, mode="determinate", maximum=100); overall.pack(fill="x")
    ttk.Label(pf, textvariable=pct_var).pack(anchor="e")
    ttk.Label(pf, textvariable=step_var).pack(anchor="w", pady=(4, 0))

    bf = ttk.Frame(root, padding=8); bf.pack(fill="x")
    start_btn = ttk.Button(bf, text="Start"); start_btn.pack(side="left")
    ttk.Button(bf, text="Open Logic projects folder", command=lambda: out_var.get() and subprocess.run(["open", out_var.get()])).pack(side="left", padx=6)
    ttk.Button(bf, text="Open log", command=lambda: subprocess.run(["open", str(app.LOG)])).pack(side="left")

    def edit_skip_list():
        f = app.SUPPORT / "skip-plugins.txt"
        f.parent.mkdir(parents=True, exist_ok=True)
        if not f.exists():
            f.write_text("# One plugin name (or part of it) per line. These are never loaded automatically -\n"
                         "# use this for plugins that make Logic say 'reported a problem... unstable'.\n"
                         "# Already built in: ada flanger, purity\n")
        w = tk.Toplevel(root); w.title("Plugins to never auto-load"); w.geometry("520x360")
        ttk.Label(w, text="One plugin name per line (lines starting with # are notes):", padding=6).pack(anchor="w")
        txt = tk.Text(w, height=14); txt.pack(fill="both", expand=True, padx=6)
        txt.insert("1.0", f.read_text())
        def save():
            f.write_text(txt.get("1.0", "end").rstrip() + "\n"); w.destroy()
            step_var.set("Saved. Reconvert a project for the change to apply.")
        ttk.Button(w, text="Save", command=save).pack(pady=6)
    ttk.Button(bf, text="Plugins to never auto-load…", command=edit_skip_list).pack(side="left", padx=6)
    ttk.Label(bf, text="Start again while running = add to the batch. Double-click a finished project to open it.").pack(side="right")

    def on_double(_e):
        sel = tree.selection()
        if sel and tree.set(sel[0], "status").startswith("Done"):
            target = Path(out_var.get()) / items[sel[0]].stem
            subprocess.run(["open", str(target if target.exists() else out_var.get())])
    tree.bind("<Double-1>", on_double)

    def worker(out_dir, pkg_dir):
        app.LOG.parent.mkdir(parents=True, exist_ok=True)
        results = []
        n = 0
        with open(app.LOG, "a") as log:
            while True:
                with plock:
                    if not pending:
                        break
                    iid, flp = pending.pop(0)
                    total = n + 1 + len(pending)
                n += 1
                q.put(("row", iid, "Running", "starting…", "run"))
                q.put(("project", n, total, flp.stem))
                def progress(stage, detail="", pct=None, iid=iid, n=n):
                    with plock:
                        total = n + len(pending)
                    shown = f"{pct}% · " if pct is not None else ""
                    q.put(("row", iid, "Running", f"{shown}{stage}: {detail}", "run"))
                    q.put(("step", stage, detail, pct, n, total))
                try:
                    ok, msg = app.convert_one(flp, out_dir, pkg_dir, log, progress)
                except Exception as exc:  # keep the batch going
                    ok, msg = False, f"error: {exc}"
                    log.write(f"ERROR {exc!r}\n")
                status, tag = ("Done", "ok") if ok else ("Failed", "fail")
                if ok and "partial" in msg:
                    status, tag = "Done (notes)", "warn"
                q.put(("row", iid, status, msg, tag))
                with plock:
                    q.put(("done_one", n, n + len(pending)))
                results.append(("OK  " if ok else "FAIL") + f"  {flp.name}: {msg}")
        summary = "\n".join(results)
        (out_dir / "FL2Logic batch summary.txt").write_text(summary + f"\n\nFull log: {app.LOG}\n")
        q.put(("finished", sum(r.startswith("OK") for r in results), len(results)))

    def start(selected_only=False):
        rows = tree.selection() if selected_only else tree.get_children()
        if selected_only:
            todo = [(iid, items[iid]) for iid in rows if tree.set(iid, "status") not in ("Running", "Queued")]
        else:
            todo = [(iid, items[iid]) for iid in rows if tree.set(iid, "status") in ("Waiting", "Failed")]
        if selected_only and not todo:
            step_var.set("Select one or more projects in the list first (Cmd-click for several)."); return
        if not todo:
            step_var.set("Nothing to convert: add projects first (or they are all done)."); return
        if not pkg_var.get() or not out_var.get():
            step_var.set("Choose both folders first (packages + Logic projects)."); return
        st.update(packages_dir=pkg_var.get(), output_dir=out_var.get()); app.save_settings(st)
        for iid, _ in todo:
            tree.set(iid, "status", "Queued"); tree.set(iid, "detail", "waiting its turn"); tree.item(iid, tags=("run",))
        with plock:
            pending.extend(todo)
            was_running = state["running"]
            state["running"] = True
        if was_running:  # a batch is going: the new projects join the end of it (KNOWN-BUGS 28)
            step_var.set(f"Added {len(todo)} project(s) to the running batch.")
            return
        state.update(started=time.time())
        overall.configure(value=0); proj_bar.configure(value=0); pct_var.set("Starting…")
        threading.Thread(target=worker, args=(Path(out_var.get()), Path(pkg_var.get())), daemon=True).start()
    start_btn.configure(command=start)
    sel_btn = ttk.Button(bf, text="Start selected", command=lambda: start(True))
    sel_btn.pack(side="left", padx=(6, 0))

    def poll():
        try:
            while True:
                m = q.get_nowait()
                if m[0] == "row":
                    _, iid, status, detail, tag = m
                    if tree.exists(iid):
                        tree.set(iid, "status", status); tree.set(iid, "detail", detail); tree.item(iid, tags=(tag,))
                elif m[0] == "project":
                    state["current"] = f"Project {m[1]} of {m[2]}: {m[3]}"
                elif m[0] == "step":
                    state["step"] = f"{m[1]} — {m[2]}"
                    if m[3] is not None:
                        proj_bar.configure(value=m[3])
                        batch = ((m[4] - 1) + m[3] / 100) / m[5] * 100
                        overall.configure(value=batch)
                        pct_var.set(f"This project {m[3]}%  ·  Batch {batch:.0f}%")
                elif m[0] == "done_one":
                    proj_bar.configure(value=100)
                    overall.configure(value=m[1] / m[2] * 100)
                    pct_var.set(f"Batch {m[1] / m[2] * 100:.0f}%  ({m[1]} of {m[2]} done)")
                elif m[0] == "finished":
                    with plock:
                        if pending:  # projects added in the last moment: keep going
                            threading.Thread(target=worker, args=(Path(out_var.get()), Path(pkg_var.get())), daemon=True).start()
                            continue
                        state["running"] = False
                    step_var.set(f"Finished: {m[1]} of {m[2]} converted. Summary saved in the Logic projects folder.")
        except queue.Empty:
            pass
        if state["running"]:
            secs = int(time.time() - state["started"])
            step_var.set(f"{state.get('current', '')}  ·  {state.get('step', '')}  ·  {secs // 60}:{secs % 60:02d} elapsed")
        root.after(300, poll)
    poll()
    root.mainloop()
