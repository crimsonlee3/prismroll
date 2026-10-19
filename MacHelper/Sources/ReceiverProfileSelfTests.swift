import Foundation

/// Pure unit tests for the profiled receiver. The existing `SelfTestRunner`
/// supplies its already validated temporary bundle, so these tests never need a
/// running Logic process, Accessibility grant, or command-line argument.
final class ReceiverProfileSelfTests {
    static func run(transfer: ValidatedTransfer) throws {
        try wrongLogicVersionMakesZeroMutations(transfer)
        try missingAccessibilityMakesZeroMutations(transfer)
        try missingApprovedFixtureMakesZeroMutations(transfer)
        try ambiguousSelectorMakesZeroMutations(transfer)
        try wrongNewTokenCannotReachSampleWrite(transfer)
        try existingSelectedTrackCannotBeRenamed(transfer)
        try failedReadbackLeavesFreshTrackAndNeverDeletes(transfer)
        try calibratedSamplePlanUsesAllStagesInOrder(transfer)
    }

    private static func wrongLogicVersionMakesZeroMutations(_ transfer: ValidatedTransfer) throws {
        let driver = PureFakeAXReceiverDriver(transfer: transfer)
        let profile = fixtureProfile()
        let wrong = fixtureLogicProfile(version: "unapproved-test-version")
        let adapter = ProfiledLogicAdapter(driver: driver, approvals: approval(for: profile), logicProfileProvider: { wrong })
        try expectFailure { try TransferTransaction(adapter: adapter).run(transfer) }
        try require(driver.mutations.isEmpty, "wrong Logic version attempted an AX mutation")
    }

    private static func missingAccessibilityMakesZeroMutations(_ transfer: ValidatedTransfer) throws {
        let driver = PureFakeAXReceiverDriver(transfer: transfer, accessibilityTrusted: false)
        let profile = fixtureProfile()
        let adapter = ProfiledLogicAdapter(driver: driver, approvals: approval(for: profile), logicProfileProvider: { fixtureLogicProfile() })
        try expectFailure { try TransferTransaction(adapter: adapter).run(transfer) }
        try require(driver.mutations.isEmpty, "missing Accessibility permission attempted an AX mutation")
    }

    private static func missingApprovedFixtureMakesZeroMutations(_ transfer: ValidatedTransfer) throws {
        let driver = PureFakeAXReceiverDriver(transfer: transfer)
        let profile = fixtureProfile()
        let policy = AXReceiverProfileApprovalPolicy(profiles: [profile], approvedFixtureSHA256: [])
        let adapter = ProfiledLogicAdapter(driver: driver, approvals: policy, logicProfileProvider: { fixtureLogicProfile() })
        try expectFailure { try TransferTransaction(adapter: adapter).run(transfer) }
        try require(driver.mutations.isEmpty, "unapproved fixture attempted an AX mutation")
    }

    private static func ambiguousSelectorMakesZeroMutations(_ transfer: ValidatedTransfer) throws {
        let driver = PureFakeAXReceiverDriver(transfer: transfer, ambiguousSelectorNames: ["projectIdentity"])
        let profile = fixtureProfile()
        let adapter = ProfiledLogicAdapter(driver: driver, approvals: approval(for: profile), logicProfileProvider: { fixtureLogicProfile() })
        try expectFailure { try TransferTransaction(adapter: adapter).run(transfer) }
        try require(driver.mutations.isEmpty, "ambiguous selector attempted an AX mutation")
    }

    private static func wrongNewTokenCannotReachSampleWrite(_ transfer: ValidatedTransfer) throws {
        let driver = PureFakeAXReceiverDriver(transfer: transfer, renameUsesWrongToken: true)
        let profile = fixtureProfile()
        let adapter = ProfiledLogicAdapter(driver: driver, approvals: approval(for: profile), logicProfileProvider: { fixtureLogicProfile() })
        try expectFailure { try TransferTransaction(adapter: adapter).run(transfer) }
        try require(!driver.mutations.contains("sample.open") && !driver.mutations.contains("sample.path"),
                    "a wrong newly created token reached the sample-writing stage")
        try require(!driver.events.contains("delete"), "wrong token test attempted cleanup deletion")
    }

    private static func existingSelectedTrackCannotBeRenamed(_ transfer: ValidatedTransfer) throws {
        let driver = PureFakeAXReceiverDriver(transfer: transfer, leavesExistingTrackSelected: true)
        let profile = fixtureProfile()
        let adapter = ProfiledLogicAdapter(driver: driver, approvals: approval(for: profile), logicProfileProvider: { fixtureLogicProfile() })
        try expectFailure { try TransferTransaction(adapter: adapter).run(transfer) }
        try require(!driver.mutations.contains("track.rename"), "receiver tried to rename an existing selected track")
        try require(!driver.mutations.contains("sample.open"), "old selected track reached a later mutation")
    }

