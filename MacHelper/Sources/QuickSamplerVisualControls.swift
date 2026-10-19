import Foundation
import AppKit
import ApplicationServices
import Vision

struct QuickSamplerVisualFailure: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

/// Local, explicit-action fallback for Logic's custom-drawn Quick Sampler editor.
/// Captures only the uniquely identified Logic-owned Quick Sampler window into
/// memory. Nothing is uploaded or saved. No ordinary desktop coordinate is used.
final class QuickSamplerVisualControls {
    let processID: pid_t
    private struct Token { let text: String; let box: CGRect }
    private struct Capture { let image: CGImage; let frame: CGRect; let tokens: [Token] }
    init(processID: pid_t) { self.processID = processID }

    func waveformDestination() throws -> CGPoint {
        let c = try capture()
        let top = try unique(c.tokens.filter { $0.text.uppercased() == "CLASSIC" }, "CLASSIC tab")
        let bottom = try rootToken(in: c)
        // The waveform is the area between the actual mode tabs and Root Key row.
        // Recognition supplies both anchors; no WAVE AX element is assumed.
        let y1 = top.box.maxY + max(3, top.box.height)
        let y2 = bottom.box.minY - max(3, bottom.box.height)
        guard y2 > y1 + 30 else { throw QuickSamplerVisualFailure("The recognized waveform anchors do not bound a usable sample drop zone.") }
        let point = CGPoint(x: c.frame.midX, y: (y1 + y2) / 2)
        guard c.frame.insetBy(dx: 10, dy: 10).contains(point) else { throw QuickSamplerVisualFailure("Waveform target escaped the identified Quick Sampler window.") }
        return point
    }

    func verifyLoadedSample(filename: String) throws {
        let deadline = Date().addingTimeInterval(3)
        repeat {
            let c = try capture()
            if c.tokens.contains(where: { $0.text.lowercased().contains(filename.lowercased()) }) { return }
            RunLoop.main.run(until: Date().addingTimeInterval(0.15))
        } while Date() < deadline
        throw QuickSamplerVisualFailure("Quick Sampler did not visibly report the copied sample name \(filename). A successful drag operation alone is not sample verification.")
    }

    func setRootKeyAndMode(rootKey: Int, mode: QuickSamplerMode) throws {
        guard (0...127).contains(rootKey) else { throw QuickSamplerVisualFailure("Invalid accepted sample root.") }
        let desiredMode = mode == .oneShot ? "ONE SHOT" : "CLASSIC"
        var c = try capture()
        let modeToken = try unique(c.tokens.filter { $0.text.uppercased() == desiredMode }, "\(desiredMode) mode tab")
        try click(modeToken.box.center)
        RunLoop.main.run(until: Date().addingTimeInterval(0.2))
        c = try capture()
        guard try modeHasSelectedColor(desiredMode, capture: c) else {
            throw QuickSamplerVisualFailure("The selected \(desiredMode) tab did not show the captured theme's active yellow-label evidence; playback mode is unverified.")
        }
        if try readRoot(c) == rootKey { return }
        // First use Apple's documented per-window Controls view, when exposed.
        // A plain 0...127 slider range is required before writing a MIDI number.
        if try setRootThroughControls(rootKey) { return }
        // A custom Root Key value can also be edited by a bounded value drag.
        // The actual root token is located afresh, and each movement must read
        // back a small MIDI change before another movement is allowed.
        try adjustRootByVerifiedDrag(rootKey)
        guard try readRoot(capture()) == rootKey else { throw QuickSamplerVisualFailure("The accepted root was not read back after adjustment.") }
    }

    func dismissCreatedSamplerEditor() throws {
        try requireForeground()
        let window = try quickSamplerWindow()
        let closeButtons = nodes(window, limit: 30, maximumDepth: 2).filter { string($0, kAXSubroleAttribute) == "AXCloseButton" }
        guard closeButtons.count == 1 else { throw QuickSamplerVisualFailure("The identified new Quick Sampler editor has no unique native close button; MIDI placement stopped to avoid an occluded destination.") }
        // Only the uniquely identified Quick Sampler EDITOR window is closed.
        // The instrument, new track and project stay loaded and unsaved.
        try perform(closeButtons[0], preferred: kAXPressAction)
        let app = AXUIElementCreateApplication(processID)
        let tracks = children(app, attribute: kAXWindowsAttribute).filter { (string($0, kAXTitleAttribute) ?? "").hasPrefix("Untitled") && (string($0, kAXTitleAttribute) ?? "").contains("Tracks") }
        guard tracks.count == 1 else { throw QuickSamplerVisualFailure("The blank test project's Tracks window is no longer unique.") }
        try perform(tracks[0], preferred: kAXRaiseAction)
        RunLoop.main.run(until: Date().addingTimeInterval(0.15))
        guard let focused = element(app, kAXFocusedWindowAttribute), CFEqual(focused, tracks[0]) else { throw QuickSamplerVisualFailure("Logic's Tracks window did not regain focus before MIDI placement.") }
    }

