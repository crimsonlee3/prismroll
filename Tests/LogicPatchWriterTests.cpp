#include "transfer/LogicPatchWriter.h"
#include "transfer/LogicPatchTemplate.h"
#include "transfer/LogicTrackLoop.h"
#include "transfer/QuickSamplerTrackLoop.h"
#include <cstring>
#include <iostream>
#include <stdexcept>
#include <cstdio>
#include <string>
#include <vector>

using namespace prism::transfer;
namespace tpl = prism::transfer::logic_patch_template;

static void check (bool value, const char* message) { if (! value) throw std::runtime_error (message); }

static juce::MemoryBlock templateXml() {
    const auto* t = reinterpret_cast<const char*> (tpl::rootCst);
    const int start = tpl::instrumentBlockStart + tpl::instrumentPrefixSize;
    const juce::String text = juce::String::fromUTF8 (t + start, (int) sizeof (tpl::rootCst) - start);
    const int end = text.indexOf ("</plist>");
    check (end > 0, "Template has no XML preset");
    return juce::MemoryBlock (t + start, (size_t) (end + 8 + 1)); // Logic stores the file's trailing newline
}

// Rebuilding the Logic-saved template from its own AU preset must reproduce it byte for byte.
static void testGoldenRoundTrip() {
    juce::String error;
    const auto cst = buildLogicInstrumentRootCst (templateXml(), "SKY Keys", 0x61756d75u, 0x55797a70u, 0x536b7973u, error);
    check (error.isEmpty(), "Golden build reported an error");
    check (cst.getSize() == sizeof (tpl::rootCst), "Golden build changed size");
    check (std::memcmp (cst.getData(), tpl::rootCst, sizeof (tpl::rootCst)) == 0, "Golden build is not byte-identical to the Logic-saved template");
}

// A different, longer preset must update the length fields consistently and keep the trailing blocks intact.
static void testLengthsAndIdentity() {
    juce::String xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>name</key><string>";
    for (int i = 0; i < 300; ++i) xml << "x";
    xml << "</string></dict></plist>\n";
    juce::MemoryBlock preset (xml.toRawUTF8(), xml.getNumBytesAsUTF8());
    juce::String error;
    const auto cst = buildLogicInstrumentRootCst (preset, "A Very Long Instrument Name", 0x61756d75u, 0x31323334u, 0x41424344u, error);
    check (error.isEmpty() && ! cst.isEmpty(), "Valid preset was rejected");
    const auto* b = static_cast<const unsigned char*> (cst.getData());
    auto le = [b] (int at) { return (unsigned) b[at] | ((unsigned) b[at + 1] << 8) | ((unsigned) b[at + 2] << 16) | ((unsigned) b[at + 3] << 24); };
    const int s = tpl::instrumentBlockStart;
    const auto padded = (preset.getSize() + 3) & ~(size_t) 3;
    check (le (s + tpl::payloadLengthOffset) == padded, "Payload length field is wrong");
    check (le (s + tpl::blockSizeOffset) == tpl::instrumentPrefixSize + padded - tpl::blockHeaderSize, "Block size field is wrong");
    check (le (s + tpl::componentCodesOffset) == 0x41424344u && le (s + tpl::componentCodesOffset + 4) == 0x61756d75u
           && le (s + tpl::componentCodesOffset + 8) == 0x31323334u, "Component codes are wrong");
    check (b[s + tpl::pluginNameOffset + tpl::pluginNameFieldSize - 1] == 0, "Plugin name is not terminated");
    const int nextBlock = s + tpl::blockHeaderSize + (int) le (s + tpl::blockSizeOffset);
    check (std::memcmp (b + nextBlock, "UCuA", 4) == 0, "Following block is misaligned");
    const auto tail = sizeof (tpl::rootCst) - (size_t) (tpl::instrumentBlockStart + tpl::instrumentPrefixSize + 5904);
    check (std::memcmp (b + cst.getSize() - tail, tpl::rootCst + sizeof (tpl::rootCst) - tail, tail) == 0, "Trailing blocks changed");
}