    private static func failedReadbackLeavesFreshTrackAndNeverDeletes(_ transfer: ValidatedTransfer) throws {
        let driver = PureFakeAXReceiverDriver(transfer: transfer, failStringControls: ["samplePath"])
        let profile = fixtureProfile()
        let adapter = ProfiledLogicAdapter(driver: driver, approvals: approval(for: profile), logicProfileProvider: { fixtureLogicProfile() })
        try expectFailure { try TransferTransaction(adapter: adapter).run(transfer) }
        try require(driver.tracksForAssertions.count == 2, "read-back failure did not leave exactly the newly created track for inspection")
        try require(driver.tracksForAssertions.contains(where: { $0.displayName.range(of: transfer.payload.token, options: [.caseInsensitive, .literal]) != nil }),
                    "read-back failure removed or lost the token-tagged fresh track")
        try require(!driver.events.contains("delete"), "read-back failure attempted automatic deletion")
    }

    private static func calibratedSamplePlanUsesAllStagesInOrder(_ transfer: ValidatedTransfer) throws {
        let driver = PureFakeAXReceiverDriver(transfer: transfer)
        let profile = fixtureProfile()
        let adapter = ProfiledLogicAdapter(driver: driver, approvals: approval(for: profile), logicProfileProvider: { fixtureLogicProfile() })
        let receipt = try TransferTransaction(adapter: adapter).run(transfer)
        try require(receipt.token == transfer.payload.token && receipt.noteCount == transfer.midiSummary.noteCount,
                    "profiled receipt lost the token or note count")
        let milestones: [ReceiverStage] = [.preflight, .createTrack, .loadQuickSampler, .mapCalibratedControls, .importMIDI, .verifyRegion, .receipt]
        var previous = -1
        for stage in milestones {
            guard let position = adapter.receiverStages.firstIndex(of: stage), position > previous else {
                throw ReceiverProfileSelfTestFailure("receiver stages omitted or reordered \(stage.rawValue)")
            }
            previous = position
        }
        let actions = driver.mutations
        try requireInOrder(actions, ["track.open", "track.softwareInstrument", "track.count", "track.create", "track.rename",
                                     "quickSampler.select", "sample.open", "sample.path", "sample.confirm",
                                     "quickSampler.root", "quickSampler.mode", "quickSampler.gain", "quickSampler.pan",
                                     "midi.open", "midi.path", "midi.confirm"])
        try require(!driver.events.contains("delete"), "successful receiver attempted automatic deletion")
    }

    private static func approval(for profile: AXReceiverProfile) -> AXReceiverProfileApprovalPolicy {
        let digest = try! profile.fixtureSHA256()
        return AXReceiverProfileApprovalPolicy(profiles: [profile], approvedFixtureSHA256: [digest])
    }

    private static func fixtureLogicProfile(version: String = "test-logic-1.0") -> LogicProfile {
        LogicProfile(bundleIdentifier: "com.apple.logic10", appName: "Logic Pro", processIdentifier: 123,
                     appVersion: version, macOSVersion: "test-macos-1", preferredLanguages: ["en"],
                     currentLanguage: "en", inspectedAt: Date(timeIntervalSince1970: 0))
    }

