#include "LogicPatchWriter.h"
#include "LogicPatchTemplate.h"
#include <cstring>

namespace prism::transfer {
namespace tpl = logic_patch_template;

static std::uint32_t readLE32(const unsigned char* p) {
    return static_cast<std::uint32_t>(p[0]) | (static_cast<std::uint32_t>(p[1]) << 8)
         | (static_cast<std::uint32_t>(p[2]) << 16) | (static_cast<std::uint32_t>(p[3]) << 24);
}
static void writeLE32(unsigned char* p, std::uint32_t v) {
    p[0] = static_cast<unsigned char>(v); p[1] = static_cast<unsigned char>(v >> 8);
    p[2] = static_cast<unsigned char>(v >> 16); p[3] = static_cast<unsigned char>(v >> 24);
}

juce::MemoryBlock buildLogicInstrumentRootCst(const juce::MemoryBlock& aupresetXml,
                                              const juce::String& pluginName,
                                              std::uint32_t type, std::uint32_t subtype,
                                              std::uint32_t manufacturer,
                                              juce::String& error) {
    const auto* t = tpl::rootCst;
    const int total = static_cast<int>(sizeof(tpl::rootCst));
    const int start = tpl::instrumentBlockStart;
    const int oldEnd = start + tpl::blockHeaderSize + static_cast<int>(readLE32(t + start + tpl::blockSizeOffset));
    if (std::memcmp(t + start, "UCuA", 4) != 0 || oldEnd > total) { error = "Patch template is corrupt."; return {}; }

    const auto* xml = static_cast<const char*>(aupresetXml.getData());
    const auto xmlSize = aupresetXml.getSize();
    if (xmlSize < 16 || std::memcmp(xml, "<?xml", 5) != 0
        || juce::String::fromUTF8(xml, static_cast<int>(xmlSize)).lastIndexOf("</plist>") < 0) {
        error = "The captured AU preset is not an XML property list."; return {};
    }
    if (type != 0x61756d75u /* aumu */) { error = "Only Audio Unit instruments (aumu) can become a Logic instrument patch."; return {}; }

    const auto padded = (xmlSize + 3u) & ~static_cast<size_t>(3u);
    juce::MemoryBlock prefix(t + start, static_cast<size_t>(tpl::instrumentPrefixSize));
    auto* p = static_cast<unsigned char*>(prefix.getData());
    std::memset(p + tpl::pluginNameOffset, 0, static_cast<size_t>(tpl::pluginNameFieldSize));
    const auto nameUtf8 = pluginName.toRawUTF8();
    std::memcpy(p + tpl::pluginNameOffset, nameUtf8,
                juce::jmin(std::strlen(nameUtf8), static_cast<size_t>(tpl::pluginNameFieldSize - 1)));
    writeLE32(p + tpl::componentCodesOffset, manufacturer);
    writeLE32(p + tpl::componentCodesOffset + 4, type);
    writeLE32(p + tpl::componentCodesOffset + 8, subtype);
    writeLE32(p + tpl::payloadLengthOffset, static_cast<std::uint32_t>(padded));
    writeLE32(p + tpl::blockSizeOffset,
              static_cast<std::uint32_t>(tpl::instrumentPrefixSize + padded - tpl::blockHeaderSize));

    juce::MemoryBlock out;
    out.append(t, static_cast<size_t>(start));
    out.append(prefix.getData(), prefix.getSize());
    out.append(xml, xmlSize);
    const char zeros[4] = {};
    out.append(zeros, padded - xmlSize);
    out.append(t + oldEnd, static_cast<size_t>(total - oldEnd)); // later blocks + footer kept verbatim
    return out;
}

#if ! JUCE_MAC
LogicPatchResult writeLogicInstrumentPatch(const juce::MemoryBlock&, const juce::String&, std::uint32_t,
                                           std::uint32_t, std::uint32_t, const juce::String&, const juce::File&) {
    return { false, "Logic patches are only written on macOS.", {} };
}
#endif

} // namespace prism::transfer
