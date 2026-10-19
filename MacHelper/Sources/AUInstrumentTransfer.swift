import Foundation
import CryptoKit
import AudioToolbox
import AudioUnit

/// Version-1, local-only handoff for one installed third-party Audio Unit preset
/// plus a standard MIDI rendition. It contains no Logic selectors, track target,
/// executable command, or promise that a preset file can create a Logic track.
struct AUInstrumentTransferManifest: Codable, Equatable {
    static let requiredFormat = "prismroll-au-instrument-transfer"
    static let requiredSchemaVersion = 1
    static let requiredSourceVersion = "0.1.12"
    static let supportedSourceVersions: Set<String> = ["0.1.10", "0.1.11", "0.1.12"]
    static let requiredPluginFormat = "AudioUnit"
    static let requiredMIDIPitchPolicy = "sounding-pitch-baked-once"

    let format: String
    let schemaVersion: Int
    let token: String
    let sourcePrismRollVersion: String
    let channel: AUInstrumentTransferChannel
    let plugin: AUInstrumentTransferPlugin
    let pattern: AUInstrumentTransferPattern
    let assets: AUInstrumentTransferAssets
    let warnings: [String]
    let unsupportedFeatures: [String]
    let midiPitchPolicy: String
}

struct AUInstrumentTransferChannel: Codable, Equatable {
    let name: String
    let id: String
    let gain: Double
    let pan: Double
    let outputPair: Int
}

/// Numeric component identity is authoritative. The two display strings retain
/// the exported catalog intent and are shown beside the actual registry display
/// identity, but are not used as brittle component selectors: AudioComponent
/// names can differ in whitespace, case, vendor prefix, or version suffix.
struct AUInstrumentTransferPlugin: Codable, Equatable {
    let name: String
    let manufacturer: String
    let typeUInt32: UInt32
    let subtypeUInt32: UInt32
    let manufacturerUInt32: UInt32
    let format: String

    var componentDescription: AudioComponentDescription {
        AudioComponentDescription(componentType: typeUInt32,
                                  componentSubType: subtypeUInt32,
                                  componentManufacturer: manufacturerUInt32,
                                  componentFlags: 0,
                                  componentFlagsMask: 0)
    }
}

struct AUInstrumentTransferPattern: Codable, Equatable {
    let lengthBeats: Double
    /// The native writer intentionally serializes this as `4.0`; keep it a
    /// finite integral Double rather than relying on JSONDecoder coercing it to
    /// an Int.
    let beatsPerBar: Double
}

struct AUInstrumentTransferAssets: Codable, Equatable {
    let preset: AUInstrumentTransferAsset
    let midi: AUInstrumentTransferAsset
}

struct AUInstrumentTransferAsset: Codable, Equatable {
    let file: String
    let bytes: Int64
    let sha256: String
}

/// A registry record deliberately contains only component metadata. No source
/// AudioUnit is opened, initialized, rendered, or otherwise instantiated while
/// checking an AU transfer bundle.
struct AUInstalledInstrument: Equatable {
    let name: String
    let manufacturer: String
    let typeUInt32: UInt32
    let subtypeUInt32: UInt32
    let manufacturerUInt32: UInt32

    var installedName: String { "\(manufacturer): \(name)" }

    /// A component may enter only when all three AudioComponent description
    /// numbers match. Registry strings are display metadata, never an alternate
    /// component selector that could substitute an arbitrary same-named plug-in.
    func hasExactIdentity(of requested: AUInstrumentTransferPlugin) -> Bool {
        typeUInt32 == requested.typeUInt32 &&
        subtypeUInt32 == requested.subtypeUInt32 &&
        manufacturerUInt32 == requested.manufacturerUInt32
    }
}

/// Result produced only after fixed assets, native AU preset identity, MIDI,
/// and the local AudioComponent registry all pass validation.
struct ValidatedAUInstrumentTransfer {
    let manifest: AUInstrumentTransferManifest
    let presetURL: URL
    let midiURL: URL
    let presetName: String?
    let midiSummary: MIDISummary
    let directory: URL
    let installedName: String

    static let externalPluginSampleWarning =
        "External plug-in samples are not embedded; the matching installed plug-in library is required."