    /// Synthetic data for the fake driver only. It is neither a Logic selector
    /// capture nor a shipping version fixture.
    private static func fixtureProfile() -> AXReceiverProfile {
        func selector(_ name: String, role: String = "AXButton", action: Bool = false, settable: Bool = false) -> AXReceiverSelector {
            AXReceiverSelector(name: name,
                               path: [AXReceiverPathComponent(role: role, stableIdentifier: "test.\(name)",
                                                              expectedActions: action ? [AXReceiverAction.press.rawValue] : [])],
                               valueMustBeSettable: settable)
        }
        func stringControl(_ name: String, calibration: String? = nil) -> AXReceiverStringControl {
            AXReceiverStringControl(selector: selector(name, role: "AXTextField", settable: true), calibrationIdentifier: calibration)
        }
        func numberControl(_ name: String, calibration: String) -> AXReceiverNumberControl {
            AXReceiverNumberControl(selector: selector(name, role: "AXSlider", settable: true), numericTolerance: 0, calibrationIdentifier: calibration)
        }

        let tracks = AXReceiverTrackInventory(container: selector("tracks", role: "AXGroup"),
                                               header: AXReceiverNodeRule(role: "AXRow", stableIdentifier: "test.trackHeader"),
                                               titleAttribute: .title, selectedAttribute: .selected,
                                               maximumHeaders: 32, maximumHeaderDepth: 2,
                                               renameControl: AXReceiverNodeRule(role: "AXTextField", stableIdentifier: "test.rename", valueMustBeSettable: true),
                                               renameReadbackAttribute: .value, maximumRenameDepth: 2)
        let create = AXReceiverCreateTrackActions(openNewTrackDialog: selector("track.open", action: true),
                                                   softwareInstrumentChoice: selector("track.softwareInstrument", action: true),
                                                   trackCount: numberControl("track.count", calibration: "new-track-count"),
                                                   create: selector("track.create", action: true))
        let midi = AXReceiverFileImportAction(openPanel: selector("midi.open", action: true),
                                               pathField: stringControl("midi.path"), confirm: selector("midi.confirm", action: true),
                                               requiredBasename: "notes.mid")
        let regions = AXReceiverMIDIRegionVerification(container: selector("regions", role: "AXGroup"),
                                                        region: AXReceiverNodeRule(role: "AXRow", stableIdentifier: "test.region"),
                                                        maximumRegions: 32, maximumRegionDepth: 2,
                                                        owningTrackTokenAttribute: .identifier, noteCountAttribute: .value,
                                                        sourcePathAttribute: .description, positionAttribute: .title,
                                                        expectedPosition: "playhead")
        let common = AXReceiverCommonActions(projectIdentity: selector("projectIdentity", role: "AXStaticText"),
                                              projectIdentityAttribute: .value,
                                              transportStopped: AXReceiverReadback(selector: selector("transport", role: "AXStaticText"),
                                                                                   attribute: .value, expectedString: "stopped"),
                                              requiredSafeState: [], trackInventory: tracks, createTrack: create,
                                              midiImport: midi, midiRegionVerification: regions)
        let quick = AXQuickSamplerActions(selectQuickSampler: selector("quickSampler.select", action: true),
                                          instrumentReadback: AXReceiverReadback(selector: selector("quickSampler.instrument", role: "AXStaticText"),
                                                                                attribute: .value, expectedString: "Quick Sampler"),
                                          sampleImport: AXReceiverFileImportAction(openPanel: selector("sample.open", action: true),
                                                                                   pathField: stringControl("samplePath"),
                                                                                   confirm: selector("sample.confirm", action: true),
                                                                                   requiredBasename: "sample.wav"),
                                          loadedSampleAttribute: selector("sample.loaded", role: "AXStaticText"),
                                          loadedSampleReadbackAttribute: .value,
                                          rootKey: numberControl("quickSampler.root", calibration: "root-key"),
                                          playbackMode: stringControl("quickSampler.mode", calibration: "playback-mode"),
                                          playbackModeValues: ["oneShot": "oneShot", "gated": "gated"],
                                          gain: numberControl("quickSampler.gain", calibration: "gain"),
                                          pan: numberControl("quickSampler.pan", calibration: "pan"))
        return AXReceiverProfile(fixtureIdentifier: "synthetic-pure-fake-only", logicVersion: "test-logic-1.0",
                                 macOSVersion: "test-macos-1", language: "en", capabilities: [.quickSampler],
                                 calibrationCapabilities: [.originalImport, .rootKey, .playbackMode, .gain, .pan, .midiPlacement],
                                 commonActions: common, quickSampler: quick)
    }

    private static func requireInOrder(_ actual: [String], _ expected: [String]) throws {
        var cursor = 0
        for item in actual where cursor < expected.count {
            if item == expected[cursor] { cursor += 1 }
        }
        try require(cursor == expected.count, "receiver AX mutations were not in the required stage order: \(actual)")
    }

    private static func expectFailure(_ body: () throws -> Void) throws {
        do { try body() }
        catch { return }
        throw ReceiverProfileSelfTestFailure("expected safe receiver stop did not occur")
    }

    private static func require(_ condition: Bool, _ message: String) throws {
        if !condition { throw ReceiverProfileSelfTestFailure(message) }
    }
}

private struct ReceiverProfileSelfTestFailure: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

/// A stateful but entirely in-memory AX substitute. It records only the methods
/// exposed by `AXReceiverDriving`; no Logic, macOS AX, files, or UI are touched.
private final class PureFakeAXReceiverDriver: AXReceiverDriving {
    let accessibilityTrusted: Bool
    let ambiguousSelectorNames: Set<String>
    let renameUsesWrongToken: Bool
    let leavesExistingTrackSelected: Bool
    let failStringControls: Set<String>
    private let transfer: ValidatedTransfer
    private var connected = false
    private var midiImported = false
    private var token = ""
    private(set) var events: [String] = []
    private(set) var mutations: [String] = []
    private(set) var tracksForAssertions: [AXReceiverTrackSnapshot] = [
        AXReceiverTrackSnapshot(displayName: "Existing Track", stableIdentifier: "existing-track", isSelected: true)
    ]

