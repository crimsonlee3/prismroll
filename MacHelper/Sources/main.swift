import Foundation
import AppKit
import ApplicationServices
import Darwin

private final class AppDelegate: NSObject, NSApplicationDelegate {
    private var window: NSWindow!
    private var previewLabel: NSTextField!
    private var statusView: NSTextView!
    private var warningView: NSTextView!
    private var saveDiagnosticButton: NSButton!
    private var diagnosticAcknowledgement: NSButton!
    private var loadedTransfer: ValidatedTransfer?
    private var loadedPlanV2: ValidatedTransferPlanV2?
    private var createTrackButton: NSButton!
    private var dragView: TransferDragView!
    private var sharedDragPayload: TransferDragPayload?
    private var experimentalButton: NSButton!
    private var experimentalAcknowledgement: NSButton!
    private var experimentalRunning = false
    private let experimentalReceiver = ExperimentalQuickSamplerReceiver()
    private var diagnostic: LogicDiagnostic?

    func applicationDidFinishLaunching(_ notification: Notification) {
        buildWindow()
        if let path = CommandLine.arguments.dropFirst().drop(while: { $0 != "--bundle" }).dropFirst().first {
            loadBundle(URL(fileURLWithPath: path))
        }
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        guard let url = urls.first else { return }
        loadBundle(url)
        window.makeKeyAndOrderFront(nil)
        application.activate(ignoringOtherApps: true)
    }

    func application(_ sender: NSApplication, openFile filename: String) -> Bool {
        loadBundle(URL(fileURLWithPath: filename))
        return loadedTransfer != nil || loadedPlanV2 != nil
    }

