import Foundation
import AppKit

/// A durable, independently revalidated copy of the two fixed transfer assets.
/// It exists solely to make a native user drag reliable after the original exporter
/// location disappears; it is not a Logic destination or automation instruction.
struct TransferDragPayload {
    let bundleRoot: URL
    let sampleURL: URL
    let midiURL: URL
    let schemaVersion: Int
    let token: String
    let channelName: String
    let rootKey: Int
    let playbackMode: QuickSamplerMode
    let warnings: [String]
    let unsupportedFeatures: [String]

    var modeDisplayName: String {
        switch playbackMode {
        case .oneShot: return "One Shot"
        case .gated: return "Gated"
        }
    }

    /// Basic file dragging is deliberately narrower than an exact receiver
    /// transaction: mapping/calibration warnings do not block a user choosing a
    /// file, but source features which cannot be represented must not be hidden.
    var isDragEnabled: Bool { unsupportedFeatures.isEmpty }

    var dragDisabledReason: String {
        guard !unsupportedFeatures.isEmpty else { return "" }
        return "Unsupported source features: " + unsupportedFeatures.joined(separator: ", ")
    }

    static func materialize(from transfer: ValidatedTransfer) throws -> TransferDragPayload {
        let copiedRoot = try materializeBundle(sourceRoot: transfer.bundleRoot,
                                               manifestURL: transfer.manifestURL,
                                               sampleURL: transfer.sampleURL,
                                               midiURL: transfer.midiURL,
                                               schemaVersion: 1)
        // Re-run the existing strict validator over the persistent copy, including
        // SHA-256 checks, rather than trusting a byte-for-byte copy operation.
        let copied = try BundleValidator().load(directoryOrManifest: copiedRoot)
        return TransferDragPayload(bundleRoot: copied.bundleRoot,
                                   sampleURL: copied.sampleURL,
                                   midiURL: copied.midiURL,
                                   schemaVersion: 1,
                                   token: copied.payload.token,
                                   channelName: copied.payload.channel.name,
                                   rootKey: copied.payload.sample.rootKey,
                                   playbackMode: copied.payload.sample.playbackMode,
                                   warnings: copied.payload.warnings,
                                   unsupportedFeatures: copied.payload.unsupportedFeatures)
    }

    static func materialize(from plan: ValidatedTransferPlanV2) throws -> TransferDragPayload {
        let copiedRoot = try materializeBundle(sourceRoot: plan.bundleRoot,
                                               manifestURL: plan.manifestURL,
                                               sampleURL: plan.sampleURL,
                                               midiURL: plan.midiURL,
                                               schemaVersion: 2)
        // V2 has a deliberately separate validator. Do not downcast or relax it
        // through the V1 compatibility carrier.
        let copied = try QuickSamplerPlanValidatorV2().load(directoryOrManifest: copiedRoot)
        return TransferDragPayload(bundleRoot: copied.bundleRoot,
                                   sampleURL: copied.sampleURL,
                                   midiURL: copied.midiURL,
                                   schemaVersion: 2,
                                   token: copied.plan.token,
                                   channelName: copied.plan.channel.name,
                                   rootKey: copied.plan.sample.rootKey,
                                   playbackMode: copied.plan.sample.playbackMode,
                                   warnings: copied.plan.warnings,
                                   unsupportedFeatures: copied.plan.unsupportedFeatures)
    }

    /// The final check occurs immediately before creating the drag item. This
    /// guards against deletion or replacement after validation/staging, and never
    /// permits a symlink or an asset outside this exact persistent bundle.
    func verifiedFileURL(for asset: TransferDragAsset, sampleRate: Int = 48_000) throws -> URL {
        if asset == .logicTrack {
            // Built fresh from the just-verified persistent sample and notes on every drag.
            return try QuickSamplerTrackLoop.write(sampleURL: try verifiedFileURL(for: .sample),
                                                   midiURL: try verifiedFileURL(for: .midi),
                                                   token: token, trackName: channelName, rootKey: rootKey,
                                                   mode: playbackMode, sampleRate: sampleRate)
        }
        let fileManager = FileManager.default
        let resolvedRoot = bundleRoot.resolvingSymlinksInPath().standardizedFileURL
        let rootValues = try resolvedRoot.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        guard rootValues.isDirectory == true, rootValues.isSymbolicLink != true else {
            throw TransferError.unsafePath("Persistent drag bundle is not a plain directory")
        }

        let expectedName = asset == .sample ? "sample.wav" : "notes.mid"
        let candidate = (asset == .sample ? sampleURL : midiURL).standardizedFileURL
        guard candidate.lastPathComponent == expectedName,
              isStrictDescendant(candidate, of: resolvedRoot) else {
            throw TransferError.unsafePath("Drag asset is outside the validated persistent bundle")
        }
        guard fileManager.fileExists(atPath: candidate.path) else {
            throw TransferError.missingFile("\(expectedName) is no longer available for dragging")
        }
        let values = try candidate.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true else {
            throw TransferError.unsafePath("\(expectedName) must remain a plain non-symlink file")
        }
        let resolvedFile = candidate.resolvingSymlinksInPath().standardizedFileURL
        guard resolvedFile == candidate, isStrictDescendant(resolvedFile, of: resolvedRoot) else {
            throw TransferError.unsafePath("\(expectedName) no longer resolves inside the validated bundle")
        }
        return resolvedFile
    }

