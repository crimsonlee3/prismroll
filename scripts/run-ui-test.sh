#!/bin/bash
set -euo pipefail
# JUCE native dialogs require window-manager atoms in addition to an X server.
if command -v openbox >/dev/null 2>&1; then
  openbox >/dev/null 2>&1 &
  WINDOW_MANAGER_PID=$!
  trap 'kill "$WINDOW_MANAGER_PID" 2>/dev/null || true' EXIT
  sleep 0.4
fi
"$@"
