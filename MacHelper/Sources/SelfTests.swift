import Foundation
import CryptoKit
import Darwin

struct SelfTestRunner {
    static func run() -> Int32 {
        do {
            let root = FileManager.default.temporaryDirectory.appendingPathComponent("PrismRollLogicTransferSelfTest-\(UUID().uuidString)", isDirectory: true)
            try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            defer { try? FileManager.default.removeItem(at: root) }
            let valid = try makeBundle(root: root, midiEndTick: 38_400, exact: true, mappingRequirements: [])
            let transfer = try BundleValidator().load(directoryOrManifest: valid)
            try require(transfer.midiSummary.noteCount == 1 && transfer.midiSummary.endTick == 38_400, "valid MIDI summary differs")
            try require(UUID.validated("3d134199fd5f42288dbdfce88c36312f") != nil, "JUCE compact token was rejected")
            try testCalibrationGatedBundle(root: root)
            try testTamper(root: root)
            try testInvalidMIDI(root: root)
            try testTransaction(transfer)
            try CapturedControlSelfTests.run()
            try ReceiverProfileSelfTests.run(transfer: transfer)
            print("SELF-TEST PASS: secure bundle validation, PCM WAV, SMF parser, token transaction protocol")
            return 0
        } catch {
            fputs("SELF-TEST FAIL: \(error.localizedDescription)\n", stderr)
            return 1
        }
    }

    private static func testCalibrationGatedBundle(root: URL) throws {
        let bundle = try makeBundle(root: root, midiEndTick: 38_400, exact: false, mappingRequirements: ["gainPanControlCalibration"])
        let transfer = try BundleValidator().load(directoryOrManifest: bundle)
        try require(transfer.payload.exactTransferBlockers.contains("gainPanControlCalibration"), "mapping requirement did not remain a calibration gate")
    }

    private static func testTamper(root: URL) throws {
        let directory = try makeBundle(root: root, midiEndTick: 38_400, exact: true, mappingRequirements: []);
        let sample = directory.appendingPathComponent("sample.wav")
        var tampered = try Data(contentsOf: sample)
        guard !tampered.isEmpty else { throw TestFailure("test WAV unexpectedly empty") }
        tampered[tampered.index(before: tampered.endIndex)] ^= 1
        try tampered.write(to: sample)
        do { _ = try BundleValidator().load(directoryOrManifest: directory); throw TestFailure("tampered sample was accepted") }
        catch TransferError.checksumMismatch { }
    }

    private static func testInvalidMIDI(root: URL) throws {
        let directory = try makeBundle(root: root, midiEndTick: 9_600, exact: true, mappingRequirements: [])
        do { _ = try BundleValidator().load(directoryOrManifest: directory); throw TestFailure("MIDI whose EOT is before pattern end was accepted") }
        catch TransferError.invalidMIDI { }
    }

    private static func testTransaction(_ transfer: ValidatedTransfer) throws {
        let adapter = FakeAdapter()
        let transaction = TransferTransaction(adapter: adapter)
        let receipt = try transaction.run(transfer)
        try require(receipt.noteCount == 1, "fake receipt lost note count")
        try require(adapter.events == ["validate", "create", "prove", "load", "map", "import", "verify", "receipt"], "transaction stages were not ordered")

        let wrong = FakeAdapter(wrongToken: true)
        let wrongTransaction = TransferTransaction(adapter: wrong)
        do { _ = try wrongTransaction.run(transfer); throw TestFailure("wrong track token was accepted") }
        catch TransferError.wrongTrackToken { }
        try require(!wrong.events.contains("load") && !wrong.events.contains("delete"), "wrong token reached mutation or deletion")

        let cancelled = FakeAdapter()
        let cancelTransaction = TransferTransaction(adapter: cancelled)
        cancelTransaction.requestCancellation()
        do { _ = try cancelTransaction.run(transfer); throw TestFailure("cancelled transaction ran") }
        catch TransferError.cancelled { }
        try require(cancelTransaction.journal.entries.contains(where: { $0.stage == .cancelled }), "cancellation was not journaled")
        try require(!cancelled.events.contains("delete"), "cancellation attempted automatic deletion")
    }

    private static func makeBundle(root: URL, midiEndTick: Int, exact: Bool, mappingRequirements: [String]) throws -> URL {
        let directory = root.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let wavURL = directory.appendingPathComponent("sample.wav")
        let midiURL = directory.appendingPathComponent("notes.mid")
        let wav = pcmWAV(frames: 441, sampleRate: 44_100, channels: 1)
        let midi = oneNoteMIDI(endTick: midiEndTick)
        try wav.write(to: wavURL); try midi.write(to: midiURL)
        let payload = TransferPayload(format: TransferPayload.requiredFormat, schemaVersion: 1, token: UUID().uuidString,
                                      channel: ChannelSpec(id: "test-channel", name: "Self Test"),
                                      pattern: PatternSpec(lengthBeats: 4, lengthTicks: 38_400),
                                      sample: SampleSpec(file: "sample.wav", rootKey: 60, sampleRate: 44_100, frames: 441, channels: 1,
                                                         durationSeconds: 0.01, playbackMode: .oneShot, cutItself: false, gain: 0.8, pan: 0),
                                      midi: MIDISpec(file: "notes.mid", format: 0, tracks: 1, ticksPerQuarter: 9_600, noteCount: 1, endTick: 38_400),
                                      files: [fileRecord(url: wavURL, relative: "sample.wav"), fileRecord(url: midiURL, relative: "notes.mid")],
                                      importMode: .original, insertAt: .playhead, exactTransferSupported: exact,
                                      warnings: mappingRequirements, unsupportedFeatures: [], mappingRequirements: mappingRequirements)
        let encoder = JSONEncoder(); encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        try encoder.encode(payload).write(to: directory.appendingPathComponent("manifest.json"))
        return directory
    }