    /// A no-I/O headless check for the construction invariants which do not need a
    /// macOS application, a transfer fixture, or generated scripts.
    static func runStaticPayloadSelfTest() throws {
        let root = URL(fileURLWithPath: "/Users/test/Library/Application Support/PrismRoll Logic Transfer/Validated Drags/static-bundle",
                       isDirectory: true).standardizedFileURL
        let sample = root.appendingPathComponent("sample.wav", isDirectory: false)
        let midi = root.appendingPathComponent("notes.mid", isDirectory: false)
        let payload = TransferDragPayload(bundleRoot: root, sampleURL: sample, midiURL: midi,
                                          schemaVersion: 2, token: "static", channelName: "Static Test", rootKey: 60,
                                          playbackMode: .oneShot, warnings: [], unsupportedFeatures: [])
        guard payload.schemaVersion == 2, payload.rootKey == 60,
              payload.playbackMode == .oneShot, payload.modeDisplayName == "One Shot",
              payload.isDragEnabled,
              isStrictDescendant(payload.sampleURL, of: payload.bundleRoot),
              isStrictDescendant(payload.midiURL, of: payload.bundleRoot),
              payload.sampleURL.lastPathComponent == "sample.wav",
              payload.midiURL.lastPathComponent == "notes.mid" else {
            throw TransferDragPayloadSelfTestError("static durable-path or mode payload validation failed")
        }
        let blocked = TransferDragPayload(bundleRoot: root, sampleURL: sample, midiURL: midi,
                                          schemaVersion: 2, token: "static", channelName: "Static Test", rootKey: 60,
                                          playbackMode: .gated, warnings: [], unsupportedFeatures: ["nativeSlide"])
        guard blocked.playbackMode == .gated, !blocked.isDragEnabled,
              blocked.dragDisabledReason.contains("nativeSlide") else {
            throw TransferDragPayloadSelfTestError("unsupported native source feature did not disable drag")
        }
    }

    private static func materializeBundle(sourceRoot: URL, manifestURL: URL, sampleURL: URL,
                                          midiURL: URL, schemaVersion: Int) throws -> URL {
        let fileManager = FileManager.default
        let appSupport = try fileManager.url(for: .applicationSupportDirectory,
                                             in: .userDomainMask,
                                             appropriateFor: nil,
                                             create: true)
        let storage = appSupport.appendingPathComponent("PrismRoll Logic Transfer/Validated Drags", isDirectory: true)
        try fileManager.createDirectory(at: storage, withIntermediateDirectories: true)
        let storageValues = try storage.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        guard storageValues.isDirectory == true, storageValues.isSymbolicLink != true else {
            throw TransferError.unsafePath("Application Support drag storage must be a plain directory")
        }

        let durableParent = storage.resolvingSymlinksInPath().standardizedFileURL
        let copiedRoot = durableParent.appendingPathComponent("schema\(schemaVersion)-\(UUID().uuidString)", isDirectory: true)
        try fileManager.createDirectory(at: copiedRoot, withIntermediateDirectories: false)
        let sourceResolvedRoot = sourceRoot.resolvingSymlinksInPath().standardizedFileURL
        try copyPlainFile(manifestURL, named: "manifest.json", sourceRoot: sourceResolvedRoot, to: copiedRoot)
        try copyPlainFile(sampleURL, named: "sample.wav", sourceRoot: sourceResolvedRoot, to: copiedRoot)
        try copyPlainFile(midiURL, named: "notes.mid", sourceRoot: sourceResolvedRoot, to: copiedRoot)
        return copiedRoot
    }

    private static func copyPlainFile(_ source: URL, named expectedName: String, sourceRoot: URL, to destinationRoot: URL) throws {
        let fileManager = FileManager.default
        let candidate = source.standardizedFileURL
        guard candidate.lastPathComponent == expectedName, isStrictDescendant(candidate, of: sourceRoot) else {
            throw TransferError.unsafePath("\(expectedName) is not inside the validated source bundle")
        }
        let values = try candidate.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true else {
            throw TransferError.unsafePath("\(expectedName) source must be a plain non-symlink file")
        }
        let destination = destinationRoot.appendingPathComponent(expectedName, isDirectory: false)
        try fileManager.copyItem(at: candidate, to: destination)
        let copiedValues = try destination.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
        guard copiedValues.isRegularFile == true, copiedValues.isSymbolicLink != true else {
            throw TransferError.unsafePath("Copied \(expectedName) is not a plain file")
        }
    }

}

