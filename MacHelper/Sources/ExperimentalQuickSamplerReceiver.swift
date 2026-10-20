import Foundation
import AppKit
import ApplicationServices
import CryptoKit

/// **Experimental and untested on a live host.** This receiver is intentionally
/// restricted to the captured English Logic Pro 11.0.1 surface and an Untitled
/// blank test project. It is not an approved receiver profile and it makes no
/// universal-Logic compatibility claim.
///
/// Call `run` only from the helper's explicit "Experimental Create" button
/// action. The receiver does not install listeners, timers, or unattended work.
enum ExperimentalTransferState: String {
    case completed
    case dispatchedAwaitingHostVerification
    case partialNewTrackOnly
    case partialSampleImported
    case failedBeforeMutation
}

struct ExperimentalTransferResult {
    let state: ExperimentalTransferState
    let completedStages: [String]
    let diagnostics: [String]
    let createdTrackName: String?
    let sampleDragOperation: NSDragOperation?
    let midiDragOperation: NSDragOperation?
}

/// A failure always carries the stage reached. In particular, creation is never
/// rolled back: the only intentionally persistent partial effect is the fresh
/// track which the user can inspect or remove themselves.
struct ExperimentalTransferFailure: LocalizedError {
    let result: ExperimentalTransferResult
    let message: String

    var errorDescription: String? {
        "Experimental Logic transfer stopped at \(result.completedStages.last ?? "preflight"): \(message)"
    }
}

final class ExperimentalQuickSamplerReceiver {
    private static var liveRuns: [UUID: ExperimentalQuickSamplerReceiver] = [:]
    private var activeTransaction: ExperimentalRun?

    /// Pure captured-shape checks. They never attach to Logic, post an AX action,
    /// or treat a fixture as host proof.
    static func runStaticSelfTests() throws {
        try ExperimentalCapturedShapeSelfTest.run()
        try QuickSamplerVisualControls.runStaticSelfTests()
        try TrackCreate014SelfTests.run()
        try InspectorInstrument015SelfTests.run()
        try InspectorMenu015SelfTests.run()
    }

    /// Required public integration point. It uses the existing durable-payload
    /// materializer rather than exporting a second sample/MIDI bundle.
    func run(plan: ValidatedTransferPlanV2,
             presenting: NSWindow,
             completion: @escaping (Result<ExperimentalTransferResult, Error>) -> Void) {
        do {
            try Self.runStaticSelfTests()
            let payload = try TransferDragPayload.materialize(from: plan)
            run(plan: plan, payload: payload, presenting: presenting, completion: completion)
        } catch {
            completion(.failure(ExperimentalTransferFailure(
                result: ExperimentalTransferResult(state: .failedBeforeMutation, completedStages: ["durable payload"],
                                                   diagnostics: [], createdTrackName: nil,
                                                   sampleDragOperation: nil, midiDragOperation: nil),
                message: "Could not materialize the shared validated drag payload: \(error.localizedDescription)")))
        }
    }

    /// Parent UI may call this overload with the exact `TransferDragPayload`
    /// already configured for the two guided tiles, ensuring both paths use the
    /// same validated durable asset URLs.
    func run(plan: ValidatedTransferPlanV2,
             payload: TransferDragPayload,
             presenting: NSWindow,
             completion: @escaping (Result<ExperimentalTransferResult, Error>) -> Void) {
        dispatchPrecondition(condition: .onQueue(.main))
        do {
            try Self.runStaticSelfTests()
        } catch {
            completion(.failure(ExperimentalTransferFailure(
                result: ExperimentalTransferResult(state: .failedBeforeMutation, completedStages: ["static captured-shape self-test"],
                                                   diagnostics: [], createdTrackName: nil, sampleDragOperation: nil, midiDragOperation: nil),
                message: "Experimental receiver static control self-test failed: \(error.localizedDescription)")))
            return
        }
        guard NSApp.isActive, presenting.isKeyWindow else {
            completion(.failure(ExperimentalTransferFailure(
                result: ExperimentalTransferResult(state: .failedBeforeMutation, completedStages: ["explicit-action foreground gate"],
                                                   diagnostics: [], createdTrackName: nil, sampleDragOperation: nil, midiDragOperation: nil),
                message: "Experimental Create must be invoked while the helper’s presenting window is foreground and key; no Logic operation was started.")))
            return
        }
        let runID = UUID()
        Self.liveRuns[runID] = self // Retain through both asynchronous AppKit drags.
        let transaction = ExperimentalRun(plan: plan, payload: payload, presenting: presenting) { [weak self] result in
            completion(result)
            self?.activeTransaction = nil
            Self.liveRuns.removeValue(forKey: runID)
        }
        activeTransaction = transaction
        transaction.start()
    }
}

private final class ExperimentalRun {
    private let plan: ValidatedTransferPlanV2
    private let payload: TransferDragPayload
    private weak var presenting: NSWindow?
    private let completed: (Result<ExperimentalTransferResult, Error>) -> Void
    private var runtime: ExperimentalAXRuntime?
    private var preTracks: [ExperimentalTrackHeader] = []
    private var newTrack: ExperimentalTrackHeader?
    private var createdTrackName: String?
    private var stages: [String] = []
    private var diagnostics: [String] = []
    private var sampleOperation: NSDragOperation?
    private var midiOperation: NSDragOperation?
    private var activeDrop: NativeFileDrop?
    private var didFinish = false
    private var didRequestCreate = false
    private var pendingMIDIDrop: ExperimentalMIDIDropTarget?
    private let createAttempt = ExperimentalTrackCreateAttempt()

    init(plan: ValidatedTransferPlanV2, payload: TransferDragPayload,
         presenting: NSWindow, completed: @escaping (Result<ExperimentalTransferResult, Error>) -> Void) {
        self.plan = plan
        self.payload = payload
        self.presenting = presenting
        self.completed = completed
    }

    func start() {
        dispatchPrecondition(condition: .onQueue(.main))
        do {
            try validateInput()
            guard ExperimentalAXRuntime.accessibilityIsTrusted(requestPrompt: true) else {
                throw ExperimentalStageError("Accessibility permission is required before the experimental receiver can inspect Logic.")
            }
            guard let logic = NSWorkspace.shared.runningApplications.first(where: { $0.bundleIdentifier == "com.apple.logic10" }) else {
                throw ExperimentalStageError("Logic Pro is not running.")
            }
            guard let version = Bundle(url: logic.bundleURL ?? URL(fileURLWithPath: "/Applications/Logic Pro.app"))?
                .object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
                version == "11.0.1" else {
                throw ExperimentalStageError("This experimental receiver accepts only the captured English Logic Pro 11.0.1 surface.")
            }
            let logicBundle = Bundle(url: logic.bundleURL ?? URL(fileURLWithPath: "/Applications/Logic Pro.app"))
            let englishLogic = Bundle.preferredLocalizations(from: logicBundle?.localizations ?? [],
                                                               forPreferences: Locale.preferredLanguages).first?.lowercased().hasPrefix("en") == true
            guard Locale.preferredLanguages.first?.lowercased().hasPrefix("en") == true, englishLogic else {
                throw ExperimentalStageError("This experimental receiver accepts only an English macOS and English Logic UI.")
            }
            let runtime = try ExperimentalAXRuntime(processID: logic.processIdentifier)
            self.runtime = runtime
            try runtime.activateAndRequireForeground()
            try runtime.requireUntitledTracksWindow()
            try runtime.requireTransportStoppedAtBarOne()
            preTracks = try runtime.trackHeaders()
            guard preTracks.count <= 1 else {
                throw ExperimentalStageError("Refusing this experiment because the Untitled test project exposes \(preTracks.count) existing track headers; start with a blank project.")
            }
            stages.append("preflight")
            diagnostics.append("Experimental gate accepted only an Untitled English Logic Pro 11.0.1 Tracks window with a stopped bar-1 transport.")
            diagnostics.append("Inactive glide-time settings do not block plain notes. Source Rack gain/pan are not applied by this baseline receiver; matching-track structure and sample root/mode are the experiment, not exact mixer-level parity.")
            createTrack()
        } catch {
            fail(error, state: .failedBeforeMutation)
        }
    }

