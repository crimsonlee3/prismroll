import Foundation

/// Identity-only regression fixtures projected from the uploaded, read-only AX
/// diagnostic capture. They exercise no native AX action and are not proof that a Logic
/// instrument transfer can be performed; native menu-action policy remains the
/// parent receiver's separate responsibility.
enum InspectorInstrument015SelfTests {
    private typealias Control = ExperimentalInspectorIdentity.Control

    /// Synthetic identity; it deliberately contains neither the capture's track
    /// name nor its project-specific token.
    private static let selectedName = "Selected Fixture [self-test-7b2c0d1e]"
    private static let sourceName = "Source Fixture [self-test-a1b2c3d4]"

    static func run() throws {
        try testCapturedProjectionAcceptsUnchangedInstrumentLabels()
        try testExactStripIdentityRejectsSubstitutions()
        try testSelectedTrackIdentityRejectsUnsafeReadback()
        try testUniqueStripCountGate()
        try testMenuGateDoesNotOpenBeforeIdentityAndUniquenessProof()
        print("INSPECTOR INSTRUMENT 0.1.15 SELF-TEST PASS: renamed track identity, unchanged instrument label, no source/bus substitution")
    }

    /// The capture shape is an editable selected Inspector name and, beneath the
    /// Mixer layout area, an AXLayoutItem whose description and direct name field
    /// both contain the full renamed track name. Its instrument label may remain
    /// "Inst 2" (or legacy "Inst 1") without becoming track identity.
    private static func testCapturedProjectionAcceptsUnchangedInstrumentLabels() throws {
        let selectedField = Control(role: "AXTextField", value: selectedName,
                                    actions: ["AXShowMenu", "AXConfirm"])
        try ExperimentalInspectorIdentity.requireSelectedTrack(expectedName: selectedName,
                                                                observedName: selectedField.value)

        let mixer = Control(role: "AXLayoutArea", description: "Mixer")
        try require(mixer.role == "AXLayoutArea" && mixer.description == "Mixer",
                    "captured Mixer layout projection changed")

        let inst2 = namedStrip(label: "Inst 2")
        try require(ExperimentalInspectorIdentity.isExactNamedStrip(inst2.strip, children: inst2.children,
                                                                      expectedName: selectedName),
                    "unchanged Inst 2 label was not accepted with an exact strip description and name field")

        let legacyInst1 = namedStrip(label: "Inst 1")
        try require(ExperimentalInspectorIdentity.isExactNamedStrip(legacyInst1.strip, children: legacyInst1.children,
                                                                      expectedName: selectedName),
                    "unchanged legacy Inst 1 label was not accepted with an exact strip description and name field")

        // Captured menu slots need not expose AXShowMenu. AXPress plus an
        // application-specific action is intentionally not authorization here:
        // parent runtime policy must decide how, or whether, to invoke it.
        let instrumentSlot = Control(role: "AXButton", description: "instrument slot",
                                     actions: ["AXPress", "AXCustomInstrumentAction"])
        try require(!instrumentSlot.actions.contains("AXShowMenu") && instrumentSlot.actions.contains("AXPress"),
                    "fixture no longer represents the non-AXShowMenu menu-slot shape")
    }