static void testRejections() {
    juce::String error;
    juce::MemoryBlock binary ("bplist00garbage", 15);
    check (buildLogicInstrumentRootCst (binary, "X", 0x61756d75u, 1, 2, error).isEmpty() && error.isNotEmpty(), "Binary plist accepted");
    error.clear();
    check (buildLogicInstrumentRootCst (templateXml(), "X", 0x61756678u /* aufx */, 1, 2, error).isEmpty(), "Effect accepted as instrument");
}

#if JUCE_MAC
static void testBundleOnDisk (const juce::File& folder) {
    folder.deleteRecursively();
    auto first = writeLogicInstrumentPatch (templateXml(), "SKY Keys", 0x61756d75u, 0x55797a70u, 0x536b7973u, "Keys / Test", folder);
    check (first.ok, first.error.toRawUTF8());
    check (first.patchBundle.getChildFile ("#Root.cst").existsAsFile() && first.patchBundle.getChildFile ("data.plist").existsAsFile(), "Bundle files missing");
    auto second = writeLogicInstrumentPatch (templateXml(), "SKY Keys", 0x61756d75u, 0x55797a70u, 0x536b7973u, "Keys / Test", folder);
    check (second.ok && second.patchBundle != first.patchBundle, "Existing bundle was overwritten");
}
#endif

// 0.1.15 one-drag loop: same layout as the companion's verified LogicTrackLoop.swift self-test.
static void testTrackLoop() {
    juce::String error;
    auto cst = buildLogicInstrumentRootCst (templateXml(), "SKY Keys", 0x61756d75u, 0x55797a70u, 0x536b7973u, error);
    cst = setChannelStripTrackName (cst, "Track A");
    const juce::String text (static_cast<const char*> (cst.getData()), cst.getSize());
    check (cst.getSize() == sizeof (tpl::rootCst), "Renaming the track changed the strip size");
    bool named = false;
    for (size_t i = 0; i + 13 <= cst.getSize(); ++i)
        if (std::memcmp (static_cast<const char*> (cst.getData()) + i, "Track A.patch", 13) == 0) named = true;
    check (named, "Track name block was not written");
    // Seven quarter notes at 100 BPM (480 ppq) -> 2 bars.
    std::vector<unsigned char> ev { 0, 0xFF, 0x51, 3, 0x09, 0x27, 0xC0 };
    for (int n = 0; n < 7; ++n) { const unsigned char e[] { (unsigned char) (n == 0 ? 0 : 10), 0x90, 60, 100, 0x83, 0x56, 0x80, 60, 0 }; ev.insert (ev.end(), e, e + 9); }
    ev.insert (ev.end(), { 0, 0xFF, 0x2F, 0 });
    std::vector<unsigned char> smf { 'M','T','h','d', 0,0,0,6, 0,0, 0,1, 0x01,0xE0, 'M','T','r','k' };
    const auto n = (unsigned) ev.size(); smf.insert (smf.end(), { (unsigned char) (n >> 24), (unsigned char) (n >> 16), (unsigned char) (n >> 8), (unsigned char) n });
    smf.insert (smf.end(), ev.begin(), ev.end());
    const auto caf = buildLogicTrackLoop (cst, juce::MemoryBlock (smf.data(), smf.size()), 48000, 0.0, error);
    check (! caf.isEmpty() && error.isEmpty(), "Loop build failed");
    const auto* c = static_cast<const unsigned char*> (caf.getData());
    check (std::memcmp (c, "caff", 4) == 0, "CAF header");
    size_t o = 8; std::vector<std::string> tags;
    while (o + 12 <= caf.getSize()) {
        unsigned long long len = 0; for (int k = 0; k < 8; ++k) len = (len << 8) | c[o + 4 + k];
        char hex[9]; std::snprintf (hex, sizeof hex, "%02x%02x%02x%02x", c[o + 12], c[o + 13], c[o + 14], c[o + 15]);
        tags.push_back (std::memcmp (c + o, "uuid", 4) == 0 ? std::string (hex) : std::string ((const char*) c + o, 4));
        o += 12 + (size_t) len;
    }
    check (o == caf.getSize(), "CAF chunk chain does not end at the file end");
    check ((tags == std::vector<std::string> { "desc", "29819273", "0352811b", "52461c71", "midi", "info", "data" }), "CAF chunk order");
    check (caf.getSize() > (size_t) (48000 * 60 * 8 / 100 * 4), "Silent audio does not cover the loop");
    check (! buildLogicTrackLoop (cst, emptyOneBarMidiFile (120.0), 44100, 120.0, error).isEmpty(), "Instrument-only loop failed");
}

