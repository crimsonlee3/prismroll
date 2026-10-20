import Foundation

/// This custom token is returned verbatim by AXUIElementCopyActionNames in the
/// user's English Logic 11.0.1 captures, not manufactured from a debug object.
/// Only the freshly enumerated token may be sent back to PerformAction. The
/// serializer itself is not an Apple compatibility guarantee.
enum ExperimentalInstrumentMenuPolicy {
    static let capturedCustomMenuAction = "Name:Open plug-in menu with legacy plug-ins Target:0x0 Selector:(null)"
    static let capturedAURootTitles: [String] = ["AU Instruments"]

    static func openingAction(for slot: ExperimentalInspectorIdentity.Control) throws -> String {
        guard slot.role == "AXButton", slot.description == "audio plug-in" else {
            throw ExperimentalStageError("The verified destination does not expose an instrument-slot button.")
        }
        if slot.actions.contains("AXShowMenu") { return "AXShowMenu" }
        if slot.actions.contains(capturedCustomMenuAction) { return capturedCustomMenuAction }
        throw ExperimentalStageError("The selected instrument slot does not advertise a captured replacement-menu action. AXPress would open the existing instrument editor and was not used.")
    }

    static func isFreshVisibleMenu<Identity: Equatable>(identity: Identity, existing: [Identity],
                                                       hitTestVisible: Bool) -> Bool {
        !existing.contains(identity) && hitTestVisible
    }
}
