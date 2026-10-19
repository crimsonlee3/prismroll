import Foundation
import ApplicationServices

struct AXReceiverTrackSnapshot: Equatable {
    let displayName: String
    let stableIdentifier: String?
    let isSelected: Bool
}

struct AXReceiverRegionSnapshot: Equatable {
    let owningTrackToken: String
    let noteCount: Int64
    let sourcePath: String
    let position: String
}

enum AXReceiverDriverFailure: Error, LocalizedError, Equatable {
    case accessibilityDenied
    case notConnected
    case missingElement(String)
    case ambiguousElement(String)
    case invalidSelector(String)
    case unsupportedAction(String)
    case valueNotSettable(String)
    case readbackFailed(String)
    case invalidSnapshot(String)
    case axError(String)

    var errorDescription: String? {
        switch self {
        case .accessibilityDenied: return "Accessibility permission is not enabled for this helper."
        case .notConnected: return "The receiver is not connected to the inspected Logic process."
        case .missingElement(let message), .ambiguousElement(let message), .invalidSelector(let message),
             .unsupportedAction(let message), .valueNotSettable(let message), .readbackFailed(let message),
             .invalidSnapshot(let message), .axError(let message): return message
        }
    }
}

/// Test seam around the only AX operations the profiled receiver needs. It has no
/// delete, save, close, focus, coordinate, keystroke, AppleScript, shell, or
/// arbitrary-command method.
protocol AXReceiverDriving: AnyObject {
    func isAccessibilityTrusted() -> Bool
    func connect(to profile: LogicProfile) throws
    func waitFor(_ selector: AXReceiverSelector, timing: AXReceiverTiming) throws
    func requireReadback(_ expected: AXReceiverReadback) throws
    func readString(_ selector: AXReceiverSelector, attribute: AXReceiverAttribute) throws -> String
    func perform(_ selector: AXReceiverSelector, action: AXReceiverAction) throws
    func setString(_ control: AXReceiverStringControl, value: String) throws
    func setNumber(_ control: AXReceiverNumberControl, value: Double) throws
    func tracks(_ inventory: AXReceiverTrackInventory) throws -> [AXReceiverTrackSnapshot]
    func renameSelectedTrack(_ inventory: AXReceiverTrackInventory, expectedOldName: String, newName: String) throws
    func regions(_ verification: AXReceiverMIDIRegionVerification) throws -> [AXReceiverRegionSnapshot]
}

/// Native implementation using only documented Accessibility APIs. Every lookup
/// walks a profile-owned, finite direct-child path and accepts exactly one match.
final class NativeAXReceiverDriver: AXReceiverDriving {
    private var application: AXUIElement?
    private let messageTimeout: Float = 0.20
    private let descendantNodeLimit = 4_096

    func isAccessibilityTrusted() -> Bool { AXIsProcessTrusted() }

    func connect(to profile: LogicProfile) throws {
        guard isAccessibilityTrusted() else { throw AXReceiverDriverFailure.accessibilityDenied }
        guard let processIdentifier = profile.processIdentifier, processIdentifier > 0 else {
            throw AXReceiverDriverFailure.notConnected
        }
        let element = AXUIElementCreateApplication(pid_t(processIdentifier))
        AXUIElementSetMessagingTimeout(element, messageTimeout)
        application = element
    }

    func waitFor(_ selector: AXReceiverSelector, timing: AXReceiverTiming) throws {
        try selector.validate()
        let deadline = Date().addingTimeInterval(Double(timing.maximumWaitMilliseconds) / 1_000.0)
        var lastError: Error = AXReceiverDriverFailure.missingElement("AX element \(selector.name) did not appear.")
        repeat {
            do {
                _ = try resolve(selector)
                return
            } catch {
                lastError = error
                Thread.sleep(forTimeInterval: Double(timing.pollMilliseconds) / 1_000.0)
            }
        } while Date() < deadline
        throw lastError
    }

