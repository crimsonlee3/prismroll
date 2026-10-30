#include "transfer/LogicPatchWriter.h"

#include "transfer/LogicPatchTemplate.inc"

#include <cstring>
#include <vector>

namespace prism::transfer {
namespace {

namespace tpl = logic_patch_template;

// Byte layout of the Logic-saved template (verified against the file, see LogicPatchTemplate.inc).
constexpr std::size_t instrumentBlockStart = 249;
constexpr std::size_t instrumentBlockEnd = 6361;      // start of the patch-reference block
constexpr std::size_t patchRefBlockEnd = 6573;
constexpr std::size_t ucuaHeaderBytes = 36;
constexpr std::size_t blockSizeField = 28;           // LE uint32 = block bytes - 36
constexpr std::size_t xmlPrefixBytes = 208;          // UCuA header + named-XML-AU prefix
constexpr std::size_t pluginNameField = 156;         // NUL-padded, 12 bytes up to the codes
constexpr std::size_t pluginNameBytes = 12;
constexpr std::size_t manufacturerField = 168;       // LE uint32 each
constexpr std::size_t typeField = 172;
constexpr std::size_t subtypeField = 176;
constexpr std::size_t versionField = 182;            // LE uint32 packed AU version
constexpr std::size_t payloadLengthField = 188;      // LE uint32 = padded XML bytes
constexpr std::size_t patchRefNameField = 52;        // NUL-padded text up to +190
constexpr std::size_t patchRefNameBytes = 138;

std::uint32_t readLE (const std::uint8_t* p) noexcept
{
    return static_cast<std::uint32_t> (p[0]) | (static_cast<std::uint32_t> (p[1]) << 8)
         | (static_cast<std::uint32_t> (p[2]) << 16) | (static_cast<std::uint32_t> (p[3]) << 24);
}

void writeLE (std::uint8_t* p, std::uint32_t v) noexcept
{
    p[0] = static_cast<std::uint8_t> (v & 0xff); p[1] = static_cast<std::uint8_t> ((v >> 8) & 0xff);
    p[2] = static_cast<std::uint8_t> ((v >> 16) & 0xff); p[3] = static_cast<std::uint8_t> ((v >> 24) & 0xff);
}

void writeText (std::uint8_t* field, std::size_t fieldBytes, const juce::String& text)
{
    std::memset (field, 0, fieldBytes);
    const auto* utf8 = text.toRawUTF8();
    const auto length = std::min (std::strlen (utf8), fieldBytes - 1); // keep a NUL terminator
    std::memcpy (field, utf8, length);
}

bool templateLooksIntact()
{
    const auto* b = tpl::cst + instrumentBlockStart;
    return tpl::cstSize > patchRefBlockEnd
        && std::memcmp (tpl::cst, "OCuA", 4) == 0
        && std::memcmp (b, "UCuA", 4) == 0
        && std::memcmp (tpl::cst + instrumentBlockEnd, "UCuA", 4) == 0
        && readLE (b + blockSizeField) + ucuaHeaderBytes == instrumentBlockEnd - instrumentBlockStart
        && readLE (b + payloadLengthField) == instrumentBlockEnd - instrumentBlockStart - xmlPrefixBytes
        && std::memcmp (b + typeField, "umua", 4) == 0                       // 'aumu' little-endian
        && std::memcmp (b + xmlPrefixBytes, "<?xml", 5) == 0;
}

juce::String xmlEscape (const juce::String& s)
{
    return s.replace ("&", "&amp;").replace ("<", "&lt;").replace (">", "&gt;").replace ("\"", "&quot;");
}

} // namespace

std::uint32_t packAUVersion (const juce::String& versionText)
{
    const auto parts = juce::StringArray::fromTokens (versionText.trim(), ".", "");
    auto part = [&parts] (int i) { return i < parts.size() ? static_cast<std::uint32_t> (juce::jlimit (0, 0xffff, parts[i].getIntValue())) : 0u; };
    return (part (0) << 16) | ((part (1) & 0xff) << 8) | (part (2) & 0xff);
}

juce::MemoryBlock buildLogicInstrumentCst (const LogicPatchInstrument& instrument,
                                           const juce::String& patchFileName,
                                           juce::String& error)
{
    if (! templateLooksIntact()) { error = "Built-in Logic channel-strip template failed its integrity check"; return {}; }
    if (instrument.type != 0x61756d75u /* 'aumu' */) { error = "Only AU instruments (type 'aumu') can be written as a Logic instrument patch"; return {}; }
    if (instrument.subtype == 0 || instrument.manufacturer == 0) { error = "Incomplete AU component identity"; return {}; }

    const auto& xml = instrument.aupresetXml;
    if (xml.getSize() < 32 || std::memcmp (xml.getData(), "<?xml", 5) != 0) { error = "Native preset is not an XML .aupreset"; return {}; }
    if (xml.getSize() > 64u * 1024u * 1024u) { error = "Native preset exceeds 64 MB"; return {}; }

    // Payload: XML text, then NULs up to a 4-byte boundary (at least one), as in the Logic-saved file.
    std::vector<std::uint8_t> payload (static_cast<const std::uint8_t*> (xml.getData()),
                                       static_cast<const std::uint8_t*> (xml.getData()) + xml.getSize());
    while (! payload.empty() && payload.back() == 0) payload.pop_back();
    do { payload.push_back (0); } while (payload.size() % 4 != 0);

    std::vector<std::uint8_t> out;
    out.reserve (tpl::cstSize + payload.size());
    out.insert (out.end(), tpl::cst, tpl::cst + instrumentBlockStart);              // OCuA header, verbatim

    const auto prefixStart = out.size();
    out.insert (out.end(), tpl::cst + instrumentBlockStart, tpl::cst + instrumentBlockStart + xmlPrefixBytes);
    auto* prefix = out.data() + prefixStart;
    writeText (prefix + pluginNameField, pluginNameBytes, instrument.pluginName);
    writeLE (prefix + manufacturerField, instrument.manufacturer);
    writeLE (prefix + typeField, instrument.type);
    writeLE (prefix + subtypeField, instrument.subtype);
    writeLE (prefix + versionField, instrument.componentVersion);
    writeLE (prefix + payloadLengthField, static_cast<std::uint32_t> (payload.size()));
    writeLE (prefix + blockSizeField, static_cast<std::uint32_t> (xmlPrefixBytes + payload.size() - ucuaHeaderBytes));
    out.insert (out.end(), payload.begin(), payload.end());

    const auto refStart = out.size();
    out.insert (out.end(), tpl::cst + instrumentBlockEnd, tpl::cst + tpl::cstSize);  // remaining blocks + footer
    writeText (out.data() + refStart + patchRefNameField, patchRefNameBytes, patchFileName);

    return juce::MemoryBlock (out.data(), out.size());
}

juce::String buildLogicPatchDataPlist (const juce::String& trackName)
{
    // Same keys and values as the Logic-saved patch's data.plist; only Channel_name differs.
    // Written as an XML property list (Logic reads property lists through CoreFoundation).
    return juce::String (R"(<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>VersionPatches</key>
	<integer>40014</integer>
	<key>channels</key>
	<array>
		<dict>
			<key>Channel_chaStrCategory</key>
			<string></string>
			<key>Channel_inputIndex_1</key>
			<integer>-1</integer>
			<key>Channel_inputIsBus</key>
			<false/>
			<key>Channel_instID</key>
			<integer>88</integer>
			<key>Channel_isMuted</key>
			<false/>
			<key>Channel_isSolo</key>
			<false/>
			<key>Channel_name</key>
			<string>)") + xmlEscape (trackName) + R"(</string>
			<key>Channel_outputIndex</key>
			<integer>0</integer>
			<key>Channel_outputIsBus</key>
			<false/>
			<key>Channel_outputIsStereo</key>
			<true/>
			<key>Channel_receiveChannel</key>
			<integer>-1</integer>
			<key>Channel_sends</key>
			<array>
				<dict/>
				<dict/>
			</array>
			<key>Channel_seqColorIndex</key>
			<integer>9</integer>
			<key>Channel_userDidModifySmartControls</key>
			<false/>
			<key>Filename</key>
			<string>#Root.cst</string>
			<key>Root</key>
			<true/>
			<key>Track_icon</key>
			<integer>4642</integer>
			<key>UUID</key>
			<string>EACE095F-D65B-4077-9C24-66B9DC7D3B21</string>
		</dict>
	</array>
</dict>
</plist>
)";
}

juce::File defaultLogicPatchDirectory()
{
    return juce::File::getSpecialLocation (juce::File::userMusicDirectory)
        .getChildFile ("Audio Music Apps/Patches/Instrument/PrismRoll");
}

LogicPatchResult writeLogicInstrumentPatch (const juce::File& directory,
                                            const juce::String& trackName,
                                            const LogicPatchInstrument& instrument)
{
    LogicPatchResult result;
    auto baseName = juce::File::createLegalFileName (trackName.trim()).trim();
    if (baseName.isEmpty()) baseName = "PrismRoll Instrument";

    if (! directory.createDirectory()) { result.error = "Cannot create " + directory.getFullPathName(); return result; }
    auto bundle = directory.getChildFile (baseName + ".patch");
    for (int n = 2; bundle.exists() && n < 1000; ++n)
        bundle = directory.getChildFile (baseName + " " + juce::String (n) + ".patch");
    if (bundle.exists()) { result.error = "Too many patches with this name"; return result; }

    juce::String error;
    const auto cst = buildLogicInstrumentCst (instrument, bundle.getFileName(), error);
    if (cst.isEmpty()) { result.error = error; return result; }

    const auto temp = directory.getNonexistentChildFile (".prismroll-patch-tmp", "", false);
    if (! temp.createDirectory()
        || ! temp.getChildFile ("#Root.cst").replaceWithData (cst.getData(), cst.getSize())
        || ! temp.getChildFile ("data.plist").replaceWithText (buildLogicPatchDataPlist (trackName.isNotEmpty() ? trackName : baseName), false, false, "\n")
        || ! temp.moveFileTo (bundle))
    {
        temp.deleteRecursively();
        result.error = "Could not write the patch bundle";
        return result;
    }
    result.ok = true;
    result.patchBundle = bundle;
    return result;
}

} // namespace prism::transfer
