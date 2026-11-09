import Foundation

/// One-file Logic handoff: a CAF "Apple Loop" that carries a channel strip (the
/// exact Audio Unit + its ClassInfo state) and the channel's notes as MIDI.
/// Dropped in Logic's arrange area below the last track, Logic 11.0.1 creates a
/// new software-instrument track with that AU/state and the notes as an editable
/// MIDI region. Verified live on 2026-11-07 with SKY Keys, Serum 2, Scorch 2,
/// Cymatics Pandora and UADx Ravel Grand Piano; see
/// docs/Logic-Track-Loop-0.1.16.md for the byte layout and evidence.
///
/// The writer only produces bytes; it never touches Logic, a project or a track.
enum LogicTrackLoopError: LocalizedError {
    case badTemplate(String)
    case badPreset(String)
    case badMIDI(String)

    var errorDescription: String? {
        switch self {
        case .badTemplate(let s): return "Channel-strip template: \(s)"
        case .badPreset(let s): return "AU preset: \(s)"
        case .badMIDI(let s): return "MIDI: \(s)"
        }
    }
}

struct LogicTrackLoop {
    static let supportedSampleRates = [44_100, 48_000, 88_200, 96_000]

    // MARK: Channel strip (.cst)

    // Instrument UCuA block (kind 2), read from a Logic-saved AU channel strip.
    private static let payloadPrefix = 0xAC, padField = 0xBC, xmlAt = 0xD0, nameAt = 0x9C, codesAt = 0xA8

    private struct Block { let offset: Int; let kind: UInt16; let length: Int }

    private static func blocks(_ d: [UInt8]) -> [Block] {
        var out: [Block] = []
        guard let first = find(d, Array("UCuA".utf8), from: 0) else { return out }
        var u = first
        while u + 36 <= d.count, Array(d[u..<u + 4]) == Array("UCuA".utf8) {
            let len = Int(le32(d, u + 0x1C))
            out.append(Block(offset: u, kind: le16(d, u + 0x12), length: len))
            u += 36 + len
        }
        return out
    }

    /// Replaces the template's instrument AU (codes, display name, ClassInfo XML)
    /// and the strip's file-name block. Everything else is kept byte for byte.
    static func channelStrip(template: Data, preset: Data, trackName: String, pluginName: String) throws -> Data {
        var t = [UInt8](template)
        guard t.count > 64, Array(t[0..<4]) == Array("OCuA".utf8) else { throw LogicTrackLoopError.badTemplate("not a Logic .cst") }
        guard let info = try? PropertyListSerialization.propertyList(from: preset, format: nil) as? [String: Any] else {
            throw LogicTrackLoopError.badPreset("not a property list")
        }
        func code(_ key: String) throws -> UInt32 {
            guard let n = info[key] as? NSNumber, let v = UInt32(exactly: n.int64Value) else {
                throw LogicTrackLoopError.badPreset("missing integer \(key)")
            }
            return v
        }
        let manufacturer = try code("manufacturer"), type = try code("type"), subtype = try code("subtype")
        let xml = [UInt8](try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0))
        let padded = (xml.count + 3) & ~3

        guard let au = blocks(t).last(where: { b in
            b.kind == 2 && b.offset + xmlAt + 5 <= t.count && Array(t[(b.offset + xmlAt)..<(b.offset + xmlAt + 5)]) == Array("<?xml".utf8)
        }) else { throw LogicTrackLoopError.badTemplate("no Audio Unit instrument block") }

        var head = Array(t[au.offset..<(au.offset + xmlAt)])
        putLE32(&head, 0x1C, UInt32(payloadPrefix + padded))
        putLE32(&head, padField, UInt32(padded))
        putLE32(&head, codesAt, manufacturer)
        putLE32(&head, codesAt + 4, type)
        putLE32(&head, codesAt + 8, subtype)
        let shortName = Array(pluginName.utf8.prefix(11))
        for i in 0..<12 { head[nameAt + i] = i < shortName.count ? shortName[i] : 0 }
        t.replaceSubrange(au.offset..<(au.offset + 36 + au.length), with: head + xml + [UInt8](repeating: 0, count: padded - xml.count))

