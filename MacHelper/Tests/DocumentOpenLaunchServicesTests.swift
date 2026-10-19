import AppKit
import Foundation
import Darwin

// Standalone regression driver. It uses NSWorkspace/Launch Services exclusively;
// it never imports helper sources or invokes AppDelegate methods directly.
//
// The helper-only instrumentation contract is:
//   --document-open-test-report <absolute report.json>
// See MacHelper/Tests/DocumentOpenLaunchServicesTests.md. The argument merely
// chooses an atomic report destination and must not change production payload
// validation, AU identity validation, Accessibility, or Logic behavior.

private enum TestFailure: Error, LocalizedError {
    case message(String)
    var errorDescription: String? {
        switch self {
        case .message(let message): return message
        }
    }
}

private func fail(_ message: String) throws -> Never { throw TestFailure.message(message) }
private func stderr(_ message: String) { FileHandle.standardError.write(Data((message + "\n").utf8)) }
private func canonicalURL(_ url: URL) -> URL { url.resolvingSymlinksInPath().standardizedFileURL }

private struct Options {
    let appURL: URL
    let fixtureURL: URL
    let timeout: TimeInterval

    static func parse(_ arguments: [String]) throws -> Options {
        var app: String?
        var fixture: String?
        var timeout = 24.0
        var index = 0
        while index < arguments.count {
            let argument = arguments[index]
            switch argument {
            case "--app", "--fixture", "--timeout":
                guard index + 1 < arguments.count else { try fail("Missing value after \(argument).") }
                let value = arguments[index + 1]
                if argument == "--app" { app = value }
                if argument == "--fixture" { fixture = value }
                if argument == "--timeout" {
                    guard let parsed = Double(value), parsed > 0, parsed <= 27 else {
                        try fail("--timeout must be greater than zero and no more than 27 seconds (the entire test remains below 30 seconds).")
                    }
                    timeout = parsed
                }
                index += 2
            case "--help", "-h":
                print("Usage: DocumentOpenLaunchServicesTests --app /absolute/path/to/PrismRoll\\ Logic\\ Transfer.app --fixture /absolute/path/to/manifest.json [--timeout 24]")
                Darwin.exit(0)
            default:
                try fail("Unknown argument: \(argument)")
            }
        }
        guard let app, let fixture else { try fail("Both --app and --fixture are required.") }
        guard app.hasPrefix("/"), fixture.hasPrefix("/") else { try fail("--app and --fixture must be absolute paths.") }
        return Options(appURL: canonicalURL(URL(fileURLWithPath: app)), fixtureURL: canonicalURL(URL(fileURLWithPath: fixture)), timeout: timeout)
    }
}

private struct ReportedOpen: Decodable {
    let path: String
    let event: String
    let validated: Bool
    let status: String
}

private struct DocumentOpenReport: Decodable {
    let pid: Int32
    let appVersion: String
    let opened: [ReportedOpen]
    let uiReady: Bool
}

private final class LaunchResult {
    private let lock = NSLock()
    private var done = false
    private var application: NSRunningApplication?
    private var error: Error?

    func complete(application: NSRunningApplication?, error: Error?) {
        lock.lock(); defer { lock.unlock() }
        done = true; self.application = application; self.error = error
    }

    func snapshot() -> (Bool, NSRunningApplication?, Error?) {
        lock.lock(); defer { lock.unlock() }
        return (done, application, error)
    }
}

private final class TestOwnedApplication {
    private let expectedAppURL: URL
    private let preexistingPIDs: Set<pid_t>
    private(set) var application: NSRunningApplication?
    private(set) var pid: pid_t?

    init(appURL: URL, bundleIdentifier: String) {
        expectedAppURL = canonicalURL(appURL)
        preexistingPIDs = Set(NSRunningApplication.runningApplications(withBundleIdentifier: bundleIdentifier).map(\.processIdentifier))
    }

    func adoptColdLaunch(_ launched: NSRunningApplication) throws {
        guard launched.bundleURL.map(canonicalURL) == expectedAppURL else {
            try fail("Launch Services returned \(launched.bundleURL?.path ?? "<no bundle>") rather than the requested test app. Refusing to terminate an unverified process.")
        }
        guard launched.processIdentifier > 0 else { try fail("Launch Services returned a GUI app without a valid PID.") }
        guard !preexistingPIDs.contains(launched.processIdentifier) else {
            try fail("Launch Services reused pre-existing PID \(launched.processIdentifier) despite createsNewApplicationInstance=true. Refusing to touch it.")
        }
        application = launched; pid = launched.processIdentifier
    }

    func requireWarmTarget(_ launched: NSRunningApplication) throws {
        guard let pid else { try fail("Internal error: warm launch before cold ownership was established.") }
        guard launched.processIdentifier == pid else {
            try fail("Warm open was routed to PID \(launched.processIdentifier), not test-created PID \(pid). The other process will not be terminated.")
        }
    }

