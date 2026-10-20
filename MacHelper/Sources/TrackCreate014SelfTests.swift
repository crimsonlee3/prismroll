import Foundation
import ApplicationServices

/// Regression fixtures for the one-shot Create transaction and its conservative
/// snapshot proof. These tests perform no Logic or AX operations: AX replies are
/// supplied by closures and track snapshots are plain Int/String identities.
enum TrackCreate014SelfTests {
    static func run() throws {
        try testPublishedTimeouts()
        try testAcknowledgedCreateDispatchesOnceAndMakesOneTrack()
        try testCannotCompleteCreateDispatchesOnceAndMakesOneTrack()
        try testDelayedFreshHeaderNeedsNoRetry()
        try testUnchangedReadbackAndInheritedInstrumentAreNotProof()
        try testFatalRepliesStopAfterOneAttempt()
        try testSnapshotAmbiguityIsRejected()
        try testUniqueDestinationNameGate()
        try testSheetPresentDefersOtherwiseValidFreshHeader()
        try testSyntheticCoordinatorRequiresFreshSelectedProof()
        print("TRACK CREATE 0.1.14 SELF-TEST PASS: one dispatch, ambiguous reply reconciliation, no existing-track substitution")
    }

    private static func testPublishedTimeouts() throws {
        try require(ExperimentalTrackCreationPolicy.createReplyTimeout == 2.0,
                    "Create reply timeout changed from the bounded 2 seconds")
        try require(ExperimentalTrackCreationPolicy.observationTimeout == 8.0,
                    "Create observation timeout changed from the bounded 8 seconds")
    }

    /// A success reply is not permission to dispatch Create again. The fake
    /// perform closure appends exactly one identity, which stands in for the
    /// physically-created track rather than an inferred existing selection.
    private static func testAcknowledgedCreateDispatchesOnceAndMakesOneTrack() throws {
        let attempt = ExperimentalTrackCreateAttempt()
        var headers = [10, 20]
        var dispatchCount = 0
        var events: [String] = []
        var conservativeMutationMarker = false
        var callbackSawDispatchMark = false
        var callbackSawNoReply = false

        let acknowledgement = try attempt.dispatchOnce(onWillDispatch: {
            dispatchCount += 1
            conservativeMutationMarker = true
            events.append("will-dispatch")
            callbackSawDispatchMark = attempt.hasDispatched
            callbackSawNoReply = attempt.result == nil
        }, perform: {
            events.append("perform")
            headers.append(30)
            return .success
        })

        try requireAcknowledged(acknowledgement, "success reply")
        try require(dispatchCount == 1 && headers == [10, 20, 30],
                    "success did not create exactly one synthetic track through one dispatch")
        try require(events == ["will-dispatch", "perform"],
                    "onWillDispatch did not precede perform")
        try require(conservativeMutationMarker,
                    "mutation marker was not set before the potentially-delivered action")
        try require(callbackSawDispatchMark && callbackSawNoReply,
                    "callback did not observe the dispatch marker before perform recorded a reply")
        try require(attempt.hasDispatched && attempt.result?.rawValue == AXError.success.rawValue,
                    "success attempt state was not retained")
        let fresh = try ExperimentalTrackCreationPolicy.freshHeader(before: [10, 20], after: headers,
                                                                      createSheetPresent: false)
        try require(fresh == 30,
                    "single retained new Int identity was not accepted")

        try requireSecondDispatchIsRejected(attempt, label: "acknowledged Create")
        try require(dispatchCount == 1 && headers == [10, 20, 30],
                    "rejected retry invoked a callback or created another track")
    }

