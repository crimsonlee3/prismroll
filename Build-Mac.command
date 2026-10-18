#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This script builds macOS Audio Units. Run it on your Mac."
  exit 1
fi
if ! xcode-select -p >/dev/null 2>&1; then
  echo "Install Xcode or Apple's Command Line Tools first: xcode-select --install"
  exit 1
fi
if ! command -v cmake >/dev/null 2>&1; then
  echo "CMake is required. With Homebrew installed, run: brew install cmake ninja"
  echo "Alternatively install CMake from https://cmake.org/download/ and add it to PATH."
  exit 1
fi
ARCH="$(uname -m)"
cmake -S . -B build-mac -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES="$ARCH"
cmake --build build-mac --config Release --parallel 4
ctest --test-dir build-mac -C Release --output-on-failure
DEST="$HOME/Library/Audio/Plug-Ins/Components"
mkdir -p "$DEST"
find build-mac -type d -name 'PrismRoll.component' -print -quit | while IFS= read -r component; do
  /usr/bin/ditto "$component" "$DEST/PrismRoll.component"
  /usr/bin/codesign --force --deep --sign - "$DEST/PrismRoll.component"
done
find build-mac -type d -name 'PrismRoll MIDI FX.component' -print -quit | while IFS= read -r component; do
  /usr/bin/ditto "$component" "$DEST/PrismRoll MIDI FX.component"
  /usr/bin/codesign --force --deep --sign - "$DEST/PrismRoll MIDI FX.component"
done
echo "Built and copied development AUs to: $DEST"
echo "Reopen Logic and validate PrismRoll / PrismRoll MIDI FX in Plug-in Manager."
echo "Rack: Instrument slot > AU Instruments > PrismRoll Project > PrismRoll."
echo "Piano Roll MIDI FX: MIDI FX slot > PrismRoll Project > PrismRoll MIDI FX."
echo "This is an unsigned/not-notarized engineering build, not a release installer."
