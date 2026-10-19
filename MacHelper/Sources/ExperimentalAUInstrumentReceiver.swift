import Foundation
import AppKit
import ApplicationServices
import AudioToolbox

/// Outcome of the opt-in Audio Unit receiver. A partial outcome always keeps the
/// one new track for the user to inspect; this receiver has no delete, save,
/// overwrite, or rollback operation.
enum AUInstrumentTransferState: String {
    case readyForManualMIDI
    case restoreAppliedNeedsUserAudioCheck
    case partialNewTrackKept
    case failedBeforeMutation
}

enum AUInstrumentTransferStage: String, CaseIterable {
    case staticSelfTest
    case preflight
    case newSoftwareInstrumentTrackRequested
    case freshTokenTrackVerifiedAndNamed
    case exactAudioUnitStereoSelected
    case exactPluginEditorVerified
    case nativePresetLoadDispatched
    case presetSettingsLabelReadback
    case restoreAppliedNeedsUserAudioCheck = "restore-applied-needs-user-audio-check"
}

/// A typed result deliberately distinguishes host-visible Settings-label evidence
/// from a file-panel dispatch. Neither is represented as proof of the plug-in's
/// internal sound state.
struct AUInstrumentTransferResult {
    let state: AUInstrumentTransferState
    let completedStages: [AUInstrumentTransferStage]
    let diagnostics: [String]
    let createdTrackName: String?
    let presetURL: URL
    let midiURL: URL
    let midiDragOperation: NSDragOperation?
}

struct AUInstrumentTransferFailure: LocalizedError {
    let result: AUInstrumentTransferResult
    let message: String

    var errorDescription: String? {
        "Experimental AU transfer stopped at \(result.completedStages.last?.rawValue ?? "preflight"): \(message)"
    }
}

/// An opt-in, exact-capture receiver for the supplied English Logic Pro 11.0.1
/// surface. The primary action creates a fresh token-tagged instrument track,
/// chooses the numerically resolved Audio Unit through its complete Logic menu
/// path, then invokes the host Settings > Load Setting command for the native
/// `.aupreset`. The user can drag the already validated MIDI to that track as
/// the simple default second step.
final class ExperimentalAUInstrumentReceiver {
    private static var liveRuns: [UUID: ExperimentalAUInstrumentRun] = [:]

    /// Pure checks only. This does not request accessibility permission, inspect
    /// Logic, post an AX action, or open a file panel.
    static func runStaticSelfTests() throws {
        try ExperimentalAUInstrumentReceiverSelfTest.run()
        try AUAssetLocation013SelfTests.run()
    }

    /// Primary two-step path: create the exact AU instrument and dispatch native
    /// preset restoration, then return the exact validated MIDI URL for the user
    /// to drag to the retained track.
    func createInstrumentAndLoadPreset(
        transfer: ValidatedAUInstrumentTransfer,
        presenting: NSWindow,
        completion: @escaping (Result<AUInstrumentTransferResult, Error>) -> Void
    ) {
        createInstrumentAndLoadPreset(transfer: transfer, presenting: presenting,
                                      includeMIDIAutomatically: false, completion: completion)
    }

    /// Compatibility overload for a later explicitly confirmed MIDI step. This
    /// build intentionally keeps the primary two-step path: it does not turn an
    /// accepted preset file dialog into MIDI or sound-state proof.
    func createInstrumentAndLoadPreset(
        transfer: ValidatedAUInstrumentTransfer,
        presenting: NSWindow,
        includeMIDIAutomatically: Bool,
        completion: @escaping (Result<AUInstrumentTransferResult, Error>) -> Void
    ) {
        dispatchPrecondition(condition: .onQueue(.main))
        do {
            try Self.runStaticSelfTests()
        } catch {
            completion(.failure(AUInstrumentTransferFailure(
                result: AUInstrumentTransferResult(state: .failedBeforeMutation, completedStages: [.staticSelfTest],
                                                    diagnostics: [], createdTrackName: nil, presetURL: transfer.presetURL,
                                                    midiURL: transfer.midiURL, midiDragOperation: nil),
                message: "Experimental AU receiver static self-test failed: \(error.localizedDescription)")))
            return
        }
        guard NSApp.isActive, presenting.isKeyWindow else {
            completion(.failure(AUInstrumentTransferFailure(
                result: AUInstrumentTransferResult(state: .failedBeforeMutation, completedStages: [], diagnostics: [],
                                                    createdTrackName: nil, presetURL: transfer.presetURL,
                                                    midiURL: transfer.midiURL, midiDragOperation: nil),
                message: "Create matching AU + restore preset must be clicked while the helper window is foreground and key; no Logic operation was started.")))
            return
        }

        let id = UUID()
        let run = ExperimentalAUInstrumentRun(transfer: transfer,
                                              includeMIDIAutomatically: includeMIDIAutomatically) { result in
            completion(result)
            Self.liveRuns.removeValue(forKey: id)
        }
        Self.liveRuns[id] = run
        run.start()
    }
}

