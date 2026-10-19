import Foundation

/// The only mutating adapter path. It remains unreachable in shipping because
/// `AXReceiverProfileApprovalPolicy.shipping` contains no approved fixtures.
final class ProfiledLogicAdapter: LogicTransactionAdapter {
    private struct ActiveSession {
        let profile: AXReceiverProfile
        let projectIdentity: String
        let beforeTracks: [AXReceiverTrackSnapshot]
        let token: String
        var identity: TrackIdentity?
    }

    private let driver: AXReceiverDriving
    private let approvals: AXReceiverProfileApprovalPolicy
    private let logicProfileProvider: () -> LogicProfile
    private var session: ActiveSession?
    private(set) var receiverStages: [ReceiverStage] = []

    init(driver: AXReceiverDriving = NativeAXReceiverDriver(),
         approvals: AXReceiverProfileApprovalPolicy = .shipping,
         logicProfileProvider: @escaping () -> LogicProfile = { LogicInspector().currentProfile() }) {
        self.driver = driver
        self.approvals = approvals
        self.logicProfileProvider = logicProfileProvider
    }

    /// Convenience factory for UI code. Calling this from the explicit Create
    /// button is safe today: the empty compiled shipping approval list fails
    /// before AX connects or mutates Logic.
    static func shipping() -> ProfiledLogicAdapter { ProfiledLogicAdapter() }

    func calibrationGate(for transfer: ValidatedTransfer) -> CalibrationGate {
        do {
            guard transfer.payload.exactTransferBlockers.isEmpty else {
                return .requiresCalibration("Legacy v1 exporter calibration requirements remain closed: \(transfer.payload.exactTransferBlockers.joined(separator: ", ")).")
            }
            guard !transfer.payload.sample.cutItself else {
                return .requiresCalibration("v1 cut-itself has no approved Quick Sampler mapping.")
            }
            let profile = try approvedQuickSamplerProfile()
            try requireCalibrationFields(requiredCalibrationFields(for: transfer), profile: profile)
            return .verifiedFixture(profile.fixtureIdentifier)
        } catch {
            return .requiresCalibration(error.localizedDescription)
        }
    }

    /// Called by a future typed v2 adapter after it has selected an approved
    /// profile. This is intentionally a capability check, not a claim that a
    /// control is available or that a legacy v1 calibration flag was proven.
    func requireCalibrationFields(_ fields: Set<ReceiverCalibrationField>) throws {
        let profile: AXReceiverProfile
        if let active = session {
            profile = active.profile
        } else {
            profile = try approvedQuickSamplerProfile()
        }
        try requireCalibrationFields(fields, profile: profile)
    }

    /// Schema-2 requirements map to the same reviewed profile capabilities.
    /// This overload deliberately performs no AX mutation and does not turn the
    /// returned v1-shaped carrier into evidence that legacy v1 was calibrated.
    func requireCalibrationFields(_ requirements: Set<QuickSamplerV2CalibrationRequirement>) throws {
        let fields = Set(requirements.map { requirement -> ReceiverCalibrationField in
            switch requirement {
            case .gainControlCalibration: return .gain
            case .panControlCalibration: return .pan
            case .rootKeyControlCalibration: return .rootKey
            case .originalImportCalibration: return .originalImport
            case .sampleModeControlCalibration: return .playbackMode
            case .outputPairControlCalibration: return .output
            case .cutItselfControlCalibration: return .cutItself
            }
        })
        try requireCalibrationFields(fields)
    }

    /// Selects the exact digest-approved native profile before a schema-2
    /// validation carrier can be admitted into the existing transaction.
    func prepareApprovedV2(_ plan: ValidatedTransferPlanV2) throws -> ValidatedTransfer {
        let profile = try approvedQuickSamplerProfile()
        try requireCalibrationFields(Set(plan.calibrationRequirements))
        guard !plan.plan.sample.cutItself, plan.plan.channelMix.prismRollOutputPair == 0,
              !plan.plan.channelMix.muted, !plan.plan.channelMix.solo else {
            throw TransferError.unsupported("This receiver profile implementation cannot yet apply cut-self, non-main routing, or mute/solo; no track was created.")
        }
        let approved = ApprovedQuickSamplerProfileV2(identifier: profile.fixtureIdentifier,
                                                     provenRequirements: Set(plan.calibrationRequirements))
        return try plan.validatedTransfer(afterApproving: approved)
    }

