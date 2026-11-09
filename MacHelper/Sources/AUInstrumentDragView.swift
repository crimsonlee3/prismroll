import Foundation
import AppKit

/// A durable, revalidated carrier for two ordinary file drags. This type does
/// not contain a Logic process, AX selector, drop target, or any command.
struct AUInstrumentDragPayload {
    let transfer: ValidatedAUInstrumentTransfer
    private let validator: AUInstrumentTransferValidator

    private init(transfer: ValidatedAUInstrumentTransfer, validator: AUInstrumentTransferValidator) {
        self.transfer = transfer
        self.validator = validator
    }

    /// Stage to Application Support/PrismRoll/AUTransfers/<token> and revalidate
    /// the copied digests plus installed component identity before exposing either
    /// URL. The durable copy intentionally has no expiry policy.
    static func materialize(from transfer: ValidatedAUInstrumentTransfer,
                            validator: AUInstrumentTransferValidator = AUInstrumentTransferValidator()) throws -> AUInstrumentDragPayload {
        AUInstrumentDragPayload(transfer: try validator.materialize(transfer), validator: validator)
    }

    /// Reopens the durable bundle for every interaction, so a stale URL, replaced
    /// file, symlink, invalid MIDI, hash mismatch, or absent/mismatched AU cannot
    /// begin an AppKit drag or be revealed as a captured transfer artifact.
    func revalidated() throws -> ValidatedAUInstrumentTransfer {
        let current = try validator.load(directoryOrManifest: transfer.directory)
        guard current.manifest == transfer.manifest,
              current.directory.standardizedFileURL == transfer.directory.standardizedFileURL else {
            throw TransferError.unsafePath("Durable AU transfer no longer matches its configured source/token")
        }
        return current
    }

    func verifiedFileURL(for asset: AUInstrumentDragAsset, sampleRate: Int = 48_000) throws -> URL {
        let current = try revalidated()
        switch asset {
        case .preset: return current.presetURL
        case .midi: return current.midiURL
        case .logicTrack:
            // Built fresh from the just-revalidated preset and notes on every drag.
            return try LogicTrackLoop.write(presetURL: current.presetURL, midiURL: current.midiURL,
                                            token: current.manifest.token,
                                            trackName: current.manifest.channel.name,
                                            pluginName: current.manifest.plugin.name,
                                            sampleRate: sampleRate)
        }
    }
}

enum AUInstrumentDragAsset {
    case logicTrack
    case preset
    case midi

    var filename: String {
        switch self {
        case .logicTrack: return "PrismRoll track.caf"
        case .preset: return "instrument.aupreset"
        case .midi: return "notes.mid"
        }
    }

    var title: String {
        switch self {
        case .logicTrack: return "New Logic track: this instrument + MIDI"
        case .preset: return "Manual: drag captured preset — AU load"
        case .midi: return "Manual: drag MIDI notes — choose the target track"
        }
    }

    var fileOnlyDetail: String {
        switch self {
        case .logicTrack:
            return "Drop in Logic's arrange area BELOW the last track (not on the track headers). Logic 11 makes a new track with this AU, its sound and the notes."

        case .preset:
            return "File only: use the selected matching Audio Unit’s Settings/Open control. It does not create a Logic track."
        case .midi:
            return "Native notes.mid file only: manually choose the target track and placement."
        }
    }
}

/// Two explicit `NSDraggingSession` sources plus a Finder reveal action. This is
/// a user-owned two-step fallback: choose the exact installed AU and load the
/// preset manually, then drag MIDI. It deliberately does not claim that dropping
/// an .aupreset creates a track or that a destination accepted either file.
final class AUInstrumentDragView: NSView {
    var onStatus: ((String) -> Void)?

    private let sourceLabel = NSTextField(labelWithString: "No AU instrument transfer selected")
    private let instructionsLabel = NSTextField(wrappingLabelWithString: "Choose the exact Audio Unit manually, load its captured preset from file, then drag MIDI. No automatic Logic action is performed or proven.")
    private let revealButton = NSButton(title: "Reveal captured preset", target: nil, action: nil)
    private let trackTile = AUInstrumentDragTileView(asset: .logicTrack)
    private let rateLabel = NSTextField(labelWithString: "Logic project sample rate:")
    private let ratePopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let presetTile = AUInstrumentDragTileView(asset: .preset)
    private let midiTile = AUInstrumentDragTileView(asset: .midi)
    private var payload: AUInstrumentDragPayload?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        translatesAutoresizingMaskIntoConstraints = false

        sourceLabel.font = NSFont.systemFont(ofSize: 14, weight: .semibold)
        sourceLabel.lineBreakMode = .byTruncatingMiddle
        sourceLabel.setAccessibilityLabel("AU transfer source and token")

        instructionsLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        instructionsLabel.textColor = .secondaryLabelColor
        instructionsLabel.maximumNumberOfLines = 3
        instructionsLabel.setAccessibilityLabel("Manual transfer instructions")

        revealButton.target = self
        revealButton.action = #selector(revealCapturedPreset(_:))
        revealButton.bezelStyle = .rounded
        revealButton.setAccessibilityLabel("Reveal captured preset in Finder")