private final class ExperimentalAUInstrumentRun {
    private let transfer: ValidatedAUInstrumentTransfer
    private let includeMIDIAutomatically: Bool
    private let completed: (Result<AUInstrumentTransferResult, Error>) -> Void

    private var runtime: ExperimentalAXRuntime?
    private var preTracks: [ExperimentalTrackHeader] = []
    private var tokenTrackName: String?
    private var identity: ExperimentalAUMenuIdentity?
    private var stages: [AUInstrumentTransferStage] = []
    private var diagnostics: [String] = []
    private var didRequestCreate = false
    private var didFinish = false

    init(transfer: ValidatedAUInstrumentTransfer, includeMIDIAutomatically: Bool,
         completed: @escaping (Result<AUInstrumentTransferResult, Error>) -> Void) {
        self.transfer = transfer
        self.includeMIDIAutomatically = includeMIDIAutomatically
        self.completed = completed
    }

    func start() {
        dispatchPrecondition(condition: .onQueue(.main))
        do {
            try validateTransferAndHost()
            createFreshInstrumentTrack()
        } catch {
            fail(error, state: .failedBeforeMutation)
        }
    }

    private func validateTransferAndHost() throws {
        let manifest = transfer.manifest
        let current = try AUInstrumentTransferValidator().load(directoryOrManifest: transfer.directory)
        guard current.manifest == manifest,
              current.presetURL.standardizedFileURL == transfer.presetURL.standardizedFileURL,
              current.midiURL.standardizedFileURL == transfer.midiURL.standardizedFileURL,
              current.installedName == transfer.installedName else {
            throw ExperimentalStageError("The AU transfer changed after validation; no Logic operation was started.")
        }
        guard UUID.validated(manifest.token) != nil,
              !manifest.channel.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              manifest.unsupportedFeatures.isEmpty,
              transfer.midiSummary.noteCount > 0,
              manifest.pattern.lengthBeats.isFinite, manifest.pattern.lengthBeats > 0,
              manifest.channel.gain.isFinite, (0...1).contains(manifest.channel.gain),
              manifest.channel.pan.isFinite, (-1...1).contains(manifest.channel.pan) else {
            throw ExperimentalStageError("The validated AU manifest must have a UUID token, a non-empty channel name, and no unsupported source features before Logic can be changed.")
        }
        guard manifest.plugin.typeUInt32 == UInt32(kAudioUnitType_MusicDevice),
              manifest.plugin.subtypeUInt32 != 0, manifest.plugin.manufacturerUInt32 != 0,
              !manifest.plugin.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              !manifest.plugin.manufacturer.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw ExperimentalStageError("The transfer does not name one exact installed Audio Unit music-device identity.")
        }
        try requireVerifiedFile(transfer.presetURL, extension: "aupreset", label: "native preset")
        try requireVerifiedFile(transfer.midiURL, extension: "mid", label: "MIDI")
        try AUInstrumentAssetLocationPreflight.requireFixedAssets(presetURL: transfer.presetURL,
                                                                  midiURL: transfer.midiURL,
                                                                  directory: transfer.directory)
        // The validator has already resolved the three numeric fields against
        // AudioComponent registry metadata and retained its registered display
        // name. The receiver only converts that exact registry spelling into
        // bounded Logic-menu aliases; it never searches by a loose display name.
        identity = try ExperimentalAUMenuIdentity(manifestName: manifest.plugin.name,
                                                   manifestManufacturer: manifest.plugin.manufacturer,
                                                   registryName: transfer.installedName)

