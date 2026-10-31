#!/usr/bin/env python3
"""flpack: build an FL Studio "zipped loop package" style folder + zip from a bare .flp,
without opening FL. Finds every referenced sample on the connected drives.

Usage: python3 flpack.py <project.flp> [more.flp ...] --out <output folder> --root <drive> [--root <drive> ...]

Never modifies the source project or samples: it only reads them and writes copies into --out.
Output per project:
  <out>/<project name>/<project>.flp
  <out>/<project name>/Samples/...      (one-shots, kits, soundfonts)
  <out>/<project name>/Audio/...        (FL Recorded / Rendered / consolidated audio)
  <out>/<project name>/PACKAGE-REPORT.txt  (found / missing, where each file came from)
  <out>/<project name>.zip
"""
import argparse, os, re, shutil, sys, zipfile, ntpath

_orig_copystat = shutil.copystat
def _safe_copystat(src, dst, *, follow_symlinks=True):
    try:
        _orig_copystat(src, dst, follow_symlinks=follow_symlinks)
    except OSError:  # NTFS-for-Mac drives refuse flags/permissions; the data copy is what matters
        pass
shutil.copystat = _safe_copystat
from pathlib import Path

AUDIO_EXT = r"wav|mp3|aif|aiff|flac|ogg|sf2|wv|rx2"
PATH_RE = re.compile(rb"(?:[\x20-\x7e]\x00){4,}")


def referenced_paths(flp: Path) -> list[str]:
    data = flp.read_bytes()
    if data[:4] != b"FLhd":
        raise SystemExit(f"{flp}: not an FL Studio project")
    out = []
    for m in PATH_RE.finditer(data):
        t = m.group().decode("utf-16le", "replace")
        if re.search(rf"\.({AUDIO_EXT})$", t, re.I) and t not in out:
            out.append(t)
    return out


def user_data_dirs(roots: list[Path]) -> list[Path]:
    """Candidate %FLStudioUserData% folders on the drives (the 'FL Studio' user folder)."""
    cands = []
    for r in roots:
        for rel in ("Image-Line/FL Studio", "FL Studio", "Image-Line/Data/FL Studio", "Documents/Image-Line/FL Studio"):
            p = r / rel
            if p.is_dir():
                cands.append(p)
    return cands


_FACTORY_CACHE: dict = {}


def factory_dirs(roots: list[Path]) -> list[Path]:
    """FL install folders (the ones holding Data/Patches = %FLStudioFactoryData%) on the drives, e.g.
    'Program Files/Image-Line/FL Studio 20' or a copied backup like 'fl studio 12 back up/FL Studio 12'.
    Searched up to three folder levels deep; newest FL version first."""
    key = tuple(map(str, roots))
    if key not in _FACTORY_CACHE:
        found = []
        for r in roots:
            for pattern in ("*/Data/Patches", "*/*/Data/Patches", "*/*/*/Data/Patches"):
                try:
                    found += [p.parent.parent for p in r.glob(pattern) if p.is_dir()]
                except OSError:
                    pass
        def ver(p):
            m = re.findall(r"\d+", p.name)
            return int(m[-1]) if m else 0
        _FACTORY_CACHE[key] = sorted(set(found), key=ver, reverse=True)
    return _FACTORY_CACHE[key]


def drive_letter_map(roots: list[Path], letters: dict[str, str]) -> dict[str, Path]:
    by_name = {r.name.lower(): r for r in roots}
    return {k.upper(): by_name[v.lower()] for k, v in letters.items() if v.lower() in by_name}