    var sourceTitle: String {
        "\(manifest.channel.name) • \(manifest.token)"
    }

    /// The exporter may add specific warnings; this baseline warning is retained
    /// even for opaque third-party state because a .aupreset cannot embed or prove
    /// the availability of an external plug-in's library/sample content.
    var displayWarnings: [String] {
        Array(Set(manifest.warnings + [Self.externalPluginSampleWarning])).sorted()
    }

    /// Native preset and MIDI file drags are intentionally unavailable when the
    /// source reports any semantics outside the basic-note transfer scope (for
    /// example native slides, modulation, note expression, or portamento).
    var isNativeDragEligible: Bool { manifest.unsupportedFeatures.isEmpty }

    var nativeDragDisabledReason: String {
        guard !isNativeDragEligible else { return "" }
        return "Unsupported source features: " + manifest.unsupportedFeatures.joined(separator: ", ")
    }
}

struct AUInstrumentTransferLimits {
    static let maxManifestBytes = 1_048_576
    static let maxAssetBytes: Int64 = 512 * 1024 * 1024
    static let maxTotalAssetBytes: Int64 = 768 * 1024 * 1024
    static let maxMIDIBytes = TransferLimits.maxMIDIBytes
    static let maxStringLength = 256
    static let maxStatusEntries = 128
}

/// Strict v1 receiver-side validator. `catalogLookup` is injectable solely for
/// pure tests; its production default uses AudioComponentFindNext plus
/// AudioComponentCopyName and never instantiates the selected Audio Unit.
struct AUInstrumentTransferValidator {
    typealias CatalogLookup = (AUInstrumentTransferPlugin) -> [AUInstalledInstrument]

    private let catalogLookup: CatalogLookup

    init(catalogLookup: CatalogLookup? = nil) {
        self.catalogLookup = catalogLookup ?? { plugin in Self.lookupInstalledComponent(plugin) }
    }

    /// Test-only catalog for the native C++ interop fixture. It is deliberately
    /// pinned to that fixture's complete registry identity rather than accepting
    /// an arbitrary manifest. Production UI and normal validation must continue
    /// to use `AUInstrumentTransferValidator()` and the live registry lookup.
    static func fixtureOnlyValidator() -> AUInstrumentTransferValidator {
        let fixture = AUInstrumentTransferPlugin(name: "Transfer fixture", manufacturer: "PrismRoll Test",
                                                 typeUInt32: 0x6175_6d75, subtypeUInt32: 1_413_829_460,
                                                 manufacturerUInt32: 1_349_677_933, format: "AudioUnit")
        return AUInstrumentTransferValidator(catalogLookup: { request in
            guard request == fixture else { return [] }
            return [AUInstalledInstrument(name: fixture.name, manufacturer: fixture.manufacturer,
                                          typeUInt32: fixture.typeUInt32, subtypeUInt32: fixture.subtypeUInt32,
                                          manufacturerUInt32: fixture.manufacturerUInt32)]
        })
    }

    /// Dedicated CLI-test hook for `--validate-au-fixture`; this must not be
    /// wired into ordinary bundle loading because it fakes a single installed AU.
    static func validateFixtureForHeadlessTest(directoryOrManifest: URL) throws -> ValidatedAUInstrumentTransfer {
        try fixtureOnlyValidator().load(directoryOrManifest: directoryOrManifest)
    }