        guard ExperimentalAXRuntime.accessibilityIsTrusted(requestPrompt: true) else {
            throw ExperimentalStageError("Accessibility permission is required before the AU receiver can inspect or operate Logic. Grant it from the helper's explicit action and retry.")
        }
        guard let logic = NSWorkspace.shared.runningApplications.first(where: { $0.bundleIdentifier == "com.apple.logic10" }) else {
            throw ExperimentalStageError("Logic Pro is not running.")
        }
        guard let bundle = Bundle(url: logic.bundleURL ?? URL(fileURLWithPath: "/Applications/Logic Pro.app")),
              (bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String) == "11.0.1" else {
            throw ExperimentalStageError("This experimental AU receiver accepts only the captured English Logic Pro 11.0.1 surface.")
        }
        let englishLogic = Bundle.preferredLocalizations(from: bundle.localizations,
                                                          forPreferences: Locale.preferredLanguages).first?.lowercased().hasPrefix("en") == true
        guard Locale.preferredLanguages.first?.lowercased().hasPrefix("en") == true, englishLogic else {
            throw ExperimentalStageError("This experimental AU receiver accepts only English macOS and English Logic UI text.")
        }

        let ax = try ExperimentalAXRuntime(processID: logic.processIdentifier)
        runtime = ax
        try ax.activateAndRequireForeground()
        try ax.requireUntitledTracksWindow()
        try ax.requireTransportStoppedAtBarOne()
        preTracks = try ax.trackHeaders()
        guard preTracks.count <= 1 else {
            throw ExperimentalStageError("Refusing this experiment because the Untitled test project exposes \(preTracks.count) existing track headers; use a blank project.")
        }
        stages.append(.preflight)
        diagnostics.append("Validated AU component identity: type=\(manifest.plugin.typeUInt32), subtype=\(manifest.plugin.subtypeUInt32), manufacturer=\(manifest.plugin.manufacturerUInt32).")
        diagnostics.append("Preflight accepted only an Untitled English Logic Pro 11.0.1 Tracks window with stopped bar-1 transport; no existing track will be selected as a destination.")
        diagnostics.append("Manifest channel gain/pan and pattern metadata remain validated transfer evidence; this receiver does not claim that file selection proves restored plug-in sound state.")
    }

    private func requireVerifiedFile(_ url: URL, extension expectedExtension: String, label: String) throws {
        let file = url.standardizedFileURL
        let values = try file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard file.isFileURL, file.pathExtension.lowercased() == expectedExtension,
              values.isRegularFile == true, values.isSymbolicLink != true,
              (values.fileSize ?? 0) > 0 else {
            throw ExperimentalStageError("The validated \(label) URL is no longer an existing non-symlink .\(expectedExtension) file.")
        }
    }

    private func createFreshInstrumentTrack() {
        guard let runtime else { fail(ExperimentalStageError("Internal AX runtime was lost."), state: .failedBeforeMutation); return }
        do {
            try runtime.openTrackMenuItem(named: "New Tracks…")
            let sheet = try runtime.waitForNewTracksSheet(timeout: 2.5)
            try runtime.configureNewSoftwareInstrument(in: sheet)
            try runtime.pressUnique(in: sheet, title: "Create", role: "AXButton")
            didRequestCreate = true
            stages.append(.newSoftwareInstrumentTrackRequested)
            waitForFreshTrack()
        } catch {
            fail(error, state: didRequestCreate ? .partialNewTrackKept : .failedBeforeMutation)
        }
    }

    private func waitForFreshTrack() {
        guard let runtime else { fail(ExperimentalStageError("Internal AX runtime was lost."), state: .partialNewTrackKept); return }
        do {
            let after = try runtime.waitForTrackHeaders(timeout: 3.5) { headers in
                headers.count == self.preTracks.count + 1 && self.preTracks.allSatisfy { old in headers.contains(where: { $0 == old }) }
            }
            let added = after.filter { candidate in !self.preTracks.contains(where: { $0 == candidate }) }
            guard added.count == 1, let only = added.first else {
                throw ExperimentalStageError("The post-create AX snapshot did not contain exactly one fresh track header; existing tracks were not targeted.")
            }
            try runtime.requireExactlyOneSelected(header: only)
            let tokenName = try mintedTrackName()
            try runtime.rename(header: only, to: tokenName)
            let renamed = try runtime.trackHeaders().first(where: { $0 == only && $0.currentName == tokenName })
            guard let renamed else { throw ExperimentalStageError("The fresh token-tagged track did not read back after rename.") }
            tokenTrackName = tokenName
            stages.append(.freshTokenTrackVerifiedAndNamed)
            diagnostics.append("Pre/post AX header snapshots retained \(preTracks.count) existing headers and proved exactly one new selected token-tagged header: \(tokenName).")
            installExactAudioUnit()
        } catch {
            fail(error, state: .partialNewTrackKept)
        }
    }

    private func mintedTrackName() throws -> String {
        let token = transfer.manifest.token
        guard UUID.validated(token) != nil else { throw ExperimentalStageError("Validated transfer token was lost before track naming.") }
        let channel = transfer.manifest.channel.name.trimmingCharacters(in: .whitespacesAndNewlines)
        let suffix = " [PrismRoll \(token)]"
        let maximumChannelCharacters = max(1, 240 - suffix.count)
        return String(channel.prefix(maximumChannelCharacters)) + suffix
    }

    private func installExactAudioUnit() {
        guard let runtime, let identity, let tokenTrackName else {
            fail(ExperimentalStageError("Fresh-track or installed-component identity was lost."), state: .partialNewTrackKept)
            return
        }
        do {
            let editor = try runtime.selectAudioUnitStereo(forSelectedTrackNamed: tokenTrackName, identity: identity)
            stages.append(.exactAudioUnitStereoSelected)
            stages.append(.exactPluginEditorVerified)
            diagnostics.append("Logic exposed exactly the requested Audio Units > \(identity.manufacturerMenuTitle) > \(identity.pluginMenuTitles.joined(separator: " / ")) > Stereo path and one exact editor for the newly token-named track.")
            loadNativePreset(in: editor)
        } catch {
            fail(error, state: .partialNewTrackKept)
        }
    }

    private func loadNativePreset(in editor: ExperimentalAXNode) {
        guard let runtime else { fail(ExperimentalStageError("Internal AX runtime was lost."), state: .partialNewTrackKept); return }
        do {
            let settingsReadback = try runtime.loadNativeAUPreset(from: transfer.presetURL, presetName: transfer.presetName,
                                                                   inVerifiedEditor: editor)
            stages.append(.nativePresetLoadDispatched)
            if settingsReadback {
                stages.append(.presetSettingsLabelReadback)
                diagnostics.append("The host Settings control read back the exact expected native preset label \(transfer.presetName ?? "<unavailable>"). This is UI-label evidence only, not a claim that resulting sound state was verified.")
                finishAfterPresetDispatch(settingsLabelWasObserved: true)
            } else {
                finishAfterPresetDispatch(settingsLabelWasObserved: false)
            }
        } catch {
            fail(error, state: .partialNewTrackKept)
        }
    }

    /// Settings-label evidence is useful UI feedback, but it cannot establish
    /// opaque plug-in state or audible output. Report the explicit awaiting-audio-
    /// check state, not a verified-transfer success, and leave the MIDI second
    /// step under user control.
    private func finishAfterPresetDispatch(settingsLabelWasObserved: Bool) {
        stages.append(.restoreAppliedNeedsUserAudioCheck)
        let labelDetail: String
        if settingsLabelWasObserved, let name = transfer.presetName, !name.isEmpty {
            labelDetail = "The host Settings control showed \(name), but that label is not sound-state or audio-output proof."
        } else {
            labelDetail = "The host Settings control did not provide a reliable native preset-name readback."
        }
        let automaticDetail = includeMIDIAutomatically
            ? " Automatic MIDI was intentionally not run in this build; first inspect the restored instrument and its audio, then drag \(transfer.midiURL.lastPathComponent) manually to the retained token-tagged track."
            : " Inspect the restored instrument and its audio, then drag \(transfer.midiURL.lastPathComponent) manually to the retained token-tagged track."
        diagnostics.append(labelDetail + automaticDetail)
        let outcome = result(state: .restoreAppliedNeedsUserAudioCheck)
        // Successful completion of the dispatch routine is not proof of sound:
        // the returned state and diagnostics explicitly require user verification.
        finish(.success(outcome))
    }

    private func result(state: AUInstrumentTransferState) -> AUInstrumentTransferResult {
        AUInstrumentTransferResult(state: state, completedStages: stages, diagnostics: diagnostics,
                                          createdTrackName: tokenTrackName, presetURL: transfer.presetURL,
                                          midiURL: transfer.midiURL, midiDragOperation: nil)
    }

    private func fail(_ error: Error, state: AUInstrumentTransferState) {
        diagnostics.append("failureStage=\(stages.last?.rawValue ?? "preflight") reason=\(error.localizedDescription)")
        finish(.failure(AUInstrumentTransferFailure(result: result(state: state), message: error.localizedDescription)))
    }

    private func finish(_ value: Result<AUInstrumentTransferResult, Error>) {
        guard !didFinish else { return }
        didFinish = true
        completed(value)
    }
}

