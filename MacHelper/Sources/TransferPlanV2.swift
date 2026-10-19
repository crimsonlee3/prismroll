import Foundation
import CryptoKit
import AVFoundation
import AudioToolbox

/// Immutable schema-2 transfer plan. This is data, not an AX selector list,
/// Quick Sampler private preset, target-track reference, folder path, or command.
struct QuickSamplerTransferPlanV2: Codable {
    static let requiredFormat = "prismroll-quick-sampler-transfer"
    static let requiredSchemaVersion = 2
    static let requiredStrategy = "quickSampler-original-v2"

    let format: String
    let schemaVersion: Int
    let token: String
    let createdUtc: String
    let sourcePrismRollVersion: String
    let requestedStrategy: String
    let receiptSchemaVersion: Int
    let channel: ChannelSpec
    let pattern: PatternSpec
    let sample: SampleSpec
    let midi: MIDISpec
    let files: [BundleFile]
    let source: QuickSamplerSourceV2
    let pitchPolicy: QuickSamplerPitchPolicyV2
    let channelMix: QuickSamplerChannelMixV2
    let profileRequirements: [QuickSamplerV2CalibrationRequirement]
    let calibrationRequirements: [QuickSamplerV2CalibrationRequirement]
    /// Retained only as an empty compatibility display field. It is not V1
    /// validation and must not be used as a legacy exactness claim.
    let mappingRequirements: [String]
    let exactTransferSupported: Bool
    let warnings: [String]
    let unsupportedFeatures: [String]

    func file(named path: String) -> BundleFile? { files.first { $0.path == path } }

    /// Safe local-only header read. It deliberately does not touch assets and
    /// must never be treated as a substitute for `QuickSamplerPlanValidatorV2`.
    static func quickReadHeader(at input: URL) throws -> QuickSamplerTransferHeaderV2 {
        let manifest = try V2BundlePaths.locate(input).manifestURL
        let data = try Data(contentsOf: manifest, options: .mappedIfSafe)
        guard data.count <= 1_048_576 else { throw TransferError.fileLimit("V2 manifest.json exceeds 1 MiB") }
        let header: QuickSamplerTransferHeaderV2
        do { header = try JSONDecoder().decode(QuickSamplerTransferHeaderV2.self, from: data) }
        catch { throw TransferError.invalidManifest("Cannot decode V2 transfer header: \(error.localizedDescription)") }
        guard header.format == requiredFormat, header.schemaVersion == requiredSchemaVersion,
              UUID.validated(header.token) != nil, header.exactTransferSupported == false else {
            throw TransferError.invalidManifest("V2 transfer header is not an unverified schema-2 Quick Sampler plan")
        }
        return header
    }
}

struct QuickSamplerTransferHeaderV2: Codable, Equatable {
    let format: String
    let schemaVersion: Int
    let token: String
    let exactTransferSupported: Bool
}

struct QuickSamplerSourceV2: Codable, Equatable {
    let kind: String
    let sampleRootKey: Int
    let playbackMode: QuickSamplerMode
    let cutItself: Bool
    let portamentoSeconds: Double
    let nativeSlideNoteCount: Int64
    let portamentoNoteCount: Int64
    let noteExpressionCount: Int64
}

struct QuickSamplerPitchPolicyV2: Codable, Equatable {
    let policy: String
    let transposeSemitones: Int
    let scaleMapping: V2ScaleMapping
    let scaleRoot: Int
    let ignoredOutOfRangeOrUnplayableNotes: Int64
}

enum V2ScaleMapping: String, Codable { case off, major, naturalMinor }

struct QuickSamplerChannelMixV2: Codable, Equatable {
    let prismRollGain: Double
    let prismRollPan: Double
    let prismRollPanLaw: String
    let prismRollOutputPair: Int
    let muted: Bool
    let solo: Bool
}

/// Each control remains a hard proof requirement even at its source default.
/// A receiver may only apply a control after an approved profile demonstrated
/// set-and-read-back semantics for that exact field.
enum QuickSamplerV2CalibrationRequirement: String, Codable, CaseIterable, Hashable {
    case gainControlCalibration
    case panControlCalibration
    case rootKeyControlCalibration
    case originalImportCalibration
    case sampleModeControlCalibration
    case outputPairControlCalibration
    case cutItselfControlCalibration
}

struct ApprovedQuickSamplerProfileV2: Equatable {
    let identifier: String
    let provenRequirements: Set<QuickSamplerV2CalibrationRequirement>

    init(identifier: String, provenRequirements: Set<QuickSamplerV2CalibrationRequirement>) {
        self.identifier = identifier
        self.provenRequirements = provenRequirements
    }
}

