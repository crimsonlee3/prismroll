import Foundation

/// Regression coverage for the receiver's pure direct-root AU asset location gate.
/// These fixtures neither parse the assets nor instantiate/inspect Audio Units or AX.
enum AUAssetLocation013SelfTests {
    static func run() throws {
        let fileManager = FileManager.default
        let temporaryRoot = fileManager.temporaryDirectory
            .appendingPathComponent("PrismRoll AU Asset Location 0.1.13 \(UUID().uuidString) ü", isDirectory: true)
        try fileManager.createDirectory(at: temporaryRoot, withIntermediateDirectories: true)
        defer { try? fileManager.removeItem(at: temporaryRoot) }

        let directRoot = temporaryRoot.appendingPathComponent("bundle with spaces ü", isDirectory: true)
        let directAssets = try makePlainAssets(in: directRoot)
        let rootWithoutTrailingSlash = URL(fileURLWithPath: directRoot.path, isDirectory: false)
        let rootWithTrailingSlash = URL(fileURLWithPath: directRoot.path + "/", isDirectory: true)

        // The new fixed-location gate must accept exactly the two direct children,
        // independent of presentation spelling for the selected directory URL.
        try requireAccepted(directAssets, directory: rootWithoutTrailingSlash, "direct-root assets with spaces/unicode")
        try requireAccepted(directAssets, directory: rootWithTrailingSlash, "direct-root assets with trailing slash")

        // Document the buggy guard precisely: the direct asset's parent is the
        // selected root, so testing parent.hasPrefix(root + "/") rejects it.
        let oldRoot = rootWithoutTrailingSlash.standardizedFileURL.path
        let oldPresetParent = directAssets.preset.deletingLastPathComponent().standardizedFileURL.path
        let oldMIDIParent = directAssets.midi.deletingLastPathComponent().standardizedFileURL.path
        try require(oldPresetParent == oldRoot && oldMIDIParent == oldRoot,
                    "direct-root asset parents did not equal the selected root")
        try require(!oldPresetParent.hasPrefix(oldRoot + "/") && !oldMIDIParent.hasPrefix(oldRoot + "/"),
                    "regression fixture did not reproduce old parent-prefix rejection")

        let siblingPrefixRoot = temporaryRoot.appendingPathComponent(directRoot.lastPathComponent + "-other", isDirectory: true)
        let siblingPrefixAssets = try makePlainAssets(in: siblingPrefixRoot)
        try requireRejected(siblingPrefixAssets, directory: directRoot, "lookalike sibling with selected-root prefix")

        let outsideRoot = temporaryRoot.appendingPathComponent("outside", isDirectory: true)
        let outsideAssets = try makePlainAssets(in: outsideRoot)
        try requireRejected(outsideAssets, directory: directRoot, "outside assets")

        let directMIDI = directAssets.midi
        let wrongPreset = try writePlainFile(named: "other.aupreset", in: directRoot)
        try requireRejected((preset: wrongPreset, midi: directMIDI), directory: directRoot, "wrong preset filename")
        let wrongMIDI = try writePlainFile(named: "other.mid", in: directRoot)
        try requireRejected((preset: directAssets.preset, midi: wrongMIDI), directory: directRoot, "wrong MIDI filename")

        let nestedRoot = temporaryRoot.appendingPathComponent("nested candidate", isDirectory: true)
        let nestedAssets = try makePlainAssets(in: nestedRoot.appendingPathComponent("child", isDirectory: true))
        try requireRejected(nestedAssets, directory: nestedRoot, "nested asset children")

        let remotePreset = URL(string: "https://example.invalid/instrument.aupreset")!
        let remoteMIDI = URL(string: "https://example.invalid/notes.mid")!
        try requireRejected((preset: remotePreset, midi: directAssets.midi), directory: directRoot, "non-file preset URL")
        try requireRejected((preset: directAssets.preset, midi: remoteMIDI), directory: directRoot, "non-file MIDI URL")

        let escapedRoot = temporaryRoot.appendingPathComponent("symlink candidates", isDirectory: true)
        try fileManager.createDirectory(at: escapedRoot, withIntermediateDirectories: true)
        let escapedTargetRoot = temporaryRoot.appendingPathComponent("symlink target outside", isDirectory: true)
        let escapedTargetAssets = try makePlainAssets(in: escapedTargetRoot)
        let presetLink = escapedRoot.appendingPathComponent("instrument.aupreset", isDirectory: false)
        try fileManager.createSymbolicLink(at: presetLink, withDestinationURL: escapedTargetAssets.preset)
        let localMIDI = try writePlainFile(named: "notes.mid", in: escapedRoot)
        try requireRejected((preset: presetLink, midi: localMIDI), directory: escapedRoot,
                            "preset symlink whose canonical location escapes root")

        try fileManager.removeItem(at: presetLink)
        let localPreset = try writePlainFile(named: "instrument.aupreset", in: escapedRoot)
        let midiLink = escapedRoot.appendingPathComponent("notes.mid", isDirectory: false)
        try fileManager.removeItem(at: localMIDI)
        try fileManager.createSymbolicLink(at: midiLink, withDestinationURL: escapedTargetAssets.midi)
        try requireRejected((preset: localPreset, midi: midiLink), directory: escapedRoot,
                            "MIDI symlink whose canonical location escapes root")

        try requireVarPrivateVarAliasIsAcceptedIfAvailable()
        print("AU ASSET LOCATION 0.1.13 SELF-TEST PASS: direct-root canonical fixed assets")
    }