    private func validateInput() throws {
        guard plan.plan.unsupportedFeatures.isEmpty, payload.unsupportedFeatures.isEmpty, payload.isDragEnabled else {
            let blockers = Array(Set(plan.plan.unsupportedFeatures + payload.unsupportedFeatures)).sorted().joined(separator: ", ")
            throw ExperimentalStageError("Unsupported source features are not silently approximated: \(blockers.isEmpty ? payload.dragDisabledReason : blockers).")
        }
        guard payload.schemaVersion == 2 else {
            throw ExperimentalStageError("The experimental path requires a schema-2 durable payload.")
        }
        // `TransferDragPayload` has intentionally narrow public fields. Re-open
        // its durable V2 manifest instead of accepting same-basename URLs, then
        // compare the signed-by-validation token and every fixed asset hash to
        // the source plan before either URL can be dragged.
        let staged = try QuickSamplerPlanValidatorV2().load(directoryOrManifest: payload.bundleRoot)
        guard staged.plan.token == plan.plan.token,
              staged.plan.files == plan.plan.files,
              staged.sampleURL.standardizedFileURL == payload.sampleURL.standardizedFileURL,
              staged.midiURL.standardizedFileURL == payload.midiURL.standardizedFileURL else {
            throw ExperimentalStageError("The durable drag payload token, asset checksums, or exact validated URLs do not match the selected schema-2 plan.")
        }
        guard (0...127).contains(payload.rootKey), !payload.channelName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw ExperimentalStageError("The validated payload does not contain a usable MIDI root key and non-empty channel name.")
        }
        let source = plan.plan.source
        guard !source.cutItself, source.nativeSlideNoteCount == 0, source.portamentoNoteCount == 0,
              source.noteExpressionCount == 0 else {
            throw ExperimentalStageError("Native slides, portamento, note expression, Cut Itself, or other unsupported playback semantics are blocked in this experiment.")
        }
        _ = try payload.verifiedFileURL(for: .sample)
        _ = try payload.verifiedFileURL(for: .midi)
    }

    private func createTrack() {
        guard let runtime else { fail(ExperimentalStageError("Internal AX runtime was lost."), state: .failedBeforeMutation); return }
        do {
            try runtime.openTrackMenuItem(named: "New Tracks…")
            let sheet = try runtime.waitForNewTracksSheet(timeout: 2.5)
            try runtime.configureNewSoftwareInstrument(in: sheet)
            let acknowledgement = try runtime.requestCreateOnce(in: sheet, attempt: createAttempt) {
                self.didRequestCreate = true
                self.stages.append("new software instrument track requested")
            }
            diagnostics.append(acknowledgement.diagnostic)
            waitForFreshTrack()
        } catch {
            fail(error, state: didRequestCreate ? .partialNewTrackOnly : .failedBeforeMutation)
        }
    }

    private func waitForFreshTrack() {
        guard let runtime else {
            fail(ExperimentalStageError("Internal AX runtime was lost."), state: didRequestCreate ? .partialNewTrackOnly : .failedBeforeMutation)
            return
        }
        do {
            let only = try runtime.waitForFreshCreatedTrack(before: preTracks)
            newTrack = only
            try runtime.rename(header: only, to: payload.channelName)
            createdTrackName = payload.channelName
            stages.append("fresh track verified and named")
            diagnostics.append("Pre/post AX track-header snapshots preserved \(preTracks.count) existing headers and identified exactly one new selected header.")
            try runtime.selectQuickSamplerSingleSampleStereo(forSelectedTrackNamed: payload.channelName)
            stages.append("Quick Sampler (Single Sample) instrument menu selected Stereo")
            waitForQuickSamplerWindow()
        } catch {
            // The Create action has happened. Never delete it on failure.
            fail(error, state: .partialNewTrackOnly)
        }
    }

    private func waitForQuickSamplerWindow() {
        guard let runtime else { fail(ExperimentalStageError("Internal AX runtime was lost."), state: .partialNewTrackOnly); return }
        do {
            let destination = try runtime.waitForWaveformDestination(timeout: 4.0)
            stages.append("Quick Sampler waveform destination verified")
            dragSample(to: destination)
        } catch {
            fail(error, state: .partialNewTrackOnly)
        }
    }

    private func dragSample(to destination: CGPoint) {
        guard let runtime, let presenting else { fail(ExperimentalStageError("The helper window or Logic AX runtime disappeared."), state: .partialNewTrackOnly); return }
        do {
            let file = try payload.verifiedFileURL(for: .sample)
            let drop = NativeFileDrop(presenting: presenting, targetProcessID: runtime.processID)
            activeDrop = drop
            drop.begin(fileURL: file, destination: destination) { [weak self] result in
                guard let self else { return }
                self.activeDrop = nil
                switch result {
                case .failure(let error): self.fail(error, state: .partialNewTrackOnly)
                case .success(let operation):
                    self.sampleOperation = operation
                    self.stages.append("sample native file drag reported \(operation.rawValue)")
                    self.afterSampleImport()
                }
            }
        } catch {
            fail(error, state: .partialNewTrackOnly)
        }
    }

    private func afterSampleImport() {
        guard let runtime else { fail(ExperimentalStageError("Internal AX runtime was lost."), state: .partialNewTrackOnly); return }
        var sampleVerified = false
        do {
            let sample = try payload.verifiedFileURL(for: .sample)
            try runtime.waitForLoadedSample(filename: sample.lastPathComponent, timeout: 4.0)
            sampleVerified = true
            stages.append("sample filename visibly verified in Quick Sampler")
            diagnostics.append("actualSampleNameObserved=\(sample.lastPathComponent)")
            try runtime.setRootKeyAndMode(rootKey: payload.rootKey, mode: payload.playbackMode)
            stages.append("root key and Quick Sampler mode visually read back")
            try QuickSamplerVisualControls(processID: runtime.processID).dismissCreatedSamplerEditor()
            stages.append("new sampler editor dismissed; Tracks window focus verified")
            let target = try runtime.midiTimelineDestination(for: newTrack, expectedTrackName: createdTrackName,
                                                              expectedRegionName: payload.midiURL.deletingPathExtension().lastPathComponent)
            pendingMIDIDrop = target
            dragMIDI(to: target.point)
        } catch {
            fail(error, state: sampleVerified ? .partialSampleImported : .partialNewTrackOnly)
        }
    }

    private func dragMIDI(to destination: CGPoint) {
        guard let runtime, let presenting else { fail(ExperimentalStageError("The helper window or Logic AX runtime disappeared."), state: .partialSampleImported); return }
        do {
            // The transport check is repeated directly before the MIDI drop. This
            // avoids placing a region at an unknown playhead after the sample drag.
            try runtime.requireTransportStoppedAtBarOne()
            let file = try payload.verifiedFileURL(for: .midi)
            let drop = NativeFileDrop(presenting: presenting, targetProcessID: runtime.processID)
            activeDrop = drop
            drop.begin(fileURL: file, destination: destination) { [weak self] result in
                guard let self else { return }
                self.activeDrop = nil
                switch result {
                case .failure(let error): self.fail(error, state: .partialSampleImported)
                case .success(let operation):
                    self.midiOperation = operation
                    self.stages.append("MIDI native file drag reported \(operation.rawValue)")
                    self.finishMIDIDispatch()
                }
            }
        } catch {
            fail(error, state: .partialSampleImported)
        }
    }

    private func finishMIDIDispatch() {
        guard let runtime, let target = pendingMIDIDrop else {
            dispatchedAwaitingHostVerification("No retained fresh-lane verification target remained after the native MIDI drag.")
            return
        }
        do {
            if try runtime.waitForFreshMIDIRegion(target, timeout: 3.0) {
                stages.append("fresh MIDI lane region name and bar-1 position verified")
                diagnostics.append("freshLaneAXRegionValidated name=\(target.expectedRegionName) laneOriginX=\(Int(target.laneOriginX.rounded()))")
                dispatchedAwaitingHostVerification("Native MIDI drag and fresh-lane AX evidence were observed, but NSDragOperation.copy is dispatch evidence rather than final host import proof.")
            } else {
                dispatchedAwaitingHostVerification("Native MIDI drag completed, but Logic did not expose a fresh AXRegion with the expected name and bar-1 position before the bounded verification deadline.")
            }
        } catch {
            dispatchedAwaitingHostVerification("Native MIDI drag completed, but post-drop host verification could not run: \(error.localizedDescription)")
        }
    }

    private func dispatchedAwaitingHostVerification(_ diagnostic: String) {
        diagnostics.append(diagnostic)
        finish(.success(ExperimentalTransferResult(state: .dispatchedAwaitingHostVerification, completedStages: stages,
                                                    diagnostics: diagnostics, createdTrackName: createdTrackName,
                                                    sampleDragOperation: sampleOperation, midiDragOperation: midiOperation)))
    }

    private func fail(_ error: Error, state: ExperimentalTransferState) {
        diagnostics.append("failureStage=\(stages.last ?? "preflight") reason=\(error.localizedDescription)")
        let result = ExperimentalTransferResult(state: state, completedStages: stages, diagnostics: diagnostics,
                                                createdTrackName: createdTrackName, sampleDragOperation: sampleOperation,
                                                midiDragOperation: midiOperation)
        finish(.failure(ExperimentalTransferFailure(result: result, message: error.localizedDescription)))
    }

    private func finish(_ result: Result<ExperimentalTransferResult, Error>) {
        guard !didFinish else { return }
        didFinish = true
        activeDrop = nil
        completed(result)
    }
}

/// Shared only by the opt-in experimental receivers. It deliberately carries a
/// user-visible bounded-stage failure rather than an AX error code that a caller
/// could use to retry against an arbitrary target.
struct ExperimentalStageError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

/// Immutable AX identity for a captured Logic track header. It is shared with
/// the AU receiver so its later operations can remain constrained to the one
/// header added during this run.
struct ExperimentalTrackHeader: Equatable {
    let element: AXUIElement
    /// The AX object, not a mutable display label, is the track identity. The
    /// hash is retained for diagnostics/bounded set membership; equality still
    /// uses CFEqual so a hash collision can never retarget a track.
    let elementHash: CFHashCode
    let trackNumber: Int
    let currentName: String
    let frame: CGRect

    init(element: AXUIElement, trackNumber: Int, currentName: String, frame: CGRect) {
        self.element = element
        self.elementHash = CFHash(element)
        self.trackNumber = trackNumber
        self.currentName = currentName
        self.frame = frame
    }

    static func == (lhs: ExperimentalTrackHeader, rhs: ExperimentalTrackHeader) -> Bool {
        lhs.elementHash == rhs.elementHash && CFEqual(lhs.element, rhs.element)
    }
}

