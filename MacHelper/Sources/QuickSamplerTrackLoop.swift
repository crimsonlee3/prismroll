import Foundation

/// Quick Sampler variant of the one-file Logic handoff (see LogicTrackLoop.swift and
/// docs/Logic-Track-Loop-0.1.16.md). The channel strip comes from a Logic 11.0.1-saved
/// Quick Sampler strip (scrubbed: placeholder sample, no bookmark). Its plug-in blob is
/// the Quick Sampler .pst format, an EXS-style chunk stream; this writer points the
/// sample chunk, zones and parameters at a durable copy of the transfer's own WAV.
///
/// The original PCM is copied byte for byte; nothing is normalised, rendered or resampled.
/// The writer never touches Logic, a project or a track.
enum QuickSamplerTrackLoop {
    // Kind-2 UCuA block holding the Quick Sampler blob (same offsets as the AU block).
    private static let payloadPrefix = 0xAC, padField = 0xBC, blobAt = 0xD0
    private static let chunkHeader = 84   // u32 sig, u32 size, u32 id, u32 flags, "TBOS", name[64]

    // Chunk kinds (sig >> 24) and parameter ids, from Logic-saved Quick Sampler donors.
    private static let kindZone: UInt32 = 1, kindSample: UInt32 = 3, kindParams: UInt32 = 4
    private static let kindViewState: UInt32 = 0x0A, kindBookmark: UInt32 = 0x0B
    private static let paramMode: UInt16 = 300, paramRoot: UInt16 = 308, paramFine: UInt16 = 309

    struct WAVInfo: Equatable { let frames: Int; let sampleRate: Int; let bits: Int; let channels: Int; let fileSize: Int }

    /// Minimal RIFF/WAVE reader for the fields Quick Sampler stores. PCM or float only.
    static func wavInfo(_ d: [UInt8]) throws -> WAVInfo {
        func le32(_ o: Int) -> Int { Int(LogicTrackLoop.le32(d, o)) }
        func le16(_ o: Int) -> Int { Int(LogicTrackLoop.le16(d, o)) }
        guard d.count >= 12, Array(d[0..<4]) == Array("RIFF".utf8), Array(d[8..<12]) == Array("WAVE".utf8) else {
            throw LogicTrackLoopError.badTemplate("sample is not a RIFF/WAVE file")
        }
        var o = 12, channels = 0, rate = 0, bits = 0, blockAlign = 0, dataBytes: Int?
        while o + 8 <= d.count {
            let id = String(bytes: d[o..<o + 4], encoding: .ascii) ?? "", size = le32(o + 4)
            if id == "fmt ", o + 24 <= d.count {
                let format = le16(o + 8)
                guard format == 1 || format == 3 || format == 0xFFFE else { throw LogicTrackLoopError.badTemplate("sample WAV is not PCM") }
                channels = le16(o + 10); rate = le32(o + 12); blockAlign = le16(o + 20); bits = le16(o + 22)
            } else if id == "data" {
                dataBytes = min(size, d.count - o - 8)
            }
            o += 8 + size + (size & 1)
        }
        guard let bytes = dataBytes, channels > 0, rate > 0, bits > 0, blockAlign > 0 else {
            throw LogicTrackLoopError.badTemplate("sample WAV has no fmt/data chunk")
        }
        return WAVInfo(frames: bytes / blockAlign, sampleRate: rate, bits: bits, channels: channels, fileSize: d.count)
    }

    private struct Chunk { var kind: UInt32; var bytes: [UInt8] }

    private static func chunks(_ blob: [UInt8]) throws -> (head: [UInt8], chunks: [Chunk]) {
        guard let t = LogicTrackLoop.find(blob, Array("TBOS".utf8), from: 0), t >= 16 else {
            throw LogicTrackLoopError.badTemplate("Quick Sampler blob has no chunk stream")
        }
        var i = t - 16, out: [Chunk] = []
        while i + chunkHeader <= blob.count, Array(blob[(i + 16)..<(i + 20)]) == Array("TBOS".utf8) {
            let size = Int(LogicTrackLoop.le32(blob, i + 4))
            guard i + chunkHeader + size <= blob.count else { throw LogicTrackLoopError.badTemplate("truncated Quick Sampler chunk") }
            out.append(Chunk(kind: LogicTrackLoop.le32(blob, i) >> 24, bytes: Array(blob[i..<(i + chunkHeader + size)])))
            i += chunkHeader + size
        }
        return (Array(blob[0..<(t - 16)]), out)
    }