    func load(directoryOrManifest input: URL) throws -> ValidatedAUInstrumentTransfer {
        let paths = try AUInstrumentBundlePaths.locate(input)
        try AUInstrumentBundlePaths.requireOnlyFixedFiles(in: paths.directory)

        let manifestData = try Data(contentsOf: paths.manifestURL, options: .mappedIfSafe)
        guard manifestData.count <= AUInstrumentTransferLimits.maxManifestBytes else {
            throw TransferError.fileLimit("AU instrument manifest.json exceeds 1 MiB")
        }
        try rejectUnsafeManifestFields(manifestData)

        let manifest: AUInstrumentTransferManifest
        do {
            manifest = try JSONDecoder().decode(AUInstrumentTransferManifest.self, from: manifestData)
        } catch {
            throw TransferError.invalidManifest("Cannot decode AU instrument manifest: \(error.localizedDescription)")
        }
        try validate(manifest)

        let presetURL = try AUInstrumentBundlePaths.fixedAsset(named: "instrument.aupreset", in: paths.directory)
        let midiURL = try AUInstrumentBundlePaths.fixedAsset(named: "notes.mid", in: paths.directory)
        try verify(manifest.assets.preset, expectedFile: "instrument.aupreset", at: presetURL)
        try verify(manifest.assets.midi, expectedFile: "notes.mid", at: midiURL)

        let total = manifest.assets.preset.bytes + manifest.assets.midi.bytes
        guard total > 0 && total <= AUInstrumentTransferLimits.maxTotalAssetBytes else {
            throw TransferError.fileLimit("AU instrument assets exceed the bounded transfer size")
        }

        let presetName = try validateNativeAUPreset(at: presetURL, matching: manifest.plugin)
        let midiData = try Data(contentsOf: midiURL, options: .mappedIfSafe)
        guard !midiData.isEmpty, midiData.count <= AUInstrumentTransferLimits.maxMIDIBytes else {
            throw TransferError.fileLimit("notes.mid is empty or exceeds 16 MiB")
        }
        let midiSummary = try MIDIParser().parse(midiData, expectedPatternBeats: manifest.pattern.lengthBeats)
        guard midiSummary.noteCount > 0 else {
            throw TransferError.invalidMIDI("AU instrument transfer requires at least one paired MIDI note")
        }

        let candidates = catalogLookup(manifest.plugin).filter { $0.hasExactIdentity(of: manifest.plugin) }
        guard candidates.count == 1, let installed = candidates.first else {
            let issue = candidates.isEmpty ? "is not installed with the requested type/subtype/manufacturer identity" :
                "has ambiguous installed registry records"
            throw TransferError.unsupported("Requested Audio Unit \(manifest.plugin.manufacturer): \(manifest.plugin.name) \(issue).")
        }

        return ValidatedAUInstrumentTransfer(manifest: manifest,
                                             presetURL: presetURL,
                                             midiURL: midiURL,
                                             presetName: presetName,
                                             midiSummary: midiSummary,
                                             directory: paths.directory,
                                             installedName: installed.installedName)
    }

    /// Copies only the validated manifest and two fixed files into a stable,
    /// per-token Application Support location. Existing copies are never trusted:
    /// they are revalidated (including both SHA-256 digests) before reuse.
    func materialize(_ transfer: ValidatedAUInstrumentTransfer) throws -> ValidatedAUInstrumentTransfer {
        let current = try load(directoryOrManifest: transfer.directory)
        guard current.manifest == transfer.manifest,
              current.presetURL.standardizedFileURL == transfer.presetURL.standardizedFileURL,
              current.midiURL.standardizedFileURL == transfer.midiURL.standardizedFileURL else {
            throw TransferError.unsafePath("AU transfer changed after it was initially validated")
        }

        let fileManager = FileManager.default
        let applicationSupport = try fileManager.url(for: .applicationSupportDirectory,
                                                      in: .userDomainMask,
                                                      appropriateFor: nil,
                                                      create: true)
        let prismRoll = applicationSupport.appendingPathComponent("PrismRoll", isDirectory: true)
        let storage = prismRoll.appendingPathComponent("AUTransfers", isDirectory: true)
        try createPlainDirectory(prismRoll)
        try createPlainDirectory(storage)

        let durableDirectory = storage.appendingPathComponent(current.manifest.token, isDirectory: true).standardizedFileURL
        guard AUInstrumentBundlePaths.isStrictDescendant(durableDirectory, of: storage) else {
            throw TransferError.unsafePath("AU transfer token does not produce a safe durable directory")
        }

        if fileManager.fileExists(atPath: durableDirectory.path) {
            let values = try durableDirectory.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
            guard values.isDirectory == true, values.isSymbolicLink != true else {
                throw TransferError.unsafePath("Existing durable AU transfer location is not a plain directory")
            }
            let existing = try load(directoryOrManifest: durableDirectory)
            guard existing.manifest == current.manifest else {
                throw TransferError.unsafePath("Existing durable AU transfer has the same token but different contents")
            }
            return existing
        }

        let staging = storage.appendingPathComponent(".\(current.manifest.token).staging-\(UUID().uuidString)", isDirectory: true)
        try fileManager.createDirectory(at: staging, withIntermediateDirectories: false)
        do {
            for (source, name) in [(pathsURL(current.directory, "manifest.json"), "manifest.json"),
                                   (current.presetURL, "instrument.aupreset"),
                                   (current.midiURL, "notes.mid")] {
                try copyPlainFile(source, named: name, sourceRoot: current.directory, destinationRoot: staging)
            }
            // The final load is both the durable digest revalidation and the exact
            // installed-component preflight. This storage has no expiry policy.
            let staged = try load(directoryOrManifest: staging)
            guard staged.manifest == current.manifest else {
                throw TransferError.invalidManifest("Durable AU transfer manifest changed during staging")
            }
            try fileManager.moveItem(at: staging, to: durableDirectory)
            return try load(directoryOrManifest: durableDirectory)
        } catch {
            try? fileManager.removeItem(at: staging)
            throw error
        }
    }