def direct_candidates(ref: str, roots: list[Path], udirs: list[Path], letters: dict[str, Path]) -> list[Path]:
    c = []
    norm = ref.replace("\\", "/")
    if norm.startswith("%FLStudioUserData%/"):
        rest = norm.split("/", 1)[1]
        c += [u / rest for u in udirs]
    elif norm.startswith("%FLStudioFactoryData%/"):
        rest = norm.split("/", 1)[1]
        c += [d / rest for d in factory_dirs(roots)]
    elif norm.startswith("%USERPROFILE%/") or re.match(r"^[A-Za-z]:/Users/[^/]+/", norm):
        rest = norm.split("/", 1)[1] if norm.startswith("%") else norm.split("/", 3)[3]
        first, _, tail = rest.partition("/")
        for r in roots:
            c.append(r / rest)
            if first.lower() == "downloads":
                for alt in ("C Drive DownLoads", "Downloads", "More Downloads", "Google Downloads"):
                    c.append(r / alt / tail)
    elif norm.startswith("/Volumes/"):
        parts = norm.split("/")
        vol, rest = parts[2], "/".join(parts[3:])
        c += [r / rest for r in roots if r.name.lower() == vol.lower()]
    elif re.match(r"^[A-Za-z]:/", norm):
        letter, rest = norm[0].upper(), norm[3:]
        if letter in letters:
            c.append(letters[letter] / rest)
        # Windows user-folder paths: ...\Documents\Image-Line\FL Studio\...
        m = re.search(r"Image-Line/(?:Data/)?FL Studio/(.*)$", norm, re.I)
        if m:
            c += [u / m.group(1) for u in udirs]
        # same relative path on any drive
        c += [r / rest for r in roots]
    return c


class NameIndex:
    """Lazy filename -> paths index over the drives, built only if something is missing."""
    SKIP = {"$recycle.bin", "system volume information", "steamlibrary", ".spotlight-v100",
            ".fseventsd", ".trashes", "program files", "videos"}

    def __init__(self, roots, priority, deep=False):
        # default: only search the --priority folders by name (fast); --deep also walks whole drives
        self.roots = roots if deep else []
        self.priority, self.idx = priority, None

    def build(self):
        self.idx = {}
        ext = re.compile(rf"\.({AUDIO_EXT})$", re.I)
        order = list(self.priority) + list(self.roots)
        seen = set()
        for top in order:
            for dirpath, dirnames, files in os.walk(top):
                if dirpath in seen:
                    dirnames[:] = []
                    continue
                seen.add(dirpath)
                dirnames[:] = [d for d in dirnames if d.lower() not in self.SKIP and not d.startswith(".")]
                for f in files:
                    if ext.search(f):
                        self.idx.setdefault(f.lower(), []).append(Path(dirpath) / f)

    cache: Path | None = None

    def find(self, name):
        if self.idx is None:
            import json, time
            if self.cache and self.cache.is_file() and time.time() - self.cache.stat().st_mtime < 6 * 3600:
                try:
                    self.idx = {k: [Path(p) for p in v] for k, v in json.loads(self.cache.read_text()).items()}
                except ValueError:
                    self.idx = None
            if self.idx is None:
                print("  building drive index for missing files (one-time)...", flush=True)
                self.build()
                if self.cache:
                    try:
                        self.cache.parent.mkdir(parents=True, exist_ok=True)
                        self.cache.write_text(json.dumps({k: [str(p) for p in v] for k, v in self.idx.items()}))
                    except OSError:
                        pass
        return self.idx.get(name.lower(), [])


_NEAR_CACHE: dict = {}


def _near_project(flp: Path, base: str):
    """Inside-out search: the project's own folder tree (3 levels), then its parent folder (2 levels).
    Small and close, so much faster than the whole-drive index when samples sit near the project."""
    for root, depth in ((flp.parent, 3), (flp.parent.parent, 2)):
        key = (str(root), depth)
        if key not in _NEAR_CACHE:
            names = {}
            try:
                for dirpath, dirnames, files in os.walk(root):
                    if Path(dirpath).relative_to(root).parts.__len__() >= depth:
                        dirnames[:] = []
                    dirnames[:] = [d for d in dirnames if d.lower() not in ("backup", "$recycle.bin")]
                    for f in files:
                        names.setdefault(f.lower(), Path(dirpath) / f)
            except OSError:
                pass
            _NEAR_CACHE[key] = names
        hit = _NEAR_CACHE[key].get(base.lower())
        if hit:
            return hit
    return None