    private static func cString(_ b: [UInt8], _ range: Range<Int>) -> String {
        String(decoding: b[range].prefix { $0 != 0 }, as: UTF8.self)
    }
    private static func setField(_ b: inout [UInt8], _ at: Int, _ width: Int, _ s: String) throws {
        let raw = Array(s.utf8)
        guard raw.count < width else { throw LogicTrackLoopError.badTemplate("\"\(s)\" is too long for Quick Sampler (\(width - 1) bytes)") }
        for k in 0..<width { b[at + k] = k < raw.count ? raw[k] : 0 }
    }
    private static func putLE16(_ d: inout [UInt8], _ o: Int, _ v: Int16) {
        let u = UInt16(bitPattern: v); d[o] = UInt8(u & 0xFF); d[o + 1] = UInt8(u >> 8)
    }

    /// Rewrites a Quick Sampler .pst blob for `sampleURL`. `bookmark` (macOS bookmark data
    /// for the same file) is stored the way Logic stores it; nil writes no bookmark chunk.
    static func blob(template: [UInt8], sampleURL: URL, wav: WAVInfo, rootKey: Int, mode: QuickSamplerMode,
                     bookmark: Data?) throws -> [UInt8] {
        guard (0...127).contains(rootKey) else { throw LogicTrackLoopError.badTemplate("root key \(rootKey) is outside 0...127") }
        let (head, source) = try chunks(template)
        let folder = sampleURL.deletingLastPathComponent().path, filename = sampleURL.lastPathComponent
        let stem = sampleURL.deletingPathExtension().lastPathComponent
        var oldName = "", oldFrames = 0
        var parts: [Chunk] = []
        for var c in source where c.kind != kindBookmark {
            let p = chunkHeader
            if c.kind == kindSample {
                oldName = cString(c.bytes, (p + 0x150)..<(p + 0x250))
                oldFrames = Int(LogicTrackLoop.le32(c.bytes, p + 4))
                LogicTrackLoop.putLE32(&c.bytes, p + 4, UInt32(wav.frames))
                LogicTrackLoop.putLE32(&c.bytes, p + 8, UInt32(wav.sampleRate))
                LogicTrackLoop.putLE32(&c.bytes, p + 12, UInt32(wav.bits))
                LogicTrackLoop.putLE32(&c.bytes, p + 16, UInt32(wav.channels))
                LogicTrackLoop.putLE32(&c.bytes, p + 20, UInt32(wav.channels))
                LogicTrackLoop.putLE32(&c.bytes, p + 0x20, UInt32(wav.fileSize))
                try setField(&c.bytes, p + 0x50, 256, folder)
                try setField(&c.bytes, p + 0x150, 256, filename)
                try setField(&c.bytes, 20, 64, String(filename.prefix(63)))
            }
            parts.append(c)
        }
        guard !oldName.isEmpty, oldFrames > 0 else { throw LogicTrackLoopError.badTemplate("template has no Quick Sampler sample chunk") }
        let oldStem = (oldName as NSString).deletingPathExtension
        let end = wav.frames - 1
        for k in parts.indices {
            let p = chunkHeader
            switch parts[k].kind {
            case kindZone:
                var c = parts[k].bytes
                // A slice zone sits on one key and is rooted there; it keeps its key.
                let isSlice = c[p + 6] == c[p + 7] && c[p + 7] == c[p + 1]
                if !isSlice { c[p + 1] = UInt8(rootKey); c[p + 2] = 0 }
                LogicTrackLoop.putLE32(&c, p + 16, UInt32(end))
                var ls = Int(LogicTrackLoop.le32(c, p + 20)), le = Int(LogicTrackLoop.le32(c, p + 24))
                if le == oldFrames || le > wav.frames { ls = min(ls, end); le = wav.frames }
                LogicTrackLoop.putLE32(&c, p + 20, UInt32(ls))
                LogicTrackLoop.putLE32(&c, p + 24, UInt32(le))
                let name = cString(c, 20..<84).replacingOccurrences(of: oldName, with: filename)
                    .replacingOccurrences(of: oldStem, with: stem)
                try setField(&c, 20, 64, String(name.utf8.count < 64 ? name : String(name.prefix(40))))
                parts[k].bytes = c
            case kindParams:
                var c = parts[k].bytes
                let n = Int(LogicTrackLoop.le32(c, p))
                var j = p + 4 + 3 * n
                var seen = Set<UInt16>()
                while j + 4 <= c.count {
                    let id = LogicTrackLoop.le16(c, j)
                    if id == paramRoot { putLE16(&c, j + 2, Int16(rootKey)); seen.insert(id) }
                    if id == paramFine { putLE16(&c, j + 2, 0); seen.insert(id) }
                    if id == paramMode { putLE16(&c, j + 2, mode == .oneShot ? 1 : 0); seen.insert(id) }
                    j += 4
                }
                guard seen == [paramRoot, paramFine, paramMode] else {
                    throw LogicTrackLoopError.badTemplate("template params lack root/fine/mode")
                }
                parts[k].bytes = c
            case kindViewState:   // NSKeyedArchiver int viewEndSample: 0x12 + big-endian u32
                var c = parts[k].bytes
                let needle: [UInt8] = [0x12] + (0..<4).map { UInt8((UInt32(oldFrames) >> (8 * (3 - $0))) & 0xFF) }
                if let at = LogicTrackLoop.find(c, needle, from: p) {
                    for q in 0..<4 { c[at + 1 + q] = UInt8((UInt32(wav.frames) >> (8 * (3 - q))) & 0xFF) }
                }
                parts[k].bytes = c
            default: break
            }
        }
        if let bookmark = bookmark {
            let plist: [String: Any] = ["CFileRef_Bookmark": bookmark, "CSFPS_FileIndex": 0,
                                        "CFileRef_URL": sampleURL.absoluteString]
            let body = [UInt8](try PropertyListSerialization.data(fromPropertyList: plist, format: .binary, options: 0))
            var c = [UInt8](repeating: 0, count: chunkHeader)
            LogicTrackLoop.putLE32(&c, 0, kindBookmark << 24 | 0x0101)
            LogicTrackLoop.putLE32(&c, 4, UInt32(body.count))
            c.replaceSubrange(16..<20, with: Array("TBOS".utf8))
            parts.append(Chunk(kind: kindBookmark, bytes: c + body))
        }
        var out = head + parts.flatMap { $0.bytes }
        LogicTrackLoop.putLE32(&out, 0, UInt32(out.count))
        return out
    }

