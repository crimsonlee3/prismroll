#include "transfer/LogicPatchWriter.h"
#include "transfer/LogicPatchTemplate.h"
#include <cstring>
#include <iostream>
#include <stdexcept>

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

int main (int argc, char** argv) {
    try {
        testGoldenRoundTrip();
        testLengthsAndIdentity();
        testRejections();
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