    /// Pure, local fixture checks. They write only a temporary fake XML preset
    /// and an SMF fixture, use an injected catalog, and never inspect, activate,
    /// instantiate, or automate Logic or an Audio Unit.
    static func runSelfTests() throws {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("PrismRollAUInstrumentTransferSelfTest-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }

        let fixture = try AUInstrumentTransferFixture.make(in: root)
        let expected = fixture.manifest.plugin
        let catalog: CatalogLookup = { request in
            guard request == expected else { return [] }
            return [AUInstalledInstrument(name: expected.name, manufacturer: expected.manufacturer,
                                          typeUInt32: expected.typeUInt32, subtypeUInt32: expected.subtypeUInt32,
                                          manufacturerUInt32: expected.manufacturerUInt32)]
        }
        let validator = AUInstrumentTransferValidator(catalogLookup: catalog)
        let valid = try validator.load(directoryOrManifest: fixture.directory)
        try AUInstrumentTransferFixture.require(valid.presetName == "Fake Captured Preset", "fake AU preset name was not read")
        try AUInstrumentTransferFixture.require(valid.midiSummary.noteCount == 1, "fake SMF note count was not parsed")
        try AUInstrumentTransferFixture.require(valid.installedName == "Fixture Vendor: Fixture Instrument", "injected registry identity was not retained")
        try AUInstrumentAssetLocationPreflight.requireFixedAssets(presetURL: valid.presetURL,
                                                                  midiURL: valid.midiURL,
                                                                  directory: valid.directory)

        let wrongCatalog = AUInstrumentTransferValidator(catalogLookup: { _ in [] })
        do {
            _ = try wrongCatalog.load(directoryOrManifest: fixture.directory)
            throw AUInstrumentTransferSelfTestFailure("missing exact registry AU was accepted")
        } catch TransferError.unsupported { }

        var altered = try Data(contentsOf: fixture.midiURL)
        altered[altered.startIndex] ^= 1
        try altered.write(to: fixture.midiURL)
        do {
            _ = try validator.load(directoryOrManifest: fixture.directory)
            throw AUInstrumentTransferSelfTestFailure("digest-altered MIDI was accepted")
        } catch TransferError.checksumMismatch { }
    }

    private func validate(_ manifest: AUInstrumentTransferManifest) throws {
        guard manifest.format == AUInstrumentTransferManifest.requiredFormat,
              manifest.schemaVersion == AUInstrumentTransferManifest.requiredSchemaVersion,
              UUID.validated(manifest.token) != nil,
              AUInstrumentTransferManifest.supportedSourceVersions.contains(manifest.sourcePrismRollVersion),
              manifest.plugin.format == AUInstrumentTransferManifest.requiredPluginFormat,
              manifest.midiPitchPolicy == AUInstrumentTransferManifest.requiredMIDIPitchPolicy else {
            throw TransferError.invalidManifest("AU instrument transfer schema/version/format/pitch policy is not supported")
        }
        guard validString(manifest.channel.name), validString(manifest.channel.id),
              manifest.channel.gain.isFinite, manifest.channel.gain >= 0, manifest.channel.gain <= 1,
              manifest.channel.pan.isFinite, manifest.channel.pan >= -1, manifest.channel.pan <= 1,
              (0..<16).contains(manifest.channel.outputPair) else {
            throw TransferError.invalidManifest("AU instrument channel metadata is invalid")
        }
        guard validString(manifest.plugin.name), validString(manifest.plugin.manufacturer),
              manifest.plugin.typeUInt32 != 0, manifest.plugin.subtypeUInt32 != 0,
              manifest.plugin.manufacturerUInt32 != 0 else {
            throw TransferError.invalidManifest("AU instrument numeric identity or registry display name/vendor is invalid")
        }
        guard manifest.pattern.lengthBeats.isFinite, manifest.pattern.lengthBeats > 0,
              manifest.pattern.lengthBeats <= TransferLimits.maxPatternBeats,
              manifest.pattern.beatsPerBar.isFinite,
              manifest.pattern.beatsPerBar.rounded() == manifest.pattern.beatsPerBar,
              (1...64).contains(Int(manifest.pattern.beatsPerBar)) else {
            throw TransferError.invalidManifest("AU instrument pattern metadata is invalid")
        }
        guard manifest.assets.preset.file == "instrument.aupreset", manifest.assets.midi.file == "notes.mid" else {
            throw TransferError.invalidManifest("AU instrument transfer assets must be instrument.aupreset and notes.mid")
        }
        guard uniqueBounded(manifest.warnings), uniqueBounded(manifest.unsupportedFeatures) else {
            throw TransferError.invalidManifest("AU instrument warning/unsupported feature lists are invalid")
        }
    }

    private func verify(_ asset: AUInstrumentTransferAsset, expectedFile: String, at file: URL) throws {
        guard asset.file == expectedFile, asset.bytes > 0, asset.bytes <= AUInstrumentTransferLimits.maxAssetBytes else {
            throw TransferError.fileLimit("\(expectedFile) has an empty or invalid declared byte count")
        }
        guard asset.sha256.range(of: "^[0-9a-f]{64}$", options: .regularExpression) != nil else {
            throw TransferError.invalidManifest("\(expectedFile) must provide a lowercase SHA-256")
        }
        let values = try file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true,
              Int64(values.fileSize ?? -1) == asset.bytes else {
            throw TransferError.fileLimit("\(expectedFile) is not the declared plain non-empty file")
        }
        let data = try Data(contentsOf: file, options: .mappedIfSafe)
        guard !data.isEmpty else { throw TransferError.fileLimit("\(expectedFile) is empty") }
        let actual = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        guard actual == asset.sha256 else {
            throw TransferError.checksumMismatch("SHA-256 mismatch for \(expectedFile)")
        }
    }

    private func validateNativeAUPreset(at url: URL, matching plugin: AUInstrumentTransferPlugin) throws -> String? {
        let data = try Data(contentsOf: url, options: .mappedIfSafe)
        guard !data.isEmpty, data.count <= AUInstrumentTransferLimits.maxAssetBytes else {
            throw TransferError.fileLimit("instrument.aupreset is empty or exceeds the bounded transfer size")
        }
        let plist: Any
        do {
            plist = try PropertyListSerialization.propertyList(from: data, options: [], format: nil)
        } catch {
            throw TransferError.invalidManifest("instrument.aupreset is not a valid native property-list preset: \(error.localizedDescription)")
        }
        guard let dictionary = plist as? [String: Any] else {
            throw TransferError.invalidManifest("instrument.aupreset must be a property-list dictionary")
        }
        let type = try plistUInt32(dictionary["type"], key: "type")
        let subtype = try plistUInt32(dictionary["subtype"], key: "subtype")
        let manufacturer = try plistUInt32(dictionary["manufacturer"], key: "manufacturer")
        guard type == plugin.typeUInt32, subtype == plugin.subtypeUInt32,
              manufacturer == plugin.manufacturerUInt32 else {
            throw TransferError.invalidManifest("instrument.aupreset numeric type/subtype/manufacturer does not match manifest.plugin")
        }
        if let rawName = dictionary["name"] {
            guard let name = rawName as? String, name.count <= AUInstrumentTransferLimits.maxStringLength else {
                throw TransferError.invalidManifest("instrument.aupreset name must be an optional bounded string")
            }
            return name
        }
        return nil
    }

    private func plistUInt32(_ raw: Any?, key: String) throws -> UInt32 {
        guard let number = raw as? NSNumber,
              CFGetTypeID(number) != CFBooleanGetTypeID(),
              number.doubleValue.isFinite,
              number.doubleValue.rounded() == number.doubleValue,
              number.doubleValue >= 0,
              number.doubleValue <= Double(UInt32.max) else {
            throw TransferError.invalidManifest("instrument.aupreset \(key) must be an unsigned 32-bit number")
        }
        return UInt32(number.uint64Value)
    }

    private func validString(_ value: String) -> Bool {
        !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && value.count <= AUInstrumentTransferLimits.maxStringLength
    }

    private func uniqueBounded(_ values: [String]) -> Bool {
        values.count <= AUInstrumentTransferLimits.maxStatusEntries &&
        Set(values).count == values.count &&
        values.allSatisfy { !$0.isEmpty && $0.count <= AUInstrumentTransferLimits.maxStringLength }
    }

    private func rejectUnsafeManifestFields(_ data: Data) throws {
        guard let root = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw TransferError.invalidManifest("AU instrument manifest root must be an object")
        }
        let forbidden: Set<String> = ["uiSelector", "selector", "command", "shellCommand", "appleScript",
                                      "targetTrack", "targetTrackName", "targetTrackIndex", "folderPath", "url"]
        guard forbidden.isDisjoint(with: Set(root.keys)) else {
            throw TransferError.invalidManifest("AU instrument transfer may not contain commands, selectors, target tracks, paths, or URLs")
        }
    }