    func requireReadback(_ expected: AXReceiverReadback) throws {
        try expected.validate("read-back")
        if let string = expected.expectedString {
            guard try readString(expected.selector, attribute: expected.attribute) == string else {
                throw AXReceiverDriverFailure.readbackFailed("AX read-back did not equal the fixture-required string for \(expected.selector.name).")
            }
        } else if let number = expected.expectedNumber {
            let observed = try readNumber(expected.selector, attribute: expected.attribute)
            let tolerance = expected.numericTolerance ?? 0
            guard abs(observed - number) <= tolerance else {
                throw AXReceiverDriverFailure.readbackFailed("AX read-back did not equal the fixture-required number for \(expected.selector.name).")
            }
        } else if let bool = expected.expectedBoolean {
            guard try readBool(expected.selector, attribute: expected.attribute) == bool else {
                throw AXReceiverDriverFailure.readbackFailed("AX read-back did not equal the fixture-required boolean for \(expected.selector.name).")
            }
        } else {
            throw AXReceiverDriverFailure.invalidSelector("Read-back for \(expected.selector.name) has no expected value.")
        }
    }

    func readString(_ selector: AXReceiverSelector, attribute: AXReceiverAttribute) throws -> String {
        let value = try copyValue(resolve(selector), attribute: attribute)
        guard let string = value as? String, !string.isEmpty else {
            throw AXReceiverDriverFailure.readbackFailed("\(selector.name) does not expose a non-empty \(attribute.rawValue) string.")
        }
        return string
    }

    func perform(_ selector: AXReceiverSelector, action: AXReceiverAction) throws {
        let element = try resolve(selector)
        guard selector.path.last?.expectedActions.contains(action.rawValue) == true else {
            throw AXReceiverDriverFailure.unsupportedAction("Profile does not allow \(action.rawValue) on \(selector.name).")
        }
        let actions = try actionNames(element)
        guard actions.contains(action.rawValue) else {
            throw AXReceiverDriverFailure.unsupportedAction("\(selector.name) does not currently support \(action.rawValue).")
        }
        let result = AXUIElementPerformAction(element, action.rawValue as CFString)
        guard result == .success else {
            throw AXReceiverDriverFailure.axError("AXUIElementPerformAction failed for \(selector.name): \(result.rawValue).")
        }
    }

    func setString(_ control: AXReceiverStringControl, value: String) throws {
        guard !value.isEmpty else { throw AXReceiverDriverFailure.invalidSelector("Refusing to set an empty AX string value.") }
        let element = try resolve(control.selector)
        try setValue(element, selector: control.selector, value: value as NSString)
        guard try stringValue(element, attribute: control.readbackAttribute) == value else {
            throw AXReceiverDriverFailure.readbackFailed("String read-back failed for \(control.selector.name).")
        }
    }

    func setNumber(_ control: AXReceiverNumberControl, value: Double) throws {
        guard value.isFinite else { throw AXReceiverDriverFailure.invalidSelector("Refusing a non-finite AX numeric value.") }
        let element = try resolve(control.selector)
        if control.valueRepresentation == .integerText {
            let text = try control.integerText(for: value)
            try setValue(element, selector: control.selector, value: text as NSString)
            guard try stringValue(element, attribute: control.readbackAttribute) == text else {
                throw AXReceiverDriverFailure.readbackFailed("Integer-text read-back failed for \(control.selector.name).")
            }
            return
        }
        try setValue(element, selector: control.selector, value: NSNumber(value: value))
        let observed = try numberValue(element, attribute: control.readbackAttribute)
        guard abs(observed - value) <= control.numericTolerance else {
            throw AXReceiverDriverFailure.readbackFailed("Numeric read-back failed for \(control.selector.name).")
        }
    }

    func tracks(_ inventory: AXReceiverTrackInventory) throws -> [AXReceiverTrackSnapshot] {
        try inventory.validate()
        let container = try resolve(inventory.container)
        let headers = try descendants(of: container, matching: inventory.header,
                                      maximumDepth: inventory.maximumHeaderDepth,
                                      maximumResults: inventory.maximumHeaders,
                                      context: "track headers")
        guard !headers.isEmpty else { throw AXReceiverDriverFailure.invalidSnapshot("No profiled Logic track headers were accessible.") }
        return try headers.map { header in
            AXReceiverTrackSnapshot(displayName: try stringValue(header, attribute: inventory.titleAttribute),
                                    stableIdentifier: optionalStringValue(header, attribute: .identifier),
                                    isSelected: try boolValue(header, attribute: inventory.selectedAttribute))
        }
    }