    func validate(_ transfer: ValidatedTransfer) throws {
        guard session == nil else {
            throw TransferError.requiresCalibration("A Logic receiver adapter instance may run only one transfer transaction.")
        }
        guard transfer.payload.exactTransferBlockers.isEmpty else {
            throw TransferError.requiresCalibration("Legacy v1 exporter calibration requirements remain closed: \(transfer.payload.exactTransferBlockers.joined(separator: ", ")).")
        }
        guard !transfer.payload.sample.cutItself else {
            throw TransferError.unsupported("v1 cut-itself is not exposed by an approved Quick Sampler mapping.")
        }
        guard UUID.validated(transfer.payload.token) != nil else {
            throw TransferError.invalidManifest("Receiver requires the validator's opaque UUID token.")
        }

        let profile: AXReceiverProfile
        do {
            profile = try approvedQuickSamplerProfile()
            try requireCalibrationFields(requiredCalibrationFields(for: transfer), profile: profile)
            guard driver.isAccessibilityTrusted() else { throw AXReceiverDriverFailure.accessibilityDenied }
            try driver.connect(to: logicProfileProvider())
            receiverStages.append(.preflight)
            try driver.waitFor(profile.commonActions.projectIdentity, timing: profile.timing)
            let projectIdentity = try driver.readString(profile.commonActions.projectIdentity,
                                                         attribute: profile.commonActions.projectIdentityAttribute)
            try driver.requireReadback(profile.commonActions.transportStopped)
            for safeState in profile.commonActions.requiredSafeState {
                try driver.requireReadback(safeState)
            }
            let before = try driver.tracks(profile.commonActions.trackInventory)
            guard !before.contains(where: { containsToken($0.displayName, token: transfer.payload.token) }) else {
                throw TransferError.wrongTrackToken("A Logic track already contains this transfer token; receiver refuses to choose or overwrite it.")
            }
            session = ActiveSession(profile: profile, projectIdentity: projectIdentity,
                                    beforeTracks: before, token: transfer.payload.token, identity: nil)
        } catch let error as TransferError {
            throw error
        } catch {
            throw TransferError.requiresCalibration("Profile-gated Logic preflight stopped before Create: \(error.localizedDescription)")
        }
    }

    func createUniqueNewTrack(token: String, channelName: String) throws -> TrackIdentity {
        var active = try requireSession(token: token)
        let profile = active.profile
        receiverStages.append(.createTrack)
        try assertProjectAndExistingTracksUnmodified(active)

        do {
            try driver.perform(profile.commonActions.createTrack.openNewTrackDialog, action: .press)
            try driver.waitFor(profile.commonActions.createTrack.softwareInstrumentChoice, timing: profile.timing)
            try driver.perform(profile.commonActions.createTrack.softwareInstrumentChoice, action: .press)
            try driver.setNumber(profile.commonActions.createTrack.trackCount, value: 1)
            let immediatelyBeforeCreate = try driver.tracks(profile.commonActions.trackInventory)
            guard sameTrackSet(immediatelyBeforeCreate, active.beforeTracks) else {
                throw TransferError.wrongTrackToken("Track inventory changed before Create; receiver will not infer a destination.")
            }
            try driver.perform(profile.commonActions.createTrack.create, action: .press)
            try driver.waitFor(profile.commonActions.trackInventory.container, timing: profile.timing)

            let afterCreate = try driver.tracks(profile.commonActions.trackInventory)
            guard afterCreate.count == active.beforeTracks.count + 1,
                  preservesExistingTracks(afterCreate, baseline: active.beforeTracks) else {
                throw TransferError.wrongTrackToken("Create did not produce exactly one additional track while preserving all pre-existing track identities.")
            }
            let selected = afterCreate.filter { $0.isSelected }
            guard selected.count == 1, let freshSelected = selected.first,
                  !active.beforeTracks.contains(where: { trackIdentity($0) == trackIdentity(freshSelected) }),
                  !containsToken(freshSelected.displayName, token: token) else {
                throw TransferError.wrongTrackToken("Logic did not select one demonstrably fresh new track; receiver will not rename an existing track.")
            }

            let displayName = makeDisplayName(token: token, channelName: channelName)
            try driver.renameSelectedTrack(profile.commonActions.trackInventory,
                                           expectedOldName: freshSelected.displayName,
                                           newName: displayName)
            let renamed = try driver.tracks(profile.commonActions.trackInventory)
            guard renamed.count == active.beforeTracks.count + 1,
                  preservesExistingTracks(renamed, baseline: active.beforeTracks) else {
                throw TransferError.wrongTrackToken("Track inventory changed while naming the fresh track; receiver stopped without touching any earlier track.")
            }
            let tokenTracks = renamed.filter { $0.displayName == displayName }
            guard tokenTracks.count == 1, tokenTracks[0].isSelected else {
                throw TransferError.wrongTrackToken("Fresh track name/token read-back is missing, ambiguous, or not selected.")
            }
            let identity = TrackIdentity(token: token, displayName: displayName)
            active.identity = identity
            session = active
            return identity
        } catch let error as TransferError {
            throw error
        } catch {
            throw TransferError.requiresCalibration("Create-new-track AX stage stopped: \(error.localizedDescription)")
        }
    }