/// Bounded, fresh-lane destination retained only while an explicit native MIDI
/// drag is in progress. The AU receiver may reuse this same proof mechanism.
struct ExperimentalMIDIDropTarget {
    let point: CGPoint
    let header: ExperimentalTrackHeader
    let expectedRegionName: String
    let laneOriginX: CGFloat
    let preDropRegionHashes: Set<CFHashCode>
}

/// Minimal AX snapshot shared by the two opt-in experimental receivers.
struct ExperimentalAXNode {
    let element: AXUIElement
    let role: String
    let title: String?
    /// Names intentionally mirror `AXDiagnosticNode`: captures serialize the
    /// native AXDescription and AXValue attributes as these separate shapes.
    let elementDescription: String?
    let textValue: String?
    let numericValue: Double?
    let identifier: String?
    let actions: Set<String>
    let valueIsSettable: Bool
    let frame: CGRect?
}

private enum ExperimentalCapturedTrackDescription {
    /// Captured header/lane descriptions are exactly `Track 1 “Inst 1”`.
    /// A track number plus the curly-quoted name is required; generic labels
    /// and dictionary/debug descriptions cannot enter the receiver path.
    private static let expression = try! NSRegularExpression(pattern: "^Track\\s+([1-9][0-9]*)\\s+“(.+)”$")

    static func parse(_ description: String?) -> (number: Int, name: String)? {
        guard let description else { return nil }
        let range = NSRange(description.startIndex..., in: description)
        guard let match = expression.firstMatch(in: description, range: range),
              let numberRange = Range(match.range(at: 1), in: description),
              let nameRange = Range(match.range(at: 2), in: description),
              let number = Int(description[numberRange]), !description[nameRange].isEmpty else { return nil }
        return (number, String(description[nameRange]))
    }
}

/// Pure fixtures from the supplied Logic 11.0.1 English read-only capture.
/// They validate selector meanings only; they never construct/inspect an AX
/// element, never manufacture host proof, and never permit a transfer.
private enum ExperimentalCapturedShapeSelfTest {
    private struct Snapshot {
        let role: String
        let title: String?
        let elementDescription: String?
        let numericValue: Double?
        let textValue: String?
        let actions: Set<String>
        let valueIsSettable: Bool
    }

    static func run() throws {
        let play = Snapshot(role: "AXCheckBox", title: "Play", elementDescription: "Play", numericValue: 0,
                            textValue: nil, actions: ["AXPress", "AXShowMenu"], valueIsSettable: false)
        let stop = Snapshot(role: "AXButton", title: "Stop", elementDescription: "Stop", numericValue: 0,
                            textValue: nil, actions: ["AXPress", "AXShowMenu"], valueIsSettable: false)
        guard isStopped(play: play, stop: stop) else { throw failure("Captured stopped transport shape was not accepted") }
        guard !isStopped(play: Snapshot(role: "AXCheckBox", title: "Play", elementDescription: "Play", numericValue: 1,
                                        textValue: nil, actions: ["AXPress"], valueIsSettable: false), stop: stop) else {
            throw failure("Playing checkbox value was accepted as stopped")
        }

        let position = [
            Snapshot(role: "AXSlider", title: nil, elementDescription: "bar", numericValue: 1, textValue: nil, actions: ["AXIncrement"], valueIsSettable: true),
            Snapshot(role: "AXSlider", title: nil, elementDescription: "beat", numericValue: 1, textValue: nil, actions: ["AXIncrement"], valueIsSettable: true),
            Snapshot(role: "AXSlider", title: nil, elementDescription: "division", numericValue: 1, textValue: nil, actions: ["AXIncrement"], valueIsSettable: true),
            Snapshot(role: "AXSlider", title: nil, elementDescription: "tick", numericValue: 1, textValue: nil, actions: ["AXIncrement"], valueIsSettable: true)
        ]
        guard hasCapturedBarOnePosition(position) else { throw failure("Captured bar/beat/division/tick position was not recognized") }

        let header = Snapshot(role: "AXLayoutItem", title: nil, elementDescription: "Track 1 “Inst 1”", numericValue: nil,
                              textValue: nil, actions: ["AXShowMenu"], valueIsSettable: false)
        let lane = Snapshot(role: "AXLayoutArea", title: nil, elementDescription: "Track 1 “Inst 1”", numericValue: 0,
                            textValue: nil, actions: ["AXShowMenu"], valueIsSettable: false)
        let inspectorName = Snapshot(role: "AXTextField", title: nil, elementDescription: nil, numericValue: nil,
                                     textValue: "Inst 1", actions: ["AXShowMenu", "AXConfirm"], valueIsSettable: true)
        let headerName = Snapshot(role: "AXTextField", title: nil, elementDescription: "Inst 1", numericValue: 0,
                                  textValue: nil, actions: ["AXPress"], valueIsSettable: false)
        guard header.role == "AXLayoutItem", header.actions.contains("AXShowMenu"),
              ExperimentalCapturedTrackDescription.parse(header.elementDescription)?.number == 1,
              lane.role == "AXLayoutArea", lane.numericValue == 0,
              inspectorName.role == "AXTextField", inspectorName.textValue == "Inst 1",
              inspectorName.valueIsSettable, inspectorName.actions.contains("AXConfirm"),
              headerName.elementDescription == "Inst 1", !headerName.valueIsSettable else {
            throw failure("Captured header/lane/Inspector shapes no longer match the receiver contract")
        }
    }

    private static func isStopped(play: Snapshot, stop: Snapshot) -> Bool {
        play.role == "AXCheckBox" && play.title == "Play" && play.elementDescription == "Play" && play.numericValue == 0 &&
        stop.role == "AXButton" && stop.title == "Stop" && stop.elementDescription == "Stop" && stop.numericValue == 0
    }

    private static func hasCapturedBarOnePosition(_ nodes: [Snapshot]) -> Bool {
        let expected = Set(["bar", "beat", "division", "tick"])
        return nodes.count == expected.count && Set(nodes.compactMap(\.elementDescription)) == expected &&
            nodes.allSatisfy { $0.role == "AXSlider" && $0.numericValue == 1 }
    }

    private static func failure(_ message: String) -> NSError {
        NSError(domain: "PrismRoll.ExperimentalCapturedShapeSelfTest", code: 1,
                userInfo: [NSLocalizedDescriptionKey: message])
    }
}

/// Runtime discovery is intentionally local, finite, and fail-closed. It uses
/// the same field names as `LogicInspector`'s JSON (`elementDescription`,
/// `textValue`, and `numericValue`) rather than a debug dictionary rendering.
/// Runtime discovery is shared by the two opt-in experimental receivers only.
/// Its public-to-module methods remain finite, foreground-gated, and
/// fail-closed; no general AX scripting surface is exposed.
final class ExperimentalAXRuntime {
    let processID: pid_t
    private let application: AXUIElement
    private let perElementTimeout: Float = 0.20
    private let nodeLimit = 2_500
    private let depthLimit = 14
    private var instrumentMenuMixer: AXUIElement?
    private var instrumentMenuSelectedName: AXUIElement?
    private var instrumentMenuStrip: AXUIElement?

    init(processID: pid_t) throws {
        guard processID > 0 else { throw ExperimentalStageError("Logic Pro did not provide a valid process ID.") }
        self.processID = processID
        self.application = AXUIElementCreateApplication(processID)
        AXUIElementSetMessagingTimeout(application, perElementTimeout)
    }

    static func accessibilityIsTrusted(requestPrompt: Bool) -> Bool {
        if requestPrompt {
            return AXIsProcessTrustedWithOptions([
                kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true
            ] as CFDictionary)
        }
        return AXIsProcessTrusted()
    }

    func activateAndRequireForeground() throws {
        guard let app = NSRunningApplication(processIdentifier: processID) else {
            throw ExperimentalStageError("The inspected Logic process is no longer running.")
        }
        app.activate(options: [.activateIgnoringOtherApps])
        RunLoop.main.run(until: Date().addingTimeInterval(0.10))
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == processID else {
            throw ExperimentalStageError("Logic Pro did not become the foreground target; no AX mutation was posted.")
        }
    }

    private func requireForeground() throws {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == processID else {
            throw ExperimentalStageError("Logic Pro is no longer the foreground target; refusing an AX UI mutation.")
        }
    }

    func requireUntitledTracksWindow() throws {
        let windows = try allNodes().filter {
            $0.role == "AXWindow" && ($0.title ?? "").hasPrefix("Untitled") && ($0.title ?? "").contains("Tracks")
        }
        guard windows.count == 1 else {
            throw ExperimentalStageError("Expected exactly one Untitled…Tracks Logic test-project window, found \(windows.count). Save/open no project and retry; no mutation was made.")
        }
    }

    /// Exact stopped evidence from the capture: Play is an AXCheckBox at zero;
    /// Stop is an AXButton also at zero. The bar display is not inferred from a
    /// title string: it is the `Playhead Position` group's four numeric sliders.
    func requireTransportStoppedAtBarOne() throws {
        let nodes = try allNodes()
        let play = try unique(in: nodes, description: "stopped Play checkbox") {
            $0.role == "AXCheckBox" && $0.title == "Play" && $0.elementDescription == "Play" &&
            $0.numericValue == 0 && $0.actions.contains(kAXPressAction as String)
        }
        _ = play
        let stop = try unique(in: nodes, description: "stopped Stop button") {
            $0.role == "AXButton" && $0.title == "Stop" && $0.elementDescription == "Stop" &&
            $0.numericValue == 0 && $0.actions.contains(kAXPressAction as String)
        }
        _ = stop
        let positionGroups = nodes.filter { $0.role == "AXGroup" && $0.elementDescription == "Playhead Position" }
        var matched = 0
        for group in positionGroups {
            let parts = try descendants(of: group.element, depth: 1)
            let required = ["bar", "beat", "division", "tick"]
            let isBarOne = required.allSatisfy { label in
                parts.contains { $0.role == "AXSlider" && $0.elementDescription == label && $0.numericValue == 1 }
            }
            if isBarOne { matched += 1 }
        }
        guard matched == 1 else {
            throw ExperimentalStageError("Could not uniquely read captured Playhead Position bar=1, beat=1, division=1, tick=1; no MIDI placement was attempted.")
        }
    }

