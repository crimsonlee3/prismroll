#include "QuickSamplerTrackLoop.h"
#include "QuickSamplerTemplate.h"

#include <algorithm>
#include <cstring>
#include <set>
#include <string>
#include <vector>

namespace prism::transfer {
namespace {

using Bytes = std::vector<std::uint8_t>;
constexpr std::size_t chunkHeader = 84;   // u32 sig, u32 size, u32 id, u32 flags, "TBOS", name[64]
constexpr std::size_t payloadPrefix = 0xAC, padField = 0xBC, blobAt = 0xD0;
constexpr std::uint32_t kindZone = 1, kindSample = 3, kindParams = 4, kindViewState = 0x0A, kindBookmark = 0x0B;
constexpr std::uint16_t paramMode = 300, paramRoot = 308, paramFine = 309;

std::uint32_t le32(const Bytes& d, std::size_t o) { return d[o] | (d[o + 1] << 8) | (d[o + 2] << 16) | (std::uint32_t(d[o + 3]) << 24); }
std::uint16_t le16(const Bytes& d, std::size_t o) { return static_cast<std::uint16_t>(d[o] | (d[o + 1] << 8)); }
void putLE32(Bytes& d, std::size_t o, std::uint32_t v) { for (int k = 0; k < 4; ++k) d[o + k] = static_cast<std::uint8_t>((v >> (8 * k)) & 0xFF); }
void putLE16(Bytes& d, std::size_t o, std::int16_t v) { const auto u = static_cast<std::uint16_t>(v); d[o] = u & 0xFF; d[o + 1] = static_cast<std::uint8_t>(u >> 8); }

std::ptrdiff_t find(const Bytes& d, const std::string& needle, std::size_t from = 0)
{
    if (needle.empty() || d.size() < needle.size()) return -1;
    for (std::size_t i = from; i + needle.size() <= d.size(); ++i)
        if (std::memcmp(d.data() + i, needle.data(), needle.size()) == 0) return static_cast<std::ptrdiff_t>(i);
    return -1;
}

std::string cString(const Bytes& b, std::size_t from, std::size_t to)
{
    std::string out;
    for (auto i = from; i < to && i < b.size() && b[i] != 0; ++i) out.push_back(static_cast<char>(b[i]));
    return out;
}

bool setField(Bytes& b, std::size_t at, std::size_t width, const std::string& s, juce::String& error)
{
    if (s.size() >= width) { error = "\"" + juce::String(s) + "\" is too long for Quick Sampler"; return false; }
    for (std::size_t k = 0; k < width; ++k) b[at + k] = k < s.size() ? static_cast<std::uint8_t>(s[k]) : 0;
    return true;
}

std::string replaceAll(std::string s, const std::string& from, const std::string& to)
{
    if (from.empty()) return s;
    for (std::size_t at = 0; (at = s.find(from, at)) != std::string::npos; at += to.size()) s.replace(at, from.size(), to);
    return s;
}

struct Chunk { std::uint32_t kind; Bytes bytes; };

struct UBlock { std::size_t offset; std::uint16_t kind; std::size_t length; };

std::vector<UBlock> ucuaBlocks(const Bytes& d)
{
    std::vector<UBlock> out;
    auto u = find(d, "UCuA");
    while (u >= 0 && static_cast<std::size_t>(u) + 36 <= d.size() && std::memcmp(d.data() + u, "UCuA", 4) == 0) {
        const auto len = static_cast<std::size_t>(le32(d, static_cast<std::size_t>(u) + 0x1C));
        out.push_back({ static_cast<std::size_t>(u), le16(d, static_cast<std::size_t>(u) + 0x12), len });
        u += static_cast<std::ptrdiff_t>(36 + len);
    }
    return out;
}

bool rewriteBlob(const Bytes& blob, const juce::File& sampleFile, const WavInfo& wav, int rootKey, bool oneShot,
                 const juce::MemoryBlock& bookmarkPlist, Bytes& out, juce::String& error)
{
    const auto t = find(blob, "TBOS");
    if (t < 16) { error = "Quick Sampler blob has no chunk stream"; return false; }
    std::size_t i = static_cast<std::size_t>(t) - 16;
    const Bytes head(blob.begin(), blob.begin() + static_cast<std::ptrdiff_t>(i));
    std::vector<Chunk> parts;
    while (i + chunkHeader <= blob.size() && std::memcmp(blob.data() + i + 16, "TBOS", 4) == 0) {
        const auto size = static_cast<std::size_t>(le32(blob, i + 4));
        if (i + chunkHeader + size > blob.size()) { error = "truncated Quick Sampler chunk"; return false; }
        const auto kind = le32(blob, i) >> 24;
        if (kind != kindBookmark)
            parts.push_back({ kind, Bytes(blob.begin() + static_cast<std::ptrdiff_t>(i), blob.begin() + static_cast<std::ptrdiff_t>(i + chunkHeader + size)) });
        i += chunkHeader + size;
    }
    const auto folder = sampleFile.getParentDirectory().getFullPathName().toStdString();
    const auto filename = sampleFile.getFileName().toStdString();
    const auto stem = sampleFile.getFileNameWithoutExtension().toStdString();
    std::string oldName; std::uint32_t oldFrames = 0;
    const std::size_t p = chunkHeader;
    for (auto& c : parts) {
        if (c.kind != kindSample) continue;
        oldName = cString(c.bytes, p + 0x150, p + 0x250);
        oldFrames = le32(c.bytes, p + 4);
        putLE32(c.bytes, p + 4, static_cast<std::uint32_t>(wav.frames));
        putLE32(c.bytes, p + 8, static_cast<std::uint32_t>(wav.sampleRate));
        putLE32(c.bytes, p + 12, static_cast<std::uint32_t>(wav.bits));
        putLE32(c.bytes, p + 16, static_cast<std::uint32_t>(wav.channels));
        putLE32(c.bytes, p + 20, static_cast<std::uint32_t>(wav.channels));
        putLE32(c.bytes, p + 0x20, static_cast<std::uint32_t>(wav.fileSize));
        if (!setField(c.bytes, p + 0x50, 256, folder, error) || !setField(c.bytes, p + 0x150, 256, filename, error)
            || !setField(c.bytes, 20, 64, filename.substr(0, 63), error)) return false;
    }
    if (oldName.empty() || oldFrames == 0) { error = "template has no Quick Sampler sample chunk"; return false; }
    const auto dot = oldName.rfind('.');
    const auto oldStem = dot == std::string::npos ? oldName : oldName.substr(0, dot);
    const auto end = static_cast<std::uint32_t>(std::max(0, wav.frames - 1));
    for (auto& part : parts) {
        auto& c = part.bytes;
        if (part.kind == kindZone) {
            const bool isSlice = c[p + 6] == c[p + 7] && c[p + 7] == c[p + 1];   // a slice zone keeps its own key
            if (!isSlice) { c[p + 1] = static_cast<std::uint8_t>(rootKey); c[p + 2] = 0; }
            putLE32(c, p + 16, end);
            auto ls = le32(c, p + 20), le = le32(c, p + 24);
            if (le == oldFrames || le > static_cast<std::uint32_t>(wav.frames)) { ls = std::min(ls, end); le = static_cast<std::uint32_t>(wav.frames); }
            putLE32(c, p + 20, ls); putLE32(c, p + 24, le);
            auto name = replaceAll(replaceAll(cString(c, 20, 84), oldName, filename), oldStem, stem);
            if (name.size() >= 64) name = name.substr(0, 40);
            if (!setField(c, 20, 64, name, error)) return false;
        } else if (part.kind == kindParams) {
            const auto n = static_cast<std::size_t>(le32(c, p));
            std::set<std::uint16_t> seen;
            for (std::size_t j = p + 4 + 3 * n; j + 4 <= c.size(); j += 4) {
                const auto id = le16(c, j);
                if (id == paramRoot) { putLE16(c, j + 2, static_cast<std::int16_t>(rootKey)); seen.insert(id); }
                if (id == paramFine) { putLE16(c, j + 2, 0); seen.insert(id); }
                if (id == paramMode) { putLE16(c, j + 2, oneShot ? 1 : 0); seen.insert(id); }
            }
            if (seen.size() != 3) { error = "template params lack root/fine/mode"; return false; }
        } else if (part.kind == kindViewState) {   // NSKeyedArchiver int viewEndSample: 0x12 + big-endian u32
            const std::string needle { '\x12', static_cast<char>((oldFrames >> 24) & 0xFF), static_cast<char>((oldFrames >> 16) & 0xFF),
                                       static_cast<char>((oldFrames >> 8) & 0xFF), static_cast<char>(oldFrames & 0xFF) };
            const auto at = find(c, needle, p);
            if (at >= 0) for (int q = 0; q < 4; ++q)
                c[static_cast<std::size_t>(at) + 1 + q] = static_cast<std::uint8_t>((static_cast<std::uint32_t>(wav.frames) >> (8 * (3 - q))) & 0xFF);
        }
    }
    if (bookmarkPlist.getSize() > 0) {
        Bytes c(chunkHeader, 0);
        putLE32(c, 0, (kindBookmark << 24) | 0x0101);
        putLE32(c, 4, static_cast<std::uint32_t>(bookmarkPlist.getSize()));
        std::memcpy(c.data() + 16, "TBOS", 4);
        const auto* b = static_cast<const std::uint8_t*>(bookmarkPlist.getData());
        c.insert(c.end(), b, b + bookmarkPlist.getSize());
        parts.push_back({ kindBookmark, c });
    }
    out = head;
    for (const auto& part : parts) out.insert(out.end(), part.bytes.begin(), part.bytes.end());
    putLE32(out, 0, static_cast<std::uint32_t>(out.size()));
    return true;
}

} // namespace

bool readWavInfo(const juce::MemoryBlock& wavBlock, WavInfo& info, juce::String& error)
{
    const auto* p = static_cast<const std::uint8_t*>(wavBlock.getData());
    const Bytes d(p, p + wavBlock.getSize());
    if (d.size() < 12 || std::memcmp(d.data(), "RIFF", 4) != 0 || std::memcmp(d.data() + 8, "WAVE", 4) != 0) { error = "sample is not a RIFF/WAVE file"; return false; }
    std::size_t o = 12; int channels = 0, rate = 0, bits = 0, blockAlign = 0; long long dataBytes = -1;
    while (o + 8 <= d.size()) {
        const auto size = static_cast<std::size_t>(le32(d, o + 4));
        if (std::memcmp(d.data() + o, "fmt ", 4) == 0 && o + 24 <= d.size()) {
            const int format = le16(d, o + 8);
            if (format != 1 && format != 3 && format != 0xFFFE) { error = "sample WAV is not PCM"; return false; }
            channels = le16(d, o + 10); rate = static_cast<int>(le32(d, o + 12)); blockAlign = le16(d, o + 20); bits = le16(d, o + 22);
        } else if (std::memcmp(d.data() + o, "data", 4) == 0) {
            dataBytes = static_cast<long long>(std::min(size, d.size() - o - 8));
        }
        o += 8 + size + (size & 1);
    }
    if (dataBytes < 0 || channels <= 0 || rate <= 0 || bits <= 0 || blockAlign <= 0) { error = "sample WAV has no fmt/data chunk"; return false; }
    info = { static_cast<int>(dataBytes / blockAlign), rate, bits, channels, static_cast<juce::int64>(d.size()) };
    return true;
}

juce::MemoryBlock buildQuickSamplerChannelStrip(const juce::File& sampleFile, const WavInfo& wav, int rootKey,
                                                bool oneShot, const juce::MemoryBlock& bookmarkPlist, juce::String& error)
{
    if (rootKey < 0 || rootKey > 127) { error = "root key outside 0...127"; return {}; }
    Bytes t(quick_sampler_template::cst, quick_sampler_template::cst + sizeof(quick_sampler_template::cst));
    const UBlock* qs = nullptr;
    const auto blocks = ucuaBlocks(t);
    for (const auto& b : blocks) {
        if (b.kind != 2) continue;
        const Bytes window(t.begin() + static_cast<std::ptrdiff_t>(b.offset), t.begin() + static_cast<std::ptrdiff_t>(std::min(t.size(), b.offset + 0x200)));
        if (find(window, "MELCPMASTRRP") >= 0) { qs = &b; break; }
    }
    if (!qs) { error = "no Quick Sampler block in the template"; return {}; }
    const auto blobLength = static_cast<std::size_t>(le32(t, qs->offset + blobAt));
    if (qs->offset + blobAt + blobLength > t.size()) { error = "truncated Quick Sampler block"; return {}; }
    const Bytes blob(t.begin() + static_cast<std::ptrdiff_t>(qs->offset + blobAt), t.begin() + static_cast<std::ptrdiff_t>(qs->offset + blobAt + blobLength));
    Bytes newBlob;
    if (!rewriteBlob(blob, sampleFile, wav, rootKey, oneShot, bookmarkPlist, newBlob, error)) return {};
    const auto padded = (newBlob.size() + 3) & ~std::size_t(3);
    Bytes head(t.begin() + static_cast<std::ptrdiff_t>(qs->offset), t.begin() + static_cast<std::ptrdiff_t>(qs->offset + blobAt));
    putLE32(head, 0x1C, static_cast<std::uint32_t>(payloadPrefix + padded));
    putLE32(head, padField, static_cast<std::uint32_t>(padded));
    head.insert(head.end(), newBlob.begin(), newBlob.end());
    head.resize(head.size() + (padded - newBlob.size()), 0);
    t.erase(t.begin() + static_cast<std::ptrdiff_t>(qs->offset), t.begin() + static_cast<std::ptrdiff_t>(qs->offset + 36 + qs->length));
    t.insert(t.begin() + static_cast<std::ptrdiff_t>(qs->offset), head.begin(), head.end());
    return juce::MemoryBlock(t.data(), t.size());
}

} // namespace prism::transfer
