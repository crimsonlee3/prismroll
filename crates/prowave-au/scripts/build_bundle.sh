#!/bin/sh
# Builds the ProWaveAnalog.component bundle from the built cdylib.
#
# Usage: sh scripts/build_bundle.sh
# The cargo environment (CARGO_TARGET_DIR etc.) must be the one used for
# `cargo build -p prowave-au --offline`.
set -eu

CRATE_DIR="$(cd "$(dirname "$0")/.." && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$CRATE_DIR/../../target}"
DYLIB="$TARGET_DIR/debug/libprowave_au.dylib"
BUNDLE="$CRATE_DIR/ProWaveAnalog.component"

if [ ! -f "$DYLIB" ]; then
    echo "missing $DYLIB — run: cargo build -p prowave-au --offline" >&2
    exit 1
fi
mkdir -p "$BUNDLE/Contents/MacOS"
cp "$DYLIB" "$BUNDLE/Contents/MacOS/ProWaveAnalog"
echo "bundle executable updated from $DYLIB"
