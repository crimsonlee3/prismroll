#!/bin/bash
# Builds the TrueMIDI plugin (AU + VST3 + Standalone) and installs the engine. macOS only.
set -euo pipefail
cd "$(dirname "$0")"
ROOT="$(pwd)"

if ! xcode-select -p >/dev/null 2>&1; then
    echo "Installing Xcode command line tools (needed to compile). Re-run this script when it finishes."
    xcode-select --install
    exit 1
fi
if ! command -v cmake >/dev/null 2>&1; then
    if command -v brew >/dev/null 2>&1; then brew install cmake
    else echo "Please install CMake (https://cmake.org/download/ or 'brew install cmake')"; exit 1; fi
fi

echo "==> Building the plugin (first build downloads JUCE, takes a few minutes)"
cmake -S plugin -B plugin/build -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES="$(uname -m)"
cmake --build plugin/build --config Release -j "$(sysctl -n hw.ncpu)"

# The build copies the plugins into ~/Library/Audio/Plug-Ins. Sign them ad hoc so macOS loads them.
for p in "$HOME/Library/Audio/Plug-Ins/Components/TrueMIDI.component" \
         "$HOME/Library/Audio/Plug-Ins/VST3/TrueMIDI.vst3"; do
    [ -e "$p" ] && codesign --force --deep -s - "$p" && xattr -dr com.apple.quarantine "$p" 2>/dev/null || true
done
killall -9 AudioComponentRegistrar 2>/dev/null || true   # refresh the AU list

STANDALONE="$(find plugin/build -name 'TrueMIDI.app' -type d | head -1)"
if [ -n "$STANDALONE" ]; then
    rm -rf "/Applications/TrueMIDI.app" 2>/dev/null || true
    cp -R "$STANDALONE" /Applications/ 2>/dev/null && echo "Standalone app copied to /Applications" || true
fi

echo "==> Installing the engine"
bash "$ROOT/engine/install_engine.sh"

echo
echo "Done. Rescan plugins in your DAW and look for 'TrueMIDI' (audio effect)."
