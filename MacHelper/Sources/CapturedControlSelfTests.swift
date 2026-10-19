import Foundation

/// Exercises control representations observed in the user's read-only capture.
/// It does not approve a Logic profile, call AX setters, or create a track.
enum CapturedControlSelfTests {
    static func run() throws {
        let component = AXReceiverPathComponent(role: "AXTextField", exactDescription: "Number of tracks to create", expectedActions: ["AXConfirm"])
        let selector = AXReceiverSelector(name: "captured.new-track-count", path: [component], valueMustBeSettable: true)
        let count = AXReceiverNumberControl(selector: selector, calibrationIdentifier: "read-only-candidate-not-calibrated", valueRepresentation: .integerText)
        try count.validate("captured track-count representation")
        guard try count.integerText(for: 1) == "1", try count.integerText(for: 8) == "8" else { throw failure("Track count was not serialized as exact integer text") }
        for bad in [1.5, Double.nan, Double.infinity, 10_000_000_000_000_000.0] {
            var rejected = false
            do { _ = try count.integerText(for: bad) } catch { rejected = true }
            guard rejected else { throw failure("Non-integer or unsafe track count was accepted") }
        }
        let radio = AXReceiverNodeRule(role: "AXRadioButton", exactDescription: "Software Instrument", expectedActions: ["AXPress"])
        try radio.validate("description-anchored software-instrument candidate")
        let encoder = JSONEncoder()
        let roundTrip = try JSONDecoder().decode(AXReceiverNumberControl.self, from: encoder.encode(count))
        guard roundTrip == count else { throw failure("Control encoding lost its integer-text representation or description anchor") }
        guard AXReceiverProfileApprovalPolicy.shipping.profiles.isEmpty else { throw failure("Read-only capture tests must not enable the shipping receiver") }
    }
    private static func failure(_ message: String) -> NSError {
        NSError(domain: "PrismRoll.CapturedControlSelfTests", code: 1, userInfo: [NSLocalizedDescriptionKey: message])
    }
}
