import Foundation
import AppKit
import ApplicationServices
import Darwin

struct InspectionCapture: Encodable {
    let stage: String
    let capturedAt: Date
    let diagnostic: LogicDiagnostic
}
struct InspectionReport: Encodable {
    let format = "prismroll-logic-inspection"
    let schemaVersion = 1
    let inspectorVersion = "0.1.0"
    let captures: [InspectionCapture]
    let readOnly = true
}

private final class InspectorDelegate: NSObject, NSApplicationDelegate {
    private var window: NSWindow!
    private var stage: NSPopUpButton!
    private var status: NSTextField!
    private var captureButton: NSButton!
    private var exportButton: NSButton!
    private var acknowledgement: NSButton!
    private var captures: [InspectionCapture] = []
    private var busy = false

    func applicationDidFinishLaunching(_ notification: Notification) { buildWindow() }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    private func buildWindow() {
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 720, height: 620),
                          styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        window.title = "PrismRoll Logic Inspector — Read Only"
        window.center()
        window.appearance = NSAppearance(named: .darkAqua)
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 14
        stack.edgeInsets = NSEdgeInsets(top: 24, left: 24, bottom: 24, right: 24)
        stack.translatesAutoresizingMaskIntoConstraints = false
        let root = NSView()
        window.contentView = root
        root.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            stack.topAnchor.constraint(equalTo: root.topAnchor)
        ])
        let title = NSTextField(labelWithString: "Capture Logic’s controls")
        title.font = .systemFont(ofSize: 25, weight: .semibold)
        stack.addArrangedSubview(title)
        stack.addArrangedSubview(label("This app only reads Logic’s interface. It cannot create tracks, load presets, record, edit, save, or delete anything in Logic. Nothing is uploaded automatically."))
        stack.addArrangedSubview(label("Use an empty test project with playback stopped. Select a stage below. Press Capture; the inspector hides for 3 seconds so you can leave the corresponding Logic window or menu open. It returns after reading the interface."))
        let permissions = NSStackView()
        permissions.orientation = .horizontal
        permissions.spacing = 10
        permissions.addArrangedSubview(button("Allow Accessibility", #selector(allowAccessibility)))
        permissions.addArrangedSubview(button("Open Accessibility Settings", #selector(openSettings)))
        stack.addArrangedSubview(permissions)
        stage = NSPopUpButton()
        stage.addItems(withTitles: ["1 — Main Tracks window", "2 — New Tracks dialog", "3 — Quick Sampler with sample loaded", "4 — Quick Sampler sample-open dialog", "Optional — AU instrument selection menu", "Optional — Third-party instrument/preset window"])
        stage.widthAnchor.constraint(equalToConstant: 660).isActive = true
        stack.addArrangedSubview(stage)
        captureButton = button("Capture after 3 seconds", #selector(capture))
        stack.addArrangedSubview(captureButton)
        status = label("No captures yet. Grant Accessibility permission to PrismRoll Logic Inspector, then choose stage 1.")
        status.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
        status.heightAnchor.constraint(greaterThanOrEqualToConstant: 72).isActive = true
        stack.addArrangedSubview(status)
        acknowledgement = NSButton(checkboxWithTitle: "I understand the report may contain visible project, track, preset, and file names.", target: self, action: #selector(updateExport))
        stack.addArrangedSubview(acknowledgement)
        exportButton = button("Save all captures…", #selector(saveCaptures))
        exportButton.isEnabled = false
        stack.addArrangedSubview(exportButton)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    private func label(_ text: String) -> NSTextField {
        let result = NSTextField(wrappingLabelWithString: text)
        result.preferredMaxLayoutWidth = 660
        result.widthAnchor.constraint(equalToConstant: 660).isActive = true
        return result
    }
    private func button(_ title: String, _ selector: Selector) -> NSButton {
        let result = NSButton(title: title, target: self, action: selector)
        result.bezelStyle = .rounded
        return result
    }
    @objc private func allowAccessibility() {
        let trusted = LogicInspector.accessibilityIsTrusted(requestPrompt: true)
        status.stringValue = trusted ? "Permission enabled. Open Logic’s empty test project and choose a capture stage." : "Enable PrismRoll Logic Inspector in System Settings → Privacy & Security → Accessibility. If macOS asks, quit and reopen this app afterward."
    }
    @objc private func openSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") { NSWorkspace.shared.open(url) }
    }
    @objc private func capture() {
        guard !busy else { return }
        guard LogicInspector.accessibilityIsTrusted(requestPrompt: false) else {
            status.stringValue = "No capture made: allow Accessibility for PrismRoll Logic Inspector first."
            return
        }
        guard NSWorkspace.shared.runningApplications.contains(where: { $0.bundleIdentifier == "com.apple.logic10" }) else {
            status.stringValue = "No capture made: open Logic Pro with an empty test project first."
            return
        }
        let chosenStage = stage.titleOfSelectedItem ?? "Unspecified"
        busy = true
        captureButton.isEnabled = false
        exportButton.isEnabled = false
        status.stringValue = "Capturing \(chosenStage) in 3 seconds. Leave the matching Logic window/menu open."
        NSApp.hide(nil)
        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in
            guard let self = self else { return }
            do {
                let diagnostic = try LogicInspector().inspectLogicReadOnly()
                self.captures.removeAll { $0.stage == chosenStage }
                self.captures.append(InspectionCapture(stage: chosenStage, capturedAt: Date(), diagnostic: diagnostic))
                let warnings = diagnostic.warnings.joined(separator: " ")
                self.status.stringValue = "Captured \(chosenStage): \(diagnostic.nodes.count) controls.\nStages saved in memory: \(self.captures.count). \(warnings)\nChoose the next stage, or check the name notice and save all captures."
            } catch { self.status.stringValue = "Capture failed: \(error.localizedDescription). No Logic controls were changed." }
            self.busy = false
            self.captureButton.isEnabled = true
            self.updateExport()
            NSApp.unhide(nil)
            self.window.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
        }
    }
    @objc private func updateExport() { exportButton.isEnabled = !busy && !captures.isEmpty && acknowledgement.state == .on }
    @objc private func saveCaptures() {
        guard !busy, !captures.isEmpty, acknowledgement.state == .on else { return }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "PrismRoll-Logic-Inspection.json"
        panel.allowedFileTypes = ["json"]
        panel.beginSheetModal(for: window) { [weak self] response in
            guard response == .OK, let self = self, let url = panel.url else { return }
            do {
                let encoder = JSONEncoder()
                encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
                encoder.dateEncodingStrategy = .iso8601
                let data = try encoder.encode(InspectionReport(captures: self.captures))
                try data.write(to: url, options: .atomic)
                self.status.stringValue = "Saved \(self.captures.count) stages to \(url.lastPathComponent).\nUpload that one JSON file in your Manus conversation. Nothing was sent automatically."
            } catch { self.status.stringValue = "Could not save the report: \(error.localizedDescription)" }
        }
    }
}

if CommandLine.arguments.dropFirst().contains("--self-test") {
    do {
        let profile = LogicProfile(bundleIdentifier: "com.apple.logic10", appName: "Fixture", processIdentifier: nil, appVersion: "test", macOSVersion: "test", preferredLanguages: ["en"], currentLanguage: "en", inspectedAt: Date(timeIntervalSince1970: 0))
        let node = AXDiagnosticNode(depth: 0, structuralPath: [], role: "AXApplication", subrole: nil, title: "Fixture", elementDescription: nil, identifier: nil, actions: [], numericValue: nil, textValue: nil, childCount: 0, valueIsSettable: false)
        let diagnostic = LogicDiagnostic(profile: profile, accessibilityTrusted: false, captureLimits: CaptureLimits(), nodes: [node], warnings: [])
        let data = try JSONEncoder().encode(InspectionReport(captures: [InspectionCapture(stage: "self-test", capturedAt: Date(timeIntervalSince1970: 0), diagnostic: diagnostic)]))
        guard let json = try JSONSerialization.jsonObject(with: data) as? [String: Any], json["readOnly"] as? Bool == true, (json["captures"] as? [Any])?.count == 1 else { throw NSError(domain: "InspectorSelfTest", code: 1) }
        print("INSPECTOR SELF-TEST PASS: read-only report, versioned capture, export JSON. No Logic/AX actions called.")
        Darwin.exit(0)
    } catch { fputs("INSPECTOR SELF-TEST FAILED: \(error)\n", stderr); Darwin.exit(1) }
} else {
    let app = NSApplication.shared
    let delegate = InspectorDelegate()
    app.delegate = delegate
    app.setActivationPolicy(.regular)
    app.run()
}
