#!/bin/bash
# Starts the TrueMIDI engine in the background (the plugin calls this automatically).
DIR="$(cd "$(dirname "$0")" && pwd)"
if [ -n "${TRUEMIDI_PYTHON:-}" ]; then PY="$TRUEMIDI_PYTHON"
elif [ -x "$DIR/.venv/bin/python" ]; then PY="$DIR/.venv/bin/python"
else PY="$DIR/python/bin/python3"; fi   # bundled Python from the .pkg installer
if [ "$(uname)" = "Darwin" ]; then LOG_DIR="$HOME/Library/Logs/TrueMIDI"; else LOG_DIR="$HOME/.cache/TrueMIDI"; fi
mkdir -p "$LOG_DIR"

# already running?
if curl -s --max-time 1 http://127.0.0.1:8765/health >/dev/null 2>&1; then exit 0; fi

cd "$DIR"
# models bundled by the installer (beat tracker, Demucs) live here
if [ -d "$DIR/models/torch" ]; then export TORCH_HOME="$DIR/models/torch"; fi
# built-in MuScriptor model present -> never contact Hugging Face
if [ -d "$DIR/models" ] && ls "$DIR"/models/muscriptor-*/model.safetensors >/dev/null 2>&1; then
    export HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1
fi
# PYTORCH_ENABLE_MPS_FALLBACK lets Apple-GPU runs fall back to CPU for unsupported ops
PYTHONDONTWRITEBYTECODE=1 PYTORCH_ENABLE_MPS_FALLBACK=1 nohup "$PY" -m truemidi_engine.server --port 8765 \
    --preload "${TRUEMIDI_PRELOAD:-medium}" >> "$LOG_DIR/engine.log" 2>&1 &
disown
exit 0