    func proveIdentity(_ identity: TrackIdentity, token: String) throws {
        _ = try proveFreshToken(identity, token: token)
    }

    func loadSample(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws {
        let active = try proveFreshToken(identity, token: transfer.payload.token)
        let quickSampler = try requireQuickSampler(active.profile)
        receiverStages.append(.loadQuickSampler)
        let sample = try verifiedAsset(transfer.sampleURL, expectedBasename: quickSampler.sampleImport.requiredBasename,
                                       bundleRoot: transfer.bundleRoot)
        do {
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.perform(quickSampler.selectQuickSampler, action: .press)
            try driver.requireReadback(quickSampler.instrumentReadback)
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.perform(quickSampler.sampleImport.openPanel, action: .press)
            try driver.waitFor(quickSampler.sampleImport.pathField.selector, timing: active.profile.timing)
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.setString(quickSampler.sampleImport.pathField, value: sample.path)
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.perform(quickSampler.sampleImport.confirm, action: .press)
            try driver.waitFor(quickSampler.loadedSampleAttribute, timing: active.profile.timing)
            let loaded = try driver.readString(quickSampler.loadedSampleAttribute,
                                               attribute: quickSampler.loadedSampleReadbackAttribute)
            guard loaded == sample.lastPathComponent else {
                throw TransferError.requiresCalibration("Quick Sampler sample read-back did not equal the hash-validated copied asset basename.")
            }
        } catch let error as TransferError {
            throw error
        } catch {
            throw TransferError.requiresCalibration("Quick Sampler sample-load stage stopped: \(error.localizedDescription)")
        }
    }

    func mapRootAndMode(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws {
        let active = try proveFreshToken(identity, token: transfer.payload.token)
        let quickSampler = try requireQuickSampler(active.profile)
        receiverStages.append(.mapCalibratedControls)
        guard let modeValue = quickSampler.playbackModeValues[transfer.payload.sample.playbackMode.rawValue] else {
            throw TransferError.unsupported("The approved Quick Sampler profile has no calibrated mapping for \(transfer.payload.sample.playbackMode.rawValue) mode.")
        }
        do {
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.setNumber(quickSampler.rootKey, value: Double(transfer.payload.sample.rootKey))
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.setString(quickSampler.playbackMode, value: modeValue)
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.setNumber(quickSampler.gain, value: transfer.payload.sample.gain)
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.setNumber(quickSampler.pan, value: transfer.payload.sample.pan)
        } catch let error as TransferError {
            throw error
        } catch {
            throw TransferError.requiresCalibration("Quick Sampler calibrated-control read-back stopped: \(error.localizedDescription)")
        }
    }

    func importMIDI(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws {
        let active = try proveFreshToken(identity, token: transfer.payload.token)
        receiverStages.append(.importMIDI)
        let midi = try verifiedAsset(transfer.midiURL, expectedBasename: active.profile.commonActions.midiImport.requiredBasename,
                                     bundleRoot: transfer.bundleRoot)
        do {
            let action = active.profile.commonActions.midiImport
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.perform(action.openPanel, action: .press)
            try driver.waitFor(action.pathField.selector, timing: active.profile.timing)
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.setString(action.pathField, value: midi.path)
            _ = try proveFreshToken(identity, token: transfer.payload.token)
            try driver.perform(action.confirm, action: .press)
        } catch let error as TransferError {
            throw error
        } catch {
            throw TransferError.requiresCalibration("Profiled MIDI-import stage stopped: \(error.localizedDescription)")
        }
    }

    func verify(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws {
        let active = try proveFreshToken(identity, token: transfer.payload.token)
        receiverStages.append(.verifyRegion)
        do {
            let verification = active.profile.commonActions.midiRegionVerification
            let expectedMIDI = try verifiedAsset(transfer.midiURL,
                                                 expectedBasename: active.profile.commonActions.midiImport.requiredBasename,
                                                 bundleRoot: transfer.bundleRoot)
            let matching = try driver.regions(verification).filter {
                $0.owningTrackToken == identity.token &&
                    $0.noteCount == Int64(transfer.midiSummary.noteCount) &&
                    sameLocalPath($0.sourcePath, expectedMIDI) &&
                    $0.position == verification.expectedPosition
            }
            guard matching.count == 1 else {
                throw TransferError.requiresCalibration("MIDI verification did not find exactly one token-associated region with the profiled note count, source path, and playhead position.")
            }
        } catch let error as TransferError {
            throw error
        } catch {
            throw TransferError.requiresCalibration("Profiled MIDI-region verification stopped: \(error.localizedDescription)")
        }
    }

    func receipt(_ transfer: ValidatedTransfer, identity: TrackIdentity) throws -> TransferReceipt {
        _ = try proveFreshToken(identity, token: transfer.payload.token)
        receiverStages.append(.receipt)
        return TransferReceipt(token: identity.token, channelName: transfer.payload.channel.name,
                               noteCount: transfer.midiSummary.noteCount,
                               summary: "Profiled Quick Sampler receiver verified the token-associated sample and MIDI region. No automatic cleanup, save, close, or existing-track mutation is available.")
    }

    private func approvedQuickSamplerProfile() throws -> AXReceiverProfile {
        try approvals.approvedProfile(for: logicProfileProvider(), capability: .quickSampler)
    }

    private func requiredCalibrationFields(for transfer: ValidatedTransfer) -> Set<ReceiverCalibrationField> {
        var fields: Set<ReceiverCalibrationField> = [.originalImport, .rootKey, .playbackMode, .gain, .pan, .midiPlacement]
        if transfer.payload.sample.cutItself { fields.insert(.cutItself) }
        return fields
    }

    private func requireCalibrationFields(_ fields: Set<ReceiverCalibrationField>, profile: AXReceiverProfile) throws {
        let missing = fields.subtracting(Set(profile.calibrationCapabilities))
        guard missing.isEmpty else {
            let names = missing.map(\.rawValue).sorted().joined(separator: ", ")
            throw TransferError.requiresCalibration("Approved fixture lacks required calibrated mappings: \(names).")
        }
    }

    private func requireQuickSampler(_ profile: AXReceiverProfile) throws -> AXQuickSamplerActions {
        guard profile.supports(.quickSampler), let quickSampler = profile.quickSampler else {
            throw TransferError.requiresCalibration("The approved fixture does not expose a calibrated Quick Sampler route.")
        }
        return quickSampler
    }

    private func requireSession(token: String) throws -> ActiveSession {
        guard let active = session else {
            throw TransferError.requiresCalibration("Profiled receiver has not completed a no-mutation preflight.")
        }
        guard active.token == token else {
            throw TransferError.wrongTrackToken("Transaction token differs from the token captured during no-mutation preflight.")
        }
        return active
    }

    private func proveFreshToken(_ identity: TrackIdentity, token: String) throws -> ActiveSession {
        var active = try requireSession(token: token)
        receiverStages.append(.proveFreshTrack)
        guard identity.token == token, active.identity == identity else {
            throw TransferError.wrongTrackToken("Caller identity does not equal the newly minted receiver identity.")
        }
        try assertProjectAndExistingTracksUnmodified(active)
        let tracks: [AXReceiverTrackSnapshot]
        do { tracks = try driver.tracks(active.profile.commonActions.trackInventory) }
        catch { throw TransferError.requiresCalibration("Could not re-enumerate token track before the next stage: \(error.localizedDescription)") }
        guard tracks.count == active.beforeTracks.count + 1,
              preservesExistingTracks(tracks, baseline: active.beforeTracks) else {
            throw TransferError.wrongTrackToken("Track count or existing-track identities changed; receiver will not select a fallback destination.")
        }
        let exact = tracks.filter { $0.displayName == identity.displayName }
        let selected = tracks.filter { $0.isSelected }
        guard exact.count == 1, exact[0].isSelected, selected.count == 1,
              selected[0].displayName == identity.displayName,
              containsToken(identity.displayName, token: token) else {
            throw TransferError.wrongTrackToken("Exact token track selection/read-back proof failed; no later Logic action is permitted.")
        }
        // Keep the stored identity immutable even though the session is a var.
        active.identity = identity
        session = active
        return active
    }

    private func assertProjectAndExistingTracksUnmodified(_ active: ActiveSession) throws {
        let currentProject = try driver.readString(active.profile.commonActions.projectIdentity,
                                                   attribute: active.profile.commonActions.projectIdentityAttribute)
        guard currentProject == active.projectIdentity else {
            throw TransferError.requiresCalibration("Logic project identity changed during this receiver transaction; stopping without cleanup.")
        }
        let currentTracks = try driver.tracks(active.profile.commonActions.trackInventory)
        guard sameTrackSet(currentTracks, active.beforeTracks) ||
              (currentTracks.count == active.beforeTracks.count + 1 && preservesExistingTracks(currentTracks, baseline: active.beforeTracks)) else {
            throw TransferError.wrongTrackToken("Existing Logic track inventory changed; receiver refuses to continue.")
        }
    }

    private func verifiedAsset(_ url: URL, expectedBasename: String, bundleRoot: URL) throws -> URL {
        let resolvedRoot = bundleRoot.resolvingSymlinksInPath().standardizedFileURL
        let resolved = url.resolvingSymlinksInPath().standardizedFileURL
        let prefix = resolvedRoot.path.hasSuffix("/") ? resolvedRoot.path : resolvedRoot.path + "/"
        guard resolved.path.hasPrefix(prefix), resolved.lastPathComponent == expectedBasename,
              FileManager.default.fileExists(atPath: resolved.path) else {
            throw TransferError.unsafePath("Receiver refused a file-panel path outside the validated copied bundle asset.")
        }
        return resolved
    }

    private func makeDisplayName(token: String, channelName: String) -> String {
        let cleaned = channelName.unicodeScalars.map { CharacterSet.controlCharacters.contains($0) ? " " : String($0) }.joined()
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return "PRISM-\(token) • \(String(cleaned.prefix(180)))"
    }

    private func containsToken(_ value: String, token: String) -> Bool {
        value.range(of: token, options: [.caseInsensitive, .literal]) != nil
    }

    private func trackIdentity(_ track: AXReceiverTrackSnapshot) -> String {
        track.stableIdentifier ?? track.displayName
    }

    private func sameTrackSet(_ lhs: [AXReceiverTrackSnapshot], _ rhs: [AXReceiverTrackSnapshot]) -> Bool {
        lhs.count == rhs.count && preservesExistingTracks(lhs, baseline: rhs) && preservesExistingTracks(rhs, baseline: lhs)
    }

    private func preservesExistingTracks(_ current: [AXReceiverTrackSnapshot], baseline: [AXReceiverTrackSnapshot]) -> Bool {
        var remaining = current.map(trackIdentity)
        for original in baseline.map(trackIdentity) {
            guard let index = remaining.firstIndex(of: original) else { return false }
            remaining.remove(at: index)
        }
        return true
    }

    private func sameLocalPath(_ observed: String, _ expected: URL) -> Bool {
        let url: URL
        if observed.hasPrefix("file:") {
            guard let parsed = URL(string: observed), parsed.isFileURL else { return false }
            url = parsed
        } else {
            url = URL(fileURLWithPath: observed)
        }
        return url.resolvingSymlinksInPath().standardizedFileURL == expected.resolvingSymlinksInPath().standardizedFileURL
    }
}