    private static func lookupInstalledComponent(_ plugin: AUInstrumentTransferPlugin) -> [AUInstalledInstrument] {
        var query = plugin.componentDescription
        var component: AudioComponent?
        var records: [AUInstalledInstrument] = []
        while let found = AudioComponentFindNext(component, &query) {
            component = found
            var description = AudioComponentDescription()
            guard AudioComponentGetDescription(found, &description) == noErr,
                  description.componentType == plugin.typeUInt32,
                  description.componentSubType == plugin.subtypeUInt32,
                  description.componentManufacturer == plugin.manufacturerUInt32 else { continue }
            var copiedName: Unmanaged<CFString>?
            guard AudioComponentCopyName(found, &copiedName) == noErr,
                  let copiedName = copiedName else { continue }
            let registryName = copiedName.takeRetainedValue() as String
            let parsed = parseRegistryName(registryName, fallbackManufacturer: description.componentManufacturer)
            records.append(AUInstalledInstrument(name: parsed.name, manufacturer: parsed.manufacturer,
                                                 typeUInt32: description.componentType,
                                                 subtypeUInt32: description.componentSubType,
                                                 manufacturerUInt32: description.componentManufacturer))
        }
        return records
    }

    private static func parseRegistryName(_ raw: String, fallbackManufacturer: UInt32) -> (manufacturer: String, name: String) {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let colon = trimmed.firstIndex(of: ":") else {
            return (fourCC(fallbackManufacturer), trimmed)
        }
        let manufacturer = String(trimmed[..<colon]).trimmingCharacters(in: .whitespacesAndNewlines)
        let name = String(trimmed[trimmed.index(after: colon)...]).trimmingCharacters(in: .whitespacesAndNewlines)
        return (manufacturer, name)
    }

