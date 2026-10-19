import Foundation
import CryptoKit
import AVFoundation
import AudioToolbox

struct TransferLimits {
    static let maxFiles = 2
    static let maxTotalBytes: Int64 = 768 * 1024 * 1024
    static let maxSingleFileBytes: Int64 = 512 * 1024 * 1024
    static let maxMIDIBytes: Int64 = 16 * 1024 * 1024
    static let minSampleDuration: Double = 1.0 / 384_000.0
    static let maxSampleDuration: Double = Double(64 * 1024 * 1024) / 8_000.0
    static let maxFrames: Int64 = 64 * 1024 * 1024
    static let maxNotes: Int64 = 100_000
    static let maxPatternBeats: Double = 16_384
    static let maxMidiTick: Int64 = 0x0fff_ffff
    static let requiredTicksPerQuarter = 9_600
}

struct ValidatedTransfer {
    let bundleRoot: URL
    let manifestURL: URL
    let payload: TransferPayload
    let sampleURL: URL
    let midiURL: URL
    let sampleDuration: Double
    let midiSummary: MIDISummary

    var previewSource: String { return "Quick Sampler • \(payload.channel.name)" }
}

struct BundleValidator {
    func load(directoryOrManifest input: URL) throws -> ValidatedTransfer {
        let selection = try locateManifest(input)
        let manifestData = try Data(contentsOf: selection.manifestURL, options: .mappedIfSafe)
        guard manifestData.count <= 1_048_576 else {
            throw TransferError.fileLimit("manifest.json exceeds 1 MiB")
        }
        let payload: TransferPayload
        do { payload = try JSONDecoder().decode(TransferPayload.self, from: manifestData) }
        catch { throw TransferError.invalidManifest("Cannot decode manifest: \(error.localizedDescription)") }
        try validateManifest(payload)

        guard payload.files.count == TransferLimits.maxFiles else {
            throw TransferError.fileLimit("Version 1 must declare exactly sample.wav and notes.mid")
        }
        guard let sampleReference = payload.file(named: payload.sample.file),
              let midiReference = payload.file(named: payload.midi.file) else {
            throw TransferError.invalidManifest("sample.file and midi.file must name entries in files")
        }
        guard sampleReference.path != midiReference.path else {
            throw TransferError.invalidManifest("sample and MIDI must be distinct files")
        }
        var total: Int64 = 0
        var verified: [String: URL] = [:]
        for reference in payload.files {
            guard verified[reference.path] == nil else { throw TransferError.invalidManifest("files contains duplicate paths") }
            verified[reference.path] = try verify(reference: reference, root: selection.rootURL, total: &total)
        }
        guard let sampleURL = verified[sampleReference.path], let midiURL = verified[midiReference.path] else {
            throw TransferError.missingFile("Required transfer files are missing")
        }
        guard sampleReference.path == "sample.wav", midiReference.path == "notes.mid" else {
            throw TransferError.invalidManifest("Version 1 only accepts fixed asset names sample.wav and notes.mid")
        }
        let duration = try validateWAV(at: sampleURL, expected: payload.sample)
        let midiData = try Data(contentsOf: midiURL, options: .mappedIfSafe)
        guard midiData.count <= TransferLimits.maxMIDIBytes else { throw TransferError.fileLimit("MIDI exceeds 16 MiB") }
        let midi = try MIDIParser().parse(midiData, expectedPatternBeats: payload.pattern.lengthBeats)
        guard midi.ticksPerQuarter == payload.midi.ticksPerQuarter,
              Int64(midi.noteCount) == payload.midi.noteCount, midi.endTick == payload.midi.endTick else {
            throw TransferError.invalidMIDI("MIDI header/count/end tick disagrees with manifest")
        }
        return ValidatedTransfer(bundleRoot: selection.rootURL, manifestURL: selection.manifestURL,
                                 payload: payload, sampleURL: sampleURL, midiURL: midiURL,
                                 sampleDuration: duration, midiSummary: midi)
    }

