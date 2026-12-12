#!/bin/sh
# S1 Share Packager launcher: runs the packager with macOS's own perl (no install needed; Apple silicon + Intel).
DIR="$(cd "$(dirname "$0")/../Resources" && pwd)"
if [ ! -x /usr/bin/perl ]; then
  /usr/bin/osascript -e 'display dialog "This Mac has no /usr/bin/perl, which S1 Share Packager needs." buttons {"OK"} with title "S1 Share Packager"'
  exit 1
fi
exec /usr/bin/perl "$DIR/s1share.pl" "$@"
