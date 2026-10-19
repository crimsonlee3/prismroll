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
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 760, height: 600),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable],
                          backing: .buffered, defer: false)
        window.title = "PrismRoll Logic Transfer"
        window.minSize = NSSize(width: 620, height: 500)
        window.center()
        window.appearance = NSAppearance(named: .darkAqua)

        let container = NSStackView()
        container.orientation = .vertical
        container.alignment = .leading
        container.spacing = 12
        container.translatesAutoresizingMaskIntoConstraints = false
        container.edgeInsets = NSEdgeInsets(top: 22, left: 24, bottom: 22, right: 24)
        let rootView = NSView()
        window.contentView = rootView
        rootView.addSubview(container)

        let heading = NSTextField(labelWithString: "PrismRoll Logic Transfer")
        heading.font = NSFont.systemFont(ofSize: 24, weight: .semibold)
        container.addArrangedSubview(heading)
        let subheading = NSTextField(wrappingLabelWithString: "A local, on-demand helper. This first milestone validates transfer bundles and captures a read-only Logic Accessibility fixture; it does not automate Logic.")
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

        let warningsTitle = NSTextField(labelWithString: "Read-only warnings")
        warningsTitle.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        container.addArrangedSubview(warningsTitle)
        warningView = textView(height: 74)
        warningView.string = "Transfer files remain local. No upload, network listener, launch agent, browser control, AppleScript, CGEvent injection, or automatic save/delete is used."
        container.addArrangedSubview(warningView)

        let statusTitle = NSTextField(labelWithString: "Status / preflight")
        statusTitle.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        container.addArrangedSubview(statusTitle)
        statusView = textView(height: 170)
        statusView.string = "Use “Check transfer” to validate hashes, WAV PCM metadata, and the bounded one-track MIDI file. Use “Inspect Logic” only after granting this helper macOS Accessibility permission."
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
        loadedPlanV2 = nil
        loadedTransfer = nil
        createTrackButton.isEnabled = false
        do {
            if let header = try? QuickSamplerTransferPlanV2.quickReadHeader(at: url), header.schemaVersion == 2 {
                let plan = try QuickSamplerPlanValidatorV2().load(directoryOrManifest: url)
                loadedPlanV2 = plan
                previewLabel.stringValue = "Source: \(plan.plan.channel.name) • schema 2\nCopied PCM + \(plan.midiSummary.noteCount) sounding-pitch MIDI notes. Source pitch is baked once."
                let gate = plan.preflight(afterApproving: nil)
                warningView.string = (plan.plan.warnings + gate.blockers).joined(separator: "\n")
                statusView.string = "Validated sample + MIDI plan locally. Check transfer tests admission; no Logic track has been changed."
                return
            }
            let transfer = try BundleValidator().load(directoryOrManifest: url)
            loadedTransfer = transfer
            let p = transfer.payload
            previewLabel.stringValue = "Source: \(p.channel.name) (\(p.channel.id))\nSample: \(transfer.sampleURL.lastPathComponent), \(String(format: "%.3f", transfer.sampleDuration)) sec PCM WAV • root \(p.sample.rootKey) • \(p.sample.playbackMode.rawValue)\nMIDI: \(transfer.midiSummary.noteCount) notes • \(p.pattern.lengthBeats) beats • at playhead"
            warningView.string = p.warnings.isEmpty ? "No exporter warnings. Exact transfer is still calibration-gated; “Create Quick Sampler track” remains disabled." : p.warnings.joined(separator: "\n")
            statusView.string = "Bundle validated locally. Click “Check transfer” for the planned, non-mutating Logic preflight report."
        } catch {
            loadedTransfer = nil
            previewLabel.stringValue = "No valid transfer loaded."
            statusView.string = "Bundle rejected: \(error.localizedDescription)"
        }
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

    @objc private func requestAccessibility(_ sender: Any?) {
        let trusted = LogicInspector.accessibilityIsTrusted(requestPrompt: true)
        statusView.string = trusted
            ? "Accessibility is enabled for this helper. It is used only when you press Inspect Logic."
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
    if arguments == ["--self-test"] {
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
