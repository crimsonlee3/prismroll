import Foundation
import AppKit
import ApplicationServices

/// An intentionally small, one-shot native drag source. `begin` must be called by
/// an explicit helper UI action; it never registers a global listener or starts a
/// drag by itself. The file is carried as `NSURL`, which makes AppKit publish the
/// standard file-url pasteboard representation rather than a path string.
enum NativeFileDropError: LocalizedError {
    case sourceWindowUnavailable
    case sourceViewUnavailable
    case inputPermissionDenied
    case targetLostFocus
    case eventConstructionFailed
    case destinationOutsideVisibleScreen
    case noReceivingOperation

    var errorDescription: String? {
        switch self {
        case .sourceWindowUnavailable: return "The helper source window is no longer available for the native drag."
        case .sourceViewUnavailable: return "The helper could not attach its one-shot native drag source view."
        case .inputPermissionDenied: return "macOS did not grant permission to post the bounded native drag events. Enable Accessibility for the helper, then retry."
        case .targetLostFocus: return "Logic Pro was not the foreground target immediately before the native drop; no drag was posted."
        case .eventConstructionFailed: return "macOS could not construct a native drag event."
        case .destinationOutsideVisibleScreen: return "The verified Logic destination is outside the visible display union; no drag was posted."
        case .noReceivingOperation: return "Logic did not report a receiving operation for the native file drag."
        }
    }
}

/// A source view deliberately lives in the helper window. It is not an invisible
/// system-wide cursor hack: AppKit owns the file drag session and the two Quartz
/// events merely carry that particular session to a pre-verified screen point.
final class NativeFileDrop: NSObject, NSDraggingSource {
    typealias Completion = (Result<NSDragOperation, Error>) -> Void

    private weak var presenting: NSWindow?
    private let targetProcessID: pid_t
    private let sourceView = NSView(frame: NSRect(x: 8, y: 8, width: 28, height: 22))
    private var completion: Completion?
    private var session: NSDraggingSession?
    private var didFinish = false
    private var deadlineTimer: Timer?

    init(presenting: NSWindow, targetProcessID: pid_t) {
        self.presenting = presenting
        self.targetProcessID = targetProcessID
        super.init()
        sourceView.wantsLayer = true
        sourceView.layer?.backgroundColor = NSColor.controlAccentColor.withAlphaComponent(0.01).cgColor
        sourceView.setAccessibilityElement(false)
    }