    func renameSelectedTrack(_ inventory: AXReceiverTrackInventory, expectedOldName: String, newName: String) throws {
        guard !expectedOldName.isEmpty, !newName.isEmpty else {
            throw AXReceiverDriverFailure.invalidSelector("Fresh-track rename requires non-empty exact old and new names.")
        }
        let container = try resolve(inventory.container)
        let headers = try descendants(of: container, matching: inventory.header,
                                      maximumDepth: inventory.maximumHeaderDepth,
                                      maximumResults: inventory.maximumHeaders,
                                      context: "track headers")
        let selected = try headers.filter { try boolValue($0, attribute: inventory.selectedAttribute) }
        guard selected.count == 1, let header = selected.first else {
            throw AXReceiverDriverFailure.ambiguousElement("The profiled track inventory does not have exactly one selected header.")
        }
        guard try stringValue(header, attribute: inventory.titleAttribute) == expectedOldName else {
            throw AXReceiverDriverFailure.invalidSnapshot("The selected track is not the freshly observed track; rename refused.")
        }
        let editor = try uniqueDescendant(of: header, matching: inventory.renameControl,
                                          maximumDepth: inventory.maximumRenameDepth,
                                          context: "fresh-track rename control")
        guard inventory.renameControl.valueMustBeSettable else {
            throw AXReceiverDriverFailure.valueNotSettable("Profile did not mark the fresh-track rename control as settable.")
        }
        guard isAttributeSettable(editor, kAXValueAttribute as CFString) else {
            throw AXReceiverDriverFailure.valueNotSettable("Fresh-track rename control is not AXValue-settable.")
        }
        let result = AXUIElementSetAttributeValue(editor, kAXValueAttribute as CFString, newName as NSString)
        guard result == .success else {
            throw AXReceiverDriverFailure.axError("AX rename setter failed: \(result.rawValue).")
        }
        guard try stringValue(editor, attribute: inventory.renameReadbackAttribute) == newName else {
            throw AXReceiverDriverFailure.readbackFailed("Fresh-track rename control did not read back the exact token name.")
        }
    }

    func regions(_ verification: AXReceiverMIDIRegionVerification) throws -> [AXReceiverRegionSnapshot] {
        try verification.validate()
        let container = try resolve(verification.container)
        let regions = try descendants(of: container, matching: verification.region,
                                      maximumDepth: verification.maximumRegionDepth,
                                      maximumResults: verification.maximumRegions,
                                      context: "MIDI regions")
        guard !regions.isEmpty else { throw AXReceiverDriverFailure.invalidSnapshot("No profile-matched MIDI regions were accessible.") }
        return try regions.map { region in
            let numeric = try numberValue(region, attribute: verification.noteCountAttribute)
            guard numeric.rounded() == numeric, numeric >= 0, numeric <= Double(Int64.max) else {
                throw AXReceiverDriverFailure.readbackFailed("MIDI-region note count is not an exact non-negative integer.")
            }
            return AXReceiverRegionSnapshot(owningTrackToken: try stringValue(region, attribute: verification.owningTrackTokenAttribute),
                                            noteCount: Int64(numeric),
                                            sourcePath: try stringValue(region, attribute: verification.sourcePathAttribute),
                                            position: try stringValue(region, attribute: verification.positionAttribute))
        }
    }

    private func resolve(_ selector: AXReceiverSelector) throws -> AXUIElement {
        try selector.validate()
        guard var current = application else { throw AXReceiverDriverFailure.notConnected }
        for component in selector.path {
            let children = try childElements(of: current, maximum: component.maximumDirectChildren,
                                             context: selector.name)
            let matches = try children.filter { try self.matches($0, component: component) }
            guard matches.count == 1, let match = matches.first else {
                if matches.isEmpty { throw AXReceiverDriverFailure.missingElement("Profile selector \(selector.name) found no exact match.") }
                throw AXReceiverDriverFailure.ambiguousElement("Profile selector \(selector.name) found \(matches.count) exact matches.")
            }
            current = match
        }
        return current
    }