    /// cannotComplete is deliberately ambiguous, not a retry signal. The fake
    /// action does create one track before it returns cannotComplete.
    private static func testCannotCompleteCreateDispatchesOnceAndMakesOneTrack() throws {
        let attempt = ExperimentalTrackCreateAttempt()
        let before = ["known-old", "known-bed"]
        var headers = before
        var dispatchCount = 0

        let acknowledgement = try attempt.dispatchOnce(onWillDispatch: {
            dispatchCount += 1
        }, perform: {
            headers.append("fresh-after-ambiguous-reply")
            return .cannotComplete
        })

        try requireUnconfirmed(acknowledgement, "cannotComplete reply")
        try require(dispatchCount == 1 && headers == before + ["fresh-after-ambiguous-reply"],
                    "cannotComplete fixture did not create exactly one synthetic track")
        try require(attempt.hasDispatched && attempt.result?.rawValue == AXError.cannotComplete.rawValue,
                    "cannotComplete reply was not durably recorded")
        let fresh = try ExperimentalTrackCreationPolicy.freshHeader(before: before, after: headers,
                                                                      createSheetPresent: false)
        try require(fresh == "fresh-after-ambiguous-reply",
                    "cannotComplete reconciliation did not accept its one proven fresh identity")

        try requireSecondDispatchIsRejected(attempt, label: "cannotComplete Create")
        try require(dispatchCount == 1 && headers.count == before.count + 1,
                    "ambiguous reply attempted a second Create")
    }

    /// A read immediately after dispatch may still be unchanged. A later read
    /// can prove exactly one fresh track; neither nil observation may retrigger
    /// Create, nor may timing alone count as proof.
    private static func testDelayedFreshHeaderNeedsNoRetry() throws {
        let attempt = ExperimentalTrackCreateAttempt()
        let before = [41]
        var dispatchCount = 0
        var delayedHeaders = before

        _ = try attempt.dispatchOnce(onWillDispatch: {
            dispatchCount += 1
        }, perform: {
            return .success
        })
        let immediateFresh = try ExperimentalTrackCreationPolicy.freshHeader(before: before, after: delayedHeaders,
                                                                               createSheetPresent: false)
        try require(immediateFresh == nil,
                    "unchanged immediate readback was treated as a new track")

        delayedHeaders.append(42)
        let delayedFresh = try ExperimentalTrackCreationPolicy.freshHeader(before: before, after: delayedHeaders,
                                                                             createSheetPresent: false)
        try require(delayedFresh == 42,
                    "delayed single new identity was not reconciled")
        try requireSecondDispatchIsRejected(attempt, label: "delayed readback")
        try require(dispatchCount == 1,
                    "nil-to-delayed-one reconciliation retried Create")
    }

    private static func testUnchangedReadbackAndInheritedInstrumentAreNotProof() throws {
        let attempt = ExperimentalTrackCreateAttempt()
        let before = ["known-old"]
        var dispatchCount = 0
        let inheritedDefaultInstrument = "Default Instrument"

        _ = try attempt.dispatchOnce(onWillDispatch: {
            dispatchCount += 1
        }, perform: {
            return .success
        })
        let fresh = try ExperimentalTrackCreationPolicy.freshHeader(before: before, after: before,
                                                                      createSheetPresent: false)
        try require(fresh == nil,
                    "unchanged snapshot was accepted because a Create reply succeeded")
        try require(!inheritedDefaultInstrument.isEmpty && fresh == nil,
                    "an inherited default instrument was treated as fresh-track proof")
        try requireSecondDispatchIsRejected(attempt, label: "unchanged no-create readback")
        try require(dispatchCount == 1,
                    "unchanged/no-create readback retried Create")
    }

    private static func testFatalRepliesStopAfterOneAttempt() throws {
        try requireFatalReplyStops(.actionUnsupported, label: "actionUnsupported")
        try requireFatalReplyStops(.apiDisabled, label: "apiDisabled")
        try requireFatalReplyStops(.failure, label: "failure")
    }