struct V2Preflight: Equatable {
    let approved: Bool
    let blockers: [String]
}

/// Schema-2 validation result. `validatedV1Equivalent` is intentionally
/// calibration-blocked. It is a convenient validated fixed-asset/MIDI carrier,
/// not evidence that V1 validates V2 or that a legacy exactness flag is true.
struct ValidatedTransferPlanV2 {
    let bundleRoot: URL
    let manifestURL: URL
    let plan: QuickSamplerTransferPlanV2
    let sampleURL: URL
    let midiURL: URL
    let sampleDuration: Double
    let midiSummary: MIDISummary
    let validatedV1Equivalent: ValidatedTransfer
    let calibrationRequirements: [QuickSamplerV2CalibrationRequirement]

    var unsupportedFeatures: [String] { plan.unsupportedFeatures }
    var previewSource: String { "Quick Sampler V2 • \(plan.channel.name)" }

    /// Does not alter the plan. A caller must pass an explicitly approved local
    /// profile; merely enabling a UI control is never an approval.
    func preflight(afterApproving profile: ApprovedQuickSamplerProfileV2?) -> V2Preflight {
        var blockers = plan.unsupportedFeatures
        guard let profile = profile, !profile.identifier.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            blockers.append("no approved Quick Sampler V2 profile")
            return V2Preflight(approved: false, blockers: Array(Set(blockers)).sorted())
        }
        let missing = Set(calibrationRequirements).subtracting(profile.provenRequirements)
        blockers.append(contentsOf: missing.map { "profile missing \($0.rawValue)" })
        return V2Preflight(approved: blockers.isEmpty, blockers: Array(Set(blockers)).sorted())
    }

    /// Produces a transaction-shaped transfer only after V2-specific profile
    /// preflight. The synthetic exact flags live only in this returned carrier;
    /// they are never written to the V2 manifest or exposed by the guarded
    /// `validatedV1Equivalent` property.
    func validatedTransfer(afterApproving profile: ApprovedQuickSamplerProfileV2) throws -> ValidatedTransfer {
        let gate = preflight(afterApproving: profile)
        guard gate.approved else {
            throw TransferError.requiresCalibration("V2 plan cannot use a receiver: \(gate.blockers.joined(separator: ", "))")
        }
        let p = validatedV1Equivalent.payload
        let approvedPayload = TransferPayload(format: TransferPayload.requiredFormat, schemaVersion: TransferPayload.requiredSchemaVersion,
                                              token: p.token, channel: p.channel, pattern: p.pattern, sample: p.sample, midi: p.midi,
                                              files: p.files, recommendedTarget: p.recommendedTarget, importMode: p.importMode,
                                              insertAt: p.insertAt, exactTransferSupported: true, warnings: p.warnings,
                                              unsupportedFeatures: [], mappingRequirements: [])
        return ValidatedTransfer(bundleRoot: bundleRoot, manifestURL: manifestURL, payload: approvedPayload,
                                 sampleURL: sampleURL, midiURL: midiURL, sampleDuration: sampleDuration, midiSummary: midiSummary)
    }
}

