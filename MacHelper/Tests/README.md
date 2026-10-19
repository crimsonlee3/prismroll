# MacHelper self-test fixtures

The legacy self-test fixtures are intentionally generated in code by `Sources/SelfTests.swift`; they contain no user/project data. The separate native document-open regression below deliberately uses the minimal strict fixture at `Tests/fixtures/quick-sampler-bundle/`, also without user/project data.

The `--self-test` path covers a valid PCM WAV + format-0 MIDI bundle, a SHA-256 tamper failure, a malformed MIDI end-tick failure, wrong-token transaction abort, cancellation journaling, and the no-automatic-delete invariant. It does **not** request Accessibility permission or instantiate the GUI.

## Native Launch Services document-open regression

`DocumentOpenLaunchServicesTests.swift` is compiled separately and run by:

```bash
scripts/build-helper.sh
scripts/test-mac-helper-document-open.sh
```

It uses `NSWorkspace.open(_:withApplicationAt:configuration:completionHandler:)` to open the strict checked-in Quick Sampler fixture on a **cold** helper launch, then a distinct copied fixture while that exact helper process is running. It also sends malformed JSON and requires an in-app recorded rejection while the helper remains alive. This is deliberately not a direct `AppDelegate` unit test.

The default app path is `build-helper/PrismRoll Logic Transfer.app`; set `PRISM_LOGIC_TRANSFER_APP` to test a different built bundle. Set `PRISM_QUICK_SAMPLER_FIXTURE` to an absolute schema-1 fixture manifest when needed. The finite default deadline is 24 seconds (maximum 27 seconds) and a missing GUI session/app is a nonzero error rather than a skipped pass.

The test-only report hook and exact atomic JSON contract are in [DocumentOpenLaunchServicesTests.md](DocumentOpenLaunchServicesTests.md). It neither opens Logic nor requests Accessibility permission, injects clicks, changes a project, or weakens normal transfer/AU validation. The driver only terminates the test-created `NSRunningApplication` PID returned by its cold `createsNewApplicationInstance` launch; it refuses to touch an existing or differently routed app process.