def package(flp: Path, out: Path, roots, letters, index: NameIndex):
    name = flp.stem
    dest = out / name
    if dest.exists():
        n = 2
        while (out / f"{name} ({n})").exists():
            n += 1
        dest = out / f"{name} ({n})"
    dest.mkdir(parents=True)
    shutil.copy2(flp, dest / flp.name)
    udirs = user_data_dirs(roots)
    found, missing, lines = 0, [], []
    used_names = set()
    for ref in referenced_paths(flp):
        base = ntpath.basename(ref.replace("/", "\\"))
        hit = next((p for p in direct_candidates(ref, roots, udirs, letters) if p.is_file()), None)
        how = "exact path"
        if hit is None:
            # project folder first (FL looks next to the .flp), then the whole-drive index
            local = flp.parent / base
            near = _near_project(flp, base) if not local.is_file() else None
            if local.is_file():
                hit, how = local, "next to project"
            elif near:
                hit, how = near, "near project"
            else:
                hits = index.find(base)
                if hits:
                    hit, how = hits[0], f"by name ({len(hits)} match{'es' if len(hits) > 1 else ''})"
        if hit is None:
            missing.append(ref)
            lines.append(f"MISSING  {ref}")
            continue
        sub = "Audio" if re.search(r"FLStudioUserData%[/\\]Audio[/\\]|_REC\.|consolidated|[/\\]Rendered[/\\]", ref) else "Samples"
        target_name = base
        k = 2
        while (sub, target_name.lower()) in used_names:
            stem, ext = os.path.splitext(base)
            target_name = f"{stem} ({k}){ext}"
            k += 1
        used_names.add((sub, target_name.lower()))
        (dest / sub).mkdir(exist_ok=True)
        shutil.copy2(hit, dest / sub / target_name)
        found += 1
        lines.append(f"FOUND    {sub}/{target_name}  <- {hit}  [{how}]")
    report = [f"Project: {flp}", f"Referenced audio files: {found + len(missing)}  found: {found}  missing: {len(missing)}", ""] + lines
    (dest / "PACKAGE-REPORT.txt").write_text("\n".join(report) + "\n")
    zpath = dest.with_suffix(".zip") if dest.suffix == "" else Path(str(dest) + ".zip")
    with zipfile.ZipFile(zpath, "w", zipfile.ZIP_STORED) as z:
        for p in sorted(dest.rglob("*")):
            if p.is_file():
                z.write(p, p.relative_to(dest))
    return dest, zpath, found, missing


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("flp", nargs="+", type=Path)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--root", type=Path, action="append", required=True, help="a drive / library root to search")
    ap.add_argument("--letter", action="append", default=[], help="Windows drive letter mapping, e.g. F=My Book")
    ap.add_argument("--priority", type=Path, action="append", default=[], help="folders to search by file name when a path is stale")
    ap.add_argument("--index-cache", type=Path, help="reuse the drive name index across runs (6 h)")
    ap.add_argument("--deep", action="store_true", help="also search whole drives by name (slow on external drives)")
    a = ap.parse_args()
    letters = drive_letter_map(a.root, dict(x.split("=", 1) for x in a.letter))
    index = NameIndex(a.root, a.priority, a.deep)
    index.cache = a.index_cache
    a.out.mkdir(parents=True, exist_ok=True)
    for flp in a.flp:
        print(f"== {flp.name}", flush=True)
        dest, z, found, missing = package(flp, a.out, a.root, letters, index)
        print(f"  {found} found, {len(missing)} missing -> {z}")
        for m in missing:
            print(f"  MISSING {m}")


if __name__ == "__main__":
    main()