    func openTrackMenuItem(named item: String) throws {
        let menuBar = try unique(description: "Track menu") { $0.role == "AXMenuBarItem" && $0.title == "Track" }
        try press(menuBar)
        try pressVisibleMenuItem(named: item)
    }

    func configureNewSoftwareInstrument(in sheet: ExperimentalAXNode) throws {
        let scopes = try descendants(of: sheet.element, depth: 5)
        let group = try unique(in: scopes, description: "MIDI/Software Instrument selector") {
            $0.role == "AXGroup" && $0.elementDescription == "MIDI, Software Instrument, selected"
        }
        let radio = try unique(in: try descendants(of: group.element, depth: 3), description: "Software Instrument radio") {
            $0.role == "AXRadioButton" && $0.elementDescription == "Software Instrument"
        }
        if radio.numericValue != 1 { try press(radio) }
        let count = try unique(in: scopes, description: "new-track count") {
            $0.role == "AXTextField" && $0.elementDescription == "Number of tracks to create"
        }
        try setValue(count, to: "1")
        let readback = try node(for: count.element)
        guard readback.textValue == "1" || readback.numericValue == 1 else {
            throw ExperimentalStageError("The New Tracks count control did not read back exact integer 1.")
        }
    }

    /// The selected Inspector track field gives the currently selected strip's
    /// exact name. Its local Mixer layout item—not a process-wide audio plug-in
    /// button—scopes the instrument menu and avoids identical buttons on other
    /// channel strips.
    func selectQuickSamplerSingleSampleStereo(forSelectedTrackNamed name: String) throws {
        let menu = try openInstrumentReplacementMenu(forSelectedTrackNamed: name)
        let variants = try openInstrumentSubmenu(in: menu, titles: ["Quick Sampler (Single Sample)"], selectedTrackName: name)
        let stereo = try instrumentMenuItem(in: variants, titles: ["Stereo"], selectedTrackName: name)
        try press(stereo)
        let insertedSlot = try wait(timeout: 2.0, label: "fresh selected Quick Sampler insert slot") {
            let refreshed = try self.selectedInspectorChannelStrip(named: name)
            let slot = try self.unique(in: try self.descendants(of: refreshed.element, depth: 4), description: "fresh selected audio plug-in slot") {
                $0.role == "AXButton" && $0.elementDescription == "audio plug-in" && $0.actions.contains(kAXPressAction as String)
            }
            return slot
        }
        // AXPress now opens the just inserted editor. It is deliberately not
        // used to choose the instrument, where it may open an existing plug-in.
        try press(insertedSlot)
    }

    /// Installs an already registry-validated component only by its complete,
    /// captured Logic hierarchy. There is deliberately no "first Audio Unit",
    /// prefix, or first Stereo fallback: every menu level must expose one exact
    /// label, and every alias is derived from the registered component name.
    func selectAudioUnitStereo(forSelectedTrackNamed name: String,
                               identity: ExperimentalAUMenuIdentity,
                               progress: (String) -> Void = { _ in }) throws -> ExperimentalAXNode {
        let menu = try openInstrumentReplacementMenu(forSelectedTrackNamed: name)
        progress("Verified the exact selected Inspector strip/name field and its newly visible replacement menu; the existing instrument editor was not used as menu evidence.")
        let manufacturers = try openInstrumentSubmenu(in: menu, titles: ExperimentalInstrumentMenuPolicy.capturedAURootTitles, selectedTrackName: name)
        let plugins = try openInstrumentSubmenu(in: manufacturers, titles: [identity.manufacturerMenuTitle], selectedTrackName: name)
        let variants = try openInstrumentSubmenu(in: plugins, titles: identity.pluginMenuTitles, selectedTrackName: name)
        let stereo = try instrumentMenuItem(in: variants, titles: ["Stereo"], selectedTrackName: name)
        try press(stereo)

        let insertedSlot = try wait(timeout: 2.5, label: "fresh selected Audio Unit insert slot") {
            let refreshed = try self.selectedInspectorChannelStrip(named: name)
            return try self.unique(in: try self.descendants(of: refreshed.element, depth: 4), description: "fresh selected audio plug-in slot") {
                $0.role == "AXButton" && $0.elementDescription == "audio plug-in" && $0.actions.contains(kAXPressAction as String)
            }
        }
        try press(insertedSlot)
        // The supplied Logic capture names plug-in windows after the track
        // ("Inst 1"), not necessarily after the instrument. Only admit this
        // freshly token-named track after its exact AU menu path was selected.
        return try waitForExactPluginEditor(namedOneOf: Array(Set(identity.editorTitles + [name])).sorted(), timeout: 3.0)
    }

    /// Loads a native `.aupreset` only through the plug-in host's Settings
    /// popup. File-panel selection is dispatch evidence, not sound-state proof;
    /// the Bool reports only whether the Settings control later showed the exact
    /// expected native preset label.
    func loadNativeAUPreset(from presetURL: URL, presetName: String?,
                            inVerifiedEditor editor: ExperimentalAXNode) throws -> Bool {
        let source = presetURL.standardizedFileURL
        let values = try source.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
        guard source.isFileURL, source.pathExtension.lowercased() == "aupreset",
              values.isRegularFile == true, values.isSymbolicLink != true else {
            throw ExperimentalStageError("The validated native preset must be an existing non-symlink .aupreset.")
        }

        let settings = try settingsPopup(in: editor)
        try showMenuOrPress(settings)
        try pressVisibleMenuItem(exactlyOneOf: ["Load Setting…", "Load Setting...", "Load…", "Load..."],
                                 description: "Settings Load Setting command")
        _ = try waitForVerifiedOpenPanel(timeout: 2.5)
        try useGoToFolderInVerifiedOpenPanel(path: source.deletingLastPathComponent().path)
        let panel = try waitForVerifiedOpenPanel(timeout: 2.0)
        let filename = try fileNameField(in: panel)
        try setValueAndRequireReadback(filename, to: source.lastPathComponent)
        try pressUnique(in: panel, title: "Open", role: "AXButton")

        // The panel closing means the host accepted the native dialog action;
        // it does not prove that the plug-in restored the sound state.
        _ = try wait(timeout: 2.5, label: "native Settings file panel dismissal") { () throws -> Bool? in
            try self.currentVerifiedOpenPanel() == nil ? true : nil
        }
        guard let presetName = presetName?.trimmingCharacters(in: .whitespacesAndNewlines), !presetName.isEmpty else {
            return false
        }
        return settingsPopupShowsExactPreset(settings, expectedName: presetName)
    }

    func waitForNewTracksSheet(timeout: TimeInterval) throws -> ExperimentalAXNode {
        try wait(timeout: timeout, label: "New Tracks sheet") {
            try self.currentNewTracksSheet()
        }
    }

    private func currentNewTracksSheet() throws -> ExperimentalAXNode? {
        let sheets = try allNodes().filter { $0.role == "AXSheet" }
        let matches = try sheets.filter { sheet in
            try self.descendants(of: sheet.element, depth: 5).contains {
                $0.role == "AXStaticText" && $0.textValue == "Create New Track"
            }
        }
        guard matches.count <= 1 else {
            throw ExperimentalStageError("New Tracks sheet is ambiguous (\(matches.count) matching AX sheets).")
        }
        return matches.first
    }

    /// Create admits an uncertain AX reply only for readback. It never
    /// repeats Create, never treats the reply as track proof, and changes only
    /// this button's reply timeout rather than a system-wide AX setting.
    func requestCreateOnce(in sheet: ExperimentalAXNode, attempt: ExperimentalTrackCreateAttempt,
                           onWillDispatch: () -> Void) throws -> ExperimentalTrackCreateAttempt.Acknowledgement {
        try requireForeground()
        guard let currentSheet = try currentNewTracksSheet(), CFEqual(currentSheet.element, sheet.element) else {
            throw ExperimentalStageError("The verified New Tracks sheet changed before Create; no Create was posted.")
        }
        let button = try unique(in: try descendants(of: currentSheet.element, depth: 5), description: "Create control") {
            $0.role == "AXButton" && $0.title == "Create" && $0.actions.contains(kAXPressAction as String)
        }
        try requireForeground()
        let timeoutResult = AXUIElementSetMessagingTimeout(button.element, ExperimentalTrackCreationPolicy.createReplyTimeout)
        guard timeoutResult == .success else {
            throw ExperimentalStageError("Cannot set the bounded Create reply timeout: \(timeoutResult.rawValue). No Create was posted.")
        }
        defer { AXUIElementSetMessagingTimeout(button.element, perElementTimeout) }
        return try attempt.dispatchOnce(onWillDispatch: onWillDispatch) {
            AXUIElementPerformAction(button.element, kAXPressAction as CFString)
        }
    }