    private static func fourCC(_ value: UInt32) -> String {
        let bytes: [UInt8] = [UInt8((value >> 24) & 0xff), UInt8((value >> 16) & 0xff),
                              UInt8((value >> 8) & 0xff), UInt8(value & 0xff)]
        return String(bytes: bytes, encoding: .macOSRoman) ?? ""
    }

    private func createPlainDirectory(_ url: URL) throws {
        let fileManager = FileManager.default
        if fileManager.fileExists(atPath: url.path) {
            let values = try url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
            guard values.isDirectory == true, values.isSymbolicLink != true else {
                throw TransferError.unsafePath("Durable AU transfer storage is not a plain directory")
            }
        } else {
            try fileManager.createDirectory(at: url, withIntermediateDirectories: true)
        }
    }

    private func copyPlainFile(_ source: URL, named name: String, sourceRoot: URL, destinationRoot: URL) throws {
        let candidate = source.standardizedFileURL
        guard candidate.lastPathComponent == name, AUInstrumentBundlePaths.isStrictDescendant(candidate, of: sourceRoot) else {
            throw TransferError.unsafePath("\(name) is not inside the validated AU transfer directory")
        }
        let values = try candidate.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true else {
            throw TransferError.unsafePath("\(name) source is not a plain file")
        }
        try FileManager.default.copyItem(at: candidate, to: destinationRoot.appendingPathComponent(name, isDirectory: false))
    }
}

