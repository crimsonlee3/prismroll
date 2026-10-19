#!/bin/bash
# Real macOS document-open regression. The helper itself must already be built;
# this script compiles only MacHelper/Tests/DocumentOpenLaunchServicesTests.swift.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
fail() { echo "ERROR: $*" >&2; exit 1; }

if [[ "$(/usr/bin/uname -s)" != "Darwin" ]]; then
  echo "ERROR: native Launch Services document-open regression requires a macOS GUI runner; it was not skipped." >&2
  exit 78
fi

command -v xcrun >/dev/null 2>&1 || fail "xcrun is required to compile the standalone macOS test driver."

APP="${PRISM_LOGIC_TRANSFER_APP:-$ROOT/build-helper/PrismRoll Logic Transfer.app}"
FIXTURE="${PRISM_QUICK_SAMPLER_FIXTURE:-$ROOT/Tests/fixtures/quick-sampler-bundle/manifest.json}"
TIMEOUT="${PRISM_DOCUMENT_OPEN_TIMEOUT:-24}"
if [[ -d "$FIXTURE" ]]; then FIXTURE="$FIXTURE/manifest.json"; fi
DRIVER_SOURCE="$ROOT/MacHelper/Tests/DocumentOpenLaunchServicesTests.swift"

[[ -d "$APP" ]] || fail "Helper app not found: $APP. Build it first with scripts/build-helper.sh or set PRISM_LOGIC_TRANSFER_APP."
[[ -f "$FIXTURE" ]] || fail "Secure Quick Sampler fixture manifest not found: $FIXTURE"
[[ -f "$DRIVER_SOURCE" ]] || fail "Standalone driver source is missing: $DRIVER_SOURCE"

absolute_existing_path() {
  local input="$1"
  local parent base
  parent="$(/usr/bin/dirname "$input")"
  base="$(/usr/bin/basename "$input")"
  parent="$(cd "$parent" && pwd -P)" || return 1
  printf '%s/%s\n' "$parent" "$base"
}
APP="$(absolute_existing_path "$APP")" || fail "Cannot resolve helper app path."
FIXTURE="$(absolute_existing_path "$FIXTURE")" || fail "Cannot resolve fixture path."

WORK="$(/usr/bin/mktemp -d "${TMPDIR:-/tmp}/prismroll-document-open-driver.XXXXXX")"
cleanup() { /bin/rm -rf "$WORK"; }
trap cleanup EXIT HUP INT TERM

SDK="$(xcrun --sdk macosx --show-sdk-path)"
DRIVER="$WORK/prismroll-document-open-launch-services-tests"
xcrun --sdk macosx swiftc -parse-as-library -swift-version 5 -sdk "$SDK" -framework AppKit \
  "$DRIVER_SOURCE" -o "$DRIVER"

"$DRIVER" --app "$APP" --fixture "$FIXTURE" --timeout "$TIMEOUT"