private func isStrictDescendant(_ candidate: URL, of root: URL) -> Bool {
    let rootPath = root.standardizedFileURL.path.hasSuffix("/")
        ? root.standardizedFileURL.path
        : root.standardizedFileURL.path + "/"
    return candidate.standardizedFileURL.path.hasPrefix(rootPath)
}

private struct TransferDragPayloadSelfTestError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

enum TransferDragAsset {
    case logicTrack
    case sample
    case midi

    var title: String {
        switch self {
        case .logicTrack: return "New Logic track: Quick Sampler + MIDI"
        case .sample: return "Manual 1: drag sample — Quick Sampler"
        case .midi: return "Manual 2: drag MIDI — same track"
        }
    }

    var filename: String {
        switch self {
        case .logicTrack: return "PrismRoll track.caf"
        case .sample: return "sample.wav"
        case .midi: return "notes.mid"
        }
    }
}

/// Two explicit AppKit drag sources. These tiles never inspect or control Logic;
/// mouseDown starts an ordinary user-owned Finder-style file drag.
final class TransferDragView: NSView {
    var onStatus: ((String) -> Void)?

    private let trackTile = TransferDragTileView(asset: .logicTrack)
    private let sampleTile = TransferDragTileView(asset: .sample)
    private let midiTile = TransferDragTileView(asset: .midi)
    private let rateLabel = NSTextField(labelWithString: "Logic project sample rate:")
    private let ratePopup = NSPopUpButton(frame: .zero, pullsDown: false)

    var selectedSampleRate: Int {
        let i = ratePopup.indexOfSelectedItem
        return LogicTrackLoop.supportedSampleRates.indices.contains(i) ? LogicTrackLoop.supportedSampleRates[i] : 48_000
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        translatesAutoresizingMaskIntoConstraints = false
        ratePopup.addItems(withTitles: LogicTrackLoop.supportedSampleRates.map { String(format: "%g kHz", Double($0) / 1000) })
        ratePopup.selectItem(at: 1)   // 48 kHz
        ratePopup.setAccessibilityLabel("Logic project sample rate for the new track file")
        ratePopup.toolTip = "Match your Logic project so Logic doesn't ask to change its sample rate."
        trackTile.sampleRate = { [weak self] in self?.selectedSampleRate ?? 48_000 }
        let rateRow = NSStackView(views: [rateLabel, ratePopup])
        rateRow.orientation = .horizontal
        rateRow.spacing = 6
        let stack = NSStackView(views: [trackTile, rateRow, sampleTile, midiTile])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor),
            stack.topAnchor.constraint(equalTo: topAnchor),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor),
            trackTile.widthAnchor.constraint(equalTo: stack.widthAnchor),
            trackTile.heightAnchor.constraint(equalToConstant: 84),
            sampleTile.widthAnchor.constraint(equalTo: stack.widthAnchor),
            midiTile.widthAnchor.constraint(equalTo: stack.widthAnchor),
            sampleTile.heightAnchor.constraint(equalToConstant: 68),
            midiTile.heightAnchor.constraint(equalToConstant: 68)
        ])
        for tile in [trackTile, sampleTile, midiTile] {
            tile.onStatus = { [weak self] message in self?.onStatus?(message) }
        }
        clear(reason: "Load and strictly validate a local transfer bundle to enable native file drags.")
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: 276) }

    func configure(with payload: TransferDragPayload) {
        trackTile.payload = payload
        sampleTile.payload = payload
        midiTile.payload = payload
    }

    func clear(reason: String) {
        trackTile.disabledReason = reason
        sampleTile.disabledReason = reason
        midiTile.disabledReason = reason
        trackTile.payload = nil
        sampleTile.payload = nil
        midiTile.payload = nil
    }
}

/// NSView is the NSDraggingSource object. The URL is checked again in mouseDown,
/// then handed to NSDraggingItem as NSURL so AppKit writes the standard fileURL
/// pasteboard representation for the receiving application.
private final class TransferDragTileView: NSView, NSDraggingSource {
    let asset: TransferDragAsset
    var onStatus: ((String) -> Void)?
    var sampleRate: () -> Int = { 48_000 }
    var disabledReason: String = "" { didSet { needsDisplay = true } }
    var payload: TransferDragPayload? {
        didSet {
            toolTip = payload?.isDragEnabled == true
                ? "Drag the persistent validated \(asset.filename) file."
                : (payload?.dragDisabledReason ?? disabledReason)
            setAccessibilityLabel(asset.title)
            needsDisplay = true
        }
    }