    private func locateManifest(_ input: URL) throws -> (rootURL: URL, manifestURL: URL) {
        let chosen = input.standardizedFileURL
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: chosen.path, isDirectory: &isDirectory) else {
            throw TransferError.missingFile("Bundle path does not exist")
        }
        let root = isDirectory.boolValue ? chosen : chosen.deletingLastPathComponent()
        let manifest = isDirectory.boolValue ? root.appendingPathComponent("manifest.json", isDirectory: false) : chosen
        guard manifest.lastPathComponent == "manifest.json" else {
            throw TransferError.invalidManifest("Select a bundle directory or a file named manifest.json")
        }
        let rootResolved = root.resolvingSymlinksInPath().standardizedFileURL
        let manifestResolved = manifest.resolvingSymlinksInPath().standardizedFileURL
        guard isDescendant(manifestResolved, of: rootResolved) else {
            throw TransferError.unsafePath("manifest.json resolves outside its selected bundle")
        }
        guard !isSymlink(manifest) else { throw TransferError.unsafePath("manifest.json must not be a symbolic link") }
        return (rootResolved, manifestResolved)
    }

    private func validateManifest(_ p: TransferPayload) throws {
        guard p.format == TransferPayload.requiredFormat, p.schemaVersion == TransferPayload.requiredSchemaVersion else {
            throw TransferError.invalidManifest("Expected \(TransferPayload.requiredFormat) schemaVersion \(TransferPayload.requiredSchemaVersion)")
        }
        guard UUID.validated(p.token) != nil else { throw TransferError.invalidManifest("token must be a UUID") }
        guard p.recommendedTarget == TransferPayload.requiredTarget else { throw TransferError.invalidManifest("recommendedTarget must be quickSampler") }
        guard !p.channel.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, p.channel.name.count <= 256,
              !p.channel.id.isEmpty, p.channel.id.count <= 256 else {
            throw TransferError.invalidManifest("channel.id and channel.name must be bounded non-empty strings")
        }
        guard p.sample.rootKey >= 0 && p.sample.rootKey <= 127 else { throw TransferError.invalidManifest("sample.rootKey must be 0–127") }
        guard p.pattern.lengthBeats.isFinite && p.pattern.lengthBeats > 0 && p.pattern.lengthBeats <= TransferLimits.maxPatternBeats,
              p.pattern.lengthTicks > 0 && p.pattern.lengthTicks <= TransferLimits.maxMidiTick else {
            throw TransferError.invalidManifest("pattern.lengthBeats is out of bounds")
        }
        guard p.sample.sampleRate.isFinite && p.sample.sampleRate >= 8_000 && p.sample.sampleRate <= 384_000,
              p.sample.frames > 0 && p.sample.frames <= TransferLimits.maxFrames,
              p.sample.channels == 1 || p.sample.channels == 2,
              p.sample.durationSeconds.isFinite && p.sample.durationSeconds > 0,
              p.sample.gain.isFinite && p.sample.gain >= 0 && p.sample.gain <= 1,
              p.sample.pan.isFinite && p.sample.pan >= -1 && p.sample.pan <= 1 else {
            throw TransferError.invalidManifest("sample metadata is out of bounds")
        }
        guard abs(p.sample.durationSeconds - Double(p.sample.frames) / p.sample.sampleRate) <= 0.0000001 else {
            throw TransferError.invalidManifest("sample.durationSeconds disagrees with frames/sampleRate")
        }
        let roundedTicks = Int64((p.pattern.lengthBeats * Double(TransferLimits.requiredTicksPerQuarter)).rounded())
        guard roundedTicks == p.pattern.lengthTicks else { throw TransferError.invalidManifest("pattern.lengthBeats disagrees with lengthTicks") }
        guard p.midi.format == 0, p.midi.tracks == 1, p.midi.ticksPerQuarter == TransferLimits.requiredTicksPerQuarter,
              p.midi.noteCount >= 0, p.midi.noteCount <= TransferLimits.maxNotes,
              p.midi.endTick == p.pattern.lengthTicks else {
            throw TransferError.invalidManifest("midi metadata is out of bounds")
        }
        guard p.importMode == .original, p.insertAt == .playhead else {
            throw TransferError.unsupported("Only Original sample mode at the playhead is accepted")
        }
    }

    private func verify(reference: BundleFile, root: URL, total: inout Int64) throws -> URL {
        let file = try safeAssetURL(reference.path, root: root)
        guard reference.bytes >= 0, reference.bytes <= TransferLimits.maxSingleFileBytes else {
            throw TransferError.fileLimit("\(reference.path) has an invalid declared byte count")
        }
        let values = try file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey, .isSymbolicLinkKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true else {
            throw TransferError.unsafePath("\(reference.path) must be a regular non-symlink file")
        }
        let bytes = Int64(values.fileSize ?? -1)
        guard bytes == reference.bytes else { throw TransferError.fileLimit("\(reference.path) byte count differs from manifest") }
        total += bytes
        guard total <= TransferLimits.maxTotalBytes else { throw TransferError.fileLimit("Bundle exceeds 768 MiB") }
        guard reference.sha256.range(of: "^[0-9a-fA-F]{64}$", options: .regularExpression) != nil else {
            throw TransferError.invalidManifest("\(reference.path) has an invalid SHA-256")
        }
        let data = try Data(contentsOf: file, options: .mappedIfSafe)
        let actual = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        guard actual == reference.sha256.lowercased() else { throw TransferError.checksumMismatch("SHA-256 mismatch for \(reference.path)") }
        return file
    }

    private func safeAssetURL(_ relative: String, root: URL) throws -> URL {
        guard !relative.isEmpty, !relative.contains("\0"), !relative.hasPrefix("/"), !relative.hasPrefix("\\") else {
            throw TransferError.unsafePath("Asset path is not a safe relative path")
        }
        let components = relative.replacingOccurrences(of: "\\", with: "/").split(separator: "/", omittingEmptySubsequences: false)
        guard !components.isEmpty, !components.contains(where: { $0.isEmpty || $0 == "." || $0 == ".." }) else {
            throw TransferError.unsafePath("Asset path contains traversal components")
        }
        let candidate = root.appendingPathComponent(relative, isDirectory: false).standardizedFileURL
        let resolved = candidate.resolvingSymlinksInPath().standardizedFileURL
        guard isDescendant(resolved, of: root), !isSymlink(candidate) else {
            throw TransferError.unsafePath("Asset path escapes the selected bundle or uses a symlink")
        }
        return resolved
    }

    private func isDescendant(_ url: URL, of root: URL) -> Bool {
        let prefix = root.path.hasSuffix("/") ? root.path : root.path + "/"
        return url.path.hasPrefix(prefix)
    }

    private func isSymlink(_ url: URL) -> Bool {
        return (try? url.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == true
    }

    private func validateWAV(at url: URL, expected: SampleSpec) throws -> Double {
        guard url.pathExtension.lowercased() == "wav" else { throw TransferError.invalidAudio("Quick Sampler prototype accepts WAV only") }
        do {
            let file = try AVAudioFile(forReading: url)
            let stream = file.fileFormat.streamDescription.pointee
            guard stream.mFormatID == kAudioFormatLinearPCM else { throw TransferError.invalidAudio("WAV must contain PCM audio") }
            let rate = file.processingFormat.sampleRate
            guard rate.isFinite && rate >= 8_000 && rate <= 384_000 && file.length > 0 else {
                throw TransferError.invalidAudio("WAV has invalid PCM format or no frames")
            }
            guard abs(rate - expected.sampleRate) < 0.01, file.length == expected.frames,
                  file.processingFormat.channelCount == AVAudioChannelCount(expected.channels) else {
                throw TransferError.invalidAudio("WAV PCM properties disagree with manifest")
            }
            let duration = Double(file.length) / rate
            guard abs(duration - expected.durationSeconds) <= 0.0000001,
                  duration >= TransferLimits.minSampleDuration && duration <= TransferLimits.maxSampleDuration else {
                throw TransferError.invalidAudio("WAV duration is outside the bounded PCM transfer range")
            }
            return duration
        } catch let error as TransferError { throw error }
        catch { throw TransferError.invalidAudio("Cannot read WAV as PCM: \(error.localizedDescription)") }
    }
}
