import Foundation
import CryptoKit

/// The receiver supports profile-defined targets. A profile may advertise a future
/// target without granting the v1 sample-only adapter any controls for it.
enum ReceiverProfileCapability: String, Codable, CaseIterable {
    case quickSampler
    case thirdPartyAU
}

/// Individually reviewed target mappings. A profile must list each field it has
/// demonstrated through set-and-read-back on its disposable host fixture.
enum ReceiverCalibrationField: String, Codable, CaseIterable, Hashable {
    case originalImport
    case rootKey
    case playbackMode
    case gain
    case pan
    case output
    case cutItself
    case midiPlacement
}

/// Internal receiver phases. These are intentionally separate from
/// `TransactionStage`: they document the concrete AX safety boundary.
enum ReceiverStage: String, Codable, CaseIterable {
    case preflight
    case createTrack
    case proveFreshTrack
    case loadQuickSampler
    case mapCalibratedControls
    case importMIDI
    case verifyRegion
    case receipt
}

enum AXReceiverAttribute: String, Codable, CaseIterable {
    case title = "AXTitle"
    case value = "AXValue"
    case description = "AXDescription"
    case identifier = "AXIdentifier"
    case selected = "AXSelected"
}

enum AXReceiverAction: String, Codable, CaseIterable {
    case press = "AXPress"
}

/// One exact step in a profile-owned AX path. There is deliberately no fuzzy
/// label matching, ordinal lookup, coordinate, keystroke, or payload selector.
struct AXReceiverPathComponent: Codable, Equatable {
    let role: String
    let stableIdentifier: String?
    let exactTitle: String?
    let exactDescription: String?
    let subrole: String?
    let expectedActions: [String]
    let maximumDirectChildren: Int

    init(role: String, stableIdentifier: String? = nil, exactTitle: String? = nil, exactDescription: String? = nil,
         subrole: String? = nil, expectedActions: [String] = [],
         maximumDirectChildren: Int = 256) {
        self.role = role
        self.stableIdentifier = stableIdentifier
        self.exactTitle = exactTitle
        self.exactDescription = exactDescription
        self.subrole = subrole
        self.expectedActions = expectedActions
        self.maximumDirectChildren = maximumDirectChildren
    }

    func validate(_ label: String) throws {
        guard !role.isEmpty, maximumDirectChildren > 0, maximumDirectChildren <= 4_096 else {
            throw ReceiverProfileFailure.invalidProfile("\(label) has an invalid role or child bound.")
        }
        guard stableIdentifier?.isEmpty == false || exactTitle?.isEmpty == false || exactDescription?.isEmpty == false || subrole?.isEmpty == false else {
            throw ReceiverProfileFailure.invalidProfile("\(label) must anchor role with a stable identifier, exact title/description, or subrole.")
        }
        guard Set(expectedActions).count == expectedActions.count else {
            throw ReceiverProfileFailure.invalidProfile("\(label) repeats an expected AX action.")
        }
    }
}

/// A path starts beneath the Logic application element and must resolve to
/// exactly one element at every component.
struct AXReceiverSelector: Codable, Equatable {
    let name: String
    let path: [AXReceiverPathComponent]
    let valueMustBeSettable: Bool

    init(name: String, path: [AXReceiverPathComponent], valueMustBeSettable: Bool = false) {
        self.name = name
        self.path = path
        self.valueMustBeSettable = valueMustBeSettable
    }

    func validate() throws {
        guard !name.isEmpty, !path.isEmpty, path.count <= 24 else {
            throw ReceiverProfileFailure.invalidProfile("Selector \(name) has an empty or unbounded path.")
        }
        for (index, component) in path.enumerated() {
            try component.validate("selector \(name) component \(index)")
        }
    }
}

/// A bounded matcher used only below an already exact profile selector.
struct AXReceiverNodeRule: Codable, Equatable {
    let role: String
    let stableIdentifier: String?
    let exactTitle: String?
    let exactDescription: String?
    let subrole: String?
    let expectedActions: [String]
    let valueMustBeSettable: Bool