/// Explicit V2 validator. BundleValidator is intentionally not called: it
/// accepts schema 1 only, and its private asset helpers are not widened here.
/// This is the public helper-facing V2 SDK name used by the headless dispatcher.
struct TransferPlanV2Validator {
    func load(directoryOrManifest input: URL) throws -> ValidatedTransferPlanV2 {
        let locations = try V2BundlePaths.locate(input)
        let manifestData = try Data(contentsOf: locations.manifestURL, options: .mappedIfSafe)
        guard manifestData.count <= 1_048_576 else { throw TransferError.fileLimit("V2 manifest.json exceeds 1 MiB") }
        try V2ManifestShape.rejectForbiddenFields(in: manifestData)
        let plan: QuickSamplerTransferPlanV2
        do { plan = try JSONDecoder().decode(QuickSamplerTransferPlanV2.self, from: manifestData) }
        catch { throw TransferError.invalidManifest("Cannot decode V2 manifest: \(error.localizedDescription)") }
        try validate(plan)

        guard plan.files.count == TransferLimits.maxFiles,
              let sampleReference = plan.file(named: plan.sample.file),
              let midiReference = plan.file(named: plan.midi.file),
              sampleReference.path == "sample.wav", midiReference.path == "notes.mid",
              sampleReference.path != midiReference.path else {
            throw TransferError.invalidManifest("V2 requires exactly fixed sample.wav and notes.mid assets")
        }
        var total: Int64 = 0
        var assets: [String: URL] = [:]
        for file in plan.files {
            guard assets[file.path] == nil else { throw TransferError.invalidManifest("V2 files contains duplicate paths") }
            assets[file.path] = try verify(file, root: locations.rootURL, total: &total)
        }
        guard let sampleURL = assets["sample.wav"], let midiURL = assets["notes.mid"] else {
            throw TransferError.missingFile("V2 fixed copied assets are missing")
        }
        let duration = try validateWAV(at: sampleURL, expected: plan.sample)
        let midiData = try Data(contentsOf: midiURL, options: .mappedIfSafe)
        guard midiData.count <= TransferLimits.maxMIDIBytes else { throw TransferError.fileLimit("V2 MIDI exceeds 16 MiB") }
        let summary = try MIDIParser().parse(midiData, expectedPatternBeats: plan.pattern.lengthBeats)
        guard summary.ticksPerQuarter == plan.midi.ticksPerQuarter,
              Int64(summary.noteCount) == plan.midi.noteCount, summary.endTick == plan.midi.endTick else {
            throw TransferError.invalidMIDI("V2 MIDI header/count/end tick disagrees with manifest")
        }

        // The equivalent deliberately preserves blockers and false exactness so
        // a legacy transaction cannot mistake a validated V2 file for approved.
        let lockedPayload = TransferPayload(format: TransferPayload.requiredFormat, schemaVersion: TransferPayload.requiredSchemaVersion,
                                            token: plan.token, channel: plan.channel, pattern: plan.pattern, sample: plan.sample,
                                            midi: plan.midi, files: plan.files, importMode: .original, insertAt: .playhead,
                                            exactTransferSupported: false, warnings: plan.warnings,
                                            unsupportedFeatures: plan.unsupportedFeatures,
                                            mappingRequirements: plan.calibrationRequirements.map(\.rawValue))
        let equivalent = ValidatedTransfer(bundleRoot: locations.rootURL, manifestURL: locations.manifestURL,
                                           payload: lockedPayload, sampleURL: sampleURL, midiURL: midiURL,
                                           sampleDuration: duration, midiSummary: summary)
        return ValidatedTransferPlanV2(bundleRoot: locations.rootURL, manifestURL: locations.manifestURL, plan: plan,
                                       sampleURL: sampleURL, midiURL: midiURL, sampleDuration: duration, midiSummary: summary,
                                       validatedV1Equivalent: equivalent, calibrationRequirements: plan.calibrationRequirements)
    }