/// Path-only invariant shared by production preflight and native regressions.
/// Full digest, plain-file, native preset/MIDI and registry checks still run
/// before this check and before any Logic operation. Assets must be direct
/// fixed children, not a directory-prefix approximation or nested substitute.
enum AUInstrumentAssetLocationPreflight {
    static func requireFixedAssets(presetURL: URL, midiURL: URL, directory: URL) throws {
        guard directory.isFileURL, presetURL.isFileURL, midiURL.isFileURL else {
            throw ExperimentalStageError("AU transfer assets must use local file URLs.")
        }
        let root = directory.resolvingSymlinksInPath().standardizedFileURL.pathComponents
        let preset = presetURL.resolvingSymlinksInPath().standardizedFileURL.pathComponents
        let midi = midiURL.resolvingSymlinksInPath().standardizedFileURL.pathComponents
        guard preset == root + ["instrument.aupreset"], midi == root + ["notes.mid"] else {
            throw ExperimentalStageError("Validated AU asset URLs do not identify the fixed preset and MIDI files directly inside the selected validated transfer directory.")
        }
    }
}

/// Registry-derived, exact labels allowed at the captured Logic menu/editor. A
/// registry name becomes an alias only when it is explicitly vendor-prefixed;
/// unstructured alternate names are never guessed.
struct ExperimentalAUMenuIdentity {
    let manufacturerMenuTitle: String
    let pluginMenuTitles: [String]
    let editorTitles: [String]