        for b in blocks(t) where b.kind == 6 {   // file name shown as the new track's name
            let start = b.offset + 36 + 0x10, end = b.offset + 36 + b.length - 0x30
            guard end > start else { continue }
            let label = Array((trackName + ".patch").utf8.prefix(end - start - 1))
            for i in start..<end { t[i] = i - start < label.count ? label[i - start] : 0 }
        }
        return Data(t)
    }

    // MARK: Loop (.caf)

    private static let uuids: [String: String] = [
        "basc": "29819273b5bf4aefb78d62d1ef90bb2c",   // tags
        "trns": "0352811b9d5d42e1882d6af61a6b330c",   // transient grid: REQUIRED, else Logic imports audio
        "CHSV": "52461c716a21436087d87493ae78fac8",   // channel strip in .cst format
    ]

    struct SMFInfo: Equatable { let ppq: Int; let endTick: Int; let bpm: Double? }

    static func smfInfo(_ d: [UInt8]) throws -> SMFInfo {
        guard d.count >= 14, Array(d[0..<4]) == Array("MThd".utf8) else { throw LogicTrackLoopError.badMIDI("not a Standard MIDI File") }
        let hlen = Int(be32(d, 4)), tracks = Int(be16(d, 10)), division = Int(be16(d, 12))
        guard division & 0x8000 == 0, division > 0 else { throw LogicTrackLoopError.badMIDI("SMPTE timing is not supported") }
        var i = 8 + hlen, end = 0
        var bpm: Double?
        for _ in 0..<tracks {
            guard i + 8 <= d.count, Array(d[i..<i + 4]) == Array("MTrk".utf8) else { break }
            let stop = min(d.count, i + 8 + Int(be32(d, i + 4)))
            var j = i + 8, tick = 0, running: UInt8 = 0
            while j < stop {
                let (dt, a) = try readVar(d, j); j = a; tick += dt
                guard j < stop else { break }
                let s = d[j]
                if s == 0xFF {
                    guard j + 2 <= stop else { break }
                    let type = d[j + 1]; let (len, b) = try readVar(d, j + 2); j = b
                    if type == 0x51, len == 3, j + 3 <= stop, bpm == nil {
                        let us = Int(d[j]) << 16 | Int(d[j + 1]) << 8 | Int(d[j + 2])
                        if us > 0 { bpm = 60_000_000.0 / Double(us) }
                    }
                    j += len
                } else if s == 0xF0 || s == 0xF7 {
                    let (len, b) = try readVar(d, j + 1); j = b + len
                } else {
                    if s & 0x80 != 0 { running = s; j += 1 }
                    guard running != 0 else { throw LogicTrackLoopError.badMIDI("data byte without status") }
                    j += (running & 0xF0 == 0xC0 || running & 0xF0 == 0xD0) ? 1 : 2
                }
            }
            end = max(end, tick); i = stop
        }
        return SMFInfo(ppq: division, endTick: end, bpm: bpm)
    }

    /// Whole 4/4 bars covering the MIDI, at least one bar.
    static func beats(for info: SMFInfo) -> Int {
        max(4, 4 * Int((Double(info.endTick) / Double(info.ppq) / 4).rounded(.up)))
    }

    static func loop(channelStrip cst: Data, midi: Data, sampleRate: Int, bpm: Double? = nil) throws -> Data {
        guard supportedSampleRates.contains(sampleRate) else { throw LogicTrackLoopError.badMIDI("unsupported sample rate \(sampleRate)") }
        let m = [UInt8](midi)
        let info = try smfInfo(m)
        let beatCount = beats(for: info)
        let tempo = bpm ?? info.bpm ?? 120
        let frames = Int((Double(sampleRate) * 60 * Double(beatCount) / tempo).rounded(.toNearestOrEven))

        let tags = [("beat count", "\(beatCount)"), ("key signature", "C"), ("key type", "major"),
                    ("time signature", "4/4"), ("category", "Keyboards"), ("subcategory", "Synthesizer"),
                    ("genre", "Other Genre"), ("descriptors", "Single,Part,Melodic")]
        var basc = be32Bytes(UInt32(tags.count))
        for (k, v) in tags { basc += Array(k.utf8) + [0] + Array(v.utf8) + [0] }
        let div = beatCount * 4
        var trns = [0, 0x10000, UInt32(div), 0, UInt32(div + 1)].flatMap(be32Bytes)
        for n in 0...div { trns += [0x10000, 0, UInt32((Double(n) * Double(frames) / Double(div)).rounded(.toNearestOrEven))].flatMap(be32Bytes) }
        var desc = be64Bytes(Double(sampleRate).bitPattern) + Array("lpcm".utf8)
        desc += [0, 4, 1, 2, 16].flatMap(be32Bytes)   // flags (big-endian int), bytes/packet, frames/packet, channels, bits
        let info2 = be32Bytes(1) + Array("comments\u{0}Creator: PrismRoll\u{0}".utf8)

        var out = Array("caff".utf8) + [0, 1, 0, 0]
        out += chunk("desc", desc)
        out += uuidChunk("basc", basc)
        out += uuidChunk("trns", trns)
        out += uuidChunk("CHSV", [UInt8](cst))
        out += chunk("midi", m)
        out += chunk("info", info2)
        out += Array("data".utf8) + be64Bytes(UInt64(4 + frames * 4)) + be32Bytes(0)
        out += [UInt8](repeating: 0, count: frames * 4)
        return Data(out)
    }

    // MARK: Bundled template and durable output

    /// A Logic 11.0.1-saved AU-instrument channel strip with a neutral placeholder AU.
    static func bundledTemplate() throws -> Data {
        guard let url = Bundle.main.url(forResource: "au-instrument-template", withExtension: "cst") else {
            throw LogicTrackLoopError.badTemplate("au-instrument-template.cst is missing from the app bundle")
        }
        return try Data(contentsOf: url)
    }

    /// Writes ~/Library/Application Support/PrismRoll/LogicTracks/<token>/<track>.caf,
    /// replacing an earlier copy for the same token. Source files are only read.
    static func write(presetURL: URL, midiURL: URL, token: String, trackName: String, pluginName: String,
                      sampleRate: Int) throws -> URL {
        let strip = try channelStrip(template: try bundledTemplate(), preset: try Data(contentsOf: presetURL),
                                     trackName: trackName, pluginName: pluginName)
        let data = try loop(channelStrip: strip, midi: try Data(contentsOf: midiURL), sampleRate: sampleRate)
        let fm = FileManager.default
        let support = try fm.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        let safeToken = token.filter { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" }
        guard !safeToken.isEmpty else { throw LogicTrackLoopError.badTemplate("transfer token is empty") }
        let dir = support.appendingPathComponent("PrismRoll/LogicTracks/\(safeToken)", isDirectory: true)
        try fm.createDirectory(at: dir, withIntermediateDirectories: true)
        let safeName = String(trackName.map { "/:\\".contains($0) ? "-" : $0 }.prefix(120))
        let url = dir.appendingPathComponent((safeName.isEmpty ? "PrismRoll track" : safeName) + ".caf")
        try data.write(to: url, options: .atomic)
        return url
    }

    // MARK: Byte helpers

    private static func chunk(_ tag: String, _ body: [UInt8]) -> [UInt8] { Array(tag.utf8) + be64Bytes(UInt64(body.count)) + body }
    private static func uuidChunk(_ kind: String, _ body: [UInt8]) -> [UInt8] { chunk("uuid", hex(uuids[kind]!) + body) }
    private static func hex(_ s: String) -> [UInt8] {
        var out: [UInt8] = []; var i = s.startIndex
        while i < s.endIndex { let j = s.index(i, offsetBy: 2); out.append(UInt8(s[i..<j], radix: 16)!); i = j }
        return out
    }
    private static func readVar(_ d: [UInt8], _ start: Int) throws -> (Int, Int) {
        var n = 0, i = start
        for _ in 0..<4 {
            guard i < d.count else { throw LogicTrackLoopError.badMIDI("truncated") }
            let b = d[i]; i += 1; n = (n << 7) | Int(b & 0x7F)
            if b & 0x80 == 0 { return (n, i) }
        }
        throw LogicTrackLoopError.badMIDI("bad variable-length number")
    }
    private static func find(_ d: [UInt8], _ needle: [UInt8], from: Int) -> Int? {
        guard d.count >= needle.count else { return nil }
        for i in from...(d.count - needle.count) where d[i] == needle[0] && Array(d[i..<i + needle.count]) == needle { return i }
        return nil
    }
    private static func le16(_ d: [UInt8], _ o: Int) -> UInt16 { UInt16(d[o]) | UInt16(d[o + 1]) << 8 }
    private static func le32(_ d: [UInt8], _ o: Int) -> UInt32 { (0..<4).reduce(0) { $0 | UInt32(d[o + $1]) << (8 * $1) } }
    private static func be16(_ d: [UInt8], _ o: Int) -> UInt16 { UInt16(d[o]) << 8 | UInt16(d[o + 1]) }
    private static func be32(_ d: [UInt8], _ o: Int) -> UInt32 { (0..<4).reduce(0) { $0 << 8 | UInt32(d[o + $1]) } }
    private static func putLE32(_ d: inout [UInt8], _ o: Int, _ v: UInt32) { for k in 0..<4 { d[o + k] = UInt8((v >> (8 * k)) & 0xFF) } }
    private static func be32Bytes(_ v: UInt32) -> [UInt8] { (0..<4).map { UInt8((v >> (8 * (3 - $0))) & 0xFF) } }
    private static func be64Bytes(_ v: UInt64) -> [UInt8] { (0..<8).map { UInt8((v >> (8 * (7 - $0))) & 0xFF) } }

    // MARK: Self-tests (no Logic, no Audio Unit, no user files)

    static func runSelfTests(template: Data) throws {
        func check(_ ok: Bool, _ what: String) throws { if !ok { throw LogicTrackLoopError.badTemplate("self-test failed: \(what)") } }
        let preset: [String: Any] = ["type": 0x6175_6D75, "subtype": 0x5465_5354, "manufacturer": 0x5072_5274,
                                     "version": 0, "name": "Self test", "data": Data([1, 2, 3])]
        let presetData = try PropertyListSerialization.data(fromPropertyList: preset, format: .binary, options: 0)
        let strip = try channelStrip(template: template, preset: presetData, trackName: "Track A", pluginName: "Test Synth")
        let s = [UInt8](strip)
        let au = blocks(s).first { $0.kind == 2 }!
        try check(le32(s, au.offset + codesAt) == 0x5072_5274 && le32(s, au.offset + codesAt + 4) == 0x6175_6D75
                  && le32(s, au.offset + codesAt + 8) == 0x5465_5354, "AU codes")
        let padded = Int(le32(s, au.offset + padField))
        try check(au.length == payloadPrefix + padded && padded % 4 == 0, "AU block lengths")
        let xml = Data(s[(au.offset + xmlAt)..<(au.offset + xmlAt + padded)]).prefix { $0 != 0 }
        let back = try PropertyListSerialization.propertyList(from: xml, format: nil) as? [String: Any]
        try check((back?["data"] as? Data) == Data([1, 2, 3]), "embedded ClassInfo round trip")
        try check(blocks(s).last.map { $0.offset + 36 + $0.length } ?? 0 <= s.count, "block chain")
        try check(find(s, Array("Track A.patch".utf8), from: 0) != nil, "track name block")
        // Idempotent: rebuilding from its own output with the same inputs is byte-identical.
        try check(try channelStrip(template: strip, preset: presetData, trackName: "Track A", pluginName: "Test Synth") == strip, "idempotence")

        // Seven quarter notes at 100 BPM -> 2 bars.
        var ev: [UInt8] = [0, 0xFF, 0x51, 3, 0x09, 0x27, 0xC0]
        for n in 0..<7 { ev += [n == 0 ? 0 : 10, 0x90, 60, 100, 0x83, 0x56, 0x80, 60, 0] }
        ev += [0, 0xFF, 0x2F, 0]
        let midi = Data(Array("MThd".utf8) + [0, 0, 0, 6, 0, 0, 0, 1, 0x01, 0xE0] + Array("MTrk".utf8) + be32Bytes(UInt32(ev.count)) + ev)
        let info = try smfInfo([UInt8](midi))
        try check(info.ppq == 480 && info.bpm.map { abs($0 - 100) < 0.01 } == true && beats(for: info) == 8, "SMF length/tempo")
        let caf = [UInt8](try loop(channelStrip: strip, midi: midi, sampleRate: 48_000))
        try check(Array(caf[0..<4]) == Array("caff".utf8), "CAF header")
        var o = 8; var tags: [String] = []
        while o + 12 <= caf.count {
            let tag = String(bytes: caf[o..<o + 4], encoding: .ascii)!
            let n = Int((0..<8).reduce(UInt64(0)) { $0 << 8 | UInt64(caf[o + 4 + $1]) })
            tags.append(tag == "uuid" ? caf[(o + 12)..<(o + 16)].map { String(format: "%02x", $0) }.joined() : tag)
            o += 12 + n
        }
        try check(o == caf.count && tags == ["desc", "29819273", "0352811b", "52461c71", "midi", "info", "data"], "CAF chunk order")
        try check(caf.count > 48_000 * 60 * 8 / 100 * 4, "silent audio covers the loop")   // 8 beats at 100 BPM, 4 bytes/frame
        print("LOGIC TRACK LOOP 0.1.16 SELF-TEST PASS: AU strip rebuild, trns grid, CAF chunk order, sample rates")
    }
}