    /// Read-only reconciliation after a single non-idempotent Create dispatch.
    /// Rename/plugin selection happen only after this returns the fresh selected
    /// identity. A busy, missing, unchanged or ambiguous surface never retries.
    func waitForFreshCreatedTrack(before: [ExperimentalTrackHeader]) throws -> ExperimentalTrackHeader {
        try wait(timeout: ExperimentalTrackCreationPolicy.observationTimeout,
                 label: "one fresh selected track and closed Create sheet; Create will not be pressed again") {
            try self.requireForeground()
            let headers = try self.trackHeaders()
            let sheetPresent = try self.currentNewTracksSheet() != nil
            guard let only = try ExperimentalTrackCreationPolicy.freshHeader(before: before, after: headers,
                                                                              createSheetPresent: sheetPresent) else { return nil }
            // The captured Inspector proves selection by exact name. If two
            // headers share that name, do not pretend it proves which identity
            // is selected; stop rather than rename an existing channel strip.
            try ExperimentalTrackCreationPolicy.requireUniqueDestinationName(only.currentName,
                                                                             observedNames: headers.map(\.currentName))
            try self.requireExactlyOneSelected(header: only)
            return only
        }
    }

    func waitForTrackHeaders(timeout: TimeInterval, predicate: @escaping ([ExperimentalTrackHeader]) -> Bool) throws -> [ExperimentalTrackHeader] {
        try wait(timeout: timeout, label: "fresh track-header snapshot") {
            let headers = try self.trackHeaders()
            return predicate(headers) ? headers : nil
        }
    }

    /// Track headers are AXLayoutItems below the sibling `Tracks header` group,
    /// not children of `Tracks contents`; the latter exposes AXLayoutArea lanes.
    func trackHeaders() throws -> [ExperimentalTrackHeader] {
        let headerContainer = try unique(description: "Tracks header") {
            $0.role == "AXGroup" && $0.elementDescription == "Tracks header"
        }
        let candidates = try descendants(of: headerContainer.element, depth: 3).compactMap { node -> ExperimentalTrackHeader? in
            guard node.role == "AXLayoutItem", node.actions.contains(kAXShowMenuAction as String),
                  let parsed = ExperimentalCapturedTrackDescription.parse(node.elementDescription),
                  let frame = node.frame else { return nil }
            return ExperimentalTrackHeader(element: node.element, trackNumber: parsed.number, currentName: parsed.name, frame: frame)
        }
        guard !candidates.isEmpty,
              Set(candidates.map(\.elementHash)).count == candidates.count else {
            throw ExperimentalStageError("The captured Tracks header AXLayoutItem snapshot was absent or hash-ambiguous.")
        }
        return candidates.sorted { $0.trackNumber == $1.trackNumber ? $0.frame.minY < $1.frame.minY : $0.trackNumber < $1.trackNumber }
    }

    func requireExactlyOneSelected(header: ExperimentalTrackHeader) throws {
        _ = try selectedInspectorTrackNameField(matching: header.currentName)
    }

    /// The header's name field is deliberately non-settable. Rename only through
    /// the uniquely matching, settable Inspector field, then AXConfirm and read
    /// both Inspector and immutable AX element identity back afresh.
    func rename(header: ExperimentalTrackHeader, to name: String) throws {
        let field = try selectedInspectorTrackNameField(matching: header.currentName)
        try setValue(field, to: name)
        try confirm(field)
        _ = try wait(timeout: 1.5, label: "confirmed fresh Inspector track name") { () throws -> Bool? in
            let inspectorReadback = try self.node(for: field.element)
            guard inspectorReadback.textValue == name else { return nil }
            let headers = try self.trackHeaders()
            return headers.contains { $0 == header && $0.currentName == name } ? true : nil
        }
    }

    func waitForWaveformDestination(timeout: TimeInterval) throws -> CGPoint {
        try wait(timeout: timeout, label: "Quick Sampler visual waveform destination") {
            do { return try QuickSamplerVisualControls(processID: self.processID).waveformDestination() }
            catch { return nil }
        }
    }

    func waitForLoadedSample(filename: String, timeout: TimeInterval) throws {
        _ = try wait(timeout: timeout, label: "Quick Sampler visible sample filename \(filename)") {
            do {
                try QuickSamplerVisualControls(processID: self.processID).verifyLoadedSample(filename: filename)
                return true
            } catch {
                return nil
            }
        }
    }

    func setRootKeyAndMode(rootKey: Int, mode: QuickSamplerMode) throws {
        try QuickSamplerVisualControls(processID: processID).setRootKeyAndMode(rootKey: rootKey, mode: mode)
    }

    func midiTimelineDestination(for header: ExperimentalTrackHeader?, expectedTrackName: String?,
                                 expectedRegionName: String) throws -> ExperimentalMIDIDropTarget {
        guard let header, let expectedTrackName, !expectedTrackName.isEmpty, !expectedRegionName.isEmpty else {
            throw ExperimentalStageError("No fresh verified track and MIDI region name are available for the timeline destination.")
        }
        let now = try trackHeaders()
        guard let current = now.first(where: { $0 == header }), current.currentName == expectedTrackName else {
            throw ExperimentalStageError("The fresh track AX element or its renamed header no longer reads back before MIDI placement.")
        }
        _ = try selectedInspectorTrackNameField(matching: expectedTrackName)
        let lane = try timelineLane(for: current)
        guard let laneFrame = lane.frame else { throw ExperimentalStageError("The verified AXLayoutArea lane has no screen rectangle.") }
        try requireTransportStoppedAtBarOne()
        try requireVisibleTimelineOriginAtBarOne(laneFrame: laneFrame, header: current)
        let inset = min(CGFloat(6), max(CGFloat(2), min(laneFrame.height * 0.12, laneFrame.width * 0.01)))
        let point = CGPoint(x: laneFrame.minX + inset, y: laneFrame.midY)
        guard laneFrame.insetBy(dx: 1, dy: 1).contains(point) else {
            throw ExperimentalStageError("The verified bar-1 lane inset escaped the fresh track's AXLayoutArea.")
        }
        let before = Set(try regionNodes(in: lane.element).map { CFHash($0.element) })
        return ExperimentalMIDIDropTarget(point: point, header: current, expectedRegionName: expectedRegionName,
                                          laneOriginX: laneFrame.minX, preDropRegionHashes: before)
    }

    /// Only a new AXRegion with both the exact imported MIDI basename (or its
    /// .mid spelling) and a left edge at the verified lane origin completes the
    /// transfer. `.copy` alone is intentionally insufficient evidence.
    func waitForFreshMIDIRegion(_ target: ExperimentalMIDIDropTarget, timeout: TimeInterval) throws -> Bool {
        do {
            _ = try wait(timeout: timeout, label: "fresh MIDI AXRegion") { () throws -> Bool? in
                let headers = try self.trackHeaders()
                guard let current = headers.first(where: { $0 == target.header }), current.currentName == target.header.currentName else {
                    return nil
                }
                let lane = try self.timelineLane(for: current)
                guard let laneFrame = lane.frame else { return nil }
                let allowedRight = target.laneOriginX + max(CGFloat(8), target.point.x - target.laneOriginX + 6)
                let matched = try self.regionNodes(in: lane.element).contains { region in
                    guard !target.preDropRegionHashes.contains(CFHash(region.element)),
                          let name = region.textValue ?? region.elementDescription ?? region.title,
                          self.matchesExpectedRegionName(name, expected: target.expectedRegionName),
                          let frame = region.frame else { return false }
                    return frame.minX >= target.laneOriginX - 1 && frame.minX <= allowedRight &&
                        frame.midY >= laneFrame.minY && frame.midY <= laneFrame.maxY
                }
                return matched ? true : nil
            }
            return true
        } catch let error as ExperimentalStageError where error.message.contains("Timed out") {
            return false
        }
    }

    private func selectedInspectorTrackNameField(matching name: String) throws -> ExperimentalAXNode {
        let inspector = try unique(description: "Inspector") { $0.role == "AXGroup" && $0.elementDescription == "Inspector" }
        return try unique(in: try descendants(of: inspector.element, depth: 6), description: "selected Inspector editable track name \(name)") {
            $0.role == "AXTextField" && $0.elementDescription == nil && $0.textValue == name && $0.valueIsSettable &&
            $0.actions.contains(kAXConfirmAction as String)
        }
    }

    private func selectedInspectorChannelStrip(named name: String) throws -> ExperimentalAXNode {
        try wait(timeout: 2.5, label: "exact selected Inspector Mixer strip name after rename") {
            let selected = try self.selectedInspectorTrackNameField(matching: name)
            try ExperimentalInspectorIdentity.requireSelectedTrack(expectedName: name, observedName: selected.textValue)
            let inspector = try self.unique(description: "Inspector") { $0.role == "AXGroup" && $0.elementDescription == "Inspector" }
            let mixer = try self.unique(in: try self.descendants(of: inspector.element, depth: 5), description: "Inspector Mixer") {
                $0.role == "AXLayoutArea" && $0.elementDescription == "Mixer"
            }
            let strips = try self.descendants(of: mixer.element, depth: 1).filter { $0.role == "AXLayoutItem" }
            let matched = try strips.filter { strip in
                let children = try self.descendants(of: strip.element, depth: 1).map(self.inspectorControl)
                return ExperimentalInspectorIdentity.isExactNamedStrip(self.inspectorControl(strip), children: children, expectedName: name)
            }
            try ExperimentalInspectorIdentity.requireUniqueStripMatch(matched.count)
            guard let only = matched.first else { return nil }
            self.instrumentMenuMixer = mixer.element
            self.instrumentMenuSelectedName = selected.element
            self.instrumentMenuStrip = only.element
            return only
        }
    }

