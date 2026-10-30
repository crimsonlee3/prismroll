#include "transfer/LogicPatchWriter.h"
#include "transfer/LogicPatchTemplate.inc"

#include <cstring>
#include <iostream>
#include <stdexcept>

namespace {
using namespace prism::transfer;

void check (bool condition, const char* message)
{
    if (! condition) throw std::runtime_error (message);
}

std::uint32_t fourCCLE (const char* s)
{
    return static_cast<std::uint32_t> (static_cast<unsigned char> (s[0])) | (static_cast<std::uint32_t> (static_cast<unsigned char> (s[1])) << 8)
         | (static_cast<std::uint32_t> (static_cast<unsigned char> (s[2])) << 16) | (static_cast<std::uint32_t> (static_cast<unsigned char> (s[3])) << 24);
}

LogicPatchInstrument templateInstrument()
{
    namespace tpl = logic_patch_template;
    LogicPatchInstrument sky;
    sky.pluginName = "SKY Keys";
    sky.manufacturer = fourCCLE ("sykS");
    sky.type = fourCCLE ("umua");
    sky.subtype = fourCCLE ("pzyU");
    sky.componentVersion = 0x000108f6u;
    const auto* xml = tpl::cst + 249 + 208;
    std::size_t length = 6361 - (249 + 208);
    while (length > 0 && xml[length - 1] == 0) --length;
    sky.aupresetXml = juce::MemoryBlock (xml, length);
    return sky;
}

void testRebuildsLogicSavedTemplateExactly()
{
    juce::String error;
    const auto cst = buildLogicInstrumentCst (templateInstrument(), "PR-Test SKY Atlas Bounce.patch", error);
    check (cst.getSize() == logic_patch_template::cstSize, "rebuilt size differs from the Logic-saved channel strip");
    check (std::memcmp (cst.getData(), logic_patch_template::cst, cst.getSize()) == 0, "rebuilt bytes differ from the Logic-saved channel strip");
}

void testDifferentPayloadUpdatesLengthsAndIdentity()
{
    auto instrument = templateInstrument();
    instrument.pluginName = "A Very Long Plugin Name";
    instrument.subtype = fourCCLE ("tseT");
    instrument.aupresetXml = juce::MemoryBlock ("<?xml version=\"1.0\"?><plist><dict/></plist>\n", 45);
    juce::String error;
    const auto cst = buildLogicInstrumentCst (instrument, "x.patch", error);
    check (cst.getSize() > 0, error.toRawUTF8());
    const auto* b = static_cast<const std::uint8_t*> (cst.getData()) + 249;
    std::uint32_t blockSize = 0, payload = 0;
    std::memcpy (&blockSize, b + 28, 4); std::memcpy (&payload, b + 188, 4);
    check (payload % 4 == 0 && payload >= 46, "payload not NUL-terminated and 4-byte aligned");
    check (blockSize + 36 == 208 + payload, "block size field does not match payload");
    check (std::memcmp (b + 176, "tseT", 4) == 0, "subtype not written");
    check (b[156 + 11] == 0, "plugin name not NUL-terminated within its field");
    check (std::memcmp (b + 208 + payload, "UCuA", 4) == 0, "next block does not follow the instrument block");
}

void testRejectsNonInstrumentsAndBinaryPresets()
{
    juce::String error;
    auto effect = templateInstrument(); effect.type = 0x61756678u; // 'aufx'
    check (buildLogicInstrumentCst (effect, "x.patch", error).isEmpty(), "effect AU was accepted as an instrument");
    auto binary = templateInstrument(); binary.aupresetXml = juce::MemoryBlock ("bplist00xxxxxxxxxxxxxxxxxxxxxxxxxxxx", 36);
    check (buildLogicInstrumentCst (binary, "x.patch", error).isEmpty(), "binary plist was accepted as XML aupreset");
}

void testWritesBundleWithoutOverwriting()
{
    const auto dir = juce::File::getSpecialLocation (juce::File::tempDirectory).getNonexistentChildFile ("prism-patch-test", "", false);
    const auto first = writeLogicInstrumentPatch (dir, "Keys & Things", templateInstrument());
    check (first.ok, first.error.toRawUTF8());
    check (first.patchBundle.getChildFile ("#Root.cst").existsAsFile(), "#Root.cst missing");
    check (first.patchBundle.getChildFile ("data.plist").loadFileAsString().contains ("<string>Keys &amp; Things</string>"), "track name not written");
    const auto second = writeLogicInstrumentPatch (dir, "Keys & Things", templateInstrument());
    check (second.ok && second.patchBundle != first.patchBundle, "second patch overwrote the first");
    dir.deleteRecursively();
}
} // namespace

int main()
{
    try
    {
        check (packAUVersion ("1.8.246") == 0x000108f6u, "AU version packing");
        testRebuildsLogicSavedTemplateExactly();
        testDifferentPayloadUpdatesLengthsAndIdentity();
        testRejectsNonInstrumentsAndBinaryPresets();
        testWritesBundleWithoutOverwriting();
        std::cout << "LogicPatchWriterTests: Logic-saved template round trip, field updates, rejection and bundle writing passed\n";
        return 0;
    }
    catch (const std::exception& error)
    {
        std::cerr << "LogicPatchWriterTests FAILED: " << error.what() << '\n';
        return 1;
    }
}
