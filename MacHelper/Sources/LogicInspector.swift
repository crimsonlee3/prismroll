import Foundation
import ApplicationServices
import AppKit

struct LogicProfile: Codable, Equatable {
    let bundleIdentifier: String?
    let appName: String
    let processIdentifier: Int32?
    let appVersion: String?
    let macOSVersion: String
    let preferredLanguages: [String]
    let currentLanguage: String
    let inspectedAt: Date
}

struct AXDiagnosticNode: Codable {
    let depth: Int
    let structuralPath: [Int]
    let role: String?
    let subrole: String?
    let title: String?
    let elementDescription: String?
    let identifier: String?
    let actions: [String]
    let numericValue: Double?
    let textValue: String?
    let childCount: Int?
    let valueIsSettable: Bool?
}

struct LogicDiagnostic: Encodable {
    let schema = "prismroll-logic-ax-diagnostic"
    let version = 2
    let profile: LogicProfile
    let accessibilityTrusted: Bool
    let captureLimits: CaptureLimits
    let nodes: [AXDiagnosticNode]
    let warnings: [String]
}

struct CaptureLimits: Encodable {
    let maxNodes: Int = 6_000
    let maxDepth: Int = 18
    let timeBudgetSeconds: Double = 4.0
    let perElementTimeoutSeconds: Float = 0.15
}

enum LogicInspectorError: LocalizedError {
    case logicNotRunning
    case accessibilityDenied

    var errorDescription: String? {
        switch self {
        case .logicNotRunning: return "Logic Pro (com.apple.logic10) is not running."
        case .accessibilityDenied: return "Accessibility permission is required for read-only Logic inspection."
        }
    }
}

/// AX capture is bounded and attribute-only. It deliberately never calls
/// AXUIElementPerformAction, AXUIElementSetAttributeValue, CGEvent, AppleScript,
/// or automation APIs. Per-element messaging timeout prevents a busy control
/// from consuming the complete user-invoked diagnostic budget.
struct LogicInspector {
    private let limits = CaptureLimits()