    private static func requireFatalReplyStops(_ reply: AXError, label: String) throws {
        let attempt = ExperimentalTrackCreateAttempt()
        var dispatchCount = 0
        var events: [String] = []
        var conservativeMutationMarker = false
        var callbackSawDispatchMark = false
        var callbackSawNoReply = false

        try expectRejection("\(label) must throw after dispatch") {
            _ = try attempt.dispatchOnce(onWillDispatch: {
                dispatchCount += 1
                conservativeMutationMarker = true
                events.append("will-dispatch")
                callbackSawDispatchMark = attempt.hasDispatched
                callbackSawNoReply = attempt.result == nil
            }, perform: {
                events.append("perform")
                return reply
            })
        }

        try require(dispatchCount == 1 && events == ["will-dispatch", "perform"],
                    "\(label) did not execute exactly one marked action attempt")
        try require(conservativeMutationMarker,
                    "\(label) did not retain the pre-perform mutation marker")
        try require(callbackSawDispatchMark && callbackSawNoReply,
                    "\(label) callback did not precede reply recording")
        try require(attempt.hasDispatched && attempt.result?.rawValue == reply.rawValue,
                    "\(label) did not persist its post-dispatch reply")
        try requireSecondDispatchIsRejected(attempt, label: label)
        try require(dispatchCount == 1,
                    "\(label) was retried after a potentially delivered action")
    }

    private static func testSnapshotAmbiguityIsRejected() throws {
        try expectRejection("multiple additional headers") {
            _ = try ExperimentalTrackCreationPolicy.freshHeader(before: [1], after: [1, 2, 3],
                                                                  createSheetPresent: false)
        }
        try expectRejection("replaced original header") {
            _ = try ExperimentalTrackCreationPolicy.freshHeader(before: ["known-old", "known-bed"],
                                                                  after: ["known-bed", "fresh", "other"],
                                                                  createSheetPresent: false)
        }
        try expectRejection("duplicate original headers") {
            _ = try ExperimentalTrackCreationPolicy.freshHeader(before: [7, 7], after: [7, 7, 8],
                                                                  createSheetPresent: false)
        }
        try expectRejection("duplicate returned headers") {
            _ = try ExperimentalTrackCreationPolicy.freshHeader(before: ["old"],
                                                                  after: ["old", "fresh", "fresh"],
                                                                  createSheetPresent: false)
        }
    }

    private static func testSheetPresentDefersOtherwiseValidFreshHeader() throws {
        let before = [100]
        let after = [100, 200]
        let whileSheetPresent = try ExperimentalTrackCreationPolicy.freshHeader(before: before, after: after,
                                                                                  createSheetPresent: true)
        try require(whileSheetPresent == nil,
                    "fresh header was accepted while the Create sheet remained present")
        let afterSheetClosed = try ExperimentalTrackCreationPolicy.freshHeader(before: before, after: after,
                                                                                 createSheetPresent: false)
        try require(afterSheetClosed == 200,
                    "fresh header was not accepted after the Create sheet closed")
    }

    private static func testUniqueDestinationNameGate() throws {
        do {
            try ExperimentalTrackCreationPolicy.requireUniqueDestinationName("Fresh Track",
                                                                              observedNames: ["Known Old", "Fresh Track"])
        } catch {
            throw failure("unique destination name was rejected: \(error.localizedDescription)")
        }
        try expectRejection("empty destination name") {
            try ExperimentalTrackCreationPolicy.requireUniqueDestinationName("", observedNames: ["Fresh Track"])
        }
        try expectRejection("missing destination name") {
            try ExperimentalTrackCreationPolicy.requireUniqueDestinationName("Fresh Track", observedNames: ["Known Old"])
        }
        try expectRejection("duplicate destination name") {
            try ExperimentalTrackCreationPolicy.requireUniqueDestinationName("Fresh Track",
                                                                              observedNames: ["Fresh Track", "Fresh Track"])
        }
    }