    init(transfer: ValidatedTransfer, accessibilityTrusted: Bool = true, ambiguousSelectorNames: Set<String> = [],
         renameUsesWrongToken: Bool = false, leavesExistingTrackSelected: Bool = false,
         failStringControls: Set<String> = []) {
        self.transfer = transfer
        self.accessibilityTrusted = accessibilityTrusted
        self.ambiguousSelectorNames = ambiguousSelectorNames
        self.renameUsesWrongToken = renameUsesWrongToken
        self.leavesExistingTrackSelected = leavesExistingTrackSelected
        self.failStringControls = failStringControls
    }

    func isAccessibilityTrusted() -> Bool { accessibilityTrusted }
    func connect(to profile: LogicProfile) throws {
        guard accessibilityTrusted else { throw AXReceiverDriverFailure.accessibilityDenied }
        connected = true
        events.append("connect")
    }
    func waitFor(_ selector: AXReceiverSelector, timing: AXReceiverTiming) throws { try assertUnique(selector) }
    func requireReadback(_ expected: AXReceiverReadback) throws { try assertUnique(expected.selector) }
    func readString(_ selector: AXReceiverSelector, attribute: AXReceiverAttribute) throws -> String {
        try assertUnique(selector)
        switch selector.name {
        case "projectIdentity": return "Fake Project Identity"
        case "quickSampler.instrument": return "Quick Sampler"
        case "sample.loaded": return transfer.sampleURL.lastPathComponent
        default: return "fake"
        }
    }
    func perform(_ selector: AXReceiverSelector, action: AXReceiverAction) throws {
        try assertUnique(selector)
        let name = selector.name
        events.append(name)
        mutations.append(name)
        if name == "track.create" {
            if leavesExistingTrackSelected {
                tracksForAssertions.append(AXReceiverTrackSnapshot(displayName: "Fresh Instrument", stableIdentifier: "fresh-track", isSelected: false))
            } else {
                tracksForAssertions = tracksForAssertions.map { AXReceiverTrackSnapshot(displayName: $0.displayName, stableIdentifier: $0.stableIdentifier, isSelected: false) }
                tracksForAssertions.append(AXReceiverTrackSnapshot(displayName: "Fresh Instrument", stableIdentifier: "fresh-track", isSelected: true))
            }
        } else if name == "midi.confirm" {
            midiImported = true
        }
    }
    func setString(_ control: AXReceiverStringControl, value: String) throws {
        try assertUnique(control.selector)
        events.append(control.selector.name)
        mutations.append(control.selector.name == "samplePath" ? "sample.path" : control.selector.name)
        if failStringControls.contains(control.selector.name) {
            throw AXReceiverDriverFailure.readbackFailed("synthetic string read-back failure")
        }
    }
    func setNumber(_ control: AXReceiverNumberControl, value: Double) throws {
        try assertUnique(control.selector)
        events.append(control.selector.name)
        mutations.append(control.selector.name)
    }
    func tracks(_ inventory: AXReceiverTrackInventory) throws -> [AXReceiverTrackSnapshot] {
        try assertUnique(inventory.container)
        return tracksForAssertions
    }
    func renameSelectedTrack(_ inventory: AXReceiverTrackInventory, expectedOldName: String, newName: String) throws {
        let selected = tracksForAssertions.enumerated().filter { $0.element.isSelected }
        guard selected.count == 1, let pair = selected.first, pair.element.displayName == expectedOldName else {
            throw AXReceiverDriverFailure.invalidSnapshot("synthetic old-track proof failed")
        }
        events.append("track.rename")
        mutations.append("track.rename")
        let replacement = renameUsesWrongToken ? "PRISM-WRONG-TOKEN • Fake" : newName
        token = replacement
        tracksForAssertions[pair.offset] = AXReceiverTrackSnapshot(displayName: replacement,
                                                                     stableIdentifier: pair.element.stableIdentifier,
                                                                     isSelected: true)
    }
    func regions(_ verification: AXReceiverMIDIRegionVerification) throws -> [AXReceiverRegionSnapshot] {
        try assertUnique(verification.container)
        guard midiImported else { throw AXReceiverDriverFailure.invalidSnapshot("synthetic MIDI has not been imported") }
        let extracted = token.replacingOccurrences(of: "PRISM-", with: "").components(separatedBy: " •").first ?? ""
        return [AXReceiverRegionSnapshot(owningTrackToken: extracted, noteCount: Int64(transfer.midiSummary.noteCount),
                                         sourcePath: transfer.midiURL.path, position: "playhead")]
    }

    private func assertUnique(_ selector: AXReceiverSelector) throws {
        guard connected || selector.name == "projectIdentity" || selector.name == "transport" else {
            throw AXReceiverDriverFailure.notConnected
        }
        if ambiguousSelectorNames.contains(selector.name) {
            throw AXReceiverDriverFailure.ambiguousElement("synthetic ambiguous selector \(selector.name)")
        }
    }
}