    private static func makePlainAssets(in directory: URL) throws -> (preset: URL, midi: URL) {
        let fileManager = FileManager.default
        try fileManager.createDirectory(at: directory, withIntermediateDirectories: true)
        return (preset: try writePlainFile(named: "instrument.aupreset", in: directory),
                midi: try writePlainFile(named: "notes.mid", in: directory))
    }

    private static func writePlainFile(named name: String, in directory: URL) throws -> URL {
        let file = directory.appendingPathComponent(name, isDirectory: false)
        try Data([0x01, 0x02, 0x03]).write(to: file, options: .atomic)
        return file
    }

    private static func requireAccepted(_ assets: (preset: URL, midi: URL), directory: URL, _ label: String) throws {
        do {
            try AUInstrumentAssetLocationPreflight.requireFixedAssets(presetURL: assets.preset,
                                                                       midiURL: assets.midi,
                                                                       directory: directory)
        } catch {
            throw failure("Expected acceptance for \(label): \(error.localizedDescription)")
        }
    }

    private static func requireRejected(_ assets: (preset: URL, midi: URL), directory: URL, _ label: String) throws {
        do {
            try AUInstrumentAssetLocationPreflight.requireFixedAssets(presetURL: assets.preset,
                                                                       midiURL: assets.midi,
                                                                       directory: directory)
            throw failure("Expected rejection for \(label)")
        } catch let error as NSError where error.domain == "PrismRoll.AUAssetLocation013SelfTests" {
            throw error
        } catch {
            // Any error from the pure preflight is the required rejection.
        }
    }

    /// macOS normally aliases /var to /private/var. Exercise that normalization
    /// only where both filesystem spellings exist and canonicalize to one root.
    private static func requireVarPrivateVarAliasIsAcceptedIfAvailable() throws {
        let fileManager = FileManager.default
        let varRoot = URL(fileURLWithPath: "/var", isDirectory: true)
        let privateVarRoot = URL(fileURLWithPath: "/private/var", isDirectory: true)
        guard fileManager.fileExists(atPath: varRoot.path),
              fileManager.fileExists(atPath: privateVarRoot.path),
              varRoot.resolvingSymlinksInPath().standardizedFileURL.pathComponents ==
                privateVarRoot.resolvingSymlinksInPath().standardizedFileURL.pathComponents else {
            return
        }

        let token = "PrismRoll AU Asset Alias 0.1.13 \(UUID().uuidString)"
        let varFixture = varRoot.appendingPathComponent("tmp", isDirectory: true)
            .appendingPathComponent(token, isDirectory: true)
        try fileManager.createDirectory(at: varFixture, withIntermediateDirectories: true)
        defer { try? fileManager.removeItem(at: varFixture) }

        let assets = try makePlainAssets(in: varFixture)
        let privateFixture = privateVarRoot.appendingPathComponent("tmp", isDirectory: true)
            .appendingPathComponent(token, isDirectory: true)
        try requireAccepted(assets, directory: privateFixture, "/var and /private/var canonical root alias")
    }

    private static func require(_ condition: @autoclosure () -> Bool, _ message: String) throws {
        guard condition() else { throw failure(message) }
    }

    private static func failure(_ message: String) -> NSError {
        NSError(domain: "PrismRoll.AUAssetLocation013SelfTests", code: 1,
                userInfo: [NSLocalizedDescriptionKey: message])
    }
}
