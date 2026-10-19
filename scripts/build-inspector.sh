#!/bin/bash
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo 'The inspector builder needs macOS.' >&2; exit 1; }
ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
OUTPUT="${1:-$ROOT/build-inspector}"
mkdir -p "$OUTPUT"
OUTPUT="$(cd "$OUTPUT" && pwd -P)"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/prismroll-inspector.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
SDK="$(/usr/bin/xcrun --sdk macosx --show-sdk-path)"
APP="$OUTPUT/PrismRoll Logic Inspector.app"
for arch in arm64 x86_64; do
  echo "Compiling read-only Logic Inspector for $arch"
  /usr/bin/xcrun swiftc -O -swift-version 5 -module-name PrismRollLogicInspector \
    -sdk "$SDK" -target "$arch-apple-macosx11.0" \
    "$ROOT/MacInspector/Sources/main.swift" "$ROOT/MacHelper/Sources/LogicInspector.swift" \
    -framework AppKit -framework ApplicationServices -o "$WORK/inspector-$arch"
done
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
/usr/bin/lipo -create "$WORK/inspector-arm64" "$WORK/inspector-x86_64" -output "$APP/Contents/MacOS/PrismRollLogicInspector"
/usr/bin/ditto "$ROOT/MacInspector/Info.plist" "$APP/Contents/Info.plist"
chmod 755 "$APP/Contents/MacOS/PrismRollLogicInspector"
/usr/bin/plutil -lint "$APP/Contents/Info.plist"
/usr/bin/codesign --force --sign - --identifier im.prismroll.logic-inspector "$APP"
/usr/bin/codesign --verify --deep --strict --verbose=2 "$APP"
/usr/bin/lipo "$APP/Contents/MacOS/PrismRollLogicInspector" -verify_arch arm64 x86_64
"$APP/Contents/MacOS/PrismRollLogicInspector" --self-test
mkdir -p "$WORK/payload/Applications" "$WORK/scripts"
/usr/bin/ditto "$APP" "$WORK/payload/Applications/PrismRoll Logic Inspector.app"
cat > "$WORK/scripts/preinstall" <<'PREINSTALL'
#!/bin/bash
set -euo pipefail
VOLUME="${3:-/}"
OLD="$VOLUME/Applications/PrismRoll Logic Inspector.app"
if [[ -d "$OLD" ]]; then
  BACKUP="$VOLUME/Library/Application Support/PrismRoll/Inspector Backups/$(date -u +%Y%m%dT%H%M%SZ)-$$"
  mkdir -p "$BACKUP"
  /usr/bin/ditto "$OLD" "$BACKUP/PrismRoll Logic Inspector.app"
fi
exit 0
PREINSTALL
chmod 755 "$WORK/scripts/preinstall"
/usr/bin/pkgbuild --analyze --root "$WORK/payload" "$WORK/component.plist"
/usr/libexec/PlistBuddy -c 'Set :0:BundleIsRelocatable false' "$WORK/component.plist"
/usr/libexec/PlistBuddy -c 'Set :0:BundleOverwriteAction upgrade' "$WORK/component.plist"
/usr/bin/pkgbuild --root "$WORK/payload" --component-plist "$WORK/component.plist" \
  --scripts "$WORK/scripts" --identifier im.prismroll.logic-inspector.installer \
  --version 0.1.0 --install-location / "$OUTPUT/PrismRoll-Logic-Inspector-v0.1.0.pkg"
/usr/bin/pkgutil --check-signature "$OUTPUT/PrismRoll-Logic-Inspector-v0.1.0.pkg" || true
/usr/bin/shasum -a 256 "$OUTPUT/PrismRoll-Logic-Inspector-v0.1.0.pkg" > "$OUTPUT/Inspector-SHA256.txt"
echo "Built standalone read-only Inspector PKG. No Audio Units or Logic projects are modified."