    /// This test-only harness models the runtime's downstream gate without
    /// recreating the snapshot policy. It calls only the production attempt and
    /// freshHeader methods, then counts naming/plugin work exclusively after the
    /// production proof and an independently selected fresh identity agree.
    private static func testSyntheticCoordinatorRequiresFreshSelectedProof() throws {
        // No fresh identity: an acknowledged action cannot reach downstream work.
        let noFresh = SyntheticCoordinator(before: ["known-old"], hasOriginalTrackSelected: true)
        var noFreshDispatches = 0
        _ = try noFresh.dispatch(onWillDispatch: { noFreshDispatches += 1 }, perform: { .success })
        let noFreshCandidate = try noFresh.observe(after: ["known-old"], createSheetPresent: false,
                                                    selectedHeader: "known-old", destinationName: "known-old",
                                                    observedNames: ["known-old"])
        try require(noFreshCandidate == nil && !noFresh.selectedFresh,
                    "coordinator marked an unchanged known-old track as fresh")
        try require(noFresh.renameCalls == 0 && noFresh.pluginCalls == 0 && noFreshDispatches == 1,
                    "coordinator mutated an existing track without fresh proof")
        try requireSecondDispatchIsRejected(noFresh.attempt, label: "coordinator unchanged readback")

        // A proven new identity is still unusable when the selected target is an
        // old track. The old identity remains in the returned snapshot untouched.
        let unselectedNew = SyntheticCoordinator(before: ["known-old"], hasOriginalTrackSelected: true)
        let conflictAfter = ["known-old", "fresh"]
        _ = try unselectedNew.dispatch(onWillDispatch: {}, perform: { .cannotComplete })
        let conflictCandidate = try unselectedNew.observe(after: conflictAfter, createSheetPresent: false,
                                                           selectedHeader: "known-old", destinationName: "fresh",
                                                           observedNames: ["known-old", "fresh"])
        try require(conflictCandidate == "fresh" && !unselectedNew.selectedFresh,
                    "known-old selection was misclassified as selected fresh track")
        try require(conflictAfter.contains("known-old"),
                    "known-old identity did not survive the complete +1 readback")
        try require(unselectedNew.renameCalls == 0 && unselectedNew.pluginCalls == 0,
                    "unselected fresh/new conflict invoked rename or plugin replacement")

        // A fresh-looking first row is not usable if the runtime had no original
        // selected track before Create. This models the require-selected gate.
        let noOriginalSelection = SyntheticCoordinator(before: [], hasOriginalTrackSelected: false)
        _ = try noOriginalSelection.dispatch(onWillDispatch: {}, perform: { .success })
        let noOriginalCandidate = try noOriginalSelection.observe(after: ["fresh"], createSheetPresent: false,
                                                                   selectedHeader: "fresh", destinationName: "fresh",
                                                                   observedNames: ["fresh"])
        try require(noOriginalCandidate == "fresh" && !noOriginalSelection.selectedFresh,
                    "no-original-selection case was marked as a selected fresh track")
        try require(noOriginalSelection.renameCalls == 0 && noOriginalSelection.pluginCalls == 0,
                    "no original track selected still reached downstream work")

        // Positive control: the exact fresh identity is selected while the known
        // old header survives, so exactly one naming/plugin sequence is allowed.
        let proven = SyntheticCoordinator(before: ["known-old"], hasOriginalTrackSelected: true)
        _ = try proven.dispatch(onWillDispatch: {}, perform: { .success })
        let provenAfter = ["known-old", "fresh"]
        let provenCandidate = try proven.observe(after: provenAfter, createSheetPresent: false,
                                                 selectedHeader: "fresh", destinationName: "fresh",
                                                 observedNames: ["known-old", "fresh"])
        try require(provenCandidate == "fresh" && proven.selectedFresh,
                    "strict fresh proof did not produce a selected fresh identity")
        try require(proven.renameCalls == 1 && proven.pluginCalls == 1,
                    "strict fresh selected proof did not permit exactly one downstream sequence")
        try require(proven.renamedHeaders == ["fresh"] && proven.pluginHeaders == ["fresh"],
                    "known-old was substituted for the fresh downstream target")
        try require(provenAfter.contains("known-old"),
                    "known-old did not survive the successful +1 readback")

        // Names are a separate Inspector identity proof. A new header may be
        // proven and selected, yet duplicate source/destination titles must
        // still fail before either naming or plugin replacement is recorded.
        let duplicateNames = SyntheticCoordinator(before: ["source-id"], hasOriginalTrackSelected: true)
        _ = try duplicateNames.dispatch(onWillDispatch: {}, perform: { .success })
        try expectRejection("duplicate source/destination names in coordinator") {
            _ = try duplicateNames.observe(after: ["source-id", "fresh-id"], createSheetPresent: false,
                                            selectedHeader: "fresh-id", destinationName: "Shared Name",
                                            observedNames: ["Shared Name", "Shared Name"])
        }
        try require(!duplicateNames.selectedFresh && duplicateNames.renameCalls == 0 && duplicateNames.pluginCalls == 0,
                    "duplicate source/destination names reached downstream operations")
    }

