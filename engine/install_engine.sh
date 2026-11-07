#!/bin/bash
# Installs the TrueMIDI engine into ~/Library/Application Support/TrueMIDI/engine
set -euo pipefail

SRC="$(cd "$(dirname "$0")" && pwd)"
if [ "$(uname)" = "Darwin" ]; then
    DEST="$HOME/Library/Application Support/TrueMIDI/engine"
else
    DEST="$HOME/.config/TrueMIDI/engine"
fi

# PyTorch for Intel Macs stops at Python 3.12, so prefer 3.12/3.11.
PY=""
for v in python3.12 python3.11 python3.10 python3.13; do
    if command -v "$v" >/dev/null 2>&1; then PY="$(command -v "$v")"; break; fi
done
if [ -z "$PY" ]; then
    echo "Python 3.10-3.12 is needed. Install it with Homebrew:  brew install python@3.12"
    exit 1
fi
echo "Using $PY"

mkdir -p "$DEST"
rm -rf "$DEST/truemidi_engine"
cp -R "$SRC/truemidi_engine" "$DEST/"
cp "$SRC/requirements.txt" "$SRC/run.sh" "$SRC/stop_engine.sh" "$DEST/"
chmod +x "$DEST/run.sh" "$DEST/stop_engine.sh"

if [ ! -x "$DEST/.venv/bin/python" ]; then
    "$PY" -m venv "$DEST/.venv"
fi
VPY="$DEST/.venv/bin/python"
"$VPY" -m pip install --upgrade pip wheel
"$VPY" -m pip install -r "$DEST/requirements.txt"
"$VPY" -m pip install --no-deps "basic-pitch==0.4.0"

echo
echo "Checking the install…"
"$VPY" -c "import truemidi_engine.pipeline, muscriptor, demucs; print('engine OK')" \
    || { echo "Import check failed - see errors above"; exit 1; }

echo
echo "==================================================================="
echo " Engine installed in: $DEST"
echo
echo " MuScriptor (the multi-instrument model) needs a free Hugging Face login:"
echo "   1. Accept the license at https://huggingface.co/MuScriptor/muscriptor-medium"
echo "      (also -small / -large if you want them)"
echo "   2. Run:  \"$DEST/.venv/bin/hf\" auth login"
echo
echo " Then optionally pre-download the models (a few GB, one time):"
echo "   \"$VPY\" -m truemidi_engine.prefetch"
echo "==================================================================="