    private func matches(_ element: AXUIElement, component: AXReceiverPathComponent) throws -> Bool {
        guard optionalStringValue(element, attribute: .description, fallbackAXAttribute: kAXRoleAttribute as CFString) == component.role else { return false }
        if let identifier = component.stableIdentifier,
           optionalStringValue(element, attribute: .identifier) != identifier { return false }
        if let title = component.exactTitle,
           optionalStringValue(element, attribute: .title) != title { return false }
        if let description = component.exactDescription,
           optionalStringValue(element, attribute: .description) != description { return false }
        if let subrole = component.subrole,
           try rawStringValue(element, attribute: kAXSubroleAttribute as CFString) != subrole { return false }
        let actualActions = try actionNames(element)
        return component.expectedActions.allSatisfy { actualActions.contains($0) }
    }

    private func matches(_ element: AXUIElement, rule: AXReceiverNodeRule) throws -> Bool {
        guard try rawStringValue(element, attribute: kAXRoleAttribute as CFString) == rule.role else { return false }
        if let identifier = rule.stableIdentifier,
           optionalStringValue(element, attribute: .identifier) != identifier { return false }
        if let title = rule.exactTitle,
           optionalStringValue(element, attribute: .title) != title { return false }
        if let description = rule.exactDescription,
           optionalStringValue(element, attribute: .description) != description { return false }
        if let subrole = rule.subrole,
           try rawStringValue(element, attribute: kAXSubroleAttribute as CFString) != subrole { return false }
        let actualActions = try actionNames(element)
        return rule.expectedActions.allSatisfy { actualActions.contains($0) }
    }

    private func descendants(of root: AXUIElement, matching rule: AXReceiverNodeRule,
                             maximumDepth: Int, maximumResults: Int, context: String) throws -> [AXUIElement] {
        guard maximumDepth >= 0, maximumResults > 0 else {
            throw AXReceiverDriverFailure.invalidSelector("\(context) has invalid bounds.")
        }
        var queue: [(element: AXUIElement, depth: Int)] = [(root, 0)]
        var scanned = 0
        var result: [AXUIElement] = []
        while !queue.isEmpty {
            let item = queue.removeFirst()
            scanned += 1
            guard scanned <= descendantNodeLimit else {
                throw AXReceiverDriverFailure.invalidSnapshot("\(context) exceeded its fixed AX descendant-node limit.")
            }
            if item.depth > 0, try matches(item.element, rule: rule) {
                result.append(item.element)
                if result.count > maximumResults {
                    throw AXReceiverDriverFailure.ambiguousElement("\(context) exceeded the profile's maximum result count.")
                }
            }
            guard item.depth < maximumDepth else { continue }
            let children = try childElements(of: item.element, maximum: descendantNodeLimit - scanned, context: context)
            for child in children { queue.append((child, item.depth + 1)) }
        }
        return result
    }

    private func uniqueDescendant(of root: AXUIElement, matching rule: AXReceiverNodeRule,
                                  maximumDepth: Int, context: String) throws -> AXUIElement {
        let matches = try descendants(of: root, matching: rule, maximumDepth: maximumDepth,
                                      maximumResults: 1, context: context)
        guard matches.count == 1, let match = matches.first else {
            throw AXReceiverDriverFailure.missingElement("No unique \(context) was found.")
        }
        return match
    }

    private func childElements(of element: AXUIElement, maximum: Int, context: String) throws -> [AXUIElement] {
        guard maximum > 0 else { throw AXReceiverDriverFailure.invalidSnapshot("\(context) exceeded a fixed AX child limit.") }
        var value: AnyObject?
        let result = AXUIElementCopyAttributeValue(element, kAXChildrenAttribute as CFString, &value)
        guard result == .success else {
            throw AXReceiverDriverFailure.axError("Could not read AX children for \(context): \(result.rawValue).")
        }
        guard let children = value as? [AXUIElement] else {
            throw AXReceiverDriverFailure.missingElement("AX children are unavailable for \(context).")
        }
        guard children.count <= maximum else {
            throw AXReceiverDriverFailure.invalidSnapshot("\(context) has more AX children than its fixed bound.")
        }
        children.forEach { AXUIElementSetMessagingTimeout($0, messageTimeout) }
        return children
    }