private enum AUInstrumentBundlePaths {
    static func locate(_ input: URL) throws -> (directory: URL, manifestURL: URL) {
        let chosen = input.standardizedFileURL
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: chosen.path, isDirectory: &isDirectory) else {
            throw TransferError.missingFile("AU instrument transfer path does not exist")
        }
        let suppliedDirectory = isDirectory.boolValue ? chosen : chosen.deletingLastPathComponent()
        let suppliedManifest = isDirectory.boolValue
            ? suppliedDirectory.appendingPathComponent("manifest.json", isDirectory: false)
            : chosen
        guard suppliedManifest.lastPathComponent == "manifest.json" else {
            throw TransferError.invalidManifest("Select an AU transfer directory or manifest.json")
        }
        let directoryValues = try suppliedDirectory.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        guard directoryValues.isDirectory == true, directoryValues.isSymbolicLink != true else {
            throw TransferError.unsafePath("AU instrument transfer root must be a plain non-symlink directory")
        }
        let manifestValues = try suppliedManifest.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
        guard manifestValues.isRegularFile == true, manifestValues.isSymbolicLink != true else {
            throw TransferError.unsafePath("manifest.json must be a plain non-symlink file")
        }
        let directory = suppliedDirectory.resolvingSymlinksInPath().standardizedFileURL
        let manifest = suppliedManifest.resolvingSymlinksInPath().standardizedFileURL
        guard isStrictDescendant(manifest, of: directory) else {
            throw TransferError.unsafePath("manifest.json resolves outside its AU transfer directory")
        }
        return (directory, manifest)
    }

    static func requireOnlyFixedFiles(in directory: URL) throws {
        let expected = Set(["manifest.json", "instrument.aupreset", "notes.mid"])
        let entries = try FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.isRegularFileKey, .isSymbolicLinkKey], options: [])
        guard Set(entries.map(\.lastPathComponent)) == expected, entries.count == expected.count else {
            throw TransferError.unsafePath("AU transfer directory must contain exactly manifest.json, instrument.aupreset, and notes.mid")
        }
        for entry in entries {
            let values = try entry.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
            guard values.isRegularFile == true, values.isSymbolicLink != true else {
                throw TransferError.unsafePath("AU transfer directory may contain only plain fixed files")
            }
        }
    }

    static func fixedAsset(named name: String, in directory: URL) throws -> URL {
        guard name == "instrument.aupreset" || name == "notes.mid" else {
            throw TransferError.unsafePath("AU transfer asset is not one of the fixed filenames")
        }
        let candidate = directory.appendingPathComponent(name, isDirectory: false).standardizedFileURL
        let resolved = candidate.resolvingSymlinksInPath().standardizedFileURL
        let values = try candidate.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true,
              candidate == resolved, isStrictDescendant(resolved, of: directory) else {
            throw TransferError.unsafePath("\(name) escapes the transfer directory or is not a plain file")
        }
        return resolved
    }

    static func isStrictDescendant(_ child: URL, of parent: URL) -> Bool {
        let prefix = parent.standardizedFileURL.path.hasSuffix("/")
            ? parent.standardizedFileURL.path
            : parent.standardizedFileURL.path + "/"
        return child.standardizedFileURL.path.hasPrefix(prefix)
    }
}