        ratePopup.addItems(withTitles: LogicTrackLoop.supportedSampleRates.map { String(format: "%g kHz", Double($0) / 1000) })
        ratePopup.selectItem(at: 1)   // 48 kHz
        ratePopup.setAccessibilityLabel("Logic project sample rate for the new track file")
        ratePopup.toolTip = "Match your Logic project so Logic doesn't ask to change its sample rate."
        ratePopup.target = self
        ratePopup.action = #selector(rateChanged(_:))
        trackTile.sampleRate = { [weak self] in self?.selectedSampleRate ?? 48_000 }
        let rateRow = NSStackView(views: [rateLabel, ratePopup])
        rateRow.orientation = .horizontal
        rateRow.spacing = 6

        let header = NSStackView(views: [sourceLabel, instructionsLabel, revealButton])
        header.orientation = .vertical
        header.alignment = .leading
        header.spacing = 5

        let tiles = NSStackView(views: [trackTile, rateRow, presetTile, midiTile])
        tiles.orientation = .vertical
        tiles.alignment = .leading
        tiles.spacing = 9

        let stack = NSStackView(views: [header, tiles])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 12
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor),
            stack.topAnchor.constraint(equalTo: topAnchor),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor),
            trackTile.widthAnchor.constraint(equalTo: stack.widthAnchor),
            trackTile.heightAnchor.constraint(equalToConstant: 84),
            presetTile.widthAnchor.constraint(equalTo: stack.widthAnchor),
            midiTile.widthAnchor.constraint(equalTo: stack.widthAnchor),
            presetTile.heightAnchor.constraint(equalToConstant: 72),
            midiTile.heightAnchor.constraint(equalToConstant: 72),
            instructionsLabel.widthAnchor.constraint(equalTo: stack.widthAnchor)
        ])
        for tile in [trackTile, presetTile, midiTile] {
            tile.onStatus = { [weak self] message in self?.onStatus?(message) }
        }
        clear(reason: "Load a strictly validated AU instrument transfer to enable manual preset/MIDI file drags.")
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: 396) }

    var selectedSampleRate: Int {
        let i = ratePopup.indexOfSelectedItem
        return LogicTrackLoop.supportedSampleRates.indices.contains(i) ? LogicTrackLoop.supportedSampleRates[i] : 48_000
    }

    @objc private func rateChanged(_ sender: Any?) {
        onStatus?("New-track file will be written at \(selectedSampleRate) Hz.")
    }

    /// Convenience for a parent controller that has just validated a source
    /// bundle. This immediately creates the persistent verified copy rather than
    /// allowing a drag from the exporter’s potentially transient location.
    func configure(with transfer: ValidatedAUInstrumentTransfer,
                   validator: AUInstrumentTransferValidator = AUInstrumentTransferValidator()) throws {
        configure(with: try AUInstrumentDragPayload.materialize(from: transfer, validator: validator))
    }

    func configure(with payload: AUInstrumentDragPayload) {
        self.payload = payload
        let transfer = payload.transfer
        sourceLabel.stringValue = "Source: \(transfer.manifest.channel.name)  •  Token: \(transfer.manifest.token)"
        let presetName = transfer.presetName.map { " Preset: \($0)." } ?? " Preset name was not supplied by the AU file."
        instructionsLabel.stringValue = "Installed AU: \(transfer.installedName).\(presetName) Drag the top tile into Logic below the last track for a new track with this instrument and the notes. The two manual tiles are the old fallback."
        revealButton.isEnabled = transfer.isNativeDragEligible
        revealButton.toolTip = transfer.isNativeDragEligible
            ? "Reveal the durable, captured instrument.aupreset file in Finder."
            : transfer.nativeDragDisabledReason
        trackTile.payload = payload
        presetTile.payload = payload
        midiTile.payload = payload
        if !transfer.displayWarnings.isEmpty {
            onStatus?("AU transfer ready for manual two-step use. Warnings: \(transfer.displayWarnings.joined(separator: " • "))")
        }
    }

    func clear(reason: String) {
        payload = nil
        sourceLabel.stringValue = "No AU instrument transfer selected"
        instructionsLabel.stringValue = "Choose the exact Audio Unit manually, load its captured preset from file, then drag MIDI. No automatic Logic action is performed or proven."
        revealButton.isEnabled = false
        revealButton.toolTip = reason
        trackTile.payload = nil
        presetTile.payload = nil
        midiTile.payload = nil
        trackTile.disabledReason = reason
        presetTile.disabledReason = reason
        midiTile.disabledReason = reason
    }

    @objc private func revealCapturedPreset(_ sender: Any?) {
        guard let payload else {
            NSSound.beep()
            return
        }
        do {
            let url = try payload.verifiedFileURL(for: .preset)
            // Finder reveal is intentionally not a host action. It makes the
            // user-visible file available for the AU’s documented/manual loader.
            NSWorkspace.shared.activateFileViewerSelecting([url])
            onStatus?("Revealed verified \(url.lastPathComponent) in Finder. Manually select the exact matching AU and use its Settings/Open control; revealing this file does not create or modify a Logic track.")
        } catch {
            onStatus?("Preset reveal was blocked: \(error.localizedDescription)")
            NSSound.beep()
        }
    }
}