    private func adjustRootByVerifiedDrag(_ wanted: Int) throws {
        var c = try capture()
        var root = try readRoot(c)
        if root == wanted { return }
        var axisIsVertical = true
        var positiveDirection = 0
        for attempt in 0..<32 {
            if root == wanted { return }
            let token = try rootValueToken(in: c)
            let sign: CGFloat
            if positiveDirection == 0 { sign = 1 }
            else { sign = (wanted - root) * positiveDirection > 0 ? 1 : -1 }
            let from = token.box.center
            let to = CGPoint(x: from.x + (axisIsVertical ? 0 : 4 * sign), y: from.y + (axisIsVertical ? 4 * sign : 0))
            try drag(from: from, to: to)
            RunLoop.main.run(until: Date().addingTimeInterval(0.12))
            let nextCapture = try capture()
            let nextRoot = try readRoot(nextCapture)
            let change = nextRoot - root
            if change == 0 {
                if attempt == 0 { axisIsVertical = false; c = nextCapture; continue }
                throw QuickSamplerVisualFailure("Quick Sampler's identified Root Key value did not respond to a bounded value drag; no keyboard input or guessed control was used.")
            }
            guard abs(change) <= 3 else { throw QuickSamplerVisualFailure("Root Key drag changed more than three semitones; stopping this uncalibrated value gesture.") }
            if positiveDirection == 0 { positiveDirection = change > 0 ? 1 : -1 }
            root = nextRoot; c = nextCapture
        }
        throw QuickSamplerVisualFailure("Root adjustment did not converge within the fixed 32-step limit.")
    }

    private func setRootThroughControls(_ wanted: Int) throws -> Bool {
        let window = try quickSamplerWindow()
        let viewButtons = nodes(window).filter {
            let label = [string($0, kAXTitleAttribute), string($0, kAXDescriptionAttribute)].compactMap { $0 }.joined(separator: " ").lowercased()
            return label == "view" || label == "view menu"
        }
        guard viewButtons.count == 1 else { return false }
        try perform(viewButtons[0], preferred: kAXShowMenuAction)
        let app = AXUIElementCreateApplication(processID)
        let menus = nodes(app).filter { string($0, kAXRoleAttribute) == "AXMenuItem" && string($0, kAXTitleAttribute) == "Controls" }
        guard menus.count == 1 else { return false }
        try perform(menus[0], preferred: kAXPressAction)
        RunLoop.main.run(until: Date().addingTimeInterval(0.15))
        let controls = nodes(window)
        let rootLabels = controls.filter {
            let label = [string($0, kAXTitleAttribute), string($0, kAXDescriptionAttribute), string($0, kAXValueAttribute)].compactMap { $0 }.joined(separator: " ").lowercased().replacingOccurrences(of: " ", with: "")
            return label == "rootkey" || label == "rootnote"
        }
        var candidates: [AXUIElement] = []
        for label in rootLabels {
            if settable(label) { candidates.append(label); continue }
            if let parent = element(label, kAXParentAttribute) {
                let nearby = nodes(parent, limit: 30, maximumDepth: 2).filter { settable($0) && ["AXSlider", "AXTextField"].contains(string($0, kAXRoleAttribute) ?? "") }
                if nearby.count == 1 { candidates.append(nearby[0]) }
            }
        }
        let distinct = candidates.reduce(into: [AXUIElement]()) { result, candidate in if !result.contains(where: { CFEqual($0, candidate) }) { result.append(candidate) } }
        guard distinct.count == 1 else {
            try restoreEditor(window); return false
        }
        let target = distinct[0]
        guard let min = number(target, kAXMinValueAttribute), let max = number(target, kAXMaxValueAttribute), min == 0, max == 127 else {
            try restoreEditor(window); return false
        }
        try requireForeground()
        guard AXUIElementSetAttributeValue(target, kAXValueAttribute as CFString, NSNumber(value: wanted)) == .success,
              number(target, kAXValueAttribute) == Double(wanted) else {
            throw QuickSamplerVisualFailure("Controls-view root write did not read back the exact MIDI number.")
        }
        try restoreEditor(window)
        guard try readRoot(capture()) == wanted else { throw QuickSamplerVisualFailure("Editor-view root does not agree with Controls-view readback.") }
        return true
    }