    /// Cache only AX identities from the freshly verified Inspector lookup.
    /// Popup trees can include hundreds of hidden effect/instrument submenus;
    /// keep subsequent reads local instead of walking the whole Logic process.
    private func requireInstrumentMenuContext(named name: String) throws -> AXUIElement {
        try requireForeground()
        guard let mixer = instrumentMenuMixer, let field = instrumentMenuSelectedName,
              let strip = instrumentMenuStrip else {
            throw ExperimentalStageError("The verified Inspector instrument-menu context was lost.")
        }
        try ExperimentalInspectorIdentity.requireSelectedTrack(expectedName: name,
                                                               observedName: try node(for: field).textValue)
        let mixerNode = try node(for: mixer)
        guard mixerNode.role == "AXLayoutArea", mixerNode.elementDescription == "Mixer" else {
            throw ExperimentalStageError("The verified Inspector Mixer is no longer available.")
        }
        let strips = try descendants(of: mixer, depth: 1).filter { $0.role == "AXLayoutItem" }
        let matches = try strips.filter { item in
            ExperimentalInspectorIdentity.isExactNamedStrip(inspectorControl(item),
                children: try descendants(of: item.element, depth: 1).map(inspectorControl), expectedName: name)
        }
        try ExperimentalInspectorIdentity.requireUniqueStripMatch(matches.count)
        guard let only = matches.first, CFEqual(only.element, strip) else {
            throw ExperimentalStageError("The selected instrument strip changed; the source or another strip was not substituted.")
        }
        return mixer
    }

    private func openInstrumentReplacementMenu(forSelectedTrackNamed name: String) throws -> ExperimentalAXNode {
        let strip = try selectedInspectorChannelStrip(named: name)
        let mixer = try requireInstrumentMenuContext(named: name)
        let existing = try descendants(of: mixer, depth: 1).filter { $0.role == "AXMenu" }.map(\.element)
        let slot = try unique(in: try descendants(of: strip.element, depth: 1), description: "selected instrument slot") {
            $0.role == "AXButton" && $0.elementDescription == "audio plug-in"
        }
        let currentSlot = try node(for: slot.element)
        let action = try ExperimentalInstrumentMenuPolicy.openingAction(for: inspectorControl(currentSlot))
        _ = try requireInstrumentMenuContext(named: name)
        try performVerifiedMenuOpening(currentSlot, action: action)
        return try wait(timeout: 2.5, label: "new hit-test-visible Inspector instrument replacement menu") {
            _ = try self.requireInstrumentMenuContext(named: name)
            let menus = try self.descendants(of: mixer, depth: 1).filter { $0.role == "AXMenu" }
            let matches = try menus.filter { menu in
                ExperimentalInstrumentMenuPolicy.isFreshVisibleMenu(identity: CFHash(menu.element), existing: existing.map { CFHash($0) },
                    hitTestVisible: try self.instrumentMenuIsHitTestVisible(menu))
            }
            guard matches.count <= 1 else {
                throw ExperimentalStageError("More than one fresh Inspector instrument menu appeared; no instrument was selected.")
            }
            return matches.first
        }
    }

    /// Select only a direct item of the verified active popup/submenu. Never
    /// choose a same-named Stereo item from another plug-in's hidden branch.
    private func instrumentMenuItem(in menu: ExperimentalAXNode, titles: [String], selectedTrackName name: String) throws -> ExperimentalAXNode {
        let accepted = Set(titles)
        guard !accepted.isEmpty, accepted.count == titles.count, !accepted.contains("") else {
            throw ExperimentalStageError("The exact instrument menu labels are empty or duplicate.")
        }
        return try wait(timeout: 2.0, label: "direct instrument menu item \(titles.joined(separator: " / "))") {
            _ = try self.requireInstrumentMenuContext(named: name)
            guard try self.instrumentMenuIsHitTestVisible(menu) else { return nil }
            let items = try self.descendants(of: menu.element, depth: 1).filter {
                $0.role == "AXMenuItem" && accepted.contains($0.title ?? "") && $0.actions.contains(kAXPressAction as String)
            }
            guard items.count <= 1 else {
                throw ExperimentalStageError("The direct selected instrument menu has ambiguous exact choices: \(titles.joined(separator: " / ")).")
            }
            return items.first
        }
    }

    private func openInstrumentSubmenu(in menu: ExperimentalAXNode, titles: [String], selectedTrackName name: String) throws -> ExperimentalAXNode {
        let item = try instrumentMenuItem(in: menu, titles: titles, selectedTrackName: name)
        _ = try requireInstrumentMenuContext(named: name)
        try performVerifiedMenuOpening(item, action: kAXPressAction as String)
        return try wait(timeout: 2.0, label: "visible direct submenu for \(titles.joined(separator: " / "))") {
            _ = try self.requireInstrumentMenuContext(named: name)
            let menus = try self.descendants(of: item.element, depth: 1).filter { $0.role == "AXMenu" }
            guard menus.count <= 1 else { throw ExperimentalStageError("The exact instrument branch has ambiguous submenus.") }
            guard let only = menus.first, try self.instrumentMenuIsHitTestVisible(only) else { return nil }
            return only
        }
    }

    /// Menu actions can return cannotComplete while AppKit is tracking a modal
    /// menu. Permit read-only postcondition checks, but do not replay the action
    /// or infer that the menu opened from an acknowledgement alone.
    private func performVerifiedMenuOpening(_ node: ExperimentalAXNode, action: String) throws {
        try requireForeground()
        guard node.actions.contains(action) else {
            throw ExperimentalStageError("The selected instrument control no longer advertises its exact menu action.")
        }
        let timeoutResult = AXUIElementSetMessagingTimeout(node.element, 2.0)
        guard timeoutResult == .success else {
            throw ExperimentalStageError("Cannot set the bounded instrument-menu reply timeout: \(timeoutResult.rawValue).")
        }
        defer { AXUIElementSetMessagingTimeout(node.element, perElementTimeout) }
        let result = AXUIElementPerformAction(node.element, action as CFString)
        guard result == .success || result == .cannotComplete else {
            throw ExperimentalStageError("The exact instrument replacement-menu action returned \(result.rawValue); no AXPress editor fallback or coordinate click was attempted.")
        }
    }

    /// A menu existing somewhere in the AX tree is not visibility proof. A
    /// foreground Logic hit-test at its frame or one of its direct rows must
    /// resolve to that exact menu/row, excluding hidden and occluded branches.
    private func instrumentMenuIsHitTestVisible(_ menu: ExperimentalAXNode) throws -> Bool {
        let fresh = try node(for: menu.element)
        guard fresh.role == "AXMenu", let menuFrame = fresh.frame else { return false }
        let items = try descendants(of: fresh.element, depth: 1).filter { $0.role == "AXMenuItem" }
        var points = [CGPoint(x: menuFrame.midX, y: menuFrame.minY + min(CGFloat(6), menuFrame.height / 2))]
        points += items.compactMap { item -> CGPoint? in
            guard let frame = item.frame, menuFrame.contains(CGPoint(x: frame.midX, y: frame.midY)) else { return nil }
            return CGPoint(x: frame.midX, y: frame.midY)
        }.prefix(12)
        for point in points {
            try requireForeground()
            var hit: AXUIElement?
            guard AXUIElementCopyElementAtPosition(application, Float(point.x), Float(point.y), &hit) == .success,
                  let hit else { continue }
            var hitPID: pid_t = 0
            guard AXUIElementGetPid(hit, &hitPID) == .success, hitPID == processID else { continue }
            if CFEqual(hit, fresh.element) || items.contains(where: { CFEqual($0.element, hit) }) { return true }
        }
        return false
    }

    private func inspectorControl(_ node: ExperimentalAXNode) -> ExperimentalInspectorIdentity.Control {
        ExperimentalInspectorIdentity.Control(role: node.role, description: node.elementDescription,
                                              value: node.textValue, actions: node.actions)
    }

    private func timelineLane(for header: ExperimentalTrackHeader) throws -> ExperimentalAXNode {
        let contents = try unique(description: "Tracks contents") { $0.role == "AXGroup" && $0.elementDescription == "Tracks contents" }
        return try unique(in: try descendants(of: contents.element, depth: 3), description: "fresh track AXLayoutArea lane") { node in
            guard node.role == "AXLayoutArea", node.numericValue == 0,
                  let parsed = ExperimentalCapturedTrackDescription.parse(node.elementDescription) else { return false }
            return parsed.number == header.trackNumber && parsed.name == header.currentName
        }
    }

    private func regionNodes(in lane: AXUIElement) throws -> [ExperimentalAXNode] {
        try descendants(of: lane, depth: 6).filter { $0.role == "AXRegion" }
    }

    private func matchesExpectedRegionName(_ observed: String, expected: String) -> Bool {
        observed == expected || observed == "\(expected).mid"
    }

    /// The inspector capture exposes no reliable ruler AX node. Therefore the
    /// only accepted fallback is the exact bar=1 transport readback above plus
    /// proof that the fresh header and its lane are simultaneously visible in
    /// their captured header/contents viewports. If that geometry cannot be
    /// checked, this method fails instead of inventing a bar-one X coordinate.
    private func requireVisibleTimelineOriginAtBarOne(laneFrame: CGRect, header: ExperimentalTrackHeader) throws {
        let viewport = try unique(description: "Tracks header viewport") {
            $0.role == "AXGroup" && $0.elementDescription == "Tracks header" && $0.frame != nil
        }
        guard let headerFrame = viewport.frame,
              header.frame.minX >= headerFrame.minX - 1, header.frame.maxX <= headerFrame.maxX + 1,
              header.frame.minY >= headerFrame.minY - 1, header.frame.maxY <= headerFrame.maxY + 1,
              laneFrame.minX >= headerFrame.minX, laneFrame.midY >= headerFrame.minY, laneFrame.midY <= headerFrame.maxY else {
            throw ExperimentalStageError("Bar 1 is read back in the transport, but the fresh header/lane viewport origin is not verifiable; MIDI was not placed using an assumed ruler coordinate.")
        }
    }