    /// Starts one actual AppKit `NSDraggingSession`, then sends a finite sequence
    /// of mouse-dragged events to the supplied *already verified* AX destination.
    /// There is no retry loop and no keyboard event path.
    func begin(fileURL: URL, destination: CGPoint, completion: @escaping Completion) {
        dispatchPrecondition(condition: .onQueue(.main))
        guard !didFinish else { return }
        self.completion = completion
        let timer = Timer(timeInterval: 15, repeats: false) { [weak self] _ in self?.finish(.failure(NativeFileDropError.noReceivingOperation)) }
        deadlineTimer = timer
        RunLoop.main.add(timer, forMode: .common)

        guard NativeFileDrop.visibleScreenUnion.contains(destination) else {
            finish(.failure(NativeFileDropError.destinationOutsideVisibleScreen))
            return
        }
        if !CGPreflightPostEventAccess() {
            // This is reached only from the explicit Experimental Create action.
            // No drag is started unless the user grants the system prompt.
            _ = CGRequestPostEventAccess()
        }
        guard CGPreflightPostEventAccess() else {
            finish(.failure(NativeFileDropError.inputPermissionDenied))
            return
        }
        guard let host = presenting, let content = host.contentView else {
            finish(.failure(NativeFileDropError.sourceWindowUnavailable))
            return
        }

        // The source must be attached to an actual helper window before AppKit
        // begins the session. It is removed as soon as AppKit reports completion.
        content.addSubview(sourceView)
        guard sourceView.window === host else {
            finish(.failure(NativeFileDropError.sourceViewUnavailable))
            return
        }
        host.makeKeyAndOrderFront(nil)

        guard let down = NSEvent.mouseEvent(with: .leftMouseDown,
                                            location: NSPoint(x: sourceView.frame.midX, y: sourceView.frame.midY),
                                            modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                            windowNumber: host.windowNumber, context: nil,
                                            eventNumber: 0, clickCount: 1, pressure: 1) else {
            finish(.failure(NativeFileDropError.eventConstructionFailed))
            return
        }

        let item = NSDraggingItem(pasteboardWriter: fileURL as NSURL)
        item.setDraggingFrame(sourceView.bounds, contents: dragImage(for: fileURL))
        session = sourceView.beginDraggingSession(with: [item], event: down, source: self)
        session?.animatesToStartingPositionsOnCancelOrFail = true

        // Apple documents that the AppKit session starts on the next run-loop
        // turn. We then foreground and verify the named Logic PID before posting
        // at most three `leftMouseDragged` events and one release.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.12) { [weak self] in
            self?.deliverDrag(to: destination)
        }
    }

    func draggingSession(_ session: NSDraggingSession,
                         sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation { .copy }

    func ignoreModifierKeys(for session: NSDraggingSession) -> Bool { true }

    func draggingSession(_ session: NSDraggingSession,
                         endedAt screenPoint: NSPoint,
                         operation: NSDragOperation) {
        if operation.isEmpty {
            finish(.failure(NativeFileDropError.noReceivingOperation))
        } else {
            finish(.success(operation))
        }
    }

    private func deliverDrag(to destination: CGPoint) {
        guard !didFinish else { return }
        guard let application = NSRunningApplication(processIdentifier: targetProcessID) else {
            finish(.failure(NativeFileDropError.targetLostFocus))
            return
        }
        application.activate(options: [.activateIgnoringOtherApps])

        DispatchQueue.main.asyncAfter(deadline: .now() + 0.10) { [weak self] in
            guard let self, !self.didFinish else { return }
            guard NSWorkspace.shared.frontmostApplication?.processIdentifier == self.targetProcessID else {
                self.finish(.failure(NativeFileDropError.targetLostFocus))
                return
            }
            guard let source = CGEventSource(stateID: .hidSystemState) else {
                self.finish(.failure(NativeFileDropError.eventConstructionFailed))
                return
            }
            // A tiny finite interpolation avoids a teleport event while remaining
            // entirely inside the already calculated source-to-target path.
            let nsStart = self.session?.draggingLocation
            let primaryTop = NSScreen.screens.first?.frame.maxY ?? 0
            let start = nsStart.map { CGPoint(x: $0.x, y: primaryTop - $0.y) } ?? destination
            let oneThird = CGPoint(x: start.x + (destination.x - start.x) / 3.0,
                                   y: start.y + (destination.y - start.y) / 3.0)
            let twoThirds = CGPoint(x: start.x + (destination.x - start.x) * 2.0 / 3.0,
                                    y: start.y + (destination.y - start.y) * 2.0 / 3.0)
            for point in [oneThird, twoThirds, destination] {
                guard let event = CGEvent(mouseEventSource: source, mouseType: .leftMouseDragged,
                                          mouseCursorPosition: point, mouseButton: .left) else {
                    self.finish(.failure(NativeFileDropError.eventConstructionFailed))
                    return
                }
                event.post(tap: .cghidEventTap)
            }
            guard let up = CGEvent(mouseEventSource: source, mouseType: .leftMouseUp,
                                   mouseCursorPosition: destination, mouseButton: .left) else {
                self.finish(.failure(NativeFileDropError.eventConstructionFailed))
                return
            }
            up.post(tap: .cghidEventTap)
        }
    }

    private func finish(_ result: Result<NSDragOperation, Error>) {
        guard !didFinish else { return }
        didFinish = true
        deadlineTimer?.invalidate(); deadlineTimer = nil
        sourceView.removeFromSuperview()
        session = nil
        let callback = completion
        completion = nil
        callback?(result)
    }

    private func dragImage(for fileURL: URL) -> NSImage {
        let size = NSSize(width: 148, height: 30)
        let image = NSImage(size: size)
        image.lockFocus()
        NSColor.controlAccentColor.withAlphaComponent(0.88).setFill()
        NSBezierPath(roundedRect: NSRect(origin: .zero, size: size), xRadius: 7, yRadius: 7).fill()
        let attributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 12, weight: .semibold), .foregroundColor: NSColor.white
        ]
        fileURL.lastPathComponent.draw(at: NSPoint(x: 10, y: 8), withAttributes: attributes)
        image.unlockFocus()
        return image
    }

    private static var visibleScreenUnion: CGRect {
        let primaryTop = NSScreen.screens.first?.frame.maxY ?? 0
        return NSScreen.screens.reduce(into: CGRect.null) { partial, screen in
            let screenCG = CGRect(x: screen.frame.minX, y: primaryTop-screen.frame.maxY, width: screen.frame.width, height: screen.frame.height)
            partial = partial.isNull ? screenCG : partial.union(screenCG)
        }
    }
}