    func terminateOnlyCreatedProcess() {
        guard let application, let pid, application.processIdentifier == pid, !application.isTerminated else { return }
        if !application.terminate() { _ = application.forceTerminate() }
        let deadline = Date().addingTimeInterval(2)
        while !application.isTerminated && Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.05))
        }
    }
}

private func waitUntil(_ timeout: TimeInterval, _ condition: () -> Bool) -> Bool {
    let deadline = Date().addingTimeInterval(timeout)
    while Date() < deadline {
        if condition() { return true }
        RunLoop.current.run(until: min(Date().addingTimeInterval(0.05), deadline))
    }
    return condition()
}

private func validateInputs(_ options: Options) throws -> String {
    var isDirectory = ObjCBool(false)
    guard FileManager.default.fileExists(atPath: options.appURL.path, isDirectory: &isDirectory), isDirectory.boolValue, options.appURL.pathExtension == "app" else {
        try fail("Target GUI app is unavailable: \(options.appURL.path) is not a .app bundle. Build it first or set PRISM_LOGIC_TRANSFER_APP.")
    }
    let executable = options.appURL.appendingPathComponent("Contents/MacOS/PrismRollLogicTransfer")
    guard FileManager.default.isExecutableFile(atPath: executable.path) else {
        try fail("Target GUI app is unavailable: \(executable.path) is missing or not executable.")
    }
    guard FileManager.default.fileExists(atPath: options.fixtureURL.path), !options.fixtureURL.hasDirectoryPath else {
        try fail("Fixture is unavailable: \(options.fixtureURL.path) is not a manifest file.")
    }
    guard let data = try? Data(contentsOf: options.fixtureURL),
          let manifest = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
          manifest["format"] as? String == "prismroll-quick-sampler-transfer",
          manifest["schemaVersion"] as? Int == 1 else {
        try fail("Fixture is not the secure schema-1 Quick Sampler manifest expected by this regression: \(options.fixtureURL.path).")
    }
    guard let identifier = Bundle(url: options.appURL)?.bundleIdentifier, identifier == "im.prismroll.logic-transfer" else {
        try fail("Target GUI app is unavailable or wrong: expected bundle identifier im.prismroll.logic-transfer.")
    }
    return identifier
}

private func openViaLaunchServices(workspace: NSWorkspace, appURL: URL, documentURL: URL, arguments: [String], createsNewInstance: Bool, timeout: TimeInterval) throws -> NSRunningApplication {
    let configuration = NSWorkspace.OpenConfiguration()
    configuration.activates = false
    configuration.addsToRecentItems = false
    configuration.createsNewApplicationInstance = createsNewInstance
    configuration.arguments = arguments

    let result = LaunchResult()
    workspace.open([documentURL], withApplicationAt: appURL, configuration: configuration) { application, error in
        result.complete(application: application, error: error)
    }
    guard waitUntil(timeout, { result.snapshot().0 }) else {
        try fail("Launch Services did not complete the \(createsNewInstance ? "cold" : "warm") request in \(String(format: "%.1f", timeout)) seconds. A GUI application session may be unavailable on this runner.")
    }
    let snapshot = result.snapshot()
    if let error = snapshot.2 { try fail("Launch Services rejected the \(createsNewInstance ? "cold" : "warm") request: \(error.localizedDescription)") }
    guard let application = snapshot.1 else {
        try fail("Launch Services completed without an NSRunningApplication. A GUI application session may be unavailable on this runner.")
    }
    return application
}

private func loadReport(_ reportURL: URL) throws -> DocumentOpenReport? {
    guard FileManager.default.fileExists(atPath: reportURL.path) else { return nil }
    do { return try JSONDecoder().decode(DocumentOpenReport.self, from: Data(contentsOf: reportURL)) }
    catch { throw TestFailure.message("Malformed atomic document-open report \(reportURL.path): \(error.localizedDescription)") }
}

private func reportProblem(_ report: DocumentOpenReport, expectedPaths: [URL], expectedValidation: [Bool], processID: pid_t) -> String? {
    guard report.pid == processID else { return "report PID \(report.pid) does not match test-created PID \(processID)" }
    guard !report.appVersion.isEmpty else { return "report appVersion is empty" }
    guard report.uiReady else { return "report says uiReady=false after a fully processed event" }
    guard report.opened.count == expectedPaths.count else { return "report has \(report.opened.count) open record(s), expected \(expectedPaths.count)" }
    for index in report.opened.indices {
        let entry = report.opened[index]
        guard canonicalURL(URL(fileURLWithPath: entry.path)) == expectedPaths[index] else {
            return "opened[\(index)].path is \(entry.path), expected \(expectedPaths[index].path)"
        }
        guard entry.event == "openURLs" || entry.event == "openFiles" || entry.event == "openFile" else {
            return "opened[\(index)].event is \(entry.event), not an AppDelegate Launch Services callback"
        }
        guard entry.validated == expectedValidation[index] else {
            return "opened[\(index)].validated is \(entry.validated), expected \(expectedValidation[index])"
        }
        guard !entry.status.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return "opened[\(index)].status is empty"
        }
    }
    return nil
}

