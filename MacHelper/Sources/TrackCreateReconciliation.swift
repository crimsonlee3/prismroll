import Foundation
import ApplicationServices

/// A failed AX reply is not proof that a non-idempotent Create action was not
/// delivered. This transaction-local object permits exactly one dispatch.
final class ExperimentalTrackCreateAttempt {
    private(set) var hasDispatched = false
    private(set) var result: AXError?

    enum Acknowledgement {
        case acknowledged
        case unconfirmedReply

        var diagnostic: String {
            switch self {
            case .acknowledged:
                return "Create was dispatched once and acknowledged. Waiting for one fresh track and the Create sheet to close."
            case .unconfirmedReply:
                return "Create was dispatched once but AX returned cannotComplete (-25204). Observing track creation without repeating Create; no instrument will be changed until the fresh-track proof passes."
            }
        }
    }

    func dispatchOnce(onWillDispatch: () -> Void, perform: () -> AXError) throws -> Acknowledgement {
        guard !hasDispatched else {
            throw ExperimentalStageError("Create has already been dispatched for this transfer. Refusing a second Create action.")
        }
        hasDispatched = true
        onWillDispatch()
        let response = perform()
        result = response
        switch response {
        case .success: return .acknowledged
        case .cannotComplete: return .unconfirmedReply
        default:
            throw ExperimentalStageError("AX Create returned \(response.rawValue) after one dispatch. No retry was posted; inspect any partial new track manually.")
        }
    }
}

/// Pure snapshot rule used by production and regression fixtures. Acknowledge
/// neither an inherited instrument nor an action return code as track proof.
enum ExperimentalTrackCreationPolicy {
    static let createReplyTimeout: Float = 2.0
    static let observationTimeout: TimeInterval = 8.0

    static func freshHeader<Header: Equatable>(before: [Header], after: [Header],
                                              createSheetPresent: Bool) throws -> Header? {
        guard !hasDuplicates(before), !hasDuplicates(after) else {
            throw ExperimentalStageError("Create readback contains duplicate track identities; preserving the project without selecting a destination.")
        }
        guard after.count <= before.count + 1 else {
            throw ExperimentalStageError("Create readback found more than one additional track. No existing or arbitrary new track will be used.")
        }
        guard after.count == before.count + 1 else { return nil }
        guard before.allSatisfy({ old in after.contains(old) }) else {
            throw ExperimentalStageError("Create readback did not retain every original track identity; no track will be renamed or replaced.")
        }
        let added = after.filter { !before.contains($0) }
        guard added.count == 1, let only = added.first else {
            throw ExperimentalStageError("Create readback did not identify exactly one fresh track.")
        }
        guard !createSheetPresent else { return nil }
        return only
    }

    static func requireUniqueDestinationName(_ name: String, observedNames: [String]) throws {
        guard !name.isEmpty, observedNames.filter({ $0 == name }).count == 1 else {
            throw ExperimentalStageError("The fresh track name is not unique; the captured Inspector cannot prove its selected identity. No track will be renamed or instrument replaced.")
        }
    }

    private static func hasDuplicates<Header: Equatable>(_ headers: [Header]) -> Bool {
        for (index, header) in headers.enumerated() {
            if headers.dropFirst(index + 1).contains(header) { return true }
        }
        return false
    }
}
