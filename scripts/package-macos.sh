#!/bin/bash
PRISM_VERSION="${PRISM_VERSION:-$(sed -n 's/^project(PrismRoll VERSION \([0-9.]*\).*/\1/p' "$(dirname "$0")/../CMakeLists.txt")}"
# Package already-built PrismRoll Audio Units for local macOS development installation.
set -euo pipefail

PACKAGE_NAME="PrismRoll-v${PRISM_VERSION}-macOS-development"
CONFIGURATION="${CMAKE_BUILD_TYPE:-Release}"

usage() {
  cat <<'USAGE'
Usage: scripts/package-macos.sh <build-dir> <output-dir>

Packages the PrismRoll and PrismRoll MIDI FX AU bundles already produced by CMake.
The primary expected paths are:
  <build-dir>/PrismRoll_artefacts/Release/AU/PrismRoll.component
  <build-dir>/PrismRollMidi_artefacts/Release/AU/PrismRoll MIDI FX.component

For a single-config build using a configuration other than Release, set
CMAKE_BUILD_TYPE before invoking this script. BUILD_COMMIT, when set, is recorded
in the package manifest.
USAGE
}

die() {
  echo "error: $*" >&2
  exit 1
}

if [[ $# -ne 2 ]]; then
  usage >&2
  exit 2
fi

[[ "$(/usr/bin/uname -s)" == "Darwin" ]] || die "This packaging script must run on macOS."
for required in /usr/bin/ditto /usr/bin/codesign /usr/bin/find /bin/mkdir /bin/rm /bin/chmod; do
  [[ -x "$required" ]] || die "Required macOS tool is unavailable: $required"
done

[[ -d "$1" ]] || die "Build directory does not exist: $1"
BUILD_DIR="$(cd "$1" && pwd -P)"
/bin/mkdir -p "$2"
OUTPUT_DIR="$(cd "$2" && pwd -P)"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd -P)"

[[ -f "$REPO_ROOT/README.md" ]] || die "Missing repository README: $REPO_ROOT/README.md"
[[ -f "$REPO_ROOT/docs/Mac-Installation.md" ]] || die "Missing installation guide: $REPO_ROOT/docs/Mac-Installation.md"

find_bundle() {
  local artefacts_dir="$1"
  local bundle_name="$2"
  local candidate
  local configuration

  # Multi-config JUCE builds normally use Release; the configured value and the
  # no-configuration path cover common single-config layouts as well.
  for configuration in "$CONFIGURATION" "Release" ""; do
    if [[ -n "$configuration" ]]; then
      candidate="$BUILD_DIR/$artefacts_dir/$configuration/AU/$bundle_name"
    else
      candidate="$BUILD_DIR/$artefacts_dir/AU/$bundle_name"
    fi
    if [[ -d "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done

  # Permit an equivalent CMake-generated configuration directory while still
  # requiring the expected JUCE artefact tree and AU location.
  if [[ -d "$BUILD_DIR/$artefacts_dir" ]]; then
    while IFS= read -r candidate; do
      [[ "$candidate" == */AU/"$bundle_name" ]] || continue
      printf '%s\n' "$candidate"
      return 0
    done < <(/usr/bin/find "$BUILD_DIR/$artefacts_dir" -type d -name "$bundle_name" -print)
  fi
  return 1
}

verify_or_adhoc_sign() {
  local bundle="$1"

  if /usr/bin/codesign --verify --deep --strict --verbose=2 "$bundle"; then
    echo "codesign verification passed without re-signing: $(basename "$bundle")"
    return 0
  fi

  echo "Reapplying a local ad-hoc signature: $(basename "$bundle")"
  /usr/bin/codesign --force --deep --sign - "$bundle"
  /usr/bin/codesign --verify --deep --strict --verbose=2 "$bundle"
  echo "codesign verification passed after ad-hoc signing: $(basename "$bundle")"
}

PRISMROLL_SOURCE="$(find_bundle "PrismRoll_artefacts" "PrismRoll.component")" \
  || die "Could not find PrismRoll.component below $BUILD_DIR/PrismRoll_artefacts (expected Release/AU)."
MIDI_FX_SOURCE="$(find_bundle "PrismRollMidi_artefacts" "PrismRoll MIDI FX.component")" \
  || die "Could not find PrismRoll MIDI FX.component below $BUILD_DIR/PrismRollMidi_artefacts (expected Release/AU)."

PACKAGE_DIR="$OUTPUT_DIR/$PACKAGE_NAME"
ARCHIVE_PATH="$OUTPUT_DIR/$PACKAGE_NAME.zip"
/bin/rm -rf "$PACKAGE_DIR" "$ARCHIVE_PATH"
/bin/mkdir -p "$PACKAGE_DIR/Components"

/usr/bin/ditto "$PRISMROLL_SOURCE" "$PACKAGE_DIR/Components/PrismRoll.component"
/usr/bin/ditto "$MIDI_FX_SOURCE" "$PACKAGE_DIR/Components/PrismRoll MIDI FX.component"

# Preserve a valid signature when possible; only reapply the explicitly local
# ad-hoc signature when verification says the copied bundle needs it.
verify_or_adhoc_sign "$PACKAGE_DIR/Components/PrismRoll.component"
verify_or_adhoc_sign "$PACKAGE_DIR/Components/PrismRoll MIDI FX.component"

/usr/bin/ditto "$REPO_ROOT/README.md" "$PACKAGE_DIR/README.md"
/usr/bin/ditto "$REPO_ROOT/docs/Mac-Installation.md" "$PACKAGE_DIR/Mac-Installation.md"

cat > "$PACKAGE_DIR/Install-PrismRoll.command" <<'INSTALLER'
#!/bin/bash
# Installs this package's components without prompting or changing macOS security settings.
set -euo pipefail

if [[ "$(/usr/bin/uname -s)" != "Darwin" ]]; then
  echo "This installer must run on macOS." >&2
  exit 1
fi
for required in /usr/bin/ditto /bin/mkdir /bin/rm /bin/date; do
  [[ -x "$required" ]] || { echo "Required macOS tool is unavailable: $required" >&2; exit 1; }
done

PACKAGE_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
SOURCE_COMPONENTS="$PACKAGE_ROOT/Components"
DESTINATION="$HOME/Library/Audio/Plug-Ins/Components"
BACKUP_ROOT="$HOME/Library/Audio/Plug-Ins/PrismRoll-Backups"
BACKUP_TIMESTAMP="$(/bin/date +%Y%m%d-%H%M%S)"

[[ -d "$SOURCE_COMPONENTS/PrismRoll.component" ]] || { echo "Package is missing PrismRoll.component." >&2; exit 1; }
[[ -d "$SOURCE_COMPONENTS/PrismRoll MIDI FX.component" ]] || { echo "Package is missing PrismRoll MIDI FX.component." >&2; exit 1; }

/bin/mkdir -p "$DESTINATION" "$BACKUP_ROOT"

backup_path_for() {
  local component_name="$1"
  local candidate="$BACKUP_ROOT/${component_name}.${BACKUP_TIMESTAMP}"
  local suffix=1

  while [[ -e "$candidate" || -L "$candidate" ]]; do
    candidate="$BACKUP_ROOT/${component_name}.${BACKUP_TIMESTAMP}-${suffix}"
    suffix=$((suffix + 1))
  done
  printf '%s\n' "$candidate"
}

install_component() {
  local component_name="$1"
  local source="$SOURCE_COMPONENTS/$component_name"
  local destination="$DESTINATION/$component_name"
  local backup

  if [[ -e "$destination" || -L "$destination" ]]; then
    backup="$(backup_path_for "$component_name")"
    /usr/bin/ditto "$destination" "$backup"
    echo "Backed up existing $component_name to: $backup"
    /bin/rm -rf "$destination"
  fi

  /usr/bin/ditto "$source" "$destination"
  echo "Installed: $destination"
}

echo "Close Logic manually before installation if it is open."
echo "This installer does not quit or launch Logic, delete plug-in caches, use sudo, or change macOS security settings."
install_component "PrismRoll.component"
install_component "PrismRoll MIDI FX.component"
echo "Installation complete. Open Logic manually, then use Plug-in Manager to rescan and validate the Audio Units."
INSTALLER
/bin/chmod 755 "$PACKAGE_DIR/Install-PrismRoll.command"

BUILD_COMMIT_VALUE="${BUILD_COMMIT:-not provided}"
cat > "$PACKAGE_DIR/MANIFEST.txt" <<MANIFEST
PrismRoll macOS development package
Package: $PACKAGE_NAME
Build directory: $BUILD_DIR
Requested configuration: $CONFIGURATION
Source commit (BUILD_COMMIT): $BUILD_COMMIT_VALUE

Files:
- Components/PrismRoll.component
- Components/PrismRoll MIDI FX.component
- Install-PrismRoll.command
- README.md
- Mac-Installation.md
- MANIFEST.txt

The package script verified each bundled component with codesign. If a copied
bundle required it, the script applied only a local ad-hoc signature. This is
not a Developer ID signature and does not mean the bundle is notarized.
MANIFEST

# --keepParent makes the archive contain one self-contained package directory
# and preserves the executable mode of Install-PrismRoll.command.
/usr/bin/ditto -c -k --keepParent "$PACKAGE_DIR" "$ARCHIVE_PATH"

echo "Created package directory: $PACKAGE_DIR"
echo "Created archive: $ARCHIVE_PATH"
echo "AU validation is intentionally not run or claimed by this packaging script."