    init(role: String, stableIdentifier: String? = nil, exactTitle: String? = nil, exactDescription: String? = nil,
         subrole: String? = nil, expectedActions: [String] = [],
         valueMustBeSettable: Bool = false) {
        self.role = role
        self.stableIdentifier = stableIdentifier
        self.exactTitle = exactTitle
        self.exactDescription = exactDescription
        self.subrole = subrole
        self.expectedActions = expectedActions
        self.valueMustBeSettable = valueMustBeSettable
    }

    func validate(_ label: String) throws {
        guard !role.isEmpty,
              stableIdentifier?.isEmpty == false || exactTitle?.isEmpty == false || exactDescription?.isEmpty == false || subrole?.isEmpty == false else {
            throw ReceiverProfileFailure.invalidProfile("\(label) is not uniquely anchored.")
        }
        guard Set(expectedActions).count == expectedActions.count else {
            throw ReceiverProfileFailure.invalidProfile("\(label) repeats an expected AX action.")
        }
    }
}

struct AXReceiverTiming: Codable, Equatable {
    let maximumWaitMilliseconds: Int
    let pollMilliseconds: Int

    init(maximumWaitMilliseconds: Int = 2_000, pollMilliseconds: Int = 50) {
        self.maximumWaitMilliseconds = maximumWaitMilliseconds
        self.pollMilliseconds = pollMilliseconds
    }

    func validate() throws {
        guard (50...10_000).contains(maximumWaitMilliseconds),
              (10...500).contains(pollMilliseconds), pollMilliseconds <= maximumWaitMilliseconds else {
            throw ReceiverProfileFailure.invalidProfile("AX timing must be finite and bounded.")
        }
    }
}

/// A static value expected from the current project UI. These checks are used
/// for stopped transport and fixture-specific safe-state indicators.
struct AXReceiverReadback: Codable, Equatable {
    let selector: AXReceiverSelector
    let attribute: AXReceiverAttribute
    let expectedString: String?
    let expectedNumber: Double?
    let expectedBoolean: Bool?
    let numericTolerance: Double?

    init(selector: AXReceiverSelector, attribute: AXReceiverAttribute,
         expectedString: String? = nil, expectedNumber: Double? = nil,
         expectedBoolean: Bool? = nil, numericTolerance: Double? = nil) {
        self.selector = selector
        self.attribute = attribute
        self.expectedString = expectedString
        self.expectedNumber = expectedNumber
        self.expectedBoolean = expectedBoolean
        self.numericTolerance = numericTolerance
    }

    func validate(_ label: String) throws {
        try selector.validate()
        let count = [expectedString != nil, expectedNumber != nil, expectedBoolean != nil].filter { $0 }.count
        guard count == 1 else {
            throw ReceiverProfileFailure.invalidProfile("\(label) must have exactly one expected read-back value.")
        }
        if let tolerance = numericTolerance {
            guard expectedNumber != nil, tolerance >= 0, tolerance <= 1 else {
                throw ReceiverProfileFailure.invalidProfile("\(label) has an invalid numeric tolerance.")
            }
        }
    }
}

struct AXReceiverStringControl: Codable, Equatable {
    let selector: AXReceiverSelector
    let readbackAttribute: AXReceiverAttribute
    let calibrationIdentifier: String?

    init(selector: AXReceiverSelector, readbackAttribute: AXReceiverAttribute = .value,
         calibrationIdentifier: String? = nil) {
        self.selector = selector
        self.readbackAttribute = readbackAttribute
        self.calibrationIdentifier = calibrationIdentifier
    }

    func validate(_ label: String, requiresCalibration: Bool = false) throws {
        try selector.validate()
        guard selector.valueMustBeSettable else {
            throw ReceiverProfileFailure.invalidProfile("\(label) must require AXValue settable.")
        }
        if requiresCalibration {
            guard calibrationIdentifier?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false else {
                throw ReceiverProfileFailure.invalidProfile("\(label) has no approved calibration identifier.")
            }
        }
    }
}