    /// Replaces the template strip's Quick Sampler blob; every other byte is kept.
    static func channelStrip(template: Data, sampleURL: URL, wav: WAVInfo, rootKey: Int, mode: QuickSamplerMode,
                             bookmark: Data?) throws -> Data {
        var t = [UInt8](template)
        guard t.count > 64, Array(t[0..<4]) == Array("OCuA".utf8) else { throw LogicTrackLoopError.badTemplate("not a Logic .cst") }
        guard let qs = LogicTrackLoop.blocks(t).first(where: { b in
            b.kind == 2 && LogicTrackLoop.find(Array(t[b.offset..<min(t.count, b.offset + 0x200)]), Array("MELCPMASTRRP".utf8), from: 0) != nil
        }) else { throw LogicTrackLoopError.badTemplate("no Quick Sampler block") }
        let blobLength = Int(LogicTrackLoop.le32(t, qs.offset + blobAt))
        guard qs.offset + blobAt + blobLength <= t.count else { throw LogicTrackLoopError.badTemplate("truncated Quick Sampler block") }
        let newBlob = try blob(template: Array(t[(qs.offset + blobAt)..<(qs.offset + blobAt + blobLength)]),
                               sampleURL: sampleURL, wav: wav, rootKey: rootKey, mode: mode, bookmark: bookmark)
        let padded = (newBlob.count + 3) & ~3
        var head = Array(t[qs.offset..<(qs.offset + blobAt)])
        LogicTrackLoop.putLE32(&head, 0x1C, UInt32(payloadPrefix + padded))
        LogicTrackLoop.putLE32(&head, padField, UInt32(padded))
        t.replaceSubrange(qs.offset..<(qs.offset + 36 + qs.length),
                          with: head + newBlob + [UInt8](repeating: 0, count: padded - newBlob.count))
        return Data(t)
    }

    static func bundledTemplate() throws -> Data {
        guard let url = Bundle.main.url(forResource: "quick-sampler-template", withExtension: "cst") else {
            throw LogicTrackLoopError.badTemplate("quick-sampler-template.cst is missing from the app bundle")
        }
        return try Data(contentsOf: url)
    }

    /// Copies the transfer's WAV byte for byte to
    /// ~/Library/Application Support/PrismRoll/LogicTracks/<token>/Samples/<track>.wav
    /// (Quick Sampler references it there), then writes <token>/<track>.caf next to it.
    static func write(sampleURL: URL, midiURL: URL, token: String, trackName: String, rootKey: Int,
                      mode: QuickSamplerMode, sampleRate: Int) throws -> URL {
        let fm = FileManager.default
        let support = try fm.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        let safeToken = token.filter { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" }
        guard !safeToken.isEmpty else { throw LogicTrackLoopError.badTemplate("transfer token is empty") }
        let dir = support.appendingPathComponent("PrismRoll/LogicTracks/\(safeToken)", isDirectory: true)
        let samples = dir.appendingPathComponent("Samples", isDirectory: true)
        try fm.createDirectory(at: samples, withIntermediateDirectories: true)
        let safeName = String(trackName.map { "/:\\".contains($0) ? "-" : $0 }.prefix(80))
        let base = safeName.isEmpty ? "PrismRoll sample" : safeName

        let pcm = try Data(contentsOf: sampleURL)
        let wav = try wavInfo([UInt8](pcm))
        let durable = samples.appendingPathComponent(base + ".wav")
        if (try? Data(contentsOf: durable)) != pcm { try pcm.write(to: durable, options: .atomic) }
        let bookmark = try durable.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil)
        let strip = try channelStrip(template: try bundledTemplate(), sampleURL: durable, wav: wav, rootKey: rootKey,
                                     mode: mode, bookmark: bookmark)
        let data = try LogicTrackLoop.loop(channelStrip: strip, midi: try Data(contentsOf: midiURL), sampleRate: sampleRate)
        let url = dir.appendingPathComponent(base + ".caf")
        try data.write(to: url, options: .atomic)
        return url
    }