    private func restoreEditor(_ window: AXUIElement) throws {
        let buttons = nodes(window).filter { string($0, kAXDescriptionAttribute)?.lowercased() == "view" || string($0, kAXTitleAttribute)?.lowercased() == "view" }
        guard buttons.count == 1 else { throw QuickSamplerVisualFailure("Controls view was opened but the per-window View menu cannot be identified for Editor restoration.") }
        try perform(buttons[0], preferred: kAXShowMenuAction)
        let matches = nodes(AXUIElementCreateApplication(processID)).filter { string($0, kAXRoleAttribute) == "AXMenuItem" && string($0, kAXTitleAttribute) == "Editor" }
        guard matches.count == 1 else { throw QuickSamplerVisualFailure("The per-window Editor view choice is unavailable or ambiguous.") }
        try perform(matches[0], preferred: kAXPressAction)
        RunLoop.main.run(until: Date().addingTimeInterval(0.15))
    }

    private func capture() throws -> Capture {
        try requireForeground()
        guard CGPreflightScreenCaptureAccess() else {
            _ = CGRequestScreenCaptureAccess()
            throw QuickSamplerVisualFailure("Enable Screen Recording for PrismRoll Logic Transfer, then retry. Visual checks are local and capture only the identified Quick Sampler window.")
        }
        let axWindow = try quickSamplerWindow()
        guard let frame = axFrame(axWindow), let title = string(axWindow, kAXTitleAttribute) else { throw QuickSamplerVisualFailure("Quick Sampler window geometry/title is unavailable.") }
        let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
        let windows = list.filter { ($0[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == processID && ($0[kCGWindowName as String] as? String) == title && ($0[kCGWindowLayer as String] as? NSNumber)?.intValue == 0 }
        guard windows.count == 1, let number = windows[0][kCGWindowNumber as String] as? NSNumber,
              let image = CGWindowListCreateImage(.null, .optionIncludingWindow, CGWindowID(number.uint32Value), [.boundsIgnoreFraming, .bestResolution]) else {
            throw QuickSamplerVisualFailure("The Logic-owned Quick Sampler window image is absent or ambiguous.")
        }
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.recognitionLanguages = ["en-US"]
        request.usesLanguageCorrection = false
        try VNImageRequestHandler(cgImage: image, options: [:]).perform([request])
        var tokens: [Token] = []
        for observation in request.results ?? [] {
            guard let candidate = observation.topCandidates(1).first, candidate.confidence >= 0.45 else { continue }
            let text = candidate.string
            let whole = screenBox(observation.boundingBox, window: frame)
            tokens.append(Token(text: text, box: whole))
            let labels = try NSRegularExpression(pattern: "(?i)\\bCLASSIC\\b|\\bONE\\s+SHOT\\b|Root\\s*Key\\s*:?")
            for match in labels.matches(in: text, range: NSRange(text.startIndex..., in: text)) {
                if let range = Range(match.range, in: text), String(text[range]) != text,
                   let rectangle = try candidate.boundingBox(for: range) {
                    tokens.append(Token(text: String(text[range]), box: screenBox(rectangle.boundingBox, window: frame)))
                }
            }
            // Split the Root Key note out of a combined OCR line using Vision's
            // character-range rectangle, not a guessed offset from the label.
            let regex = try NSRegularExpression(pattern: "(?i)root\\s*key\\s*:?\\s*([A-G][#♯b♭]?[-]?[0-9]+)")
            if let match = regex.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)),
               let range = Range(match.range(at: 1), in: text),
               let rectangle = try candidate.boundingBox(for: range) {
                tokens.append(Token(text: String(text[range]), box: screenBox(rectangle.boundingBox, window: frame)))
            }
        }
        return Capture(image: image, frame: frame, tokens: tokens)
    }