// 0.1.15 Quick Sampler one-drag: mirrors the companion's QuickSamplerTrackLoop self-test.
static void testQuickSamplerStrip() {
    std::vector<unsigned char> w { 'R','I','F','F', 0,0,0,0, 'W','A','V','E','f','m','t',' ', 16,0,0,0, 1,0, 2,0,
                                   0x44,0xAC,0,0, 0x10,0xB1,2,0, 4,0, 16,0, 'd','a','t','a', 0x20,0x62,0x05,0 };
    w.resize (w.size() + 352800, 0);
    WavInfo wav; juce::String error;
    check (readWavInfo (juce::MemoryBlock (w.data(), w.size()), wav, error), "WAV header not read");
    check (wav.frames == 88200 && wav.sampleRate == 44100 && wav.bits == 16 && wav.channels == 2, "WAV fields");
    const juce::File sample ("/Users/test/Library/Application Support/PrismRoll/LogicTracks/t/Samples/Kick A.wav");
    const unsigned char bm[] { 9, 9 };
    const auto strip = buildQuickSamplerChannelStrip (sample, wav, 36, true, juce::MemoryBlock (bm, 2), error);
    check (! strip.isEmpty() && error.isEmpty(), "Quick Sampler strip failed");
    const juce::MemoryBlock gated = buildQuickSamplerChannelStrip (sample, wav, 36, false, {}, error);
    check (! gated.isEmpty() && gated.getSize() != strip.getSize(), "Bookmark chunk did not change the strip");
    auto contains = [] (const juce::MemoryBlock& b, const char* s) {
        const auto n = std::strlen (s);
        for (size_t i = 0; i + n <= b.getSize(); ++i) if (std::memcmp (static_cast<const char*> (b.getData()) + i, s, n) == 0) return true;
        return false;
    };
    check (contains (strip, "Kick A.wav") && contains (strip, "History zone (Kick A.wav)"), "Sample / zone names not written");
    check (contains (strip, "/Users/test/Library/Application Support/PrismRoll/LogicTracks/t/Samples"), "Sample folder not written");
    check (! buildLogicTrackLoop (strip, emptyOneBarMidiFile (120.0), 48000, 120.0, error).isEmpty(), "Quick Sampler loop failed");
}

int main (int argc, char** argv) {
    try {
        testGoldenRoundTrip();
        testLengthsAndIdentity();
        testRejections();
        testTrackLoop();
        testQuickSamplerStrip();
#if JUCE_MAC
        const juce::File out (argc > 1 ? juce::String (argv[1]) : juce::File::getCurrentWorkingDirectory().getChildFile ("logic-patch-output").getFullPathName());
        testBundleOnDisk (out);
#else
        juce::ignoreUnused (argc, argv);
#endif
        std::cout << "LogicPatchWriterTests: golden Logic 11.0.1 template round-trip, length/identity fields, rejections passed\n";
        return 0;
    } catch (const std::exception& e) {
        std::cerr << "LogicPatchWriterTests FAILED: " << e.what() << '\n';
        return 1;
    }
}