enum AXReceiverNumericRepresentation: String, Codable {
    case number
    case integerText
}

struct AXReceiverNumberControl: Codable, Equatable {
    let selector: AXReceiverSelector
    let readbackAttribute: AXReceiverAttribute
    let numericTolerance: Double
    let calibrationIdentifier: String
    let valueRepresentation: AXReceiverNumericRepresentation

    init(selector: AXReceiverSelector, readbackAttribute: AXReceiverAttribute = .value,
         numericTolerance: Double = 0, calibrationIdentifier: String,
         valueRepresentation: AXReceiverNumericRepresentation = .number) {
        self.selector = selector
        self.readbackAttribute = readbackAttribute
        self.numericTolerance = numericTolerance
        self.calibrationIdentifier = calibrationIdentifier
        self.valueRepresentation = valueRepresentation
    }

    func integerText(for value: Double) throws -> String {
        guard valueRepresentation == .integerText, value.isFinite,
              value.rounded() == value, abs(value) <= 9_007_199_254_740_991 else {
            throw ReceiverProfileFailure.invalidProfile("Integer-text control needs a finite exact integer.")
        }
        return String(Int64(value))
    }

    func validate(_ label: String) throws {
        try selector.validate()
        if valueRepresentation == .integerText {
            guard selector.path.last?.role == "AXTextField", numericTolerance == 0 else {
                throw ReceiverProfileFailure.invalidProfile("Integer-text control must be an exact text-field read-back.")
            }
        }
        guard selector.valueMustBeSettable, numericTolerance >= 0, numericTolerance <= 1,
              !calibrationIdentifier.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw ReceiverProfileFailure.invalidProfile("\(label) is not a calibrated, settable numeric control.")
        }
    }
}

struct AXReceiverFileImportAction: Codable, Equatable {
    /// Opens one fixture-captured native file panel. The only value set later is
    /// the already hash-validated, bundle-local path supplied by the adapter.
    let openPanel: AXReceiverSelector
    let pathField: AXReceiverStringControl
    let confirm: AXReceiverSelector
    let requiredBasename: String

    func validate(_ label: String) throws {
        try openPanel.validate()
        try pathField.validate("\(label) path field")
        try confirm.validate()
        guard !requiredBasename.isEmpty, !requiredBasename.contains("/"), !requiredBasename.contains("\\") else {
            throw ReceiverProfileFailure.invalidProfile("\(label) has an unsafe required basename.")
        }
    }
}

struct AXReceiverTrackInventory: Codable, Equatable {
    let container: AXReceiverSelector
    let header: AXReceiverNodeRule
    let titleAttribute: AXReceiverAttribute
    let selectedAttribute: AXReceiverAttribute
    let maximumHeaders: Int
    let maximumHeaderDepth: Int
    let renameControl: AXReceiverNodeRule
    let renameReadbackAttribute: AXReceiverAttribute
    let maximumRenameDepth: Int

    func validate() throws {
        try container.validate()
        try header.validate("track header matcher")
        try renameControl.validate("track rename matcher")
        guard renameControl.valueMustBeSettable else {
            throw ReceiverProfileFailure.invalidProfile("Track rename control must require AXValue settable.")
        }
        guard (1...1_024).contains(maximumHeaders), (1...12).contains(maximumHeaderDepth),
              (1...12).contains(maximumRenameDepth) else {
            throw ReceiverProfileFailure.invalidProfile("Track inventory bounds are invalid.")
        }
    }
}

struct AXReceiverCreateTrackActions: Codable, Equatable {
    let openNewTrackDialog: AXReceiverSelector
    let softwareInstrumentChoice: AXReceiverSelector
    let trackCount: AXReceiverNumberControl
    let create: AXReceiverSelector

    func validate() throws {
        try openNewTrackDialog.validate()
        try softwareInstrumentChoice.validate()
        try trackCount.validate("new-track count")
        try create.validate()
    }
}

