#!/bin/bash
# Package only the Logic Transfer companion; native Audio Units stay unchanged.
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo 'Build this package on macOS.' >&2; exit 1; }
ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
HELPER="${1:-$ROOT/build-helper/PrismRoll Logic Transfer.app}"
OUTPUT="${2:-$ROOT/build-helper}"
mkdir -p "$OUTPUT"
OUTPUT="$(cd "$OUTPUT" && pwd -P)"
test -d "$HELPER"
VERSION="$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$HELPER/Contents/Info.plist")"
ID="$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$HELPER/Contents/Info.plist")"
[[ "$ID" == im.prismroll.logic-transfer && "$VERSION" == 0.1.13 ]]
/usr/bin/codesign --verify --deep --strict --verbose=2 "$HELPER"
/usr/bin/lipo "$HELPER/Contents/MacOS/PrismRollLogicTransfer" -verify_arch arm64 x86_64
WORK="$(mktemp -d "${TMPDIR:-/tmp}/prismroll-transfer-pkg.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/payload" "$WORK/scripts"
/usr/bin/ditto "$HELPER" "$WORK/payload/PrismRoll Logic Transfer.app"
cat > "$WORK/scripts/preinstall" <<'PRE'
#!/bin/bash
set -euo pipefail
[[ "${3:-/}" == / ]] || exit 1
[[ ! -L /Applications ]] || { echo 'Refusing a symbolic-link Applications directory.' >&2; exit 1; }
if /usr/bin/pgrep -x 'Logic Pro' >/dev/null 2>&1; then
  echo 'Please quit Logic Pro before installing this PrismRoll companion hotfix.' >&2; exit 1
fi
if /usr/bin/pgrep -f '^/Applications/PrismRoll Logic Transfer\.app/Contents/MacOS/PrismRollLogicTransfer($| )' >/dev/null 2>&1; then
  echo 'Please quit PrismRoll Logic Transfer before installing its update.' >&2; exit 1
fi
OLD='/Applications/PrismRoll Logic Transfer.app'
[[ ! -L "$OLD" ]] || { echo 'Refusing to replace a symbolic-link helper.' >&2; exit 1; }
if [[ -e "$OLD" ]]; then
  [[ -d "$OLD" ]] || exit 1
  ID="$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$OLD/Contents/Info.plist")"
  [[ "$ID" == im.prismroll.logic-transfer ]] || { echo 'An unrelated app occupies the companion path.' >&2; exit 1; }
  BASE='/Library/Application Support/PrismRoll/Helper Backups'
  for path in '/Library/Application Support' '/Library/Application Support/PrismRoll' "$BASE"; do
    [[ ! -L "$path" ]] || exit 1
  done
  /bin/mkdir -p "$BASE"
  /usr/sbin/chown root:wheel "$BASE"
  /bin/chmod 700 "$BASE"
  BACKUP="$(/usr/bin/mktemp -d "$BASE/Before-$(/bin/date +%Y%m%d-%H%M%S).XXXXXX")"
  /usr/bin/ditto "$OLD" "$BACKUP/PrismRoll Logic Transfer.app"
fi
PRE
cat > "$WORK/scripts/postinstall" <<'POST'
#!/bin/bash
set -euo pipefail
/usr/bin/codesign --verify --deep --strict --verbose=2 '/Applications/PrismRoll Logic Transfer.app'
REGISTRAR='/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister'
if [[ -x "$REGISTRAR" ]]; then
  "$REGISTRAR" -f '/Applications/PrismRoll Logic Transfer.app' || echo 'Launch Services registration will refresh when the app is opened.'
fi
# Never launch the helper/Logic or request permissions from Installer.
POST
chmod 755 "$WORK/scripts/preinstall" "$WORK/scripts/postinstall"
/usr/bin/pkgbuild --analyze --root "$WORK/payload" "$WORK/components.plist"
python3 - "$WORK/components.plist" <<'PY'
import plistlib,sys
p=sys.argv[1]
with open(p,'rb') as f: entries=plistlib.load(f)
assert len(entries)==1
for e in entries:
    e['BundleIsRelocatable']=False
    e['BundleIsVersionChecked']=False
    e['BundleHasStrictIdentifier']=True
    e['BundleOverwriteAction']='upgrade'
with open(p,'wb') as f: plistlib.dump(entries,f)
PY
PACKAGE="$OUTPUT/PrismRoll-Logic-Transfer-v$VERSION-Hotfix.pkg"
/usr/bin/pkgbuild --root "$WORK/payload" --component-plist "$WORK/components.plist" \
  --scripts "$WORK/scripts" --identifier im.prismroll.logic-transfer.pkg --version "$VERSION" \
  --install-location /Applications --ownership recommended "$PACKAGE"
/usr/bin/shasum -a 256 "$PACKAGE" > "$OUTPUT/Helper-Hotfix-SHA256.txt"
echo "Built companion-only hotfix: $PACKAGE. Native Audio Units and transfer documents are unchanged."
