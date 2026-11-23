# Team truemidi-life — the TrueMIDI engine is never started, so the whole dock is dead

Traven: "TrueMIDI doesn't work — the engine's not running, you can't click Choose audio, you can't drag and
drop audio, you can't press Record. So many things are still turned off. Why have we not audited what's turned
off and got it all connected?"

## The facts (checked on this Mac, 2026-11-23)
- The engine **is installed**: `~/Library/Application Support/TrueMIDI/engine` with `run.sh`, `stop_engine.sh`,
  `requirements.txt`, `truemidi_engine/`.
- It is **not running**: `curl 127.0.0.1:8765/health` → connection refused.
- The dock disables Choose audio / Record / drop when `health` fails. So the controls are not broken — **nothing
  ever starts the engine**, and the disabled state explains itself only in a hover.

## What to build (one commit each)
1. **Lifecycle**: a "Start engine" button in the dock's header when the health check fails, which launches the
   installed `run.sh` as a child process (no shell quoting games, no Terminal, no admin), polls `/health` with a
   spinner, and reports the real reason on failure (missing Python, missing deps, port busy, took too long) —
   the actual stderr line, not "engine not running". Also stop the engine from the dock, and refuse to start a
   second one.
2. **Never a dead end**: with the engine down, **Choose audio… and drag-and-drop still work** — they queue the
   file and say "engine starting / click Start engine"; Record likewise offers Start engine. Nothing that the
   user can reasonably do is disabled because a background service is asleep.
3. **Persistence**: if the user started the engine once, start it automatically on next launch (a preference,
   default on), and clean up on quit.
4. Tests: launching is exercised through an injected fake command (unit test of the state machine: down →
   starting → up → down, and the failure message path), the queue-when-down path, and the disabled states that
   remain (with reasons).
Screenshots: the dock in three states (engine down, starting, ready) in Dark and Light.