/// The profile must make a token-track association visible through explicitly
/// captured AX attributes. If Logic does not expose this, MIDI import is gated.
struct AXReceiverMIDIRegionVerification: Codable, Equatable {
    let container: AXReceiverSelector
    let region: AXReceiverNodeRule
    let maximumRegions: Int
    let maximumRegionDepth: Int
    let owningTrackTokenAttribute: AXReceiverAttribute
    let noteCountAttribute: AXReceiverAttribute
    let sourcePathAttribute: AXReceiverAttribute
    let positionAttribute: AXReceiverAttribute
    let expectedPosition: String

    func validate() throws {
        try container.validate()
        try region.validate("MIDI region matcher")
        guard (1...1_024).contains(maximumRegions), (1...12).contains(maximumRegionDepth),
              !expectedPosition.isEmpty else {
            throw ReceiverProfileFailure.invalidProfile("MIDI-region verification bounds or position are invalid.")
        }
    }
}

/// Controls that are common to all future targets. There are intentionally no
/// speculative AU browser or preset controls in this v1 profile model.
struct AXReceiverCommonActions: Codable, Equatable {
    let projectIdentity: AXReceiverSelector
    let projectIdentityAttribute: AXReceiverAttribute
    let transportStopped: AXReceiverReadback
    let requiredSafeState: [AXReceiverReadback]
    let trackInventory: AXReceiverTrackInventory
    let createTrack: AXReceiverCreateTrackActions
    let midiImport: AXReceiverFileImportAction
    let midiRegionVerification: AXReceiverMIDIRegionVerification

    func validate() throws {
        try projectIdentity.validate()
        try transportStopped.validate("transport stopped read-back")
        for (index, item) in requiredSafeState.enumerated() {
            try item.validate("safe-state read-back \(index)")
        }
        try trackInventory.validate()
        try createTrack.validate()
        try midiImport.validate("MIDI import")
        try midiRegionVerification.validate()
    }
}

struct AXQuickSamplerActions: Codable, Equatable {
    let selectQuickSampler: AXReceiverSelector
    let instrumentReadback: AXReceiverReadback
    let sampleImport: AXReceiverFileImportAction
    let loadedSampleAttribute: AXReceiverSelector
    let loadedSampleReadbackAttribute: AXReceiverAttribute
    let rootKey: AXReceiverNumberControl
    let playbackMode: AXReceiverStringControl
    /// Maps the payload's declared mode raw value to the exact fixture-captured
    /// AXValue. A mode outside this map is a hard stop.
    let playbackModeValues: [String: String]
    let gain: AXReceiverNumberControl
    let pan: AXReceiverNumberControl

    func validate() throws {
        try selectQuickSampler.validate()
        try instrumentReadback.validate("Quick Sampler instrument read-back")
        try sampleImport.validate("Quick Sampler sample import")
        try loadedSampleAttribute.validate()
        try rootKey.validate("Quick Sampler root key")
        try playbackMode.validate("Quick Sampler playback mode", requiresCalibration: true)
        try gain.validate("Quick Sampler gain")
        try pan.validate("Quick Sampler pan")
        guard !playbackModeValues.isEmpty,
              playbackModeValues.allSatisfy({ !$0.key.isEmpty && !$0.value.isEmpty }) else {
            throw ReceiverProfileFailure.invalidProfile("Quick Sampler has no calibrated playback-mode mapping.")
        }
    }
}

/// A reviewed, immutable fixture for exactly one Logic/macOS/UI-language tuple.
/// Its digest is approval material, not data supplied by a transfer bundle.
struct AXReceiverProfile: Codable, Equatable {
    static let schemaVersion = 1

    let schema: Int
    let fixtureIdentifier: String
    let logicBundleIdentifier: String
    let logicVersion: String
    let macOSVersion: String
    let language: String
    let capabilities: [ReceiverProfileCapability]
    let calibrationCapabilities: [ReceiverCalibrationField]
    let timing: AXReceiverTiming
    let commonActions: AXReceiverCommonActions
    let quickSampler: AXQuickSamplerActions?