    private static func testExactStripIdentityRejectsSubstitutions() throws {
        let expected = selectedName
        let exactChildren = directChildren(label: "Inst 2", name: expected)

        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: expected),
            children: directChildren(label: "Inst 2", name: sourceName)
        ), expectedName: expected, "wrong direct name-field value")

        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: expected + " copy"),
            children: exactChildren
        ), expectedName: expected, "prefix or suffix strip description")

        // A plugin/static label equal to the target text cannot stand in for the
        // AXTextField(description: "name") direct child.
        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: expected),
            children: [Control(role: "AXStaticText", description: "label", value: expected)]
        ), expectedName: expected, "same-name plugin label only")

        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: sourceName),
            children: directChildren(label: "Inst 1", name: sourceName)
        ), expectedName: expected, "source strip with Inst 1 label")

        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: "Stereo Output"),
            children: directChildren(label: "Output", name: "Stereo Output")
        ), expectedName: expected, "Stereo Output bus")

        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: expected),
            children: [Control(role: "AXStaticText", description: "label", value: "Inst 2")]
        ), expectedName: expected, "missing direct name field")

        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: expected),
            children: directChildren(label: "Inst 2", name: expected) +
                [Control(role: "AXTextField", description: "name", value: expected)]
        ), expectedName: expected, "duplicate direct name fields")

        try requireNotExact(StripFixture(
            strip: Control(role: "AXGroup", description: expected),
            children: exactChildren
        ), expectedName: expected, "wrong strip role")

        let truncated = "Selected Fixture [self-test-7b2c"
        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: truncated),
            children: directChildren(label: "Inst 2", name: truncated)
        ), expectedName: expected, "truncated synthetic token")

        try requireNotExact(StripFixture(
            strip: Control(role: "AXLayoutItem", description: expected),
            children: directChildren(label: "Inst 2", name: "Previous Fixture [self-test-7b2c0d1e]")
        ), expectedName: expected, "renamed strip with stale name field")
    }

    private static func testSelectedTrackIdentityRejectsUnsafeReadback() throws {
        try expectRejection("selected target mismatch") {
            try ExperimentalInspectorIdentity.requireSelectedTrack(expectedName: selectedName, observedName: sourceName)
        }
        try expectRejection("nil selected target") {
            try ExperimentalInspectorIdentity.requireSelectedTrack(expectedName: selectedName, observedName: nil)
        }
        try expectRejection("empty expected selected target") {
            try ExperimentalInspectorIdentity.requireSelectedTrack(expectedName: "", observedName: "")
        }
    }

    private static func testUniqueStripCountGate() throws {
        do {
            try ExperimentalInspectorIdentity.requireUniqueStripMatch(1)
        } catch {
            throw failure("single matching Inspector strip was rejected: \(error.localizedDescription)")
        }
        try expectRejection("zero matching Inspector strips") {
            try ExperimentalInspectorIdentity.requireUniqueStripMatch(0)
        }
        try expectRejection("two matching Inspector strips") {
            try ExperimentalInspectorIdentity.requireUniqueStripMatch(2)
        }
    }

    /// A deliberately small harness for ordering, not native menu execution. It
    /// calls the production selected-name and exact-strip/unique-count gates; its
    /// counter can advance only after both gates have returned successfully.
    private static func testMenuGateDoesNotOpenBeforeIdentityAndUniquenessProof() throws {
        let positive = SyntheticMenuGate(expectedName: selectedName)
        try positive.openMenu(selectedName: selectedName, strips: [namedStrip(label: "Inst 2")])
        try require(positive.menuOpenCalls == 1,
                    "one exact selected strip did not permit exactly one synthetic menu-open call")

        try requireRejectedWithNoMenu("wrong source strip", selectedName: selectedName,
                                      strips: [StripFixture(
                                        strip: Control(role: "AXLayoutItem", description: sourceName),
                                        children: directChildren(label: "Inst 1", name: sourceName)
                                      )])
        try requireRejectedWithNoMenu("Stereo Output bus", selectedName: selectedName,
                                      strips: [StripFixture(
                                        strip: Control(role: "AXLayoutItem", description: "Stereo Output"),
                                        children: directChildren(label: "Output", name: "Stereo Output")
                                      )])
        try requireRejectedWithNoMenu("ambiguous exact strips", selectedName: selectedName,
                                      strips: [namedStrip(label: "Inst 1"), namedStrip(label: "Inst 2")])
        try requireRejectedWithNoMenu("label-only candidate", selectedName: selectedName,
                                      strips: [StripFixture(
                                        strip: Control(role: "AXLayoutItem", description: selectedName),
                                        children: [Control(role: "AXStaticText", description: "label", value: selectedName)]
                                      )])
    }

    private static func namedStrip(label: String) -> StripFixture {
        StripFixture(strip: Control(role: "AXLayoutItem", description: selectedName),
                     children: directChildren(label: label, name: selectedName))
    }

    private static func directChildren(label: String, name: String) -> [Control] {
        [
            Control(role: "AXStaticText", description: "label", value: label),
            Control(role: "AXTextField", description: "name", value: name)
        ]
    }

    private static func requireNotExact(_ fixture: StripFixture, expectedName: String, _ label: String) throws {
        try require(!ExperimentalInspectorIdentity.isExactNamedStrip(fixture.strip, children: fixture.children,
                                                                      expectedName: expectedName),
                    "unsafe substitute was accepted: \(label)")
    }

    private static func requireRejectedWithNoMenu(_ label: String, selectedName: String?, strips: [StripFixture]) throws {
        let gate = SyntheticMenuGate(expectedName: Self.selectedName)
        try expectRejection(label) {
            try gate.openMenu(selectedName: selectedName, strips: strips)
        }
        try require(gate.menuOpenCalls == 0,
                    "\(label) reached a synthetic menu-open call before identity and uniqueness proof")
    }

    private static func expectRejection(_ label: String, _ operation: () throws -> Void) throws {
        do {
            try operation()
            throw failure("Expected rejection for \(label)")
        } catch let error as NSError where error.domain == "PrismRoll.InspectorInstrument015SelfTests" {
            throw error
        } catch {
            // The production gate rejected the unsafe condition as required.
        }
    }

    private static func require(_ condition: @autoclosure () -> Bool, _ message: String) throws {
        guard condition() else { throw failure(message) }
    }

    private static func failure(_ message: String) -> NSError {
        NSError(domain: "PrismRoll.InspectorInstrument015SelfTests", code: 1,
                userInfo: [NSLocalizedDescriptionKey: message])
    }

    private struct StripFixture {
        let strip: Control
        let children: [Control]
    }

    private final class SyntheticMenuGate {
        let expectedName: String
        private(set) var menuOpenCalls = 0

        init(expectedName: String) {
            self.expectedName = expectedName
        }

        func openMenu(selectedName: String?, strips: [StripFixture]) throws {
            try ExperimentalInspectorIdentity.requireSelectedTrack(expectedName: expectedName,
                                                                    observedName: selectedName)
            let matching = strips.filter {
                ExperimentalInspectorIdentity.isExactNamedStrip($0.strip, children: $0.children,
                                                                 expectedName: expectedName)
            }
            try ExperimentalInspectorIdentity.requireUniqueStripMatch(matching.count)
            menuOpenCalls += 1
        }
    }
}
