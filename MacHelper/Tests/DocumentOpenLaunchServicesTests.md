# Native Launch Services document-opening regression

## Agreed test-only helper hook

The built helper accepts exactly:

```text
--document-open-test-report <absolute report.json>
```

The argument is **test instrumentation only**. It supplies a report destination; it must never be read from a transfer payload and must not change document validation, AU installed-identity checks, drag materialization, Logic behavior, Accessibility/TCC behavior, or any project operation.

After every fully processed **local** document delegate event, the helper atomically replaces the report at the supplied path:

```json
{
  "pid": 12345,
  "appVersion": "0.1.11",
  "opened": [
    {
      "path": "/absolute/path/to/manifest.json",
      "event": "openURLs",
      "validated": true,
      "status": "..."
    }
  ],
  "uiReady": true
}
```

`event` is the AppDelegate callback origin (`openURLs`, `openFiles`, or `openFile`; never `commandline` in this regression). `opened` is retained for the lifetime of the test-created process, so the driver can require two accepted records for two real Launch Services opens. A rejected local document is recorded with `validated: false` and a non-empty status while the helper remains alive.

The handler may be called before `applicationDidFinishLaunching`; the helper queues URLs until UI setup is complete, validates normally, then writes the completed result. It must reply success to an app-open request it handled even when payload validation fails, so macOS does not show a generic document/URL alert instead of the helper's in-app validator error.

## Scope of the driver

`DocumentOpenLaunchServicesTests.swift` is a separately compiled Swift executable. It invokes `NSWorkspace.open(_:withApplicationAt:configuration:completionHandler:)`; it does **not** import helper sources, invoke an AppDelegate method directly, launch Logic, request Accessibility permission, or inject clicks.

The driver passes the report argument only on a cold launch made with `createsNewApplicationInstance = true`, records the returned PID, and then opens a second, distinct copied manifest through Launch Services while that exact process is running. It verifies the atomically updated report is from the test-created PID and that both records validated. It also opens a deliberately invalid JSON file and requires a recorded rejection without killing the helper. Its total deadline is capped at 30 seconds and it terminates only the exact `NSRunningApplication` object returned for the new cold-launch PID; it refuses to terminate a pre-existing or differently routed application.

The shell entry point is `scripts/test-mac-helper-document-open.sh`. It defaults to `build-helper/PrismRoll Logic Transfer.app` and `Tests/fixtures/quick-sampler-bundle/manifest.json`, with `PRISM_LOGIC_TRANSFER_APP` and `PRISM_QUICK_SAMPLER_FIXTURE` overrides. A missing GUI app/session is a concrete nonzero failure, never a skip/pass.