    func waitForUnique(description: String, timeout: TimeInterval,
                       predicate: @escaping (ExperimentalAXNode) -> Bool) throws -> ExperimentalAXNode {
        try wait(timeout: timeout, label: description) {
            do { return try self.unique(description: description, predicate: predicate) } catch { return nil }
        }
    }

    func unique(description: String, predicate: (ExperimentalAXNode) -> Bool) throws -> ExperimentalAXNode {
        try unique(in: allNodes(), description: description, predicate: predicate)
    }

    func unique(in nodes: [ExperimentalAXNode], description: String,
                predicate: (ExperimentalAXNode) -> Bool) throws -> ExperimentalAXNode {
        let matches = nodes.filter(predicate)
        guard matches.count == 1, let only = matches.first else {
            throw ExperimentalStageError(matches.isEmpty
                ? "Required native AX control is absent: \(description)."
                : "Required native AX control is ambiguous (\(matches.count) matches): \(description).")
        }
        return only
    }

    func pressUnique(in root: ExperimentalAXNode, title: String, role: String) throws {
        let node = try unique(in: try descendants(of: root.element, depth: 5), description: "\(title) control") {
            $0.role == role && $0.title == title
        }
        try press(node)
    }

    private func waitForVisibleMenuItem(named name: String, timeout: TimeInterval) throws -> ExperimentalAXNode {
        try wait(timeout: timeout, label: "visible selected menu item \(name)") {
            let menus = try self.allNodes().filter { $0.role == "AXMenu" }
            guard !menus.isEmpty else { return nil }
            let candidates = try menus.flatMap { try self.descendants(of: $0.element, depth: 5, includeRoot: true) }
            let matches = candidates.filter { $0.role == "AXMenuItem" && $0.title == name && $0.actions.contains(kAXPressAction as String) }
            guard matches.count <= 1 else {
                throw ExperimentalStageError("Selected visible AXMenu contains ambiguous \(name) choices (\(matches.count)).")
            }
            return matches.first
        }
    }

    private func pressVisibleMenuItem(named name: String) throws {
        try press(waitForVisibleMenuItem(named: name, timeout: 1.5))
    }

    private func pressVisibleMenuItem(exactlyOneOf names: [String], description: String) throws {
        let accepted = Set(names.filter { !$0.isEmpty })
        guard !accepted.isEmpty, accepted.count == names.count else {
            throw ExperimentalStageError("The receiver's exact \(description) labels are empty or duplicate.")
        }
        let item: ExperimentalAXNode = try wait(timeout: 1.8, label: description) { () throws -> ExperimentalAXNode? in
            let menus = try self.allNodes().filter { $0.role == "AXMenu" }
            guard !menus.isEmpty else { return nil }
            let candidates = try menus.flatMap { try self.descendants(of: $0.element, depth: 5, includeRoot: true) }
                .filter { $0.role == "AXMenuItem" && accepted.contains($0.title ?? "") && $0.actions.contains(kAXPressAction as String) }
            guard candidates.count <= 1 else {
                throw ExperimentalStageError("Required \(description) is ambiguous (\(candidates.count) exact visible choices); no menu fallback is permitted.")
            }
            return candidates.first
        }
        try press(item)
    }

    private func waitForExactPluginEditor(namedOneOf names: [String], timeout: TimeInterval) throws -> ExperimentalAXNode {
        let accepted = Set(names.filter { !$0.isEmpty })
        guard !accepted.isEmpty, accepted.count == names.count else {
            throw ExperimentalStageError("The registry-derived Audio Unit editor identity is empty or ambiguous.")
        }
        return try wait(timeout: timeout, label: "visible exact Audio Unit editor") {
            let matches = try self.allNodes().filter { $0.role == "AXWindow" && accepted.contains($0.title ?? "") }
            guard matches.count <= 1 else {
                throw ExperimentalStageError("More than one visible Audio Unit editor has the exact registered title; preserving the new track without loading a preset.")
            }
            return matches.first
        }
    }

    private func settingsPopup(in editor: ExperimentalAXNode) throws -> ExperimentalAXNode {
        let labels: Set<String> = ["settings", "setting"]
        let descendants = try self.descendants(of: editor.element, depth: 3)
        let labeled = descendants.filter { node in
            guard (node.role == "AXPopUpButton" || node.role == "AXButton"),
                  node.actions.contains(kAXPressAction as String) else { return false }
            return [node.title, node.elementDescription].compactMap { $0 }.contains {
                labels.contains($0.trimmingCharacters(in: .whitespacesAndNewlines).lowercased())
            }
        }
        if !labeled.isEmpty {
            guard labeled.count == 1 else { throw ExperimentalStageError("Plug-in Settings label is ambiguous.") }
            return labeled[0]
        }
        // Actual inspection: the host Settings control has no title/description;
        // it is a direct AXPopUpButton child with AXValue "Default Preset".
        // Stay out of the AU's deeper custom content and reject the View percent.
        return try unique(in: try self.descendants(of: editor.element, depth: 1), description: "host preset popup") { node in
            guard node.role == "AXPopUpButton", node.actions.contains(kAXPressAction as String),
                  let value = node.textValue?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !value.isEmpty, !value.contains("%") else { return false }
            return ![node.title, node.elementDescription].compactMap { $0 }.contains { $0.lowercased() == "view" }
        }
    }

    private func showMenuOrPress(_ node: ExperimentalAXNode) throws {
        if node.actions.contains(kAXShowMenuAction as String) {
            try showMenu(node)
        } else {
            try press(node)
        }
    }

    /// Open panels are recognized from their own finite subtree, not merely an
    /// `Open` button elsewhere in Logic. The sheet form takes precedence over a
    /// window form so an app-owned panel is not double-counted through AX.
    private func currentVerifiedOpenPanel() throws -> ExperimentalAXNode? {
        let all = try allNodes()
        let sheets = try all.filter { node in
            guard node.role == "AXSheet" else { return false }
            return try self.isVerifiedOpenPanel(node)
        }
        if !sheets.isEmpty {
            guard sheets.count == 1 else { throw ExperimentalStageError("More than one verified native Open sheet is visible.") }
            return sheets[0]
        }
        let windows = try all.filter { node in
            guard node.role == "AXWindow" else { return false }
            return try self.isVerifiedOpenPanel(node)
        }
        guard windows.count <= 1 else { throw ExperimentalStageError("More than one verified native Open window is visible.") }
        return windows.first
    }

    private func waitForVerifiedOpenPanel(timeout: TimeInterval) throws -> ExperimentalAXNode {
        try wait(timeout: timeout, label: "native Settings Open panel") { try self.currentVerifiedOpenPanel() }
    }

    private func isVerifiedOpenPanel(_ panel: ExperimentalAXNode) throws -> Bool {
        let scope = try descendants(of: panel.element, depth: 6, includeRoot: true)
        let openButtons = scope.filter { $0.role == "AXButton" && $0.title == "Open" && $0.actions.contains(kAXPressAction as String) }
        let cancelButtons = scope.filter { $0.role == "AXButton" && $0.title == "Cancel" && $0.actions.contains(kAXPressAction as String) }
        let textFields = scope.filter { $0.role == "AXTextField" && $0.valueIsSettable }
        return openButtons.count == 1 && cancelButtons.count == 1 && !textFields.isEmpty
    }

    private func useGoToFolderInVerifiedOpenPanel(path: String) throws {
        guard path.hasPrefix("/"), FileManager.default.fileExists(atPath: path) else {
            throw ExperimentalStageError("The exact preset directory no longer exists; native Settings loading was not attempted.")
        }
        _ = try waitForVerifiedOpenPanel(timeout: 0.2)
        try requireForeground()
        if !CGPreflightPostEventAccess() { _ = CGRequestPostEventAccess() }
        guard CGPreflightPostEventAccess(), let source = CGEventSource(stateID: .hidSystemState),
              let down = CGEvent(keyboardEventSource: source, virtualKey: 5, keyDown: true),
              let up = CGEvent(keyboardEventSource: source, virtualKey: 5, keyDown: false) else {
            throw ExperimentalStageError("macOS did not grant Accessibility input permission for the verified native Open panel; no path keystroke was posted.")
        }
        down.flags = [.maskCommand, .maskShift]
        up.flags = [.maskCommand, .maskShift]
        down.post(tap: .cghidEventTap); up.post(tap: .cghidEventTap)

        let goSheet = try waitForGoToFolderSheet(timeout: 1.5)
        let pathField = try unique(in: try descendants(of: goSheet.element, depth: 5), description: "Go to Folder exact path field") {
            $0.role == "AXTextField" && $0.valueIsSettable
        }
        try setValueAndRequireReadback(pathField, to: path)
        try pressUnique(in: goSheet, title: "Go", role: "AXButton")
        _ = try waitForVerifiedOpenPanel(timeout: 1.5)
    }

