import Foundation

/// Pure regression fixtures for the captured Inspector menu policy. They make
/// no AX calls and model a returned action string only as an acknowledgement,
/// never as proof that a menu became usable.
enum InspectorMenu015SelfTests {
    private typealias Control = ExperimentalInspectorIdentity.Control

    static func run() throws {
        try testCapturedOpeningAction()
        try testOpeningActionRejections()
        try testCapturedAURootTitle()
        try testFreshVisibleMenuGate()
        try testSyntheticInstrumentChoiceNeedsFreshVisibleMenu()
        print("INSPECTOR MENU 0.1.15 SELF-TEST PASS: captured custom action, fresh visible popup, no editor/hidden-menu fallback")
    }

    private static func testCapturedOpeningAction() throws {
        let custom = ExperimentalInstrumentMenuPolicy.capturedCustomMenuAction
        let slot = Control(role: "AXButton", description: "audio plug-in", value: "ignored",
                           actions: [custom])
        let action = try ExperimentalInstrumentMenuPolicy.openingAction(for: slot)
        try require(action == custom,
                    "the exact observed custom action was not returned for its exact slot")

        let showMenu = Control(role: "AXButton", description: "audio plug-in", value: "ignored",
                               actions: ["AXShowMenu"])
        let showMenuAction = try ExperimentalInstrumentMenuPolicy.openingAction(for: showMenu)
        try require(showMenuAction == "AXShowMenu",
                    "AXShowMenu was not accepted when present")

        let both = Control(role: "AXButton", description: "audio plug-in", value: "ignored",
                           actions: [custom, "AXShowMenu"])
        let bothAction = try ExperimentalInstrumentMenuPolicy.openingAction(for: both)
        try require(bothAction == "AXShowMenu",
                    "AXShowMenu did not take priority over the captured custom action")
    }

    private static func testOpeningActionRejections() throws {
        let custom = ExperimentalInstrumentMenuPolicy.capturedCustomMenuAction
        try requireRejected("AXPress-only slot must not fall back to an editor") {
            _ = try ExperimentalInstrumentMenuPolicy.openingAction(for: Control(
                role: "AXButton", description: "audio plug-in", value: "ignored", actions: ["AXPress"]))
        }
        try requireRejected("custom action on wrong role") {
            _ = try ExperimentalInstrumentMenuPolicy.openingAction(for: Control(
                role: "AXGroup", description: "audio plug-in", value: "ignored", actions: [custom]))
        }
        try requireRejected("custom action on wrong description") {
            _ = try ExperimentalInstrumentMenuPolicy.openingAction(for: Control(
                role: "AXButton", description: "instrument slot", value: "ignored", actions: [custom]))
        }
        try requireRejected("custom action on nil description") {
            _ = try ExperimentalInstrumentMenuPolicy.openingAction(for: Control(
                role: "AXButton", description: nil, value: "ignored", actions: [custom]))
        }

        let bogusActions = [
            custom.debugDescription,
            "prefix " + custom,
            custom + " suffix",
            alteredTarget(in: custom)
        ]
        for bogus in bogusActions {
            try requireRejected("altered custom action was authorized") {
                _ = try ExperimentalInstrumentMenuPolicy.openingAction(for: Control(
                    role: "AXButton", description: "audio plug-in", value: "ignored", actions: [bogus]))
            }
        }
        try requireRejected("slot with no actions") {
            _ = try ExperimentalInstrumentMenuPolicy.openingAction(for: Control(
                role: "AXButton", description: "audio plug-in", value: "ignored", actions: []))
        }
        try requireRejected("unrelated actions without an approved action") {
            _ = try ExperimentalInstrumentMenuPolicy.openingAction(for: Control(
                role: "AXButton", description: "audio plug-in", value: "ignored",
                actions: ["AXPress", "AXConfirm", "AXUnrelatedAction"]))
        }
    }

    private static func testCapturedAURootTitle() throws {
        // This is the root title from the prior actual Logic capture, not a
        // normalized or guessed spelling of the Audio Unit category.
        try require(ExperimentalInstrumentMenuPolicy.capturedAURootTitles == ["AU Instruments"],
                    "captured AU root title changed or was replaced with a guessed category")
    }