/// AppKit writes NSURL as a standard public.file-url pasteboard item. A tile has
/// no destination process ID and cannot select, create, or modify a Logic track.
private final class AUInstrumentDragTileView: NSView, NSDraggingSource {
    let asset: AUInstrumentDragAsset
    var onStatus: ((String) -> Void)?
    var sampleRate: () -> Int = { 48_000 }
    var disabledReason = "" { didSet { needsDisplay = true } }
    var payload: AUInstrumentDragPayload? {
        didSet {
            setAccessibilityLabel(asset.title)
            toolTip = isEnabledForDrag
                ? "Drag the verified durable \(asset.filename) file. \(asset.fileOnlyDetail)"
                : (payload?.transfer.nativeDragDisabledReason ?? disabledReason)
            needsDisplay = true
        }
    }

    init(asset: AUInstrumentDragAsset) {
        self.asset = asset
        super.init(frame: .zero)
        wantsLayer = true
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        setAccessibilityLabel(asset.title)
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private var isEnabledForDrag: Bool { payload?.transfer.isNativeDragEligible == true }

    override func resetCursorRects() {
        if isEnabledForDrag { addCursorRect(bounds, cursor: .openHand) }
    }

    override func draw(_ dirtyRect: NSRect) {
        let enabled = isEnabledForDrag
        let rect = bounds.insetBy(dx: 1, dy: 1)
        let shape = NSBezierPath(roundedRect: rect, xRadius: 9, yRadius: 9)
        (enabled ? NSColor.controlAccentColor.withAlphaComponent(0.18) : NSColor.disabledControlTextColor.withAlphaComponent(0.10)).setFill()
        shape.fill()
        (enabled ? NSColor.controlAccentColor.withAlphaComponent(0.82) : NSColor.disabledControlTextColor.withAlphaComponent(0.40)).setStroke()
        shape.lineWidth = 1.5
        shape.stroke()

        let titleAttributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 14, weight: .semibold),
            .foregroundColor: enabled ? NSColor.labelColor : NSColor.disabledControlTextColor
        ]
        let detailAttributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 10.5, weight: .regular),
            .foregroundColor: enabled ? NSColor.secondaryLabelColor : NSColor.disabledControlTextColor
        ]
        let detail: String
        if let transfer = payload?.transfer {
            detail = enabled
                ? "\(asset.filename) • persistent verified copy • \(asset.fileOnlyDetail)"
                : "Disabled — \(transfer.nativeDragDisabledReason)"
        } else {
            detail = "Disabled — \(disabledReason)"
        }
        asset.title.draw(at: NSPoint(x: 14, y: bounds.height - 27), withAttributes: titleAttributes)
        detail.draw(in: NSRect(x: 14, y: 6, width: max(0, bounds.width - 28), height: max(0, bounds.height - 38)), withAttributes: detailAttributes)
    }

    override func mouseDown(with event: NSEvent) {
        guard let payload, isEnabledForDrag else {
            NSSound.beep()
            return
        }
        do {
            let fileURL = try payload.verifiedFileURL(for: asset, sampleRate: sampleRate())
            let draggingItem = NSDraggingItem(pasteboardWriter: fileURL as NSURL)
            draggingItem.setDraggingFrame(bounds, contents: dragImage())
            onStatus?("\(asset.title): native user file drag began for verified \(fileURL.lastPathComponent). \(asset.fileOnlyDetail) No Logic track creation, targeting, or preset application is asserted.")
            let session = beginDraggingSession(with: [draggingItem], event: event, source: self)
            session.animatesToStartingPositionsOnCancelOrFail = true
        } catch {
            onStatus?("\(asset.title) was not started: \(error.localizedDescription).")
            NSSound.beep()
        }
    }

    func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation {
        .copy
    }

    func ignoreModifierKeys(for session: NSDraggingSession) -> Bool { true }

    func draggingSession(_ session: NSDraggingSession, endedAt screenPoint: NSPoint, operation: NSDragOperation) {
        if operation.isEmpty {
            onStatus?("\(asset.title): drag ended without a receiver. No Logic import, AU preset load, or track creation occurred.")
        } else {
            let reported = operation.contains(.copy) ? "copy" : "destination operation \(operation.rawValue)"
            onStatus?("\(asset.title): destination reported \(reported). This is only native file-drag dispatch evidence, not proof that Logic loaded a preset, imported MIDI, or created a track.")
        }
    }

    private func dragImage() -> NSImage {
        let image = NSImage(size: bounds.size)
        image.lockFocus()
        NSColor.controlAccentColor.withAlphaComponent(0.82).setFill()
        NSBezierPath(roundedRect: NSRect(origin: .zero, size: bounds.size), xRadius: 9, yRadius: 9).fill()
        let attributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 13, weight: .semibold),
            .foregroundColor: NSColor.white
        ]
        asset.filename.draw(at: NSPoint(x: 14, y: max(11, bounds.height / 2 - 8)), withAttributes: attributes)
        image.unlockFocus()
        return image
    }
}