    static func accessibilityIsTrusted(requestPrompt: Bool) -> Bool {
        if requestPrompt {
            return AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary)
        }
        return AXIsProcessTrusted()
    }

    func currentProfile() -> LogicProfile {
        let workspace = NSWorkspace.shared
        let app = workspace.runningApplications.first { $0.bundleIdentifier == "com.apple.logic10" }
        let bundle = Bundle(url: app?.bundleURL ?? URL(fileURLWithPath: "/Applications/Logic Pro.app"))
        return LogicProfile(bundleIdentifier: app?.bundleIdentifier,
                            appName: app?.localizedName ?? "Logic Pro",
                            processIdentifier: app.map { Int32($0.processIdentifier) },
                            appVersion: bundle?.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
                            macOSVersion: ProcessInfo.processInfo.operatingSystemVersionString,
                            preferredLanguages: bundle?.preferredLocalizations ?? [],
                            currentLanguage: Bundle.preferredLocalizations(from: bundle?.localizations ?? [], forPreferences: Locale.preferredLanguages).first ?? Locale.current.identifier,
                            inspectedAt: Date())
    }

    func inspectLogicReadOnly() throws -> LogicDiagnostic {
        guard LogicInspector.accessibilityIsTrusted(requestPrompt: false) else { throw LogicInspectorError.accessibilityDenied }
        guard let app = NSWorkspace.shared.runningApplications.first(where: { $0.bundleIdentifier == "com.apple.logic10" }) else {
            throw LogicInspectorError.logicNotRunning
        }
        let profile = currentProfile()
        let root = AXUIElementCreateApplication(app.processIdentifier)
        let deadline = Date().addingTimeInterval(limits.timeBudgetSeconds)
        var queue: [(AXUIElement, Int, [Int])] = [(root, 0, [])]
        var nodes: [AXDiagnosticNode] = []
        var warnings: [String] = []

        while !queue.isEmpty && nodes.count < limits.maxNodes && Date() < deadline {
            let (element, depth, path) = queue.removeFirst()
            AXUIElementSetMessagingTimeout(element, limits.perElementTimeoutSeconds)
            let node = capture(element, depth: depth, path: path, deadline: deadline)
            nodes.append(node)
            guard depth < limits.maxDepth, Date() < deadline else { continue }
            let children = copyArrayAttribute(element, kAXChildrenAttribute as CFString, deadline: deadline) ?? []
            var ordered = Array(children.enumerated())
            if depth == 0 {
                // Keep original structural indices, but inspect windows before
                // the application's potentially huge menu tree.
                let ranks = children.map { copyStringAttribute($0, kAXRoleAttribute as CFString, deadline: deadline) == "AXWindow" ? 0 : 1 }
                ordered.sort { ranks[$0.offset] == ranks[$1.offset] ? $0.offset < $1.offset : ranks[$0.offset] < ranks[$1.offset] }
            }
            for (index, child) in ordered.reversed() { queue.insert((child, depth + 1, path + [index]), at: 0) }
        }
        if nodes.count >= limits.maxNodes { warnings.append("Capture stopped at the 6000-node safety limit.") }
        if Date() >= deadline { warnings.append("Capture stopped at the 4-second safety budget.") }
        return LogicDiagnostic(profile: profile, accessibilityTrusted: true, captureLimits: limits, nodes: nodes, warnings: warnings)
    }

    private func capture(_ element: AXUIElement, depth: Int, path: [Int], deadline: Date) -> AXDiagnosticNode {
        let role = copyStringAttribute(element, kAXRoleAttribute as CFString, deadline: deadline)
        let subrole = copyStringAttribute(element, kAXSubroleAttribute as CFString, deadline: deadline)
        let title = copyStringAttribute(element, kAXTitleAttribute as CFString, deadline: deadline)
        let description = copyStringAttribute(element, kAXDescriptionAttribute as CFString, deadline: deadline)
        let identifier = copyStringAttribute(element, kAXIdentifierAttribute as CFString, deadline: deadline)
        let textValue = copyStringAttribute(element, kAXValueAttribute as CFString, deadline: deadline)
        let numericValue = copyNumberAttribute(element, kAXValueAttribute as CFString, deadline: deadline)
        var settable = DarwinBoolean(false)
        let settableValue: Bool? = Date() < deadline && AXUIElementIsAttributeSettable(element, kAXValueAttribute as CFString, &settable) == .success ? settable.boolValue : nil
        return AXDiagnosticNode(depth: depth, structuralPath: path, role: sanitize(role), subrole: sanitize(subrole), title: sanitize(title),
                                elementDescription: sanitize(description), identifier: sanitize(identifier),
                                actions: copyActionNames(element, deadline: deadline).map { sanitize($0) ?? "" }.filter { !$0.isEmpty },
                                numericValue: numericValue, textValue: sanitize(textValue),
                                childCount: copyArrayAttribute(element, kAXChildrenAttribute as CFString, deadline: deadline)?.count,
                                valueIsSettable: settableValue)
    }

    private func copyStringAttribute(_ element: AXUIElement, _ attribute: CFString, deadline: Date) -> String? {
        var value: CFTypeRef?
        guard Date() < deadline, AXUIElementCopyAttributeValue(element, attribute, &value) == .success,
              let string = value as? String else { return nil }
        return string
    }

    private func copyNumberAttribute(_ element: AXUIElement, _ attribute: CFString, deadline: Date) -> Double? {
        var value: CFTypeRef?
        guard Date() < deadline, AXUIElementCopyAttributeValue(element, attribute, &value) == .success else { return nil }
        if let number = value as? NSNumber { return number.doubleValue }
        return nil
    }

    private func copyArrayAttribute(_ element: AXUIElement, _ attribute: CFString, deadline: Date) -> [AXUIElement]? {
        var value: CFTypeRef?
        guard Date() < deadline, AXUIElementCopyAttributeValue(element, attribute, &value) == .success,
              let array = value as? [AXUIElement] else { return nil }
        return array
    }

    private func copyActionNames(_ element: AXUIElement, deadline: Date) -> [String] {
        var names: CFArray?
        guard Date() < deadline, AXUIElementCopyActionNames(element, &names) == .success,
              let list = names as? [String] else { return [] }
        return list
    }

    private func sanitize(_ value: String?) -> String? {
        guard let value = value else { return nil }
        let cleaned = value.unicodeScalars.map { CharacterSet.controlCharacters.contains($0) ? " " : String($0) }.joined()
        return String(cleaned.prefix(512))
    }
}
