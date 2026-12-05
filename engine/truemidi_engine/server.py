"""Local HTTP server the plugin talks to (127.0.0.1 only)."""
from __future__ import annotations

import argparse
import json
import logging
import threading
import time
import traceback
import uuid
from concurrent.futures import ThreadPoolExecutor

from fastapi import FastAPI, HTTPException
from pydantic import BaseModel

from . import __version__, muscriptor_backend, separation
from .pipeline import Options, run

log = logging.getLogger("truemidi")
app = FastAPI(title="TrueMIDI engine", version=__version__)
_executor = ThreadPoolExecutor(max_workers=1)
_jobs: dict[str, dict] = {}
_lock = threading.Lock()


def _plain(obj):
    """numpy scalars/arrays -> plain JSON types."""
    import numpy as np
    def default(o):
        if isinstance(o, np.generic):
            return o.item()
        if isinstance(o, np.ndarray):
            return o.tolist()
        return str(o)
    return json.loads(json.dumps(obj, default=default))


class JobRequest(BaseModel):
    input_path: str
    engine: str = "auto"
    model_size: str = "medium"
    bpm_hint: float | None = None
    align_to_daw: bool = True
    quantize: float = 0.0
    sensitivity: float = 0.5
    instruments: list[str] | None = None
    estimate_velocity: bool = True
    mode: str = "auto"
    save_stems: bool = True
    output_root: str | None = None


@app.get("/health")
def health():
    return {
        "ok": True,
        "version": __version__,
        "engines": {"muscriptor": muscriptor_backend.available(), "classic": separation.available()},
        "busy": any(j["status"] == "running" for j in _jobs.values()),
        "engine_dir": str(__import__("pathlib").Path(__file__).resolve().parent.parent),
        "builtin_model": muscriptor_backend._any_bundled() if muscriptor_backend.available() else None,
    }


class TokenRequest(BaseModel):
    token: str


@app.post("/hf_login")
def hf_login(req: TokenRequest):
    """Save a Hugging Face token so the MuScriptor weights can be downloaded (no Terminal needed)."""
    from huggingface_hub import login, whoami
    token = req.token.strip()
    try:
        login(token=token, add_to_git_credential=False)
        user = whoami(token=token).get("name", "?")
    except Exception as exc:
        return {"ok": False, "error": f"Token not accepted: {exc}"}
    muscriptor_backend._MODELS.clear()
    try:
        from huggingface_hub import auth_check
        auth_check("MuScriptor/muscriptor-medium", token=token)
    except ImportError:
        pass
    except Exception:
        return {"ok": False, "error": f"Logged in as {user}, but the MuScriptor license isn't accepted yet. "
                                      "Open huggingface.co/MuScriptor/muscriptor-medium, accept it, then save again."}
    return {"ok": True, "message": f"Hugging Face: logged in as {user}. MuScriptor will download on first use."}


@app.get("/instruments")
def instruments():
    return {"instruments": muscriptor_backend.instrument_names() if muscriptor_backend.available() else []}


@app.post("/jobs")
def create_job(req: JobRequest):
    job_id = uuid.uuid4().hex[:12]
    job = {"id": job_id, "status": "queued", "progress": 0.0, "message": "Queued",
           "result": None, "error": None, "created": time.time()}
    with _lock:
        _jobs[job_id] = job

    def progress(frac, msg):
        job["progress"] = round(float(frac), 3)
        job["message"] = msg

    def work():
        job["status"] = "running"
        try:
            opts = Options(**req.model_dump(exclude={"input_path"}))
            job["result"] = _plain(run(req.input_path, opts, progress))
            job["status"] = "done"
            job["progress"] = 1.0
            job["message"] = "Done"
        except Exception as exc:  # report to the plugin instead of crashing
            log.error("job %s failed: %s", job_id, traceback.format_exc())
            job["status"] = "error"
            job["error"] = str(exc) or type(exc).__name__
            job["message"] = "Failed"

    _executor.submit(work)
    return {"job_id": job_id}


@app.get("/jobs/{job_id}")
def get_job(job_id: str):
    job = _jobs.get(job_id)
    if not job:
        raise HTTPException(404, "unknown job")
    return job


def _prewarm(size: str):
    try:
        if muscriptor_backend.available():
            muscriptor_backend.load_model(size)
            log.info("MuScriptor %s loaded", size)
    except Exception as exc:
        log.warning("could not preload MuScriptor: %s", exc)


def main():
    ap = argparse.ArgumentParser(description="TrueMIDI engine server")
    ap.add_argument("--port", type=int, default=8765)
    ap.add_argument("--preload", default="medium", help="MuScriptor size to load at startup ('' = none)")
    args = ap.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    if args.preload:
        threading.Thread(target=_prewarm, args=(args.preload,), daemon=True).start()
    import uvicorn
    uvicorn.run(app, host="127.0.0.1", port=args.port, log_level="warning")


if __name__ == "__main__":
    main()