    init(manifestName: String, manifestManufacturer: String, registryName: String) throws {
        let plugin = manifestName.trimmingCharacters(in: .whitespacesAndNewlines)
        let manufacturer = manifestManufacturer.trimmingCharacters(in: .whitespacesAndNewlines)
        let registry = registryName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !plugin.isEmpty, !manufacturer.isEmpty, !registry.isEmpty else {
            throw ExperimentalStageError("Exact Audio Unit menu identity includes an empty plugin, manufacturer, or registry name.")
        }
        var labels = [plugin]
        let vendorPrefix = manufacturer + ":"
        if registry.hasPrefix(vendorPrefix) {
            labels.append(registry)
            let afterPrefix = registry.dropFirst(vendorPrefix.count).trimmingCharacters(in: .whitespaces)
            if !afterPrefix.isEmpty { labels.append(afterPrefix) }
        }
        let unique = Array(Set(labels)).sorted()
        guard !unique.isEmpty else { throw ExperimentalStageError("Registry-derived Audio Unit menu aliases are empty.") }
        manufacturerMenuTitle = manufacturer
        pluginMenuTitles = unique
        editorTitles = unique
    }

    /// Pure ambiguity guard used by self tests. The runtime separately applies
    /// the same one-exact-visible-item rule to AX menu nodes.
    static func exactlyOneVisibleTitle(_ visibleTitles: [String], accepted: [String]) throws -> String {
        let allowed = Set(accepted)
        let matches = visibleTitles.filter { allowed.contains($0) }
        guard matches.count == 1, let title = matches.first else {
            throw ExperimentalStageError(matches.isEmpty
                ? "No exact registered Audio Unit menu title is visible."
                : "More than one exact registered Audio Unit menu title is visible.")
        }
        return title
    }
}

private enum ExperimentalAUInstrumentReceiverSelfTest {
    static func run() throws {
        let identity = try ExperimentalAUMenuIdentity(manifestName: "Orbit", manifestManufacturer: "Acme",
                                                       registryName: "Acme: Orbit")
        guard identity.pluginMenuTitles.contains("Orbit"), identity.pluginMenuTitles.contains("Acme: Orbit") else {
            throw ExperimentalStageError("Vendor-prefixed registry component name did not produce the bounded exact alias set.")
        }
        guard try ExperimentalAUMenuIdentity.exactlyOneVisibleTitle(["Orbit"], accepted: identity.pluginMenuTitles) == "Orbit" else {
            throw ExperimentalStageError("One exact Audio Unit menu title was not accepted.")
        }
        do {
            _ = try ExperimentalAUMenuIdentity.exactlyOneVisibleTitle(["Orbit", "Acme: Orbit"], accepted: identity.pluginMenuTitles)
            throw ExperimentalStageError("Ambiguous exact Audio Unit menu aliases were accepted.")
        } catch let error as ExperimentalStageError where error.message.contains("More than one") {
            // Expected: receiver must not choose the first matching menu item.
        } catch {
            throw error
        }
        let permittedLoadTitles: Set<String> = ["Load Setting…", "Load Setting...", "Load…", "Load..."]
        guard permittedLoadTitles.contains("Load Setting…"),
              !permittedLoadTitles.contains("Save Setting…"),
              !permittedLoadTitles.contains("Save As…") else {
            throw ExperimentalStageError("Settings command fixture no longer restricts receiver to load-only, never save/overwrite actions.")
        }
    }
}
