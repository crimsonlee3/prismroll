import Foundation

enum TransactionStage: String, Codable, CaseIterable {
    case validate
    case createUniqueNewTrack
    case proveIdentity
    case loadSample
    case mapRootAndMode
    case importMIDI
    case verify
    case receipt
    case cancelled
    case aborted
}

struct TransactionJournalEntry: Codable, Equatable {
    let stage: TransactionStage
    let timestamp: Date
    let detail: String
}

struct TransactionJournal: Codable {
    private(set) var entries: [TransactionJournalEntry] = []

    mutating func record(_ stage: TransactionStage, _ detail: String) {
        entries.append(TransactionJournalEntry(stage: stage, timestamp: Date(), detail: detail))
    }
}

struct TrackIdentity: Equatable {
    let token: String
    let displayName: String
}

struct TransferReceipt: Codable {
    let token: String
    let channelName: String
    let noteCount: Int
    let summary: String
}

enum CalibrationGate: Equatable {
    case verifiedFixture(String)
    case requiresCalibration(String)
}

/// This protocol names the only allowed future mutation stages. It intentionally
/// lacks a delete/remove/overwrite operation: failures and cancellation leave any
/// token-tagged new track for the user to inspect or clean up manually.
protocol LogicTransactionAdapter {
    func calibrationGate(for transfer: ValidatedTransfer) -> CalibrationGate
    func validate(_ transfer: ValidatedTransfer) throws
    func createUniqueNewTrack(token: String, channelName: String) throws -> TrackIdentity
    func proveIdentity(_ identity: TrackIdentity, token: String) throws
    func loadSample(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws
    func mapRootAndMode(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws
    func importMIDI(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws
    func verify(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws
    func receipt(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws -> TransferReceipt
}

/// The current shipping adapter is deliberately non-mutating. A future exact
/// Logic/macOS/language fixture may implement this protocol only after its AX
/// selectors and read-back behavior have been captured and approved.
struct CalibrationOnlyLogicAdapter: LogicTransactionAdapter {
    func calibrationGate(for transfer: ValidatedTransfer) -> CalibrationGate {
        return .requiresCalibration("Automatic track creation is disabled until an exact Logic AX profile fixture is tested for this build.")
    }
    func validate(_ transfer: ValidatedTransfer) throws { throw calibrationError() }
    func createUniqueNewTrack(token: String, channelName: String) throws -> TrackIdentity { throw calibrationError() }
    func proveIdentity(_ identity: TrackIdentity, token: String) throws { throw calibrationError() }
    func loadSample(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws { throw calibrationError() }
    func mapRootAndMode(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws { throw calibrationError() }
    func importMIDI(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws { throw calibrationError() }
    func verify(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws { throw calibrationError() }
    func receipt(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws -> TransferReceipt { throw calibrationError() }

    private func calibrationError() -> TransferError {
        return .requiresCalibration("No tested Logic AX profile is installed; no Logic UI mutation was attempted.")
    }
}

final class TransferTransaction {
    private let adapter: LogicTransactionAdapter
    private(set) var journal = TransactionJournal()
    private var cancellationRequested = false

    init(adapter: LogicTransactionAdapter) { self.adapter = adapter }

    func requestCancellation() {
        cancellationRequested = true
        journal.record(.cancelled, "Cancellation requested; no automatic delete is available.")
    }

    func preflight(_ transfer: ValidatedTransfer) -> CalibrationGate {
        journal.record(.validate, "Validated immutable local bundle token \(transfer.payload.token).")
        let blockers = transfer.payload.exactTransferBlockers
        if !blockers.isEmpty {
            let detail = "Exact transfer is blocked by exporter flags: \(blockers.joined(separator: ", "))."
            journal.record(.aborted, detail)
            return .requiresCalibration(detail)
        }
        return adapter.calibrationGate(for: transfer)
    }

    func run(_ transfer: ValidatedTransfer) throws -> TransferReceipt {
        let blockers = transfer.payload.exactTransferBlockers
        if !blockers.isEmpty {
            let detail = "Exact transfer is blocked by exporter flags: \(blockers.joined(separator: ", "))."
            journal.record(.aborted, detail)
            throw TransferError.unsupported(detail)
        }
        switch preflight(transfer) {
        case .verifiedFixture:
            break
        case .requiresCalibration(let detail):
            journal.record(.aborted, detail)
            throw TransferError.requiresCalibration(detail)
        }
        try checkCancelled()
        try adapter.validate(transfer)

        let token = transfer.payload.token
        journal.record(.createUniqueNewTrack, "Requesting exactly one new token-tagged track.")
        let identity = try adapter.createUniqueNewTrack(token: token, channelName: transfer.payload.channel.name)
        try checkCancelled()

        journal.record(.proveIdentity, "Proving fresh track token before every later mutation.")
        guard identity.token == token else {
            journal.record(.aborted, "Returned track identity token did not match the minted payload token.")
            throw TransferError.wrongTrackToken("Track identity proof failed; no fallback to selected, last, or existing track is permitted.")
        }
        try adapter.proveIdentity(identity, token: token)
        try checkCancelled()

        journal.record(.loadSample, "Loading verified hashed sample on the token-proven track.")
        try adapter.loadSample(transfer, identity: identity)
        try checkCancelled()

        journal.record(.mapRootAndMode, "Mapping root key and declared playback mode with future read-back.")
        try adapter.mapRootAndMode(transfer, identity: identity)
        try checkCancelled()

        journal.record(.importMIDI, "Importing the validated one-track MIDI only after token proof.")
        try adapter.importMIDI(transfer, identity: identity)
        try checkCancelled()

        journal.record(.verify, "Verifying the resulting sample state and MIDI destination.")
        try adapter.verify(transfer, identity: identity)
        try checkCancelled()

        let receipt = try adapter.receipt(transfer, identity: identity)
        journal.record(.receipt, "Receipt recorded for token \(receipt.token).")
        return receipt
    }

    private func checkCancelled() throws {
        if cancellationRequested { throw TransferError.cancelled }
    }
}

struct TransferPreflightReport {
    let text: String

    init(_ transfer: ValidatedTransfer, gate: CalibrationGate) {
        let payload = transfer.payload
        let blocked = payload.exactTransferBlockers
        let featureText = blocked.isEmpty ? "none" : blocked.joined(separator: ", ")
        let gateText: String
        switch gate {
        case .verifiedFixture(let profile): gateText = "Tested profile: \(profile)"
        case .requiresCalibration(let reason): gateText = "Automatic track creation is not enabled: \(reason)"
        }
        text = """
        Planned destination: new Quick Sampler software-instrument track only
        Source channel: \(payload.channel.name)
        Root key: \(payload.sample.rootKey) (MIDI C3 default is 60)
        Playback mode: \(payload.sample.playbackMode.rawValue), import mode: Original
        Channel mix requirements: gain \(payload.sample.gain), pan \(payload.sample.pan) (copied PCM is never normalized)
        MIDI: \(transfer.midiSummary.noteCount) paired notes, \(payload.pattern.lengthBeats) beats, insert at playhead
        Unsupported flags: \(featureText)
        \(gateText)
        This build performs validation and read-only inspection only; it does not create or modify a Logic track.
        """
    }
}