    private func rootToken(in c: Capture) throws -> Token {
        let exact = c.tokens.filter { $0.text.lowercased().replacingOccurrences(of: " ", with: "").replacingOccurrences(of: ":", with: "") == "rootkey" }
        if !exact.isEmpty { return try unique(exact, "Root Key label") }
        let found = c.tokens.filter { $0.text.lowercased().replacingOccurrences(of: " ", with: "").contains("rootkey") }
        return try unique(found, "Root Key label")
    }
    private func rootValueToken(in c: Capture) throws -> Token {
        let label = try rootToken(in: c)
        let regex = try NSRegularExpression(pattern: "^[A-G][#♯b♭]?[-]?[0-9]+$", options: [.caseInsensitive])
        let matches = c.tokens.filter { token in
            regex.firstMatch(in: token.text, range: NSRange(token.text.startIndex..., in: token.text)) != nil
            && abs(token.box.midY - label.box.midY) < max(8, label.box.height)
            && token.box.minX >= label.box.minX && token.box.minX <= label.box.maxX + c.frame.width * 0.22
        }
        return try unique(matches, "Root Key note value")
    }
    private func readRoot(_ c: Capture) throws -> Int {
        let token = try rootValueToken(in: c)
        guard let value = Self.midiNumber(for: token.text) else { throw QuickSamplerVisualFailure("Recognized root note is invalid: \(token.text)") }
        return value
    }
    private func modeHasSelectedColor(_ name: String, capture c: Capture) throws -> Bool {
        let token = try unique(c.tokens.filter { $0.text.uppercased() == name }, "active \(name) mode")
        let box = token.box
        let pixelBox = CGRect(x: (box.minX-c.frame.minX)/c.frame.width*Double(c.image.width), y: (box.minY-c.frame.minY)/c.frame.height*Double(c.image.height), width: box.width/c.frame.width*Double(c.image.width), height: box.height/c.frame.height*Double(c.image.height)).insetBy(dx: -2, dy: -2)
        guard let crop = c.image.cropping(to: pixelBox.integral), let context = CGContext(data: nil, width: crop.width, height: crop.height, bitsPerComponent: 8, bytesPerRow: crop.width*4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
        context.draw(crop, in: CGRect(x: 0, y: 0, width: crop.width, height: crop.height))
        guard let data = context.data else { return false }
        let bytes = data.assumingMemoryBound(to: UInt8.self)
        var active = 0
        for i in 0..<(crop.width*crop.height) { let r=Int(bytes[i*4]), g=Int(bytes[i*4+1]), b=Int(bytes[i*4+2]); if r > 120 && g > 90 && r > b+35 && g > b+25 { active += 1 } }
        return active >= 5
    }

    private func quickSamplerWindow() throws -> AXUIElement {
        let app = AXUIElementCreateApplication(processID)
        let windows = children(app, attribute: kAXWindowsAttribute)
        let found = windows.filter { window in
            nodes(window, limit: 800).contains { element in
                [string(element, kAXTitleAttribute), string(element, kAXValueAttribute), string(element, kAXDescriptionAttribute)].compactMap { $0 }.contains { $0.trimmingCharacters(in: .whitespacesAndNewlines) == "Quick Sampler" }
            }
        }
        guard found.count == 1 else { throw QuickSamplerVisualFailure("Expected one Logic-owned Quick Sampler editor, found \(found.count). Close unrelated sampler editors before retrying the test.") }
        return found[0]
    }
    private func requireForeground() throws {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == processID else { throw QuickSamplerVisualFailure("Logic lost foreground focus before the visual control action.") }
    }
    private func click(_ point: CGPoint) throws {
        try requireForeground()
        guard CGPreflightPostEventAccess(), let down=CGEvent(mouseEventSource:nil, mouseType:.leftMouseDown, mouseCursorPosition:point, mouseButton:.left), let up=CGEvent(mouseEventSource:nil, mouseType:.leftMouseUp, mouseCursorPosition:point, mouseButton:.left) else { throw QuickSamplerVisualFailure("Mouse-event permission or construction failed.") }
        down.post(tap:.cghidEventTap); up.post(tap:.cghidEventTap)
    }
    private func drag(from: CGPoint, to: CGPoint) throws {
        try requireForeground()
        guard CGPreflightPostEventAccess(), let down=CGEvent(mouseEventSource:nil, mouseType:.leftMouseDown, mouseCursorPosition:from, mouseButton:.left), let move=CGEvent(mouseEventSource:nil, mouseType:.leftMouseDragged, mouseCursorPosition:to, mouseButton:.left), let up=CGEvent(mouseEventSource:nil, mouseType:.leftMouseUp, mouseCursorPosition:to, mouseButton:.left) else { throw QuickSamplerVisualFailure("Root value gesture could not be constructed.") }
        down.post(tap:.cghidEventTap); move.post(tap:.cghidEventTap); up.post(tap:.cghidEventTap)
    }
    private func perform(_ item: AXUIElement, preferred: String) throws {
        try requireForeground()
        var names: CFArray?
        AXUIElementCopyActionNames(item, &names)
        let actions = (names as? [String]) ?? []
        let action = actions.contains(preferred) ? preferred : kAXPressAction
        guard actions.contains(action), AXUIElementPerformAction(item, action as CFString) == .success else { throw QuickSamplerVisualFailure("The identified native view/control action failed.") }
    }
    private func nodes(_ root: AXUIElement, limit: Int = 1200, maximumDepth: Int = 12) -> [AXUIElement] {
        var queue: [(AXUIElement,Int)] = [(root,0)], result: [AXUIElement] = []
        var index = 0
        while index < queue.count && index < limit {
            let item=queue[index]; index += 1; result.append(item.0)
            AXUIElementSetMessagingTimeout(item.0, 0.10)
            if item.1 < maximumDepth { for child in children(item.0) { queue.append((child,item.1+1)) } }
        }
        return result
    }
    private func children(_ root: AXUIElement, attribute: String = kAXChildrenAttribute) -> [AXUIElement] {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(root, attribute as CFString, &value) == .success else { return [] }
        return (value as? [AXUIElement]) ?? []
    }
    private func element(_ root: AXUIElement, _ attribute: String) -> AXUIElement? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(root, attribute as CFString, &value) == .success, let value, CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        return unsafeBitCast(value, to: AXUIElement.self)
    }
    private func string(_ root: AXUIElement, _ attribute: String) -> String? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(root, attribute as CFString, &value) == .success else { return nil }
        if let text=value as? String { return text }; if let n=value as? NSNumber { return n.stringValue }; return nil
    }
    private func number(_ root: AXUIElement, _ attribute: String) -> Double? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(root, attribute as CFString, &value) == .success else { return nil }; return (value as? NSNumber)?.doubleValue
    }
    private func settable(_ root: AXUIElement) -> Bool {
        var flag=DarwinBoolean(false); return AXUIElementIsAttributeSettable(root, kAXValueAttribute as CFString, &flag) == .success && flag.boolValue
    }
    private func axFrame(_ root: AXUIElement) -> CGRect? {
        var p: CFTypeRef?, s: CFTypeRef?
        guard AXUIElementCopyAttributeValue(root,kAXPositionAttribute as CFString,&p) == .success, AXUIElementCopyAttributeValue(root,kAXSizeAttribute as CFString,&s) == .success, let p, let s, CFGetTypeID(p) == AXValueGetTypeID(), CFGetTypeID(s) == AXValueGetTypeID() else { return nil }
        var point=CGPoint.zero, size=CGSize.zero
        guard AXValueGetValue(unsafeBitCast(p,to:AXValue.self),.cgPoint,&point), AXValueGetValue(unsafeBitCast(s,to:AXValue.self),.cgSize,&size), size.width>0, size.height>0 else { return nil }
        return CGRect(origin:point,size:size)
    }
    private func screenBox(_ box: CGRect, window: CGRect) -> CGRect {
        CGRect(x:window.minX+box.minX*window.width, y:window.minY+(1-box.maxY)*window.height, width:box.width*window.width, height:box.height*window.height)
    }
    private func unique(_ tokens: [Token], _ name: String) throws -> Token {
        guard tokens.count == 1 else { throw QuickSamplerVisualFailure("Visual \(name) is absent or ambiguous: \(tokens.count) matches.") }; return tokens[0]
    }
    static func midiNumber(for text: String) -> Int? {
        let normalized=text.uppercased().replacingOccurrences(of:"♯",with:"#").replacingOccurrences(of:"♭",with:"B")
        guard let first=normalized.first, let base=["C":0,"D":2,"E":4,"F":5,"G":7,"A":9,"B":11][String(first)] else { return nil }
        var rest=String(normalized.dropFirst()), accidental=0
        if rest.hasPrefix("#") { accidental=1; rest.removeFirst() } else if rest.hasPrefix("B") { accidental = -1; rest.removeFirst() }
        guard let octave=Int(rest) else { return nil }
        let midi=(octave+2)*12+base+accidental
        return (0...127).contains(midi) ? midi : nil
    }
    static func runStaticSelfTests() throws {
        guard midiNumber(for:"C3") == 60, midiNumber(for:"E3") == 64, midiNumber(for:"A2") == 57, midiNumber(for:"C#3") == 61, midiNumber(for:"Db3") == 61, midiNumber(for:"noise") == nil else { throw QuickSamplerVisualFailure("Root label numeric identity self-test failed.") }
    }
}
private extension CGRect { var center: CGPoint { CGPoint(x:midX,y:midY) } }
