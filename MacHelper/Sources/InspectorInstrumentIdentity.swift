import Foundation

/// Pure projection of fields from the user-provided read-only AX captures.
/// The channel-strip `label` is a distinct instrument label (e.g. Inst 2); it
/// need not change when the track name is renamed. Never use that static label
/// as the selected track's identity, and never infer identity by strip position.
enum ExperimentalInspectorIdentity {
    struct Control {
        let role: String
        let description: String?
        let value: String?
        let actions: Set<String>

        init(role: String, description: String? = nil, value: String? = nil, actions: Set<String> = []) {
            self.role = role
            self.description = description
            self.value = value
            self.actions = actions
        }
    }

    static func requireSelectedTrack(expectedName: String, observedName: String?) throws {
        guard !expectedName.isEmpty, observedName == expectedName else {
            throw ExperimentalStageError("The selected Inspector track name no longer matches the verified destination; no instrument menu was opened.")
        }
    }

    static func isExactNamedStrip(_ strip: Control, children: [Control], expectedName: String) -> Bool {
        guard !expectedName.isEmpty, strip.role == "AXLayoutItem", strip.description == expectedName else { return false }
        let names = children.filter { $0.role == "AXTextField" && $0.description == "name" }
        return names.count == 1 && names.first?.value == expectedName
    }

    static func requireUniqueStripMatch(_ matchingCount: Int) throws {
        guard matchingCount == 1 else {
            throw ExperimentalStageError(matchingCount == 0
                ? "The exact selected Inspector Mixer strip and its name field have not read back yet; no existing instrument was substituted."
                : "The selected Inspector Mixer strip identity is ambiguous; no instrument menu was opened.")
        }
    }
}
