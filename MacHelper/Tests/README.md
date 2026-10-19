# MacHelper self-test fixtures

Fixtures are intentionally generated in code by `Sources/SelfTests.swift`; no binary sample audio or user/project data is checked into the repository.

The `--self-test` path covers a valid PCM WAV + format-0 MIDI bundle, a SHA-256 tamper failure, a malformed MIDI end-tick failure, wrong-token transaction abort, cancellation journaling, and the no-automatic-delete invariant. It does **not** request Accessibility permission or instantiate the GUI.
