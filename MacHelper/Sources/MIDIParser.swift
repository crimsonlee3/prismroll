import Foundation

struct MIDISummary: Codable, Equatable {
    let ticksPerQuarter: Int
    let noteCount: Int
    let endTick: Int64
}

/// Deliberately small SMF reader for the validated v1 transfer path. It accepts
/// only format 0 / one track, rejects tempo and SysEx, bounds every read, and
/// proves every note-on has a later matching note-off before EOT.
struct MIDIParser {
    private static let maxEvents = 250_000
    private static let maxNotes = 100_000

    func parse(_ data: Data, expectedPatternBeats: Double) throws -> MIDISummary {
        var reader = ByteReader(data)
        guard try reader.ascii(4) == "MThd" else { throw TransferError.invalidMIDI("Missing MThd header") }
        guard try reader.u32() == 6 else { throw TransferError.invalidMIDI("MThd length must be 6") }
        guard try reader.u16() == 0, try reader.u16() == 1 else {
            throw TransferError.invalidMIDI("Only SMF format 0 with one track is accepted")
        }
        let division = try reader.u16()
        guard division > 0 && (division & 0x8000) == 0 else { throw TransferError.invalidMIDI("SMPTE or zero MIDI division is unsupported") }
        guard try reader.ascii(4) == "MTrk" else { throw TransferError.invalidMIDI("Missing MTrk chunk") }
        let declaredLength = try reader.u32()
        guard declaredLength <= UInt32(reader.remaining) else { throw TransferError.invalidMIDI("MTrk length exceeds file") }
        let trackEnd = reader.position + Int(declaredLength)
        guard trackEnd == data.count else { throw TransferError.invalidMIDI("Only one exact MTrk chunk is accepted") }

        let expectedTicksDouble = expectedPatternBeats * Double(division)
        let expectedTicks = Int64(expectedTicksDouble.rounded())
        guard abs(expectedTicksDouble - Double(expectedTicks)) < 0.000001 else {
            throw TransferError.invalidMIDI("pattern.lengthBeats must land on a MIDI tick")
        }

        var tick: Int64 = 0
        var lastChannelStatus: UInt8?
        var active: [Int: [Int64]] = [:]
        var noteCount = 0
        var sawEOT = false
        var events = 0
        while reader.position < trackEnd {
            events += 1
            guard events <= MIDIParser.maxEvents else { throw TransferError.invalidMIDI("Too many MIDI events") }
            let delta = try reader.vlq()
            guard tick <= Int64.max - Int64(delta) else { throw TransferError.invalidMIDI("MIDI tick overflow") }
            tick += Int64(delta)
            let first = try reader.byte()
            if first == 0xff {
                let type = try reader.byte()
                let length = try reader.vlq()
                guard Int(length) <= trackEnd - reader.position else { throw TransferError.invalidMIDI("Meta event exceeds track") }
                guard type == 0x2f, length == 0 else { throw TransferError.invalidMIDI("Only end-of-track meta data is accepted; tempo and other meta data are unsupported") }
                sawEOT = true
                guard tick == expectedTicks else { throw TransferError.invalidMIDI("End-of-track does not equal pattern length") }
                guard reader.position == trackEnd else { throw TransferError.invalidMIDI("Bytes follow end-of-track") }
                break
            }
            if first == 0xf0 || first == 0xf7 { throw TransferError.invalidMIDI("SysEx is unsupported") }
            var status: UInt8
            var data1: UInt8
            if first & 0x80 == 0 {
                guard let running = lastChannelStatus else { throw TransferError.invalidMIDI("Running status without channel status") }
                status = running
                data1 = first
            } else {
                guard first < 0xf0 else { throw TransferError.invalidMIDI("System MIDI messages are unsupported") }
                status = first
                lastChannelStatus = status
                data1 = try reader.byte()
            }
            let command = status & 0xf0
            let channel = Int(status & 0x0f)
            guard data1 < 128 else { throw TransferError.invalidMIDI("Invalid MIDI data byte") }
            switch command {
            case 0x80, 0x90:
                let data2 = try reader.byte()
                guard data2 < 128 else { throw TransferError.invalidMIDI("Invalid MIDI data byte") }
                if command == 0x90 && data2 > 0 {
                    let key = channel * 128 + Int(data1)
                    active[key, default: []].append(tick)
                } else if command == 0x80 {
                    let key = channel * 128 + Int(data1)
                    guard var starts = active[key], let start = starts.popLast() else {
                        throw TransferError.invalidMIDI("Note-off has no matching note-on")
                    }
                    guard tick > start else { throw TransferError.invalidMIDI("Notes must have positive length") }
                    if starts.isEmpty { active.removeValue(forKey: key) } else { active[key] = starts }
                    noteCount += 1
                    guard noteCount <= MIDIParser.maxNotes else { throw TransferError.invalidMIDI("Too many MIDI notes") }
                } else {
                    throw TransferError.invalidMIDI("Zero-velocity note-on is unsupported; use a normal note-off")
                }
            default:
                throw TransferError.invalidMIDI("Only MIDI note-on and note-off events are accepted")
            }
        }
        guard sawEOT, reader.position == trackEnd else { throw TransferError.invalidMIDI("Missing end-of-track") }
        guard active.isEmpty else { throw TransferError.invalidMIDI("Unpaired note-on at end-of-track") }
        return MIDISummary(ticksPerQuarter: Int(division), noteCount: noteCount, endTick: tick)
    }
}

private struct ByteReader {
    let bytes: [UInt8]
    var position: Int = 0
    init(_ data: Data) { bytes = Array(data) }
    var remaining: Int { return bytes.count - position }

    mutating func byte() throws -> UInt8 {
        guard position < bytes.count else { throw TransferError.invalidMIDI("Unexpected end of MIDI file") }
        defer { position += 1 }
        return bytes[position]
    }
    mutating func ascii(_ count: Int) throws -> String {
        let value = try take(count)
        guard let string = String(bytes: value, encoding: .ascii) else { throw TransferError.invalidMIDI("Invalid ASCII MIDI chunk") }
        return string
    }
    mutating func u16() throws -> UInt16 {
        let a = try byte(), b = try byte()
        return UInt16(a) << 8 | UInt16(b)
    }
    mutating func u32() throws -> UInt32 {
        let a = try byte(), b = try byte(), c = try byte(), d = try byte()
        return UInt32(a) << 24 | UInt32(b) << 16 | UInt32(c) << 8 | UInt32(d)
    }
    mutating func vlq() throws -> UInt32 {
        var value: UInt32 = 0
        for index in 0..<4 {
            let byte = try self.byte()
            guard value <= 0x01ff_ffff else { throw TransferError.invalidMIDI("VLQ overflow") }
            value = (value << 7) | UInt32(byte & 0x7f)
            if byte & 0x80 == 0 { return value }
            if index == 3 { break }
        }
        throw TransferError.invalidMIDI("VLQ is longer than four bytes")
    }
    mutating func skip(_ count: Int) throws { _ = try take(count) }
    mutating func take(_ count: Int) throws -> [UInt8] {
        guard count >= 0 && count <= remaining else { throw TransferError.invalidMIDI("Unexpected end of MIDI file") }
        defer { position += count }
        return Array(bytes[position..<(position + count)])
    }
}