private func pathsURL(_ directory: URL, _ name: String) -> URL {
    directory.appendingPathComponent(name, isDirectory: false).standardizedFileURL
}

private struct AUInstrumentTransferSelfTestFailure: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

private enum AUInstrumentTransferFixture {
    struct Fixture {
        let directory: URL
        let manifest: AUInstrumentTransferManifest
        let midiURL: URL
    }

    static func make(in root: URL) throws -> Fixture {
        let directory = root.appendingPathComponent("bundle", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let plugin = AUInstrumentTransferPlugin(name: "Fixture Instrument", manufacturer: "Fixture Vendor",
                                                typeUInt32: 0x6175_6d75, subtypeUInt32: 0x6678_7374,
                                                manufacturerUInt32: 0x6669_7874, format: "AudioUnit")
        let presetURL = directory.appendingPathComponent("instrument.aupreset")
        let midiURL = directory.appendingPathComponent("notes.mid")
        let preset: [String: Any] = ["name": "Fake Captured Preset", "type": NSNumber(value: plugin.typeUInt32),
                                     "subtype": NSNumber(value: plugin.subtypeUInt32),
                                     "manufacturer": NSNumber(value: plugin.manufacturerUInt32), "data": [String: Any]()] 
        let presetData = try PropertyListSerialization.data(fromPropertyList: preset, format: .xml, options: 0)
        try presetData.write(to: presetURL)
        try oneNoteMIDI(endTick: 38_400).write(to: midiURL)
        let manifest = AUInstrumentTransferManifest(format: AUInstrumentTransferManifest.requiredFormat,
                                                    schemaVersion: AUInstrumentTransferManifest.requiredSchemaVersion,
                                                    token: "3d134199-fd5f-4228-8dbd-fce88c36312f",
                                                    sourcePrismRollVersion: AUInstrumentTransferManifest.requiredSourceVersion,
                                                    channel: AUInstrumentTransferChannel(name: "Fixture Channel", id: "fixture-channel", gain: 0.8, pan: 0, outputPair: 0),
                                                    plugin: plugin,
                                                    pattern: AUInstrumentTransferPattern(lengthBeats: 4, beatsPerBar: 4),
                                                    assets: AUInstrumentTransferAssets(preset: asset(presetURL, "instrument.aupreset"), midi: asset(midiURL, "notes.mid")),
                                                    warnings: [], unsupportedFeatures: [],
                                                    midiPitchPolicy: AUInstrumentTransferManifest.requiredMIDIPitchPolicy)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        try encoder.encode(manifest).write(to: directory.appendingPathComponent("manifest.json"))
        return Fixture(directory: directory, manifest: manifest, midiURL: midiURL)
    }

    static func require(_ condition: Bool, _ message: String) throws {
        if !condition { throw AUInstrumentTransferSelfTestFailure(message) }
    }

    private static func asset(_ url: URL, _ name: String) -> AUInstrumentTransferAsset {
        let data = (try? Data(contentsOf: url)) ?? Data()
        return AUInstrumentTransferAsset(file: name, bytes: Int64(data.count),
                                         sha256: SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined())
    }

    private static func oneNoteMIDI(endTick: Int) -> Data {
        var track: [UInt8] = [0x00, 0x90, 60, 100]
        track += vlq(9_600) + [0x80, 60, 0]
        track += vlq(endTick - 9_600) + [0xff, 0x2f, 0x00]
        var data: [UInt8] = Array("MThd".utf8) + [0, 0, 0, 6, 0, 0, 0, 1, 0x25, 0x80] + Array("MTrk".utf8)
        data += [UInt8((track.count >> 24) & 0xff), UInt8((track.count >> 16) & 0xff),
                 UInt8((track.count >> 8) & 0xff), UInt8(track.count & 0xff)]
        data += track
        return Data(data)
    }

    private static func vlq(_ value: Int) -> [UInt8] {
        var remaining = value
        var bytes = [UInt8(remaining & 0x7f)]
        remaining >>= 7
        while remaining > 0 {
            bytes.append(UInt8((remaining & 0x7f) | 0x80))
            remaining >>= 7
        }
        return Array(bytes.reversed())
    }
}
