import Foundation

/// Exact local handoff contract emitted by Source/transfer/QuickSamplerTransfer.cpp.
/// This model deliberately has no destination track, selector, URL, or command field.
struct TransferPayload: Codable {
    static let requiredFormat = "prismroll-quick-sampler-transfer"
    static let requiredSchemaVersion = 1
    static let requiredTarget = "quickSampler"

    let format: String
    let schemaVersion: Int
    let token: String
    let channel: ChannelSpec
    let pattern: PatternSpec
    let sample: SampleSpec
    let midi: MIDISpec
    let files: [BundleFile]
    let recommendedTarget: String
    let importMode: ImportMode
    let insertAt: InsertPosition
    let exactTransferSupported: Bool
    let warnings: [String]
    let unsupportedFeatures: [String]
    let mappingRequirements: [String]

    init(format: String, schemaVersion: Int, token: String, channel: ChannelSpec,
         pattern: PatternSpec, sample: SampleSpec, midi: MIDISpec, files: [BundleFile],
         recommendedTarget: String = TransferPayload.requiredTarget, importMode: ImportMode,
         insertAt: InsertPosition, exactTransferSupported: Bool, warnings: [String] = [],
         unsupportedFeatures: [String] = [], mappingRequirements: [String] = []) {
        self.format = format
        self.schemaVersion = schemaVersion
        self.token = token
        self.channel = channel
        self.pattern = pattern
        self.sample = sample
        self.midi = midi
        self.files = files
        self.recommendedTarget = recommendedTarget
        self.importMode = importMode
        self.insertAt = insertAt
        self.exactTransferSupported = exactTransferSupported
        self.warnings = warnings
        self.unsupportedFeatures = unsupportedFeatures
        self.mappingRequirements = mappingRequirements
    }

    func file(named path: String) -> BundleFile? { return files.first { $0.path == path } }

    /// These do not make a local payload malformed. They prevent the future exact
    /// path from mutating Logic and are surfaced by the non-mutating preflight.
    var exactTransferBlockers: [String] {
        var blockers = unsupportedFeatures + mappingRequirements
        if !exactTransferSupported { blockers.append("exporter marked exactTransferSupported=false") }
        return Array(Set(blockers)).sorted()
    }
}

struct BundleFile: Codable, Equatable {
    let path: String
    let bytes: Int64
    let sha256: String
    init(path: String, bytes: Int64, sha256: String) {
        self.path = path
        self.bytes = bytes
        self.sha256 = sha256.lowercased()
    }
}

struct SampleSpec: Codable, Equatable {
    let file: String
    let rootKey: Int
    let sampleRate: Double
    let frames: Int64
    let channels: Int
    let durationSeconds: Double
    let playbackMode: QuickSamplerMode
    let cutItself: Bool
    let gain: Double
    let pan: Double
}

struct MIDISpec: Codable, Equatable {
    let file: String
    let format: Int
    let tracks: Int
    let ticksPerQuarter: Int
    let noteCount: Int64
    let endTick: Int64
}

struct PatternSpec: Codable, Equatable {
    let lengthBeats: Double
    let lengthTicks: Int64
}

struct ChannelSpec: Codable, Equatable {
    let id: String
    let name: String
}

enum QuickSamplerMode: String, Codable { case oneShot, gated }
enum ImportMode: String, Codable { case original }
enum InsertPosition: String, Codable { case playhead }

enum TransferError: Error, LocalizedError, Equatable {
    case invalidManifest(String)
    case unsafePath(String)
    case missingFile(String)
    case fileLimit(String)
    case checksumMismatch(String)
    case unsupported(String)
    case invalidAudio(String)
    case invalidMIDI(String)
    case requiresCalibration(String)
    case wrongTrackToken(String)
    case cancelled

    var errorDescription: String? {
        switch self {
        case .invalidManifest(let message), .unsafePath(let message), .missingFile(let message),
             .fileLimit(let message), .checksumMismatch(let message), .unsupported(let message),
             .invalidAudio(let message), .invalidMIDI(let message), .requiresCalibration(let message),
             .wrongTrackToken(let message): return message
        case .cancelled: return "Transfer cancelled. The helper never automatically deletes a Logic track."
        }
    }
}

extension UUID {
    static func validated(_ string: String) -> UUID? {
        if string.utf8.count == 32 && string.utf8.allSatisfy({
            (48...57).contains($0) || (65...70).contains($0) || (97...102).contains($0)
        }) {
            let characters = Array(string)
            let boundaries = [0, 8, 12, 16, 20, 32]
            let dashed = (0..<5).map { String(characters[boundaries[$0]..<boundaries[$0 + 1]]) }.joined(separator: "-")
            return UUID(uuidString: dashed)
        }
        return UUID(uuidString: string)
    }
}