    private static func fileRecord(url: URL, relative: String) -> BundleFile {
        let data = (try? Data(contentsOf: url)) ?? Data()
        let hash = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        return BundleFile(path: relative, bytes: Int64(data.count), sha256: hash)
    }

    private static func pcmWAV(frames: Int, sampleRate: Int, channels: Int) -> Data {
        let blockAlign = channels * 2, dataBytes = frames * blockAlign
        var bytes: [UInt8] = []
        func text(_ string: String) { bytes += Array(string.utf8) }
        func u16(_ value: Int) { bytes += [UInt8(value & 255), UInt8((value >> 8) & 255)] }
        func u32(_ value: Int) { bytes += [UInt8(value & 255), UInt8((value >> 8) & 255), UInt8((value >> 16) & 255), UInt8((value >> 24) & 255)] }
        text("RIFF"); u32(36 + dataBytes); text("WAVEfmt "); u32(16); u16(1); u16(channels)
        u32(sampleRate); u32(sampleRate * blockAlign); u16(blockAlign); u16(16); text("data"); u32(dataBytes)
        bytes += Array(repeating: 0, count: dataBytes)
        return Data(bytes)
    }

    private static func oneNoteMIDI(endTick: Int) -> Data {
        var track: [UInt8] = [0x00, 0x90, 60, 100]
        track += vlq(9_600); track += [0x80, 60, 0]
        track += vlq(max(0, endTick - 9_600)); track += [0xff, 0x2f, 0x00]
        var bytes: [UInt8] = Array("MThd".utf8) + [0, 0, 0, 6, 0, 0, 0, 1, 0x25, 0x80] + Array("MTrk".utf8)
        let count = track.count
        bytes += [UInt8((count >> 24) & 255), UInt8((count >> 16) & 255), UInt8((count >> 8) & 255), UInt8(count & 255)]
        bytes += track
        return Data(bytes)
    }

    private static func vlq(_ value: Int) -> [UInt8] {
        var remaining = value, bytes = [UInt8(remaining & 0x7f)]
        remaining >>= 7
        while remaining > 0 { bytes.append(UInt8((remaining & 0x7f) | 0x80)); remaining >>= 7 }
        return Array(bytes.reversed())
    }

    private static func require(_ condition: Bool, _ message: String) throws { if !condition { throw TestFailure(message) } }
}

private struct TestFailure: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { return message }
}

private final class FakeAdapter: LogicTransactionAdapter {
    let wrongToken: Bool
    var events: [String] = []
    init(wrongToken: Bool = false) { self.wrongToken = wrongToken }
    func calibrationGate(for transfer: ValidatedTransfer) -> CalibrationGate { return .verifiedFixture("synthetic test profile") }
    func validate(_ transfer: ValidatedTransfer) throws { events.append("validate") }
    func createUniqueNewTrack(token: String, channelName: String) throws -> TrackIdentity { events.append("create"); return TrackIdentity(token: wrongToken ? "wrong-token" : token, displayName: channelName) }
    func proveIdentity(_ identity: TrackIdentity, token: String) throws { events.append("prove") }
    func loadSample(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws { events.append("load") }
    func mapRootAndMode(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws { events.append("map") }
    func importMIDI(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws { events.append("import") }
    func verify(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws { events.append("verify") }
    func receipt(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws -> TransferReceipt { events.append("receipt"); return TransferReceipt(token: identity.token, channelName: transfer.payload.channel.name, noteCount: transfer.midiSummary.noteCount, summary: "fake") }
}

struct ValidationCLIResult: Codable {
    let ok: Bool
    let exactTransferEligible: Bool?
    let calibrationRequired: Bool?
    let blockers: [String]?
    let source: String?
    let sample: String?
    let noteCount: Int?
    let patternLengthBeats: Double?
    let error: String?
    static func success(_ transfer: ValidatedTransfer) -> ValidationCLIResult {
        let blockers = transfer.payload.exactTransferBlockers
        return ValidationCLIResult(ok: true, exactTransferEligible: blockers.isEmpty, calibrationRequired: true, blockers: blockers,
                                   source: transfer.previewSource, sample: transfer.sampleURL.lastPathComponent,
                                   noteCount: transfer.midiSummary.noteCount, patternLengthBeats: transfer.payload.pattern.lengthBeats, error: nil)
    }
    static func failure(_ error: Error) -> ValidationCLIResult {
        return ValidationCLIResult(ok: false, exactTransferEligible: nil, calibrationRequired: nil, blockers: nil, source: nil, sample: nil, noteCount: nil, patternLengthBeats: nil, error: error.localizedDescription)
    }
}

func printValidationJSON(_ result: ValidationCLIResult) {
    let encoder = JSONEncoder(); encoder.outputFormatting = [.sortedKeys]
    let data = (try? encoder.encode(result)) ?? Data("{\"ok\":false,\"error\":\"encoding failed\"}".utf8)
    FileHandle.standardOutput.write(data); FileHandle.standardOutput.write(Data("\n".utf8))
}