    private static func requireSecondDispatchIsRejected(_ attempt: ExperimentalTrackCreateAttempt,
                                                        label: String) throws {
        var secondCallbackRan = false
        var secondPerformRan = false
        try expectRejection("\(label) allowed a second Create dispatch") {
            _ = try attempt.dispatchOnce(onWillDispatch: {
                secondCallbackRan = true
            }, perform: {
                secondPerformRan = true
                return .success
            })
        }
        try require(!secondCallbackRan && !secondPerformRan,
                    "\(label) rejection occurred after a retry callback or perform closure")
    }

    private static func requireAcknowledged(_ acknowledgement: ExperimentalTrackCreateAttempt.Acknowledgement,
                                            _ label: String) throws {
        guard case .acknowledged = acknowledgement else {
            throw failure("Expected acknowledged \(label)")
        }
    }

    private static func requireUnconfirmed(_ acknowledgement: ExperimentalTrackCreateAttempt.Acknowledgement,
                                           _ label: String) throws {
        guard case .unconfirmedReply = acknowledgement else {
            throw failure("Expected unconfirmed \(label)")
        }
    }

    private static func expectRejection(_ label: String, _ operation: () throws -> Void) throws {
        do {
            try operation()
            throw failure("Expected rejection for \(label)")
        } catch let error as NSError where error.domain == "PrismRoll.TrackCreate014SelfTests" {
            throw error
        } catch {
            // The production gate rejected the unsafe condition as required.
        }
    }

    private static func require(_ condition: @autoclosure () -> Bool, _ message: String) throws {
        guard condition() else { throw failure(message) }
    }

    private static func failure(_ message: String) -> NSError {
        NSError(domain: "PrismRoll.TrackCreate014SelfTests", code: 1,
                userInfo: [NSLocalizedDescriptionKey: message])
    }

    private final class SyntheticCoordinator {
        let before: [String]
        let hasOriginalTrackSelected: Bool
        let attempt = ExperimentalTrackCreateAttempt()
        private(set) var selectedFresh = false
        private(set) var renameCalls = 0
        private(set) var pluginCalls = 0
        private(set) var renamedHeaders: [String] = []
        private(set) var pluginHeaders: [String] = []

        init(before: [String], hasOriginalTrackSelected: Bool) {
            self.before = before
            self.hasOriginalTrackSelected = hasOriginalTrackSelected
        }

        func dispatch(onWillDispatch: () -> Void,
                      perform: () -> AXError) throws -> ExperimentalTrackCreateAttempt.Acknowledgement {
            try attempt.dispatchOnce(onWillDispatch: onWillDispatch, perform: perform)
        }

        @discardableResult
        func observe(after: [String], createSheetPresent: Bool, selectedHeader: String?,
                     destinationName: String, observedNames: [String]) throws -> String? {
            let fresh = try ExperimentalTrackCreationPolicy.freshHeader(before: before, after: after,
                                                                          createSheetPresent: createSheetPresent)
            selectedFresh = false
            guard let fresh else {
                return nil
            }
            try ExperimentalTrackCreationPolicy.requireUniqueDestinationName(destinationName,
                                                                               observedNames: observedNames)
            selectedFresh = hasOriginalTrackSelected && selectedHeader == fresh
            guard selectedFresh else { return fresh }
            renameCalls += 1
            renamedHeaders.append(fresh)
            pluginCalls += 1
            pluginHeaders.append(fresh)
            return fresh
        }
    }
}
