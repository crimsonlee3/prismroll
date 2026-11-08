#!/bin/bash
PRISM_VERSION="${PRISM_VERSION:-$(sed -n 's/^project(PrismRoll VERSION \([0-9.]*\).*/\1/p' "$(dirname "$0")/../CMakeLists.txt")}"
# Native macOS installer for already validated PrismRoll Audio Units.
# Packaging approach references Surge's public installer and Apple's pkgbuild/productbuild.
set -euo pipefail
[[ $# -eq 2 ]] || { echo "Usage: build-pkg.sh <compiled-package-folder> <output-folder>" >&2; exit 2; }
[[ "$(uname -s)" == Darwin ]] || { echo "Run this builder on macOS." >&2; exit 1; }
SOURCE="$(cd "$1" && pwd -P)"
mkdir -p "$2"
OUTPUT="$(cd "$2" && pwd -P)"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/prismroll-pkg.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
PAYLOAD="$WORK/payload"
SCRIPTS="$WORK/scripts"
RESOURCES="$WORK/resources"
mkdir -p "$PAYLOAD" "$SCRIPTS" "$RESOURCES"
for name in 'PrismRoll' 'PrismRoll MIDI FX'; do
  component="$SOURCE/Components/$name.component"
  test -d "$component"
  /usr/bin/codesign --verify --deep --strict --verbose=2 "$component"
  /usr/bin/lipo "$component/Contents/MacOS/$name" -verify_arch arm64 x86_64
  /usr/bin/ditto "$component" "$PAYLOAD/$name.component"
done

cat > "$SCRIPTS/preinstall" <<'PREINSTALL'
#!/bin/bash
set -euo pipefail
# Installer runs this with elevated privileges; only touch these known system paths.
TARGET="${3:-/}"
[[ "$TARGET" == / ]] || { echo "PrismRoll must be installed on the current startup disk." >&2; exit 1; }
if /usr/bin/pgrep -x 'Logic Pro' >/dev/null 2>&1; then
  echo "Please quit Logic Pro, then run the PrismRoll installer again. No app was closed automatically." >&2
  exit 1
fi
COMPONENTS='/Library/Audio/Plug-Ins/Components'
BACKUPS='/Library/Audio/Plug-Ins/PrismRoll-Backups'
for path in /Library /Library/Audio /Library/Audio/Plug-Ins "$COMPONENTS" "$BACKUPS"; do
  [[ ! -L "$path" ]] || { echo "Refusing to install through a symbolic link: $path" >&2; exit 1; }
done
BACKUP=''
for name in 'PrismRoll.component' 'PrismRoll MIDI FX.component'; do
  old="$COMPONENTS/$name"
  [[ ! -L "$old" ]] || { echo "Refusing to replace a symbolic-link component: $old" >&2; exit 1; }
  if [[ -e "$old" ]]; then
    [[ -d "$old" ]] || { echo "An unexpected file occupies $old" >&2; exit 1; }
    if [[ -z "$BACKUP" ]]; then
      /bin/mkdir -p "$BACKUPS"
      /usr/sbin/chown root:wheel "$BACKUPS"
      /bin/chmod 755 "$BACKUPS"
      BACKUP="$(/usr/bin/mktemp -d "$BACKUPS/Before-$(/bin/date +%Y%m%d-%H%M%S).XXXXXX")"
      /bin/chmod 700 "$BACKUP"
    fi
    /usr/bin/ditto "$old" "$BACKUP/$name"
    echo "Previous component backed up: $BACKUP/$name"
  fi
done
# Replacement is left to Apple's package engine. Do not delete original bundles here.
PREINSTALL

cat > "$SCRIPTS/postinstall" <<'POSTINSTALL'
#!/bin/bash
set -euo pipefail
for name in 'PrismRoll.component' 'PrismRoll MIDI FX.component'; do
  /usr/bin/codesign --verify --deep --strict --verbose=2 "/Library/Audio/Plug-Ins/Components/$name"
done
# No app quitting, cache deletion, registrar resets or security policy changes.
exit 0
POSTINSTALL
chmod 755 "$SCRIPTS/preinstall" "$SCRIPTS/postinstall"

/usr/bin/pkgbuild --analyze --root "$PAYLOAD" "$WORK/components.plist"
python3 - "$WORK/components.plist" <<'PY'
import plistlib,sys
path=sys.argv[1]
with open(path,'rb') as f: bundles=plistlib.load(f)
assert len(bundles)==2, 'Expected exactly two AU bundles'
for bundle in bundles:
    bundle['BundleIsRelocatable']=False
    bundle['BundleIsVersionChecked']=False
    bundle['BundleHasStrictIdentifier']=True
    bundle['BundleOverwriteAction']='upgrade'
with open(path,'wb') as f: plistlib.dump(bundles,f)
PY

/usr/bin/pkgbuild --root "$PAYLOAD" --component-plist "$WORK/components.plist" \
  --scripts "$SCRIPTS" --identifier im.prismroll.audio-units.pkg --version ${PRISM_VERSION} \
  --install-location /Library/Audio/Plug-Ins/Components --ownership recommended \
  "$WORK/PrismRoll-AudioUnits.pkg"

HELPER="$SOURCE/Applications/PrismRoll Logic Transfer.app"
test -d "$HELPER"
/usr/bin/codesign --verify --deep --strict --verbose=2 "$HELPER"
/usr/bin/lipo "$HELPER/Contents/MacOS/PrismRollLogicTransfer" -verify_arch arm64 x86_64
HELPER_PAYLOAD="$WORK/helper-payload"
HELPER_SCRIPTS="$WORK/helper-scripts"
mkdir -p "$HELPER_PAYLOAD" "$HELPER_SCRIPTS"
/usr/bin/ditto "$HELPER" "$HELPER_PAYLOAD/PrismRoll Logic Transfer.app"
cat > "$HELPER_SCRIPTS/preinstall" <<'HELPERPRE'
#!/bin/bash
set -euo pipefail
[[ "${3:-/}" == / ]] || exit 1
[[ ! -L /Applications ]] || { echo 'Refusing a symbolic-link Applications directory.' >&2; exit 1; }
if /usr/bin/pgrep -x 'Logic Pro' >/dev/null 2>&1; then
  echo 'Please quit Logic Pro before installing PrismRoll.' >&2; exit 1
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
HELPERPRE
cat > "$HELPER_SCRIPTS/postinstall" <<'HELPERPOST'
#!/bin/bash
set -euo pipefail
/usr/bin/codesign --verify --deep --strict --verbose=2 '/Applications/PrismRoll Logic Transfer.app'
# Refresh Launch Services metadata for the alternate JSON viewer. This does not
# change the default JSON application, request permissions or open a document.
REGISTRAR='/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister'
if [[ -x "$REGISTRAR" ]]; then
  "$REGISTRAR" -f '/Applications/PrismRoll Logic Transfer.app' || echo 'Launch Services registration will refresh when the app is opened.'
fi
# Do not request TCC permissions, open Logic or launch the helper from Installer.
HELPERPOST
chmod 755 "$HELPER_SCRIPTS/preinstall" "$HELPER_SCRIPTS/postinstall"
/usr/bin/pkgbuild --analyze --root "$HELPER_PAYLOAD" "$WORK/helper-components.plist"
python3 - "$WORK/helper-components.plist" <<'HELPERPLIST'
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
HELPERPLIST
/usr/bin/pkgbuild --root "$HELPER_PAYLOAD" --component-plist "$WORK/helper-components.plist" \
  --scripts "$HELPER_SCRIPTS" --identifier im.prismroll.logic-transfer.pkg --version ${PRISM_VERSION} \
  --install-location /Applications --ownership recommended "$WORK/PrismRoll-Logic-Transfer.pkg"

cat > "$RESOURCES/welcome.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><style>body{font:14px -apple-system,sans-serif;padding:10px;color:#222}h1{font-size:24px}</style></head><body>
<h1>PrismRoll ${PRISM_VERSION}</h1><p>Install the native piano roll and Channel Rack for Logic Pro.</p>
<p>This installer includes <b>PrismRoll</b> (instrument) and <b>PrismRoll MIDI FX</b>. Both support Apple Silicon and Intel Macs. A separate <b>PrismRoll Logic Transfer</b> transfer app is installed in Applications.</p>
<p><b>Quit Logic Pro and PrismRoll Logic Transfer before continuing.</b> macOS will request an administrator password or Touch ID to install the Audio Units for all users.</p>
<p>This is a development build, not a completed FL Studio recreation. The plugin binaries passed Apple's AU validator on the Mac build server.</p>
</body></html>
HTML
cat > "$RESOURCES/readme.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><style>body{font:13px -apple-system,sans-serif;padding:10px;color:#222}h2{font-size:19px}</style></head><body>
<h2>What this installer changes</h2>
<p>Both Audio Units are installed in <b>/Library/Audio/Plug-Ins/Components</b>. Existing system-wide PrismRoll components are backed up before replacement in <b>/Library/Audio/Plug-Ins/PrismRoll-Backups</b>.</p>
<p>This installer does not automatically quit Logic, delete plugin caches, change Gatekeeper, or disable any macOS security setting.</p>
<h2>Quick Sampler companion</h2><p>Right-click a loaded sample channel and choose Transfer sample + MIDI to Logic. Guided tiles and the experimental automatic receiver share the same validated files and root mapping. <b>Experimental automatic transfer is enabled only by its explicit checkbox/button in an Untitled blank test project.</b> It uses Accessibility, bounded mouse/file-drag events and local Quick Sampler window recognition; Screen Recording approval is needed for visual checks. This is not proven end-to-end Logic compatibility. Missing controls stop with a stage report and leave any new track for inspection. There is no automatic project save, deletion, closure or background service.</p>
<h2>Third-party Audio Unit companion</h2><p>Right-click a loaded Audio Unit channel and choose Send instrument + MIDI to Logic helper. Its opt-in test creates a matching AU track and loads the captured native preset, then lets you drag MIDI onto that track. Use only a new Untitled English Logic Pro 11.0.1 test project. Settings-label readback is not proof of restored audio. External libraries must remain installed; VST3 state is not converted to AU. The manual preset-load/MIDI fallback remains available. Rack bars have visible 16-step gaps, channel menu priorities are reordered, Shift locks precise vertical slices to the selected grid, and the numeric transpose control can be dragged or typed.</p>
<h2>Development signing</h2><p>The Audio Unit binaries are ad-hoc signed. This package is not Developer ID-signed or notarized. macOS may display a security prompt or block installation. Use only the normal macOS approval interface if you choose to allow it.</p>
<h2>Testing</h2><p>Use a new Logic test project first. Select COUNT 4, arm PrismRoll REC, then press Logic Play. The Rack AU emits four audio-only clicks before pattern playback and capture begin at pattern bar one. Turn Logic's click off when using PrismRoll's click to avoid doubling; the audio-less MIDI FX version uses Logic's audible click. Leave Logic Record off for this workflow. This update adds per-channel transpose and optional white-key scale mapping, actual paint/slice/mute gestures, reused note lengths, expanded visible Rack steps and host-beat-phase count-in. Notes-only MIDI bakes sounding pitches once; this build includes both guided and experimental automatic sample transfer, plus automatic root suggestions/manual overrides and independent channel duplication. Automatic receiver dispatch is not proof of region contents or sound. Native slides/portamento and Cut Itself transfer are not supported by the experimental route; source channel gain/pan are not copied by that baseline. Hosted editors stay inside PrismRoll. FL feature parity, central receivers and comprehensive host compatibility remain in development. MIDI FX transmits ordinary notes, not native sampler slides.</p>
</body></html>
HTML
cat > "$RESOURCES/conclusion.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><style>body{font:14px -apple-system,sans-serif;padding:10px;color:#222}</style></head><body>
<h1>Ready for Logic testing</h1><p>Open Logic Pro and create a Software Instrument track.</p>
<p>Choose <b>AU Instruments → PrismRoll Project → PrismRoll</b> in the Instrument slot. A new instance opens with one Sampler and a blank pattern; choose Load slide demo from the Channel Rack menu for the optional example.</p>
<p>To drive a Logic instrument, put <b>PrismRoll MIDI FX</b> in its MIDI FX slot.</p>
<p>If the entries do not appear, open <b>Logic Pro → Settings → Plug-in Manager</b> and rescan PrismRoll Project. A restart may be needed for macOS to discover newly installed Audio Units.</p>
</body></html>
HTML

cat > "$WORK/Distribution.xml" <<'XML'
<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
  <title>PrismRoll ${PRISM_VERSION} — Audio Units</title>
  <welcome file="welcome.html" mime-type="text/html"/>
  <readme file="readme.html" mime-type="text/html"/>
  <conclusion file="conclusion.html" mime-type="text/html"/>
  <options customize="never" require-scripts="false" hostArchitectures="arm64,x86_64" rootVolumeOnly="true"/>
  <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
  <allowed-os-versions><os-version min="11.0"/></allowed-os-versions>
  <choices-outline><line choice="logic-transfer"/><line choice="audio-units"/></choices-outline>
  <choice id="logic-transfer" visible="false" enabled="false" selected="true" title="PrismRoll Logic Transfer">
    <pkg-ref id="im.prismroll.logic-transfer.pkg"/>
  </choice>
  <choice id="audio-units" visible="false" enabled="false" selected="true" title="PrismRoll Audio Units">
    <pkg-ref id="im.prismroll.audio-units.pkg"/>
  </choice>
  <pkg-ref id="im.prismroll.logic-transfer.pkg" version="${PRISM_VERSION}" onConclusion="none">PrismRoll-Logic-Transfer.pkg</pkg-ref>
  <pkg-ref id="im.prismroll.audio-units.pkg" version="${PRISM_VERSION}" onConclusion="none">PrismRoll-AudioUnits.pkg</pkg-ref>
</installer-gui-script>
XML

# the HTML/XML above are quoted heredocs: fill in the version afterwards
for f in "$RESOURCES"/*.html "$WORK/Distribution.xml"; do
  /usr/bin/sed -i '' "s/\${PRISM_VERSION}/${PRISM_VERSION}/g" "$f"
done
FINAL="$OUTPUT/PrismRoll-v${PRISM_VERSION}-macOS-Installer.pkg"
/usr/bin/productbuild --distribution "$WORK/Distribution.xml" --resources "$RESOURCES" \
  --package-path "$WORK" "$FINAL"
/usr/sbin/installer -showChoicesXML -pkg "$FINAL" -target / > "$OUTPUT/installer-choices.xml"
/usr/sbin/pkgutil --expand "$FINAL" "$WORK/expanded"
test -f "$WORK/expanded/Distribution"
test -f "$WORK/expanded/PrismRoll-AudioUnits.pkg/PackageInfo"
test -f "$WORK/expanded/PrismRoll-Logic-Transfer.pkg/PackageInfo"
/usr/bin/shasum -a 256 "$FINAL" > "$OUTPUT/installer-sha256.txt"
echo "Native Installer package created: $FINAL"
echo "Signing status: unsigned PKG; included plugin binaries retain verified ad-hoc signatures. Not notarized."
