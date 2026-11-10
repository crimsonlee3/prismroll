#include "LogicTrackLoop.h"

#include <cmath>
#include <cstring>
#include <string>
#include <optional>
#include <vector>

namespace prism::transfer {
namespace {

using Bytes = std::vector<std::uint8_t>;

Bytes toBytes(const juce::MemoryBlock& block)
{
    const auto* p = static_cast<const std::uint8_t*>(block.getData());
    return Bytes(p, p + block.getSize());
}

juce::MemoryBlock toBlock(const Bytes& bytes) { return juce::MemoryBlock(bytes.data(), bytes.size()); }

std::uint32_t le32(const Bytes& d, std::size_t o) { return d[o] | (d[o + 1] << 8) | (d[o + 2] << 16) | (std::uint32_t(d[o + 3]) << 24); }
std::uint16_t le16(const Bytes& d, std::size_t o) { return static_cast<std::uint16_t>(d[o] | (d[o + 1] << 8)); }
std::uint32_t be32(const Bytes& d, std::size_t o) { return (std::uint32_t(d[o]) << 24) | (d[o + 1] << 16) | (d[o + 2] << 8) | d[o + 3]; }
std::uint16_t be16(const Bytes& d, std::size_t o) { return static_cast<std::uint16_t>((d[o] << 8) | d[o + 1]); }

void putBE32(Bytes& out, std::uint32_t v) { for (int k = 3; k >= 0; --k) out.push_back(static_cast<std::uint8_t>((v >> (8 * k)) & 0xFF)); }
void putBE64(Bytes& out, std::uint64_t v) { for (int k = 7; k >= 0; --k) out.push_back(static_cast<std::uint8_t>((v >> (8 * k)) & 0xFF)); }
void putText(Bytes& out, const char* s) { while (*s) out.push_back(static_cast<std::uint8_t>(*s++)); }

struct Block { std::size_t offset; std::uint16_t kind; std::size_t length; };

std::vector<Block> blocks(const Bytes& d)
{
    std::vector<Block> out;
    std::size_t u = 0;
    for (; u + 4 <= d.size(); ++u)
        if (d[u] == 'U' && d[u + 1] == 'C' && d[u + 2] == 'u' && d[u + 3] == 'A') break;
    while (u + 36 <= d.size() && d[u] == 'U' && d[u + 1] == 'C' && d[u + 2] == 'u' && d[u + 3] == 'A') {
        const auto len = static_cast<std::size_t>(le32(d, u + 0x1C));
        out.push_back({ u, le16(d, u + 0x12), len });
        u += 36 + len;
    }
    return out;
}

bool readVar(const Bytes& d, std::size_t& i, int& value)
{
    value = 0;
    for (int k = 0; k < 4; ++k) {
        if (i >= d.size()) return false;
        const auto b = d[i++];
        value = (value << 7) | (b & 0x7F);
        if ((b & 0x80) == 0) return true;
    }
    return false;
}

struct SmfInfo { int ppq = 0; long long endTick = 0; std::optional<double> bpm; };

bool smfInfo(const Bytes& d, SmfInfo& info, juce::String& error)
{
    if (d.size() < 14 || std::memcmp(d.data(), "MThd", 4) != 0) { error = "not a Standard MIDI File"; return false; }
    const auto hlen = be32(d, 4); const int tracks = be16(d, 10); const int division = be16(d, 12);
    if ((division & 0x8000) != 0 || division <= 0) { error = "SMPTE MIDI timing is not supported"; return false; }
    std::size_t i = 8 + hlen;
    for (int t = 0; t < tracks; ++t) {
        if (i + 8 > d.size() || std::memcmp(d.data() + i, "MTrk", 4) != 0) break;
        const auto stop = std::min(d.size(), i + 8 + be32(d, i + 4));
        std::size_t j = i + 8; long long tick = 0; std::uint8_t running = 0;
        while (j < stop) {
            int dt = 0;
            if (!readVar(d, j, dt)) { error = "truncated MIDI"; return false; }
            tick += dt;
            if (j >= stop) break;
            const auto s = d[j];
            if (s == 0xFF) {
                if (j + 2 > stop) break;
                const auto type = d[j + 1]; j += 2; int len = 0;
                if (!readVar(d, j, len)) { error = "truncated MIDI"; return false; }
                if (type == 0x51 && len == 3 && j + 3 <= stop && !info.bpm) {
                    const int us = (d[j] << 16) | (d[j + 1] << 8) | d[j + 2];
                    if (us > 0) info.bpm = 60000000.0 / us;
                }
                j += static_cast<std::size_t>(len);
            } else if (s == 0xF0 || s == 0xF7) {
                ++j; int len = 0;
                if (!readVar(d, j, len)) { error = "truncated MIDI"; return false; }
                j += static_cast<std::size_t>(len);
            } else {
                if (s & 0x80) { running = s; ++j; }
                if (running == 0) { error = "MIDI data byte without status"; return false; }
                j += ((running & 0xF0) == 0xC0 || (running & 0xF0) == 0xD0) ? 1 : 2;
            }
        }
        info.endTick = std::max(info.endTick, tick);
        i = stop;
    }
    info.ppq = division;
    return true;
}

Bytes chunk(const char* tag, const Bytes& body)
{
    Bytes out; putText(out, tag); putBE64(out, body.size()); out.insert(out.end(), body.begin(), body.end());
    return out;
}

Bytes uuidChunk(const char* hex, const Bytes& body)
{
    Bytes payload;
    for (int i = 0; hex[i] && hex[i + 1]; i += 2) payload.push_back(static_cast<std::uint8_t>(std::stoi(std::string(hex + i, 2), nullptr, 16)));
    payload.insert(payload.end(), body.begin(), body.end());
    return chunk("uuid", payload);
}

} // namespace

juce::MemoryBlock setChannelStripTrackName(const juce::MemoryBlock& cst, const juce::String& trackName)
{
    auto t = toBytes(cst);
    const auto label = (trackName + ".patch").toStdString();
    for (const auto& b : blocks(t)) {
        if (b.kind != 6 || b.length < 0x40) continue;   // file-name block, shown as the new track's name
        const auto start = b.offset + 36 + 0x10, end = b.offset + 36 + b.length - 0x30;
        if (end <= start || end > t.size()) continue;
        const auto room = end - start - 1;
        for (auto i = start; i < end; ++i) {
            const auto at = i - start;
            t[i] = at < std::min(room, label.size()) ? static_cast<std::uint8_t>(label[at]) : 0;
        }
    }
    return toBlock(t);
}

juce::MemoryBlock buildLogicTrackLoop(const juce::MemoryBlock& cst, const juce::MemoryBlock& smf,
                                      int sampleRate, double bpm, juce::String& error)
{
    const auto strip = toBytes(cst);
    if (strip.size() < 64 || std::memcmp(strip.data(), "OCuA", 4) != 0) { error = "channel strip is not a Logic .cst"; return {}; }
    if (sampleRate < 22050 || sampleRate > 192000) { error = "unsupported sample rate " + juce::String(sampleRate); return {}; }
    const auto m = toBytes(smf);
    SmfInfo info;
    if (!smfInfo(m, info, error)) return {};
    // Whole 4/4 bars covering the MIDI, at least one bar.
    const int beatCount = std::max(4, 4 * static_cast<int>(std::ceil(static_cast<double>(info.endTick) / info.ppq / 4.0 - 1.0e-9)));
    const double tempo = bpm > 0.0 ? bpm : info.bpm.value_or(120.0);
    const auto frames = static_cast<std::uint64_t>(std::llround(sampleRate * 60.0 * beatCount / tempo));

    const char* tags[][2] = { { "beat count", nullptr }, { "key signature", "C" }, { "key type", "major" },
                              { "time signature", "4/4" }, { "category", "Keyboards" }, { "subcategory", "Synthesizer" },
                              { "genre", "Other Genre" }, { "descriptors", "Single,Part,Melodic" } };
    const auto beatText = std::to_string(beatCount);
    Bytes basc; putBE32(basc, 8);
    for (auto& tag : tags) {
        putText(basc, tag[0]); basc.push_back(0);
        putText(basc, tag[1] ? tag[1] : beatText.c_str()); basc.push_back(0);
    }
    // Transient grid (REQUIRED: without it Logic imports the file as audio): a 16th-note grid to the loop end.
    const auto div = static_cast<std::uint32_t>(beatCount * 4);
    Bytes trns; for (auto v : { 0u, 0x10000u, div, 0u, div + 1 }) putBE32(trns, v);
    for (std::uint32_t n = 0; n <= div; ++n) {
        putBE32(trns, 0x10000); putBE32(trns, 0);
        putBE32(trns, static_cast<std::uint32_t>(std::llround(static_cast<double>(n) * frames / div)));
    }
    Bytes desc;
    std::uint64_t rateBits; const double rate = sampleRate; std::memcpy(&rateBits, &rate, sizeof rate);
    putBE64(desc, rateBits); putText(desc, "lpcm");
    for (auto v : { 0u, 4u, 1u, 2u, 16u }) putBE32(desc, v);   // flags (big-endian int), bytes/packet, frames/packet, channels, bits
    Bytes infoChunk; putBE32(infoChunk, 1); putText(infoChunk, "comments"); infoChunk.push_back(0);
    putText(infoChunk, "Creator: PrismRoll"); infoChunk.push_back(0);

    Bytes out; putText(out, "caff"); out.insert(out.end(), { 0, 1, 0, 0 });
    for (const auto& part : { chunk("desc", desc),
                              uuidChunk("29819273b5bf4aefb78d62d1ef90bb2c", basc),   // basc: tags
                              uuidChunk("0352811b9d5d42e1882d6af61a6b330c", trns),   // trns: transient grid
                              uuidChunk("52461c716a21436087d87493ae78fac8", strip),  // CHSV: channel strip
                              chunk("midi", m), chunk("info", infoChunk) })
        out.insert(out.end(), part.begin(), part.end());
    putText(out, "data"); putBE64(out, 4 + frames * 4); putBE32(out, 0);
    out.resize(out.size() + static_cast<std::size_t>(frames * 4), 0);   // silent PCM covering whole bars
    return toBlock(out);
}

juce::MemoryBlock emptyOneBarMidiFile(double bpm)
{
    const int us = static_cast<int>(std::llround(60000000.0 / (bpm > 0.0 ? bpm : 120.0)));
    Bytes ev = { 0, 0xFF, 0x51, 3, static_cast<std::uint8_t>((us >> 16) & 0xFF), static_cast<std::uint8_t>((us >> 8) & 0xFF),
                 static_cast<std::uint8_t>(us & 0xFF),
                 0x87, 0x40, 0xFF, 0x2F, 0 };   // end of track after 960 ticks = one 4/4 bar at 240 ppq
    Bytes out; putText(out, "MThd"); putBE32(out, 6); out.insert(out.end(), { 0, 0, 0, 1, 0, 240 });
    putText(out, "MTrk"); putBE32(out, static_cast<std::uint32_t>(ev.size())); out.insert(out.end(), ev.begin(), ev.end());
    return toBlock(out);
}

} // namespace prism::transfer