    init(asset: TransferDragAsset) {
        self.asset = asset
        super.init(frame: .zero)
        wantsLayer = true
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        setAccessibilityLabel(asset.title)
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private var dragIsAllowed: Bool { payload?.isDragEnabled == true }

    override func resetCursorRects() {
        if dragIsAllowed { addCursorRect(bounds, cursor: .openHand) }
    }

    override func draw(_ dirtyRect: NSRect) {
        let enabled = dragIsAllowed
        let rect = bounds.insetBy(dx: 1, dy: 1)
        let path = NSBezierPath(roundedRect: rect, xRadius: 9, yRadius: 9)
        (enabled ? NSColor.controlAccentColor.withAlphaComponent(0.20) : NSColor.disabledControlTextColor.withAlphaComponent(0.10)).setFill()
        path.fill()
        (enabled ? NSColor.controlAccentColor.withAlphaComponent(0.82) : NSColor.disabledControlTextColor.withAlphaComponent(0.40)).setStroke()
        path.lineWidth = 1.5
        path.stroke()

        let titleAttributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 16, weight: .semibold),
            .foregroundColor: enabled ? NSColor.labelColor : NSColor.disabledControlTextColor
        ]
        let detail: String
        if let payload = payload {
            if enabled && asset == .logicTrack {
                detail = "\(payload.channelName).caf • root \(payload.rootKey) • \(payload.modeDisplayName) • Drop in Logic's arrange area BELOW the last track (not on the track headers). Logic 11 makes a new Quick Sampler track with this sample and the notes."
            } else if enabled {
                detail = "Persistent validated copy • \(asset.filename) • root \(payload.rootKey) • \(payload.modeDisplayName)"
            } else {
                detail = "Disabled — \(payload.dragDisabledReason)"
            }
        } else {
            detail = "Disabled — \(disabledReason)"
        }
        let detailAttributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 11, weight: .regular),
            .foregroundColor: enabled ? NSColor.secondaryLabelColor : NSColor.disabledControlTextColor
        ]
        asset.title.draw(at: NSPoint(x: 16, y: bounds.height - 28), withAttributes: titleAttributes)
        detail.draw(in: NSRect(x: 16, y: 8, width: max(0, bounds.width - 32), height: max(0, bounds.height - 40)), withAttributes: detailAttributes)
    }

    override func mouseDown(with event: NSEvent) {
        guard let payload = payload, payload.isDragEnabled else {
            NSSound.beep()
            return
        }
        do {
            let verifiedURL = try payload.verifiedFileURL(for: asset, sampleRate: sampleRate())
            // NSURL is AppKit's standard file-url pasteboard writer. It writes the
            // public.file-url / NSPasteboard.PasteboardType.fileURL representation,
            // not a text path or an application-specific command.
            let draggingItem = NSDraggingItem(pasteboardWriter: verifiedURL as NSURL)
            draggingItem.setDraggingFrame(bounds, contents: dragImage())
            onStatus?("\(asset.title): native user drag started from the verified persistent \(verifiedURL.lastPathComponent) file. Drop it manually in Logic; this helper does not target or control a track.")
            let session = beginDraggingSession(with: [draggingItem], event: event, source: self)
            session.animatesToStartingPositionsOnCancelOrFail = true
        } catch {
            onStatus?("\(asset.title) was not started: \(error.localizedDescription) Tiles remain safe until a valid persistent copy is available.")
            NSSound.beep()
        }
    }

    func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation {
        .copy
    }

    func ignoreModifierKeys(for session: NSDraggingSession) -> Bool { true }

    func draggingSession(_ session: NSDraggingSession, endedAt screenPoint: NSPoint, operation: NSDragOperation) {
        if operation.isEmpty {
            onStatus?("\(asset.title): drag ended without a receiving operation. No Logic track, sample import, or MIDI import is asserted.")
        } else {
            let operationDescription = operation.contains(.copy) ? "copy" : "destination operation \(operation.rawValue)"
            onStatus?("\(asset.title): destination reported \(operationDescription). This only reports the native drag result; manually inspect Logic and do not treat it as proof that a sample or MIDI import succeeded.")
        }
    }

    private func dragImage() -> NSImage {
        let image = NSImage(size: bounds.size)
        image.lockFocus()
        NSColor.controlAccentColor.withAlphaComponent(0.82).setFill()
        NSBezierPath(roundedRect: NSRect(origin: .zero, size: bounds.size), xRadius: 9, yRadius: 9).fill()
        let attributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 14, weight: .semibold),
            .foregroundColor: NSColor.white
        ]
        asset.title.draw(at: NSPoint(x: 14, y: max(12, bounds.height / 2 - 8)), withAttributes: attributes)
        image.unlockFocus()
        return image
    }
}