    private func validate(_ p: QuickSamplerTransferPlanV2) throws {
        guard p.format == QuickSamplerTransferPlanV2.requiredFormat,
              p.schemaVersion == QuickSamplerTransferPlanV2.requiredSchemaVersion,
              UUID.validated(p.token) != nil, p.exactTransferSupported == false,
              p.requestedStrategy == QuickSamplerTransferPlanV2.requiredStrategy,
              p.receiptSchemaVersion == 1,
              !p.createdUtc.isEmpty, p.createdUtc.count <= 128,
              !p.sourcePrismRollVersion.isEmpty, p.sourcePrismRollVersion.count <= 128 else {
            throw TransferError.invalidManifest("V2 plan identity must be schema 2 and unverified")
        }
        guard !p.channel.id.isEmpty, p.channel.id.count <= 256,
              !p.channel.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, p.channel.name.count <= 256,
              p.pattern.lengthBeats.isFinite, p.pattern.lengthBeats > 0, p.pattern.lengthBeats <= TransferLimits.maxPatternBeats,
              p.pattern.lengthTicks > 0, p.pattern.lengthTicks <= TransferLimits.maxMidiTick,
              Int64((p.pattern.lengthBeats * Double(TransferLimits.requiredTicksPerQuarter)).rounded()) == p.pattern.lengthTicks else {
            throw TransferError.invalidManifest("V2 channel or pattern metadata is invalid")
        }
        guard p.sample.file == "sample.wav", p.sample.rootKey >= 0, p.sample.rootKey <= 127,
              p.sample.sampleRate.isFinite, p.sample.sampleRate >= 8_000, p.sample.sampleRate <= 384_000,
              p.sample.frames > 0, p.sample.frames <= TransferLimits.maxFrames,
              p.sample.channels == 1 || p.sample.channels == 2,
              p.sample.durationSeconds.isFinite, p.sample.durationSeconds > 0,
              abs(p.sample.durationSeconds - Double(p.sample.frames) / p.sample.sampleRate) <= 0.0000001,
              p.sample.gain.isFinite, p.sample.gain >= 0, p.sample.gain <= 1,
              p.sample.pan.isFinite, p.sample.pan >= -1, p.sample.pan <= 1,
              p.midi.file == "notes.mid", p.midi.format == 0, p.midi.tracks == 1,
              p.midi.ticksPerQuarter == TransferLimits.requiredTicksPerQuarter,
              p.midi.noteCount >= 0, p.midi.noteCount <= TransferLimits.maxNotes,
              p.midi.endTick == p.pattern.lengthTicks else {
            throw TransferError.invalidManifest("V2 fixed sample or MIDI descriptor is invalid")
        }
        guard p.source.kind == "sample-pcm", p.source.sampleRootKey == p.sample.rootKey,
              p.source.playbackMode == p.sample.playbackMode, p.source.cutItself == p.sample.cutItself,
              p.source.portamentoSeconds.isFinite, p.source.portamentoSeconds >= 0, p.source.portamentoSeconds <= 2,
              [p.source.nativeSlideNoteCount, p.source.portamentoNoteCount, p.source.noteExpressionCount]
                .allSatisfy({ $0 >= 0 && $0 <= TransferLimits.maxNotes }) else {
            throw TransferError.invalidManifest("V2 source attributes are invalid or lost source state")
        }
        guard p.pitchPolicy.policy == "baked-sounding-midi-v1",
              (-24...24).contains(p.pitchPolicy.transposeSemitones), (0...11).contains(p.pitchPolicy.scaleRoot),
              p.pitchPolicy.ignoredOutOfRangeOrUnplayableNotes >= 0,
              p.pitchPolicy.ignoredOutOfRangeOrUnplayableNotes <= TransferLimits.maxNotes else {
            throw TransferError.invalidManifest("V2 pitch policy is invalid")
        }
        guard p.channelMix.prismRollGain.isFinite, p.channelMix.prismRollGain >= 0, p.channelMix.prismRollGain <= 1,
              p.channelMix.prismRollPan.isFinite, p.channelMix.prismRollPan >= -1, p.channelMix.prismRollPan <= 1,
              abs(p.channelMix.prismRollGain - p.sample.gain) <= 0.000001,
              abs(p.channelMix.prismRollPan - p.sample.pan) <= 0.000001,
              p.channelMix.prismRollPanLaw == "prismroll-linear-pan-v1",
              (0..<16).contains(p.channelMix.prismRollOutputPair) else {
            throw TransferError.invalidManifest("V2 channel mix is invalid or disagrees with source metadata")
        }
        let required = Set(QuickSamplerV2CalibrationRequirement.allCases)
        guard Set(p.calibrationRequirements) == required, p.calibrationRequirements.count == required.count,
              Set(p.profileRequirements) == required, p.profileRequirements.count == required.count,
              p.mappingRequirements.isEmpty, uniqueBounded(p.warnings), uniqueBounded(p.unsupportedFeatures) else {
            throw TransferError.invalidManifest("V2 calibration/profile/status requirements are invalid")
        }
    }

    private func verify(_ reference: BundleFile, root: URL, total: inout Int64) throws -> URL {
        guard reference.path == "sample.wav" || reference.path == "notes.mid" else {
            throw TransferError.unsafePath("V2 assets must use fixed filenames")
        }
        let file = try V2BundlePaths.fixedAsset(reference.path, root: root)
        guard reference.bytes >= 0, reference.bytes <= TransferLimits.maxSingleFileBytes else {
            throw TransferError.fileLimit("\(reference.path) has an invalid declared byte count")
        }
        let values = try file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey, .isSymbolicLinkKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true else {
            throw TransferError.unsafePath("\(reference.path) must be a regular non-symlink file")
        }
        let count = Int64(values.fileSize ?? -1)
        guard count == reference.bytes else { throw TransferError.fileLimit("\(reference.path) byte count differs from V2 manifest") }
        total += count
        guard total <= TransferLimits.maxTotalBytes else { throw TransferError.fileLimit("V2 bundle exceeds 768 MiB") }
        guard reference.sha256.range(of: "^[0-9a-f]{64}$", options: .regularExpression) != nil else {
            throw TransferError.invalidManifest("\(reference.path) has an invalid lowercase SHA-256")
        }
        let actual = SHA256.hash(data: try Data(contentsOf: file, options: .mappedIfSafe)).map { String(format: "%02x", $0) }.joined()
        guard actual == reference.sha256 else { throw TransferError.checksumMismatch("V2 SHA-256 mismatch for \(reference.path)") }
        return file
    }