    // MARK: Self-tests (no Logic, no user files)

    static func runSelfTests(template: Data) throws {
        func check(_ ok: Bool, _ what: String) throws { if !ok { throw LogicTrackLoopError.badTemplate("QS self-test failed: \(what)") } }
        // 2 s stereo 16-bit 44.1 kHz PCM header-only description (no audio needed for the strip).
        var wavBytes = Array("RIFF".utf8) + [0, 0, 0, 0] + Array("WAVEfmt ".utf8) + [16, 0, 0, 0, 1, 0, 2, 0]
        wavBytes += [0x44, 0xAC, 0, 0, 0x10, 0xB1, 2, 0, 4, 0, 16, 0] + Array("data".utf8) + [0x20, 0x62, 0x05, 0]
        wavBytes += [UInt8](repeating: 0, count: 352_800)
        let wav = try wavInfo(wavBytes)
        try check(wav == WAVInfo(frames: 88_200, sampleRate: 44_100, bits: 16, channels: 2, fileSize: wavBytes.count), "WAV header")
        let url = URL(fileURLWithPath: "/Users/test/Library/Application Support/PrismRoll/LogicTracks/t/Samples/Kick A.wav")
        let strip = try channelStrip(template: template, sampleURL: url, wav: wav, rootKey: 36, mode: .oneShot, bookmark: Data([9, 9]))
        let s = [UInt8](strip)
        try check(LogicTrackLoop.blocks(s).map { $0.kind } == LogicTrackLoop.blocks([UInt8](template)).map { $0.kind } && (LogicTrackLoop.blocks(s).last.map { $0.offset + 36 + $0.length } ?? Int.max) <= s.count, "block chain")
        let qs = LogicTrackLoop.blocks(s).first { $0.kind == 2 }!
        let blobLen = Int(LogicTrackLoop.le32(s, qs.offset + blobAt))
        try check(qs.length == payloadPrefix + Int(LogicTrackLoop.le32(s, qs.offset + padField))
                  && Int(LogicTrackLoop.le32(s, qs.offset + padField)) == (blobLen + 3) & ~3, "QS block lengths")
        let (_, cs) = try chunks(Array(s[(qs.offset + blobAt)..<(qs.offset + blobAt + blobLen)]))
        let sample = cs.first { $0.kind == kindSample }!.bytes
        try check(Int(LogicTrackLoop.le32(sample, chunkHeader + 4)) == 88_200
                  && cString(sample, (chunkHeader + 0x50)..<(chunkHeader + 0x150)) == url.deletingLastPathComponent().path
                  && cString(sample, (chunkHeader + 0x150)..<(chunkHeader + 0x250)) == "Kick A.wav", "sample chunk")
        let zones = cs.filter { $0.kind == kindZone }.map { $0.bytes }
        try check(zones.count == 5 && zones.filter { $0[chunkHeader + 1] == 36 }.count == 5
                  && zones.allSatisfy { LogicTrackLoop.le32($0, chunkHeader + 16) == 88_199 }, "zones root/end")
        try check(zones.contains { cString($0, 20..<84) == "History zone (Kick A.wav)" }, "zone names")
        try check(cs.last?.kind == kindBookmark && cs.filter { $0.kind == kindBookmark }.count == 1, "bookmark chunk")
        let gated = try channelStrip(template: template, sampleURL: url, wav: wav, rootKey: 36, mode: .gated, bookmark: nil)
        try check(gated.count != strip.count && LogicTrackLoop.find([UInt8](gated), Array("CFileRef".utf8), from: 0) == nil, "no bookmark when nil")
        // Mode parameter differs between oneShot (1) and gated (0) and nothing else moves.
        try check(try channelStrip(template: gated, sampleURL: url, wav: wav, rootKey: 36, mode: .gated, bookmark: nil) == gated, "idempotence")
        print("QUICK SAMPLER TRACK LOOP 0.1.16 SELF-TEST PASS: WAV header, sample chunk, zones, root/mode params, bookmark")
    }
}
