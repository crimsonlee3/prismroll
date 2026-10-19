# Count-in phase synchronization — user report 2026-10-19 11:29 JST

The user reports that the count-in sometimes does not line up with Logic's audible metronome after Record is armed and Logic Play is pressed. After several attempts it eventually aligned. This is an intermittent live-host failure, NOT a resolved feature merely because the counter runs or one take worked.

The current selector represents **4 or 8 beats** (internally one/two bars in 4/4), not four/eight bars. The user described both as bars in speech; keep units clear and verify meter-dependent behavior rather than silently implementing a 16/32-beat pre-count.

## Required behavior

With the DAW metronome enabled, PrismRoll's count clicks must align with the same musical beat phase on EVERY start, restart and arm-while-playing case. The first recorded note should be captured on the advertised downbeat without an extra block/beat pause. A successful retry does not close this bug.

## Investigation and tests

Inspect `PrismProcessor::processBlock` in `Source/PluginProcessor.cpp`: host PPQ/sample-clock acquisition, play-state edges, `recordingElapsedBeats`, `recordingCountInTarget`, internal click scheduling, pattern offset, loop locator cache and stop/reset paths. Distinguish PPQ phase from elapsed callback frame counting. Compare actual audible clicks, not just a GUI countdown value. Account for supported latency metadata and do not claim a plug-in can eliminate hardware latency or control Logic's transport globally.

Test from exact bar starts, mid-beat starts, nonzero project bars, negative/near-zero PPQ, tempo changes, supported non-4/4 meters, sample rates/buffer sizes, declared cycle wraps, seek/stop/restart and arming while Logic is already playing. Use fake-playhead regressions AND a real Logic capture with both clicks audible. Ensure the click is audio only: no metronome notes should enter the recorder or destination MIDI export.

Potential cause hypotheses (not confirmed fixes): count origin anchored only to local elapsed samples rather than host beat phase; incomplete state reset; stale AU host timing; source/destination/plugin latency mismatch. Do not implement a retry workaround or weaken the existing loop/count-in regressions.