    private func waitForGoToFolderSheet(timeout: TimeInterval) throws -> ExperimentalAXNode {
        try wait(timeout: timeout, label: "native Go to Folder sheet") {
            let matches = try self.allNodes().filter { sheet in
                guard sheet.role == "AXSheet" else { return false }
                let contents = try self.descendants(of: sheet.element, depth: 4, includeRoot: true)
                let hasExactPrompt = contents.contains { candidate in
                    [candidate.title, candidate.textValue, candidate.elementDescription].compactMap { $0 }.contains("Go to the folder:")
                }
                return hasExactPrompt && contents.contains { $0.role == "AXButton" && $0.title == "Go" && $0.actions.contains(kAXPressAction as String) }
            }
            guard matches.count <= 1 else { throw ExperimentalStageError("The native Go to Folder sheet is ambiguous.") }
            return matches.first
        }
    }

    private func fileNameField(in panel: ExperimentalAXNode) throws -> ExperimentalAXNode {
        let labels: Set<String> = ["File name:", "File name"]
        return try unique(in: try descendants(of: panel.element, depth: 6), description: "native Open-panel File name field") { node in
            guard node.role == "AXTextField" && node.valueIsSettable else { return false }
            return [node.title, node.elementDescription].compactMap { $0 }.contains { labels.contains($0) }
        }
    }

    private func setValueAndRequireReadback(_ node: ExperimentalAXNode, to value: String) throws {
        try setValue(node, to: value)
        guard try self.node(for: node.element).textValue == value else {
            throw ExperimentalStageError("Native file-panel text field did not read back the exact requested value.")
        }
    }

    private func settingsPopupShowsExactPreset(_ settings: ExperimentalAXNode, expectedName: String) -> Bool {
        guard let refreshed = try? node(for: settings.element) else { return false }
        return [refreshed.title, refreshed.textValue, refreshed.elementDescription].compactMap { $0 }.contains(expectedName)
    }

    func press(_ node: ExperimentalAXNode) throws {
        try requireForeground()
        guard node.actions.contains(kAXPressAction as String) else {
            throw ExperimentalStageError("Native AX control does not expose AXPress: \(node.title ?? node.elementDescription ?? node.role).")
        }
        let result = AXUIElementPerformAction(node.element, kAXPressAction as CFString)
        guard result == .success else {
            throw ExperimentalStageError("AXPress failed for \(node.title ?? node.elementDescription ?? node.role): \(result.rawValue).")
        }
    }

    private func showMenu(_ node: ExperimentalAXNode) throws {
        try requireForeground()
        guard node.actions.contains(kAXShowMenuAction as String) else {
            throw ExperimentalStageError("Native selected-slot control does not expose AXShowMenu: \(node.elementDescription ?? node.role).")
        }
        let result = AXUIElementPerformAction(node.element, kAXShowMenuAction as CFString)
        guard result == .success else {
            throw ExperimentalStageError("AXShowMenu failed for selected-slot control \(node.elementDescription ?? node.role): \(result.rawValue).")
        }
    }

    private func confirm(_ node: ExperimentalAXNode) throws {
        try requireForeground()
        guard node.actions.contains(kAXConfirmAction as String) else {
            throw ExperimentalStageError("Fresh Inspector name field does not expose AXConfirm.")
        }
        let result = AXUIElementPerformAction(node.element, kAXConfirmAction as CFString)
        guard result == .success else {
            throw ExperimentalStageError("AXConfirm failed for the fresh Inspector name field: \(result.rawValue).")
        }
    }

    func setValue(_ node: ExperimentalAXNode, to value: String) throws {
        try requireForeground()
        guard node.valueIsSettable else {
            throw ExperimentalStageError("Required AXValue control is not settable: \(node.title ?? node.elementDescription ?? node.role).")
        }
        let result = AXUIElementSetAttributeValue(node.element, kAXValueAttribute as CFString, value as NSString)
        guard result == .success else {
            throw ExperimentalStageError("AXValue write failed for \(node.title ?? node.elementDescription ?? node.role): \(result.rawValue).")
        }
    }

    func node(for element: AXUIElement) throws -> ExperimentalAXNode { try makeNode(element) }

    private func allNodes() throws -> [ExperimentalAXNode] {
        try descendants(of: application, depth: depthLimit, includeRoot: true)
    }

    /// AXVisibleChildren is preferred when Logic exposes it, so post-menu scans
    /// see the active AXMenu context rather than hidden duplicate menu trees.
    /// Root children are ordered with windows first, keeping the bounded scan
    /// focused on foreground UI rather than a potentially huge menu hierarchy.
    private func descendants(of root: AXUIElement, depth: Int, includeRoot: Bool = false) throws -> [ExperimentalAXNode] {
        guard depth >= 0 else { throw ExperimentalStageError("Invalid bounded AX depth.") }
        var queue: [(element: AXUIElement, depth: Int)] = [(root, 0)]
        var output: [ExperimentalAXNode] = []
        var inspected = 0
        while !queue.isEmpty {
            let next = queue.removeFirst()
            inspected += 1
            guard inspected <= nodeLimit else {
                throw ExperimentalStageError("The bounded AX search exceeded \(nodeLimit) nodes; refusing an unbounded UI scan.")
            }
            if includeRoot || next.depth > 0 { output.append(try makeNode(next.element)) }
            guard next.depth < depth else { continue }
            var children = try children(of: next.element)
            if next.depth == 0 {
                children.sort {
                    let lhs = (try? makeNode($0).role) == "AXWindow" ? 0 : 1
                    let rhs = (try? makeNode($1).role) == "AXWindow" ? 0 : 1
                    return lhs == rhs ? false : lhs < rhs
                }
            }
            for child in children { queue.append((child, next.depth + 1)) }
        }
        return output
    }

    private func children(of element: AXUIElement) throws -> [AXUIElement] {
        if let visible = copyElementArray(element, attribute: kAXVisibleChildrenAttribute as CFString) {
            visible.forEach { AXUIElementSetMessagingTimeout($0, perElementTimeout) }
            return visible
        }
        let children = copyElementArray(element, attribute: kAXChildrenAttribute as CFString) ?? []
        guard children.count <= 600 else { throw ExperimentalStageError("AX container has \(children.count) children, over the experimental bounded limit.") }
        children.forEach { AXUIElementSetMessagingTimeout($0, perElementTimeout) }
        return children
    }

    private func copyElementArray(_ element: AXUIElement, attribute: CFString) -> [AXUIElement]? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, attribute, &value) == .success else { return nil }
        return value as? [AXUIElement]
    }

    private func makeNode(_ element: AXUIElement) throws -> ExperimentalAXNode {
        AXUIElementSetMessagingTimeout(element, perElementTimeout)
        let role = string(element, attribute: kAXRoleAttribute as CFString) ?? ""
        var settable = DarwinBoolean(false)
        let valueIsSettable = AXUIElementIsAttributeSettable(element, kAXValueAttribute as CFString, &settable) == .success && settable.boolValue
        return ExperimentalAXNode(element: element, role: role,
                                  title: string(element, attribute: kAXTitleAttribute as CFString),
                                  elementDescription: string(element, attribute: kAXDescriptionAttribute as CFString),
                                  textValue: string(element, attribute: kAXValueAttribute as CFString),
                                  numericValue: number(element, attribute: kAXValueAttribute as CFString),
                                  identifier: string(element, attribute: kAXIdentifierAttribute as CFString),
                                  actions: Set(actionNames(element)), valueIsSettable: valueIsSettable,
                                  frame: frame(element))
    }

    private func string(_ element: AXUIElement, attribute: CFString) -> String? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, attribute, &value) == .success else { return nil }
        return value as? String
    }

    private func number(_ element: AXUIElement, attribute: CFString) -> Double? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, attribute, &value) == .success else { return nil }
        return (value as? NSNumber)?.doubleValue
    }

    private func actionNames(_ element: AXUIElement) -> [String] {
        var actions: CFArray?
        guard AXUIElementCopyActionNames(element, &actions) == .success else { return [] }
        return (actions as? [String]) ?? []
    }

    private func frame(_ element: AXUIElement) -> CGRect? {
        var rawPosition: CFTypeRef?
        var rawSize: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, kAXPositionAttribute as CFString, &rawPosition) == .success,
              AXUIElementCopyAttributeValue(element, kAXSizeAttribute as CFString, &rawSize) == .success,
              let positionValue = rawPosition, let sizeValue = rawSize,
              CFGetTypeID(positionValue) == AXValueGetTypeID(), CFGetTypeID(sizeValue) == AXValueGetTypeID() else { return nil }
        let positionAXValue = unsafeBitCast(positionValue, to: AXValue.self)
        let sizeAXValue = unsafeBitCast(sizeValue, to: AXValue.self)
        var position = CGPoint.zero
        var size = CGSize.zero
        guard AXValueGetType(positionAXValue) == .cgPoint, AXValueGetType(sizeAXValue) == .cgSize,
              AXValueGetValue(positionAXValue, .cgPoint, &position), AXValueGetValue(sizeAXValue, .cgSize, &size),
              size.width.isFinite, size.height.isFinite, size.width > 0, size.height > 0 else { return nil }
        return CGRect(origin: position, size: size)
    }

    private func wait<T>(timeout: TimeInterval, label: String, operation: @escaping () throws -> T?) throws -> T {
        let deadline = Date().addingTimeInterval(timeout)
        var lastError: Error?
        repeat {
            do { if let result = try operation() { return result } }
            catch { lastError = error }
            RunLoop.main.run(until: Date().addingTimeInterval(0.12))
        } while Date() < deadline
        if let lastError { throw lastError }
        throw ExperimentalStageError("Timed out after \(String(format: "%.1f", timeout)) seconds waiting for \(label).")
    }
}