    private func isAttributeSettable(_ element: AXUIElement, _ attribute: CFString) -> Bool {
        var settable = DarwinBoolean(false)
        return AXUIElementIsAttributeSettable(element, attribute, &settable) == .success && settable.boolValue
    }

    private func setValue(_ element: AXUIElement, selector: AXReceiverSelector, value: AnyObject) throws {
        guard selector.valueMustBeSettable else {
            throw AXReceiverDriverFailure.valueNotSettable("Profile did not allow AXValue writing for \(selector.name).")
        }
        guard isAttributeSettable(element, kAXValueAttribute as CFString) else {
            throw AXReceiverDriverFailure.valueNotSettable("\(selector.name) is not AXValue-settable.")
        }
        let result = AXUIElementSetAttributeValue(element, kAXValueAttribute as CFString, value)
        guard result == .success else {
            throw AXReceiverDriverFailure.axError("AX value setter failed for \(selector.name): \(result.rawValue).")
        }
    }

    private func copyValue(_ element: AXUIElement, attribute: AXReceiverAttribute) throws -> Any {
        var value: AnyObject?
        let result = AXUIElementCopyAttributeValue(element, attribute.rawValue as CFString, &value)
        guard result == .success, let value = value else {
            throw AXReceiverDriverFailure.readbackFailed("Could not read \(attribute.rawValue): \(result.rawValue).")
        }
        return value
    }

    private func rawStringValue(_ element: AXUIElement, attribute: CFString) throws -> String? {
        var value: AnyObject?
        let result = AXUIElementCopyAttributeValue(element, attribute, &value)
        guard result == .success else { return nil }
        return value as? String
    }

    private func optionalStringValue(_ element: AXUIElement, attribute: AXReceiverAttribute,
                                     fallbackAXAttribute: CFString? = nil) -> String? {
        if let fallback = fallbackAXAttribute {
            return try? rawStringValue(element, attribute: fallback)
        }
        return try? stringValue(element, attribute: attribute)
    }

    private func stringValue(_ element: AXUIElement, attribute: AXReceiverAttribute) throws -> String {
        let value = try copyValue(element, attribute: attribute)
        guard let string = value as? String, !string.isEmpty else {
            throw AXReceiverDriverFailure.readbackFailed("\(attribute.rawValue) is not a non-empty string.")
        }
        return string
    }

    private func numberValue(_ element: AXUIElement, attribute: AXReceiverAttribute) throws -> Double {
        let value = try copyValue(element, attribute: attribute)
        guard let number = value as? NSNumber else {
            throw AXReceiverDriverFailure.readbackFailed("\(attribute.rawValue) is not numeric.")
        }
        return number.doubleValue
    }

    private func boolValue(_ element: AXUIElement, attribute: AXReceiverAttribute) throws -> Bool {
        let value = try copyValue(element, attribute: attribute)
        guard let number = value as? NSNumber, CFGetTypeID(number) == CFBooleanGetTypeID() else {
            throw AXReceiverDriverFailure.readbackFailed("\(attribute.rawValue) is not a boolean.")
        }
        return number.boolValue
    }

    private func readNumber(_ selector: AXReceiverSelector, attribute: AXReceiverAttribute) throws -> Double {
        try numberValue(resolve(selector), attribute: attribute)
    }

    private func readBool(_ selector: AXReceiverSelector, attribute: AXReceiverAttribute) throws -> Bool {
        try boolValue(resolve(selector), attribute: attribute)
    }

    private func actionNames(_ element: AXUIElement) throws -> [String] {
        var names: CFArray?
        let result = AXUIElementCopyActionNames(element, &names)
        guard result == .success else {
            throw AXReceiverDriverFailure.axError("Could not read AX actions: \(result.rawValue).")
        }
        return (names as? [String]) ?? []
    }
}
