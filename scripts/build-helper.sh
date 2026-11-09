#!/bin/bash
# Build the user-invoked macOS companion. No services; automatic control runs only after an explicit experimental UI action.
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo 'Build this app on macOS.' >&2; exit 1; }
ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
OUTPUT="${1:-$ROOT/build-helper}"
mkdir -p "$OUTPUT"
OUTPUT="$(cd "$OUTPUT" && pwd -P)"
APP="$OUTPUT/PrismRoll Logic Transfer.app"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/prismroll-helper.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
SDK="$(/usr/bin/xcrun --sdk macosx --show-sdk-path)"
SOURCES=("$ROOT"/MacHelper/Sources/*.swift)
[[ -f "${SOURCES[0]}" && -f "$ROOT/MacHelper/Info.plist" ]]
for arch in arm64 x86_64; do
  echo "Compiling Logic Transfer helper for $arch"
  /usr/bin/xcrun swiftc -O -swift-version 5 -module-name PrismRollLogicTransfer \
    -sdk "$SDK" -target "$arch-apple-macosx11.0" \
    "${SOURCES[@]}" -o "$WORK/helper-$arch" \
    -framework AppKit -framework ApplicationServices -framework AVFoundation -framework CryptoKit -framework Vision -framework AudioToolbox
 done
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
/usr/bin/lipo -create "$WORK/helper-arm64" "$WORK/helper-x86_64" -output "$APP/Contents/MacOS/PrismRollLogicTransfer"
/usr/bin/ditto "$ROOT/MacHelper/Info.plist" "$APP/Contents/Info.plist"
/usr/bin/ditto "$ROOT/MacHelper/Resources/au-instrument-template.cst" "$APP/Contents/Resources/au-instrument-template.cst"
/usr/bin/ditto "$ROOT/MacHelper/Resources/quick-sampler-template.cst" "$APP/Contents/Resources/quick-sampler-template.cst"
/usr/bin/plutil -lint "$APP/Contents/Info.plist"
chmod 755 "$APP/Contents/MacOS/PrismRollLogicTransfer"
/usr/bin/codesign --force --sign - --identifier im.prismroll.logic-transfer "$APP"
/usr/bin/codesign --verify --deep --strict --verbose=2 "$APP"
/usr/bin/lipo "$APP/Contents/MacOS/PrismRollLogicTransfer" -verify_arch arm64 x86_64
"$APP/Contents/MacOS/PrismRollLogicTransfer" --self-test
"$APP/Contents/MacOS/PrismRollLogicTransfer" --drag-payload-self-test
if [[ -n "${PRISM_QUICK_SAMPLER_FIXTURE:-}" ]]; then
  "$APP/Contents/MacOS/PrismRollLogicTransfer" --validate "$PRISM_QUICK_SAMPLER_FIXTURE"
fi
printf 'Built shared transfer companion: %s\n' "$APP"
