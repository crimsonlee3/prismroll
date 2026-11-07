"""Command line: python -m truemidi_engine.cli song.wav [--engine classic] [--bpm 120]"""
from __future__ import annotations

import argparse
import contextlib
import json
import logging
import sys

from .pipeline import Options, run


def main():
    ap = argparse.ArgumentParser(description="Transcribe audio or MIDI into per-instrument MIDI files")
    ap.add_argument("input")
    ap.add_argument("--engine", default="auto", choices=["auto", "muscriptor", "classic"])
    ap.add_argument("--model", default="medium", choices=["small", "medium", "large"])
    ap.add_argument("--bpm", type=float, default=None, help="DAW tempo")
    ap.add_argument("--follow-song", action="store_true", help="keep the song's own tempo map / bar position")
    ap.add_argument("--quantize", type=float, default=0.0, help="0..1")
    ap.add_argument("--instruments", default=None, help="comma list, e.g. 'piano,electric_bass,drums'")
    ap.add_argument("--mode", default="auto", choices=["auto", "single"], help="classic engine only")
    ap.add_argument("--out", default=None, help="output root folder")
    a = ap.parse_args()
    logging.basicConfig(level=logging.WARNING)
    opts = Options(engine=a.engine, model_size=a.model, bpm_hint=a.bpm, align_to_daw=not a.follow_song,
                   quantize=a.quantize, mode=a.mode, output_root=a.out,
                   instruments=[s for s in a.instruments.split(",") if s.strip()] if a.instruments else None)
    # libraries print progress to stdout; keep stdout clean for the JSON result
    with contextlib.redirect_stdout(sys.stderr):
        res = run(a.input, opts, lambda f, m: print(f"[{f * 100:5.1f}%] {m}", file=sys.stderr))
    print(json.dumps(res, indent=2, default=lambda o: o.item() if hasattr(o, "item") else str(o)))


if __name__ == "__main__":
    main()