    init(schema: Int = AXReceiverProfile.schemaVersion, fixtureIdentifier: String,
         logicBundleIdentifier: String = "com.apple.logic10", logicVersion: String,
         macOSVersion: String, language: String, capabilities: [ReceiverProfileCapability],
         calibrationCapabilities: [ReceiverCalibrationField] = [],
         timing: AXReceiverTiming = AXReceiverTiming(), commonActions: AXReceiverCommonActions,
         quickSampler: AXQuickSamplerActions?) {
        self.schema = schema
        self.fixtureIdentifier = fixtureIdentifier
        self.logicBundleIdentifier = logicBundleIdentifier
        self.logicVersion = logicVersion
        self.macOSVersion = macOSVersion
        self.language = language
        self.capabilities = capabilities
        self.calibrationCapabilities = calibrationCapabilities
        self.timing = timing
        self.commonActions = commonActions
        self.quickSampler = quickSampler
    }

    func matches(_ observed: LogicProfile) -> Bool {
        return observed.bundleIdentifier == logicBundleIdentifier &&
            observed.appVersion == logicVersion &&
            observed.macOSVersion == macOSVersion &&
            observed.currentLanguage == language
    }

    func supports(_ capability: ReceiverProfileCapability) -> Bool {
        return capabilities.contains(capability)
    }

    func fixtureSHA256() throws -> String {
        try validateStructure()
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        let data = try encoder.encode(self)
        return SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    func validateStructure() throws {
        guard schema == AXReceiverProfile.schemaVersion,
              !fixtureIdentifier.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              logicBundleIdentifier == "com.apple.logic10",
              !logicVersion.isEmpty, !macOSVersion.isEmpty, !language.isEmpty,
              Set(capabilities).count == capabilities.count,
              Set(calibrationCapabilities).count == calibrationCapabilities.count else {
            throw ReceiverProfileFailure.invalidProfile("Profile identity is incomplete or unsupported.")
        }
        try timing.validate()
        try commonActions.validate()
        if supports(.quickSampler) {
            guard let quickSampler = quickSampler else {
                throw ReceiverProfileFailure.invalidProfile("Quick Sampler capability lacks its calibrated controls.")
            }
            try quickSampler.validate()
        } else if quickSampler != nil {
            throw ReceiverProfileFailure.invalidProfile("Quick Sampler controls are present without the Quick Sampler capability.")
        }
    }
}

/// The whitelist is compiled/reviewed independently from profile JSON. Matching
/// a version tuple alone never enables mutation.
struct AXReceiverProfileApprovalPolicy {
    let profiles: [AXReceiverProfile]
    let approvedFixtureSHA256: Set<String>

    init(profiles: [AXReceiverProfile], approvedFixtureSHA256: Set<String>) {
        self.profiles = profiles
        self.approvedFixtureSHA256 = Set(approvedFixtureSHA256.map { $0.lowercased() })
    }

    func approvedProfile(for observed: LogicProfile, capability: ReceiverProfileCapability) throws -> AXReceiverProfile {
        var candidates: [AXReceiverProfile] = []
        for profile in profiles {
            try profile.validateStructure()
            guard profile.matches(observed), profile.supports(capability),
                  approvedFixtureSHA256.contains(try profile.fixtureSHA256()) else { continue }
            candidates.append(profile)
        }
        guard candidates.count == 1, let profile = candidates.first else {
            throw ReceiverProfileFailure.noApprovedFixture("No single approved AX fixture matches this exact Logic, macOS, and UI-language tuple.")
        }
        return profile
    }

    /// There are intentionally no shipping profile fixtures or approved digests
    /// yet. This is the only policy production code should use until a reviewed
    /// real-host fixture is compiled into the app.
    static let shipping = AXReceiverProfileApprovalPolicy(profiles: [], approvedFixtureSHA256: [])
}

enum ReceiverProfileFailure: Error, LocalizedError, Equatable {
    case invalidProfile(String)
    case noApprovedFixture(String)

    var errorDescription: String? {
        switch self {
        case .invalidProfile(let message), .noApprovedFixture(let message): return message
        }
    }
}