private func waitForReport(_ reportURL: URL, expectedPaths: [URL], expectedValidation: [Bool], processID: pid_t, timeout: TimeInterval) throws {
    var lastProblem = "report has not been written"
    let passed = waitUntil(timeout) {
        do {
            guard let report = try loadReport(reportURL) else { return false }
            if let problem = reportProblem(report, expectedPaths: expectedPaths, expectedValidation: expectedValidation, processID: processID) {
                lastProblem = problem; return false
            }
            return true
        } catch { lastProblem = error.localizedDescription; return false }
    }
    guard passed else { try fail("Timed out waiting for \(expectedPaths.count) processed document event(s): \(lastProblem). This is a real GUI/Launch Services failure, not a skipped test.") }
}

private func prepareWarmFixture(from fixtureURL: URL, into root: URL) throws -> URL {
    let sourceBundle = fixtureURL.deletingLastPathComponent()
    let copiedBundle = root.appendingPathComponent("warm-secure-fixture", isDirectory: true)
    try FileManager.default.copyItem(at: sourceBundle, to: copiedBundle)
    let copiedManifest = copiedBundle.appendingPathComponent(fixtureURL.lastPathComponent)
    guard FileManager.default.fileExists(atPath: copiedManifest.path) else { try fail("Could not copy the secure fixture manifest for the warm-open case.") }
    return canonicalURL(copiedManifest)
}

private func run() throws {
    let options = try Options.parse(Array(CommandLine.arguments.dropFirst()))
    let bundleIdentifier = try validateInputs(options)
    let testRoot = URL(fileURLWithPath: NSTemporaryDirectory(), isDirectory: true).appendingPathComponent("prismroll-document-open-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: testRoot, withIntermediateDirectories: false)
    let reportURL = testRoot.appendingPathComponent("document-open-report.json")
    let warmFixture = try prepareWarmFixture(from: options.fixtureURL, into: testRoot)
    let rejectedFixture = testRoot.appendingPathComponent("invalid-manifest.json")
    try Data("{ invalid json intentionally used by document-open regression".utf8).write(to: rejectedFixture, options: .atomic)

    var passed = false
    defer {
        if passed { try? FileManager.default.removeItem(at: testRoot) }
        else { stderr("Document-open diagnostics retained: \(testRoot.path)") }
    }

    let testApp = TestOwnedApplication(appURL: options.appURL, bundleIdentifier: bundleIdentifier)
    defer { testApp.terminateOnlyCreatedProcess() }
    let perStage = options.timeout / 3.0
    let workspace = NSWorkspace.shared

    let coldApplication = try openViaLaunchServices(workspace: workspace, appURL: options.appURL, documentURL: options.fixtureURL, arguments: ["--document-open-test-report", reportURL.path], createsNewInstance: true, timeout: perStage)
    try testApp.adoptColdLaunch(coldApplication)
    guard let processID = testApp.pid else { try fail("Internal error: no PID after cold launch.") }
    try waitForReport(reportURL, expectedPaths: [options.fixtureURL], expectedValidation: [true], processID: processID, timeout: perStage)

    let warmApplication = try openViaLaunchServices(workspace: workspace, appURL: options.appURL, documentURL: warmFixture, arguments: [], createsNewInstance: false, timeout: perStage)
    try testApp.requireWarmTarget(warmApplication)
    try waitForReport(reportURL, expectedPaths: [options.fixtureURL, warmFixture], expectedValidation: [true, true], processID: processID, timeout: perStage)

    let rejectedApplication = try openViaLaunchServices(workspace: workspace, appURL: options.appURL, documentURL: rejectedFixture, arguments: [], createsNewInstance: false, timeout: perStage)
    try testApp.requireWarmTarget(rejectedApplication)
    try waitForReport(reportURL, expectedPaths: [options.fixtureURL, warmFixture, canonicalURL(rejectedFixture)], expectedValidation: [true, true, false], processID: processID, timeout: perStage)
    guard let runningApplication = testApp.application, !runningApplication.isTerminated else {
        try fail("The test-created helper exited after recording the rejected local document instead of remaining available for its in-app validation error.")
    }

    passed = true
    print("PASS: Launch Services delivered accepted cold/warm secure manifests and a recorded rejected manifest to test-created helper PID \(processID).")
}

@main
private enum DocumentOpenLaunchServicesTests {
    static func main() {
        do { try run() }
        catch { stderr("FAIL: \(error.localizedDescription)"); Darwin.exit(1) }
    }
}