    private func buildWindow() {
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 800, height: 840),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable],
                          backing: .buffered, defer: false)
        window.title = "PrismRoll Logic Transfer"
        window.minSize = NSSize(width: 660, height: 650)
        window.center()
        window.appearance = NSAppearance(named: .darkAqua)

        let container = NSStackView()
        container.orientation = .vertical
        container.alignment = .leading
        container.spacing = 12
        container.translatesAutoresizingMaskIntoConstraints = false
        container.edgeInsets = NSEdgeInsets(top: 22, left: 24, bottom: 22, right: 24)
        let rootView = NSView()
        rootView.translatesAutoresizingMaskIntoConstraints = false
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.documentView = rootView
        window.contentView = scroll
        rootView.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor).isActive = true
        rootView.addSubview(container)

        let heading = NSTextField(labelWithString: "PrismRoll Logic Transfer")
        heading.font = NSFont.systemFont(ofSize: 24, weight: .semibold)
        container.addArrangedSubview(heading)
        let subheading = NSTextField(wrappingLabelWithString: "One validated sample + MIDI package, two routes: guided file drags and an explicit experimental automatic receiver. Automatic transfer is unverified in real Logic and must be tried only in an Untitled blank test project.")
        subheading.textColor = .secondaryLabelColor
        subheading.maximumNumberOfLines = 3
        container.addArrangedSubview(subheading)

        let sourceTitle = NSTextField(labelWithString: "Loaded transfer")
        sourceTitle.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        container.addArrangedSubview(sourceTitle)
        previewLabel = NSTextField(wrappingLabelWithString: "No bundle loaded. Open a local manifest.json or transfer directory.")
        previewLabel.textColor = .secondaryLabelColor
        container.addArrangedSubview(previewLabel)

        let buttons = NSStackView()
        buttons.orientation = .horizontal
        buttons.spacing = 8
        buttons.distribution = .fillProportionally
        buttons.addArrangedSubview(button(title: "Open transfer bundle", action: #selector(openBundle(_:))))
        buttons.addArrangedSubview(button(title: "Check transfer", action: #selector(checkTransfer(_:))))
        buttons.addArrangedSubview(button(title: "Allow Accessibility", action: #selector(requestAccessibility(_:))))
        buttons.addArrangedSubview(button(title: "Inspect Logic", action: #selector(inspectLogic(_:))))
        container.addArrangedSubview(buttons)

        createTrackButton = button(title: "Create matching Quick Sampler + MIDI track", action: #selector(createMatchingTrack(_:)))
        createTrackButton.isEnabled = false
        createTrackButton.toolTip = "Requires a compiled, digest-approved profile for this exact Logic/macOS/language build."
        container.addArrangedSubview(createTrackButton)
        experimentalAcknowledgement = NSButton(checkboxWithTitle: "Enable experimental automatic transfer — Untitled blank test project only", target: self, action: #selector(experimentalPermissionChanged(_:)))
        experimentalAcknowledgement.state = .off
        container.addArrangedSubview(experimentalAcknowledgement)
        experimentalButton = button(title: "Experimental: create Quick Sampler + MIDI automatically", action: #selector(runExperimentalTransfer(_:)))
        experimentalButton.isEnabled = false
        experimentalButton.toolTip = "Executes native Logic UI operations and both file drags; stops at any missing or unverified stage. No automatic save, deletion or project closure."
        container.addArrangedSubview(experimentalButton)


        let dragGuideTitle = NSTextField(labelWithString: "Guided fallback — same sample and MIDI")
        dragGuideTitle.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        container.addArrangedSubview(dragGuideTitle)
        let dragGuide = NSTextField(wrappingLabelWithString: "Apple-supported manual path: drag the sample onto the HEADER of a blank Logic track (left of the timeline), then choose Quick Sampler → Original. Drag the MIDI onto that same created track. This is a two-stage user test, not a one-gesture track-matching transfer.")
        dragGuide.maximumNumberOfLines = 4
        dragGuide.textColor = .secondaryLabelColor
        container.addArrangedSubview(dragGuide)

        dragView = TransferDragView()
        dragView.onStatus = { [weak self] message in self?.statusView.string = message }
        container.addArrangedSubview(dragView)

        let warningsTitle = NSTextField(labelWithString: "Permissions and transfer safety")
        warningsTitle.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        container.addArrangedSubview(warningsTitle)
        warningView = textView(height: 74)
        warningView.string = "Guided drags need no Accessibility permission. Inspect Logic remains read-only. The opt-in automatic action uses Accessibility, bounded native mouse/file-drag events and local window-only visual checks; it requires Screen Recording for those checks. No automatic project save, deletion, closure or network upload."
        container.addArrangedSubview(warningView)

        let statusTitle = NSTextField(labelWithString: "Shared transfer status")
        statusTitle.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        container.addArrangedSubview(statusTitle)
        statusView = textView(height: 145)
        statusView.string = "Load a bundle to prepare the shared files. Guided tiles use actual user drags. The opt-in experimental action attempts both drags and matching-track setup automatically in a blank test project. Inspect Logic remains read-only."
        container.addArrangedSubview(statusView)

        diagnosticAcknowledgement = NSButton(checkboxWithTitle: "I understand a diagnostic can contain visible Logic track or project names.", target: self, action: #selector(diagnosticAcknowledgementChanged(_:)))
        diagnosticAcknowledgement.state = .off
        container.addArrangedSubview(diagnosticAcknowledgement)
        saveDiagnosticButton = button(title: "Save diagnostic…", action: #selector(saveDiagnostic(_:)))
        saveDiagnosticButton.isEnabled = false
        container.addArrangedSubview(saveDiagnosticButton)

        NSLayoutConstraint.activate([
            container.leadingAnchor.constraint(equalTo: rootView.leadingAnchor),
            container.trailingAnchor.constraint(equalTo: rootView.trailingAnchor),
            container.topAnchor.constraint(equalTo: rootView.topAnchor),
            container.bottomAnchor.constraint(equalTo: rootView.bottomAnchor),
            subheading.widthAnchor.constraint(equalTo: container.widthAnchor),
            previewLabel.widthAnchor.constraint(equalTo: container.widthAnchor),
            dragGuide.widthAnchor.constraint(equalTo: container.widthAnchor),
            dragView.widthAnchor.constraint(equalTo: container.widthAnchor),
            warningView.widthAnchor.constraint(equalTo: container.widthAnchor),
            statusView.widthAnchor.constraint(equalTo: container.widthAnchor)
        ])
        window.makeKeyAndOrderFront(nil)
    }

    private func button(title: String, action: Selector?) -> NSButton {
        let result = NSButton(title: title, target: self, action: action)
        result.bezelStyle = .rounded
        return result
    }

    private func textView(height: CGFloat) -> NSTextView {
        let view = NSTextView()
        view.isEditable = false
        view.isSelectable = true
        view.drawsBackground = true
        view.backgroundColor = NSColor.controlBackgroundColor
        view.font = NSFont.monospacedSystemFont(ofSize: 11, weight: .regular)
        view.textContainerInset = NSSize(width: 7, height: 7)
        view.isHorizontallyResizable = false
        view.isVerticallyResizable = true
        view.heightAnchor.constraint(equalToConstant: height).isActive = true
        return view
    }

    @objc private func openBundle(_ sender: Any?) {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = false
        panel.message = "Choose a PrismRoll transfer directory or manifest.json"
        panel.beginSheetModal(for: window) { [weak self] response in
            if response == .OK, let url = panel.url { self?.loadBundle(url) }
        }
    }

    private func loadBundle(_ url: URL) {
        if experimentalRunning { statusView.string = "Wait for the active automatic transfer before replacing the payload."; return }
        sharedDragPayload = nil
        loadedPlanV2 = nil
        loadedTransfer = nil
        createTrackButton.isEnabled = false
        dragView.clear(reason: "Load and strictly validate a local transfer bundle to enable native file drags.")
        do {
            if let header = try? QuickSamplerTransferPlanV2.quickReadHeader(at: url), header.schemaVersion == 2 {
                let plan = try QuickSamplerPlanValidatorV2().load(directoryOrManifest: url)
                loadedPlanV2 = plan
                let dragStage = prepareDragTiles(for: plan)
                refreshExperimentalButton()
                previewLabel.stringValue = "Source: \(plan.plan.channel.name) • schema 2\nCopied PCM + \(plan.midiSummary.noteCount) sounding-pitch MIDI notes • root \(plan.plan.sample.rootKey) • \(displayMode(plan.plan.sample.playbackMode)). Source pitch is baked once."
                let gate = plan.preflight(afterApproving: nil)
                warningView.string = dragSafetyWarning(warnings: plan.plan.warnings + gate.blockers,
                                                       unsupportedFeatures: plan.unsupportedFeatures)
                statusView.string = "Validated V2 sample + MIDI plan locally; no Logic track has been changed. \(dragStage)\n\(manualDragStage(rootKey: plan.plan.sample.rootKey, mode: plan.plan.sample.playbackMode))"
                return
            }
            let transfer = try BundleValidator().load(directoryOrManifest: url)
            loadedTransfer = transfer
            let p = transfer.payload
            let dragStage = prepareDragTiles(for: transfer)
            refreshExperimentalButton()
            previewLabel.stringValue = "Source: \(p.channel.name) (\(p.channel.id)) • schema 1\nSample: \(transfer.sampleURL.lastPathComponent), \(String(format: "%.3f", transfer.sampleDuration)) sec PCM WAV • root \(p.sample.rootKey) • \(displayMode(p.sample.playbackMode))\nMIDI: \(transfer.midiSummary.noteCount) notes • \(p.pattern.lengthBeats) beats • at playhead"
            warningView.string = dragSafetyWarning(warnings: p.warnings + p.mappingRequirements,
                                                   unsupportedFeatures: p.unsupportedFeatures)
            statusView.string = "Bundle validated locally. \(dragStage)\n\(manualDragStage(rootKey: p.sample.rootKey, mode: p.sample.playbackMode))\nClick “Check transfer” for the planned, non-mutating Logic receiver preflight."
        } catch {
            loadedTransfer = nil
            loadedPlanV2 = nil
            sharedDragPayload = nil
            refreshExperimentalButton()
            dragView.clear(reason: "Disabled because the selected bundle was rejected.")
            previewLabel.stringValue = "No valid transfer loaded."
            statusView.string = "Bundle rejected: \(error.localizedDescription)"
        }
    }

    private func prepareDragTiles(for transfer: ValidatedTransfer) -> String {
        do {
            let dragPayload = try TransferDragPayload.materialize(from: transfer)
            sharedDragPayload = dragPayload
            dragView.configure(with: dragPayload)
            return dragPayload.isDragEnabled
                ? "Persistent Application Support copies are ready for the two native user drags."
                : "Persistent copies were revalidated, but both drag tiles are disabled: \(dragPayload.dragDisabledReason)."
        } catch {
            dragView.clear(reason: "Persistent drag copy could not be prepared.")
            return "Native drag tiles remain disabled because the persistent Application Support copy could not be revalidated: \(error.localizedDescription)"
        }
    }

    private func prepareDragTiles(for plan: ValidatedTransferPlanV2) -> String {
        do {
            let dragPayload = try TransferDragPayload.materialize(from: plan)
            sharedDragPayload = dragPayload
            dragView.configure(with: dragPayload)
            return dragPayload.isDragEnabled
                ? "Persistent Application Support copies are ready for the two native user drags."
                : "Persistent copies were revalidated, but both drag tiles are disabled: \(dragPayload.dragDisabledReason)."
        } catch {
            dragView.clear(reason: "Persistent drag copy could not be prepared.")
            return "Native drag tiles remain disabled because the persistent Application Support copy could not be revalidated: \(error.localizedDescription)"
        }
    }

    private func displayMode(_ mode: QuickSamplerMode) -> String {
        switch mode {
        case .oneShot: return "One Shot"
        case .gated: return "Gated"
        }
    }

    private func dragSafetyWarning(warnings: [String], unsupportedFeatures: [String]) -> String {
        var lines: [String] = []
        if unsupportedFeatures.isEmpty {
            lines.append("No unsupported exporter features: the basic manual file-drag baseline is available after the persistent copy passes validation. This does not approve or enable the profile-gated Create action.")
        } else {
            lines.append("Native file-drag baseline is disabled; unsupported source features are not silently approximated: \(unsupportedFeatures.joined(separator: ", ")).")
        }
        if !warnings.isEmpty {
            lines.append(contentsOf: warnings.map { "Exporter/preflight note: \($0)" })
        }
        lines.append("Guided file drags are user-operated and need no Accessibility permission. Inspect Logic remains read-only. The separate opt-in automatic action uses AX controls, native file drags and local visual readback; missing controls stop the transfer.")
        return lines.joined(separator: "\n")
    }

    private func manualDragStage(rootKey: Int, mode: QuickSamplerMode) -> String {
        return "Manual stage 1: drop the sample on a blank track HEADER left of the Logic timeline, then choose Quick Sampler → Original if Logic presents a different default. Manual stage 2: drop MIDI on that same created track. Manually choose/verify root key \(rootKey) and \(displayMode(mode)); this helper does not mutate root or mode controls."
    }

    @objc private func checkTransfer(_ sender: Any?) {
        createTrackButton.isEnabled = false
        let adapter = ProfiledLogicAdapter.shipping()
        if let plan = loadedPlanV2 {
            do {
                let approved = try adapter.prepareApprovedV2(plan)
                switch adapter.calibrationGate(for: approved) {
                case .verifiedFixture(let name):
                    createTrackButton.isEnabled = true
                    statusView.string = "Profile approved: \(name). Create will add one new matching Quick Sampler track and MIDI; existing tracks are never overwritten."
                case .requiresCalibration(let reason): statusView.string = "Receiver not enabled: \(reason). Use Inspect Logic to capture the missing fixture."
                }
            } catch { statusView.string = "Receiver not enabled: \(error.localizedDescription). Validation is not track creation. Use Inspect Logic for calibration." }
            return
        }
        guard let transfer = loadedTransfer else {
            statusView.string = "Open a valid local transfer bundle first."
            return
        }
        let transaction = TransferTransaction(adapter: adapter)
        statusView.string = TransferPreflightReport(transfer, gate: transaction.preflight(transfer)).text
    }

    @objc private func createMatchingTrack(_ sender: Any?) {
        guard createTrackButton.isEnabled else { return }
        createTrackButton.isEnabled = false
        do {
            let adapter = ProfiledLogicAdapter.shipping()
            let transfer: ValidatedTransfer
            if let plan = loadedPlanV2 { transfer = try adapter.prepareApprovedV2(plan) }
            else if let legacy = loadedTransfer { transfer = legacy }
            else { return }
            let transaction = TransferTransaction(adapter: adapter)
            let receipt = try transaction.run(transfer)
            statusView.string = receipt.summary + "\nToken: " + receipt.token
        } catch {
            statusView.string = "Transfer stopped: \(error.localizedDescription). No automatic save or deletion was performed; inspect any partial new token track manually."
        }
    }

    private func refreshExperimentalButton() {
        experimentalButton.isEnabled = !experimentalRunning && loadedPlanV2 != nil
            && sharedDragPayload?.isDragEnabled == true && experimentalAcknowledgement.state == .on
    }
    @objc private func experimentalPermissionChanged(_ sender: Any?) { refreshExperimentalButton() }
    @objc private func runExperimentalTransfer(_ sender: Any?) {
        guard !experimentalRunning, experimentalAcknowledgement.state == .on,
              let plan = loadedPlanV2, let payload = sharedDragPayload, payload.isDragEnabled else { return }
        experimentalRunning = true; refreshExperimentalButton()
        dragView.clear(reason: "The same payload is being used by the automatic receiver. Guided drags return when it finishes.")
        statusView.string = "Running experimental automatic transfer in an Untitled blank Logic project. Leave the mouse and keyboard idle; missing controls stop the process. Partial new tracks are left for inspection, never deleted automatically."
        experimentalReceiver.run(plan: plan, payload: payload, presenting: window) { [weak self] result in
            guard let self else { return }
            self.experimentalRunning = false
            self.dragView.configure(with: payload)
            self.refreshExperimentalButton()
            switch result {
            case .success(let outcome):
                self.statusView.string = "Automatic receiver state: \(outcome.state.rawValue)\nStages: \(outcome.completedStages.joined(separator: " → "))\n\(outcome.diagnostics.joined(separator: "\n"))\nA drag acceptance is not proof of MIDI contents, pitch or audio. Check the actual new track before calling this a successful transfer."
            case .failure(let error):
                if let failure = error as? ExperimentalTransferFailure {
                    self.statusView.string = "Stopped: \(failure.message)\nState: \(failure.result.state.rawValue)\nStages: \(failure.result.completedStages.joined(separator: " → "))\n\(failure.result.diagnostics.joined(separator: "\n"))\nAny partial new track was left for inspection; no existing track was substituted or deleted. Guided dragging remains available for this same payload."
                } else { self.statusView.string = "Automatic transfer stopped: \(error.localizedDescription)" }
            }
        }
    }

    @objc private func requestAccessibility(_ sender: Any?) {
        let trusted = LogicInspector.accessibilityIsTrusted(requestPrompt: true)
        statusView.string = trusted
            ? "Accessibility is enabled for this helper. Inspect Logic uses it read-only; the explicit experimental automatic action uses it to control the new test track."
            : "macOS will show (or has shown) the Accessibility settings prompt. This helper’s local macOS Accessibility permission is distinct from any Manus remote-session permission. A signed app update or ad-hoc development build can require approval again. Return here and press Inspect Logic after enabling PrismRoll Logic Transfer."
    }

    @objc private func inspectLogic(_ sender: Any?) {
        do {
            diagnostic = try LogicInspector().inspectLogicReadOnly()
            if let diagnostic = diagnostic {
                statusView.string = "Read-only inspection captured \(diagnostic.nodes.count) AX nodes from \(diagnostic.profile.appName) \(diagnostic.profile.appVersion ?? "unknown version"). No AX actions or setters were called. Review the name warning before saving a local diagnostic."
            }
            refreshSaveButton()
        } catch {
            statusView.string = "Inspection did not run: \(error.localizedDescription) The local helper permission is distinct from Manus remote-session permission."
        }
    }

    @objc private func diagnosticAcknowledgementChanged(_ sender: Any?) { refreshSaveButton() }

    private func refreshSaveButton() {
        saveDiagnosticButton.isEnabled = diagnostic != nil && diagnosticAcknowledgement.state == .on
    }

    @objc private func saveDiagnostic(_ sender: Any?) {
        guard let diagnostic = diagnostic, diagnosticAcknowledgement.state == .on else { return }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "PrismRoll-Logic-AX-Diagnostic.json"
        panel.allowedFileTypes = ["json"]
        panel.beginSheetModal(for: window) { [weak self] response in
            guard response == .OK, let url = panel.url else { return }
            do {
                let encoder = JSONEncoder()
                encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
                try encoder.encode(diagnostic).write(to: url, options: .atomic)
                self?.statusView.string = "Diagnostic saved locally to \(url.lastPathComponent). It was not uploaded or sent anywhere."
            } catch {
                self?.statusView.string = "Could not save diagnostic: \(error.localizedDescription)"
            }
        }
    }
}

private func runHeadlessArguments() -> Bool {
    let arguments = Array(CommandLine.arguments.dropFirst())
    if arguments == ["--drag-payload-self-test"] {
        do {
            try TransferDragPayload.runStaticPayloadSelfTest()
            try ExperimentalQuickSamplerReceiver.runStaticSelfTests()
            print("DRAG PAYLOAD SELF-TEST PASS: static durable path and mode payload validation")
            Darwin.exit(0)
        } catch {
            fputs("DRAG PAYLOAD SELF-TEST FAIL: \(error.localizedDescription)\n", stderr)
            Darwin.exit(1)
        }
    }
    if arguments == ["--self-test"] {
        do {
            try TransferDragPayload.runStaticPayloadSelfTest()
            try QuickSamplerVisualControls.runStaticSelfTests()
        } catch {
            fputs("DRAG PAYLOAD SELF-TEST FAIL: \(error.localizedDescription)\n", stderr)
            Darwin.exit(1)
        }
        Darwin.exit(SelfTestRunner.run())
    }
    if arguments.count == 2 && arguments[0] == "--validate-plan-v2" {
        do {
            let plan = try QuickSamplerPlanValidatorV2().load(directoryOrManifest: URL(fileURLWithPath: arguments[1]))
            let report: [String: Any] = ["status": "validated-not-automated", "schemaVersion": 2,
                "token": plan.plan.token, "noteCount": plan.midiSummary.noteCount,
                "unsupportedFeatures": plan.unsupportedFeatures,
                "calibrationRequirements": plan.calibrationRequirements.map(\.rawValue),
                "logicTrackCreated": false]
            let data = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
            print(String(decoding: data, as: UTF8.self)); Darwin.exit(0)
        } catch {
            printValidationJSON(.failure(error)); Darwin.exit(1)
        }
    }
    if arguments.count == 2 && arguments[0] == "--validate" {
        do {
            let transfer = try BundleValidator().load(directoryOrManifest: URL(fileURLWithPath: arguments[1]))
            printValidationJSON(.success(transfer))
            Darwin.exit(0)
        } catch {
            printValidationJSON(.failure(error))
            Darwin.exit(1)
        }
    }
    return false
}

if !runHeadlessArguments() {
    let app = NSApplication.shared
    let delegate = AppDelegate()
    app.delegate = delegate
    app.setActivationPolicy(.regular)
    app.run()
}