    private func validateWAV(at url: URL, expected: SampleSpec) throws -> Double {
        guard url.pathExtension.lowercased() == "wav" else { throw TransferError.invalidAudio("V2 accepts WAV only") }
        do {
            let audio = try AVAudioFile(forReading: url)
            let stream = audio.fileFormat.streamDescription.pointee
            guard stream.mFormatID == kAudioFormatLinearPCM else { throw TransferError.invalidAudio("V2 WAV must contain PCM") }
            let rate = audio.processingFormat.sampleRate
            guard rate.isFinite, rate >= 8_000, rate <= 384_000, audio.length > 0,
                  abs(rate - expected.sampleRate) < 0.01, audio.length == expected.frames,
                  audio.processingFormat.channelCount == AVAudioChannelCount(expected.channels) else {
                throw TransferError.invalidAudio("V2 WAV metadata disagrees with manifest")
            }
            let duration = Double(audio.length) / rate
            guard abs(duration - expected.durationSeconds) <= 0.0000001,
                  duration >= TransferLimits.minSampleDuration, duration <= TransferLimits.maxSampleDuration else {
                throw TransferError.invalidAudio("V2 WAV duration is out of bounds")
            }
            return duration
        } catch let error as TransferError { throw error }
        catch { throw TransferError.invalidAudio("Cannot read V2 WAV: \(error.localizedDescription)") }
    }

    private func uniqueBounded(_ values: [String]) -> Bool {
        guard values.count <= 128 else { return false }
        return Set(values).count == values.count && values.allSatisfy { !$0.isEmpty && $0.count <= 128 }
    }
}

/// Compatibility spelling for callers drafted before the helper dispatcher was
/// named. New integrations should use `TransferPlanV2Validator`.
typealias QuickSamplerPlanValidatorV2 = TransferPlanV2Validator

/// A small callable self-test entry for helper-owned test dispatch. It does not
/// create a receiver transaction or relax the V2 profile/unsupported gates.
enum TransferPlanV2SelfTest {
    static func validateFixture(directoryOrManifest: URL) throws -> ValidatedTransferPlanV2 {
        try TransferPlanV2Validator().load(directoryOrManifest: directoryOrManifest)
    }
}

private enum V2BundlePaths {
    static func locate(_ input: URL) throws -> (rootURL: URL, manifestURL: URL) {
        let chosen = input.standardizedFileURL
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: chosen.path, isDirectory: &isDirectory) else {
            throw TransferError.missingFile("V2 bundle path does not exist")
        }
        let root = isDirectory.boolValue ? chosen : chosen.deletingLastPathComponent()
        let manifest = isDirectory.boolValue ? root.appendingPathComponent("manifest.json", isDirectory: false) : chosen
        guard manifest.lastPathComponent == "manifest.json" else { throw TransferError.invalidManifest("Select a V2 bundle directory or manifest.json") }
        let rootResolved = root.resolvingSymlinksInPath().standardizedFileURL
        let manifestResolved = manifest.resolvingSymlinksInPath().standardizedFileURL
        guard isDescendant(manifestResolved, of: rootResolved), !isSymlink(root), !isSymlink(manifest) else {
            throw TransferError.unsafePath("V2 manifest resolves outside selected non-symlink bundle")
        }
        return (rootResolved, manifestResolved)
    }

    static func fixedAsset(_ name: String, root: URL) throws -> URL {
        guard name == "sample.wav" || name == "notes.mid" else { throw TransferError.unsafePath("V2 asset filename is not fixed") }
        let candidate = root.appendingPathComponent(name, isDirectory: false).standardizedFileURL
        let resolved = candidate.resolvingSymlinksInPath().standardizedFileURL
        guard isDescendant(resolved, of: root), !isSymlink(candidate) else {
            throw TransferError.unsafePath("V2 fixed asset escapes bundle or is a symlink")
        }
        return resolved
    }

    static func isDescendant(_ url: URL, of root: URL) -> Bool {
        let prefix = root.path.hasSuffix("/") ? root.path : root.path + "/"
        return url.path.hasPrefix(prefix)
    }

    static func isSymlink(_ url: URL) -> Bool {
        (try? url.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == true
    }
}

private enum V2ManifestShape {
    static func rejectForbiddenFields(in data: Data) throws {
        guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw TransferError.invalidManifest("V2 manifest root must be an object")
        }
        let forbidden: Set<String> = ["uiSelector", "selector", "command", "shellCommand", "appleScript",
                                      "targetTrack", "targetTrackName", "targetTrackIndex", "folderPath"]
        guard forbidden.isDisjoint(with: Set(object.keys)) else {
            throw TransferError.invalidManifest("V2 plan may not contain selectors, commands, target tracks, or folder paths")
        }
    }
}