    private static func testFreshVisibleMenuGate() throws {
        let baselineHiddenMenus = Array(0..<48)
        try require(baselineHiddenMenus.count == 48, "fixture no longer has 48 baseline hidden menus")
        try require(ExperimentalInstrumentMenuPolicy.isFreshVisibleMenu(identity: 48,
                                                                         existing: baselineHiddenMenus,
                                                                         hitTestVisible: true),
                    "new hit-test-visible menu was not accepted")
        try require(!ExperimentalInstrumentMenuPolicy.isFreshVisibleMenu(identity: 0,
                                                                          existing: baselineHiddenMenus,
                                                                          hitTestVisible: true),
                    "old identity was accepted merely because it was visible")
        try require(!ExperimentalInstrumentMenuPolicy.isFreshVisibleMenu(identity: 48,
                                                                          existing: baselineHiddenMenus,
                                                                          hitTestVisible: false),
                    "new hidden menu was accepted")
        try require(!ExperimentalInstrumentMenuPolicy.isFreshVisibleMenu(identity: 47,
                                                                          existing: baselineHiddenMenus,
                                                                          hitTestVisible: false),
                    "old hidden menu was accepted")
    }

    /// This intentionally small harness calls both production policies. A
    /// returned action acknowledges only an attempted opening action; the
    /// counter represents downstream instrument-choice work and needs new,
    /// hit-test-visible menu proof.
    private static func testSyntheticInstrumentChoiceNeedsFreshVisibleMenu() throws {
        let custom = ExperimentalInstrumentMenuPolicy.capturedCustomMenuAction
        let slot = Control(role: "AXButton", description: "audio plug-in", value: "ignored", actions: [custom])
        let harness = SyntheticMenuHarness(existingMenus: ["old-menu"])

        let actionOnly = try harness.acknowledgeActionThenProveMenu(slot: slot, observedMenu: nil,
                                                                     hitTestVisible: false)
        try require(actionOnly == custom && harness.instrumentChoiceCalls == 0,
                    "an action acknowledgement counted as menu proof")

        _ = try harness.acknowledgeActionThenProveMenu(slot: slot, observedMenu: "new-hidden",
                                                        hitTestVisible: false)
        _ = try harness.acknowledgeActionThenProveMenu(slot: slot, observedMenu: "old-menu",
                                                        hitTestVisible: true)
        try require(harness.instrumentChoiceCalls == 0,
                    "nil, hidden, or old popup reached instrument choice")

        _ = try harness.acknowledgeActionThenProveMenu(slot: slot, observedMenu: "new-visible",
                                                        hitTestVisible: true)
        try require(harness.instrumentChoiceCalls == 1,
                    "one fresh visible popup did not permit exactly one instrument choice")
    }

    private static func alteredTarget(in action: String) -> String {
        var fields = action.split(separator: " ", omittingEmptySubsequences: false).map(String.init)
        if let index = fields.firstIndex(where: { $0.hasPrefix("Target:") }) {
            fields[index] = "Target:altered"
        } else {
            fields.append("Target:altered")
        }
        return fields.joined(separator: " ")
    }

    private static func requireRejected(_ label: String, _ operation: () throws -> Void) throws {
        do {
            try operation()
            throw failure("Expected rejection: \(label)")
        } catch let error as NSError where error.domain == "PrismRoll.InspectorMenu015SelfTests" {
            throw error
        } catch {
            // The production policy correctly rejected the unsafe fixture.
        }
    }

    private static func require(_ condition: @autoclosure () -> Bool, _ message: String) throws {
        guard condition() else { throw failure(message) }
    }

    private static func failure(_ message: String) -> NSError {
        NSError(domain: "PrismRoll.InspectorMenu015SelfTests", code: 1,
                userInfo: [NSLocalizedDescriptionKey: message])
    }

    private final class SyntheticMenuHarness {
        private let existingMenus: [String]
        private(set) var instrumentChoiceCalls = 0

        init(existingMenus: [String]) {
            self.existingMenus = existingMenus
        }

        @discardableResult
        func acknowledgeActionThenProveMenu(slot: Control, observedMenu: String?,
                                            hitTestVisible: Bool) throws -> String {
            let action = try ExperimentalInstrumentMenuPolicy.openingAction(for: slot)
            guard let observedMenu,
                  ExperimentalInstrumentMenuPolicy.isFreshVisibleMenu(identity: observedMenu,
                                                                       existing: existingMenus,
                                                                       hitTestVisible: hitTestVisible) else {
                return action
            }
            instrumentChoiceCalls += 1
            return action
        }
    }
}
