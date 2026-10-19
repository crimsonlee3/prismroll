#include "transfer/NativeAUPreset.h"

#include <juce_cryptography/juce_cryptography.h>

#include <array>
#include <limits>

#if JUCE_MAC
 #include <AudioToolbox/AudioUnitUtilities.h>
 #include <AudioUnit/AudioUnit.h>
 #include <CoreFoundation/CoreFoundation.h>
#endif

namespace prism::transfer {
namespace {

juce::String fourCCText (std::uint32_t value)
{
    const char text[] { static_cast<char> ((value >> 24) & 0xff),
                        static_cast<char> ((value >> 16) & 0xff),
                        static_cast<char> ((value >> 8) & 0xff),
                        static_cast<char> (value & 0xff), 0 };
    return juce::String::fromUTF8 (text, 4);
}

bool isPrintableFourCC (const juce::String& text)
{
    if (text.getNumBytesAsUTF8() != 4)
        return false;

    const auto* bytes = reinterpret_cast<const unsigned char*> (text.toRawUTF8());
    for (int index = 0; index < 4; ++index)
        if (bytes[index] < 0x20 || bytes[index] > 0x7e)
            return false;

    return true;
}

std::uint32_t parseFourCC (const juce::String& text)
{
    const auto* bytes = reinterpret_cast<const unsigned char*> (text.toRawUTF8());
    return (static_cast<std::uint32_t> (bytes[0]) << 24)
         | (static_cast<std::uint32_t> (bytes[1]) << 16)
         | (static_cast<std::uint32_t> (bytes[2]) << 8)
         |  static_cast<std::uint32_t> (bytes[3]);
}

NativeAUPresetResult failed (NativeAUPresetError error, const juce::String& message)
{
    NativeAUPresetResult result;
    result.error = error;
    result.message = message;
    return result;
}

bool isMessageThreadForNativeState (juce::String& error)
{
    auto* messageManager = juce::MessageManager::getInstanceWithoutCreating();
    if (messageManager == nullptr || ! messageManager->isThisTheMessageThread())
    {
        error = "Native AU preset capture/restore must run on JUCE's message thread; it is forbidden from processBlock, audio callbacks, and background workers.";
        return false;
    }

    return true;
}

#if JUCE_MAC

ComponentIdentity componentIdentity (const AudioComponentDescription& description)
{
    return { static_cast<std::uint32_t> (description.componentType),
             static_cast<std::uint32_t> (description.componentSubType),
             static_cast<std::uint32_t> (description.componentManufacturer) };
}

bool liveComponentIdentity (AudioUnit audioUnit, ComponentIdentity& identity, juce::String& error)
{
    if (audioUnit == nullptr)
    {
        error = "Hosted AudioUnit handle is null.";
        return false;
    }

    const auto component = AudioComponentInstanceGetComponent (audioUnit);
    if (component == nullptr)
    {
        error = "AudioComponentInstanceGetComponent returned no live component.";
        return false;
    }

    AudioComponentDescription description {};
    const auto status = AudioComponentGetDescription (component, &description);
    if (status != noErr)
    {
        error = "AudioComponentGetDescription failed (OSStatus " + juce::String (static_cast<int> (status)) + ").";
        return false;
    }

    identity = componentIdentity (description);
    if (! identity.isComplete())
    {
        error = "Live AudioComponentDescription contains an incomplete numeric identity.";
        return false;
    }

    return true;
}

bool numberIsExactOSType (CFTypeRef value, std::uint32_t expected)
{
    if (value == nullptr || CFGetTypeID (value) != CFNumberGetTypeID())
        return false;

    const auto number = static_cast<CFNumberRef> (value);
    if (CFNumberIsFloatType (number))
        return false;

    std::int64_t integer = 0;
    if (! CFNumberGetValue (number, kCFNumberSInt64Type, &integer))
        return false;

    // AU implementations have historically written FourCCs either as signed
    // SInt32 or as a positive wider integer. Accept only those lossless forms.
    if (integer >= 0 && static_cast<std::uint64_t> (integer) <= std::numeric_limits<std::uint32_t>::max())
        return static_cast<std::uint32_t> (integer) == expected;

    if (integer >= std::numeric_limits<std::int32_t>::min() && integer < 0)
        return static_cast<std::uint32_t> (static_cast<std::int32_t> (integer)) == expected;

    return false;
}

NativeAUPresetValidation validateClassInfoDictionary (CFPropertyListRef propertyList,
                                                       const ComponentIdentity& expected)
{
    NativeAUPresetValidation result;
    if (propertyList == nullptr || CFGetTypeID (propertyList) != CFDictionaryGetTypeID())
    {
        result.error = "Audio Unit ClassInfo is not a property-list dictionary.";
        return result;
    }

    if (! CFPropertyListIsValid (propertyList, kCFPropertyListBinaryFormat_v1_0))
    {
        result.error = "Audio Unit ClassInfo dictionary contains values that cannot be serialized as a native property list.";
        return result;
    }

    const auto dictionary = static_cast<CFDictionaryRef> (propertyList);
    const std::array<CFStringRef, 3> keys { CFSTR ("type"), CFSTR ("subtype"), CFSTR ("manufacturer") };
    const std::array<std::uint32_t, 3> expectedValues { expected.type, expected.subtype, expected.manufacturer };

    for (std::size_t index = 0; index < keys.size(); ++index)
    {
        if (! numberIsExactOSType (CFDictionaryGetValue (dictionary, keys[index]), expectedValues[index]))
        {
            result.error = "Audio Unit ClassInfo " + juce::String::fromUTF8 (CFStringGetCStringPtr (keys[index], kCFStringEncodingUTF8) != nullptr
                                                                            ? CFStringGetCStringPtr (keys[index], kCFStringEncodingUTF8)
                                                                            : "identity")
                         + " is absent, non-integral, wider than 32-bit, or does not match the live AudioComponentDescription.";
            return result;
        }
    }

    result.valid = true;
    result.identity = expected;
    return result;
}

NativeAUPresetResult verifyAudioUnitAndDescription (AudioUnit audioUnit,
                                                     const juce::PluginDescription& description,
                                                     ComponentIdentity& liveIdentity)
{
    ComponentIdentity expected;
    juce::String parseError;
    if (! componentIdentityFromPluginDescription (description, expected, parseError))
        return failed (description.pluginFormatName.equalsIgnoreCase ("AudioUnit")
                           ? NativeAUPresetError::badPluginDescriptionIdentifier
                           : NativeAUPresetError::notAnAudioUnitPlugin,
                       parseError);

    juce::String liveError;
    if (! liveComponentIdentity (audioUnit, liveIdentity, liveError))
        return failed (audioUnit == nullptr ? NativeAUPresetError::nullAudioUnit : NativeAUPresetError::noLiveAudioComponent, liveError);

    if (liveIdentity != expected)
        return failed (NativeAUPresetError::liveComponentDoesNotMatchPluginDescription,
                       "Live AudioComponentDescription " + liveIdentity.toDisplayString()
                         + " does not match PluginDescription identifier " + expected.toDisplayString() + ".");

    NativeAUPresetResult result;
    result.identity = liveIdentity;
    return result;
}

NativeAUPresetResult setOrRequireNegativePresentPreset (AudioUnit audioUnit,
                                                         const NativeAUPresetCaptureOptions& options)
{
    NativeAUPresetResult result;
    if (options.presentPresetPolicy == NegativePresentPresetPolicy::readOnlyClassInfo)
    {
        result.capturedReadOnlyClassInfo = true;
        result.warnings.add ("ClassInfo was captured read-only. TN2157 negative PresentPreset was not set, so this result must not be represented as a standalone custom .aupreset.");
        return result;
    }

    if (options.presentPresetPolicy == NegativePresentPresetPolicy::requireAlreadyNegativeUserPreset)
    {
        AUPreset present {};
        UInt32 size = sizeof (present);
        const auto status = AudioUnitGetProperty (audioUnit, kAudioUnitProperty_PresentPreset,
                                                  kAudioUnitScope_Global, 0, &present, &size);
        const bool isNegative = status == noErr && size == sizeof (present) && present.presetNumber < 0;
        if (present.presetName != nullptr)
            CFRelease (present.presetName);

        if (! isNegative)
            return failed (NativeAUPresetError::presentPresetPolicyBlocked,
                           "Capture policy forbids changing PresentPreset, but this AU does not expose an already-negative user preset. No source preset was restored or changed.");

        result.canBeSavedAsStandaloneCustomPreset = true;
        result.warnings.add ("Captured an already-negative PresentPreset without changing the source AU.");
        return result;
    }

    if (! options.userInitiated)
        return failed (NativeAUPresetError::presentPresetPolicyBlocked,
                       "Setting a negative PresentPreset is allowed only from an explicit user-initiated save/export action. No source preset was changed.");

    if (options.userPresetName.isEmpty())
        return failed (NativeAUPresetError::presentPresetPolicyBlocked,
                       "A non-empty userPresetName is required before setting the negative PresentPreset required by TN2157.");

    const auto presetName = CFStringCreateWithCString (kCFAllocatorDefault, options.userPresetName.toRawUTF8(), kCFStringEncodingUTF8);
    if (presetName == nullptr)
        return failed (NativeAUPresetError::setNegativePresentPresetFailed, "Cannot create the requested user preset name.");

    AUPreset preset {};
    preset.presetNumber = -1;
    preset.presetName = presetName;
    const auto status = AudioUnitSetProperty (audioUnit, kAudioUnitProperty_PresentPreset,
                                              kAudioUnitScope_Global, 0, &preset, sizeof (preset));
    CFRelease (presetName);

    if (status != noErr)
        return failed (NativeAUPresetError::setNegativePresentPresetFailed,
                       "AudioUnitSetProperty(PresentPreset with negative user preset) failed (OSStatus " + juce::String (static_cast<int> (status)) + ").");

    result.presentPresetWasRetagged = true;
    result.canBeSavedAsStandaloneCustomPreset = true;
    result.warnings.add ("PresentPreset was retagged as a negative user preset for TN2157 capture. The prior preset was deliberately not restored, because restoring a factory preset can reset audible state.");
    return result;
}

NativeAUPresetResult captureFromVerifiedAudioUnit (AudioUnit audioUnit,
                                                    const ComponentIdentity& liveIdentity,
                                                    const NativeAUPresetCaptureOptions& options)
{
    auto presetResult = setOrRequireNegativePresentPreset (audioUnit, options);
    if (! presetResult.succeeded())
        return presetResult;

    CFPropertyListRef classInfo = nullptr;
    UInt32 size = sizeof (classInfo);
    const auto getStatus = AudioUnitGetProperty (audioUnit, kAudioUnitProperty_ClassInfo,
                                                 kAudioUnitScope_Global, 0, &classInfo, &size);
    if (getStatus != noErr || classInfo == nullptr)
    {
        if (classInfo != nullptr)
            CFRelease (classInfo);
        return failed (NativeAUPresetError::getClassInfoFailed,
                       "AudioUnitGetProperty(ClassInfo) failed (OSStatus " + juce::String (static_cast<int> (getStatus)) + ").");
    }

    const auto validation = validateClassInfoDictionary (classInfo, liveIdentity);
    if (! validation.valid)
    {
        CFRelease (classInfo);
        return failed (NativeAUPresetError::classInfoIdentityDoesNotMatchLiveComponent, validation.error);
    }

    CFErrorRef serializationError = nullptr;
    const auto encoded = CFPropertyListCreateData (kCFAllocatorDefault, classInfo,
                                                   kCFPropertyListBinaryFormat_v1_0, 0, &serializationError);
    CFRelease (classInfo);
    if (serializationError != nullptr)
        CFRelease (serializationError);

    if (encoded == nullptr)
        return failed (NativeAUPresetError::propertyListSerializationFailed,
                       "The live Audio Unit ClassInfo dictionary could not be serialized as a native plist.");

    const auto encodedBytes = static_cast<std::size_t> (CFDataGetLength (encoded));
    if (encodedBytes > options.maximumPlistBytes)
    {
        CFRelease (encoded);
        return failed (NativeAUPresetError::oversizedClassInfo,
                       "Native Audio Unit ClassInfo exceeds the configured size limit of " + juce::String (static_cast<juce::int64> (options.maximumPlistBytes)) + " bytes.");
    }

    NativeAUPresetResult result = presetResult;
    result.identity = liveIdentity;
    result.nativePlistBytes.append (CFDataGetBytePtr (encoded), encodedBytes);
    CFRelease (encoded);
    result.nativePlistSHA256 = juce::SHA256 (result.nativePlistBytes).toHexString();
    result.classInfoIsExactNativeState = true;
    return result;
}

CFPropertyListRef readNativePropertyList (const juce::MemoryBlock& bytes)
{
    if (bytes.getSize() == 0)
        return nullptr;

    const auto data = CFDataCreate (kCFAllocatorDefault, static_cast<const UInt8*> (bytes.getData()),
                                    static_cast<CFIndex> (bytes.getSize()));
    if (data == nullptr)
        return nullptr;

    CFErrorRef error = nullptr;
    const auto plist = CFPropertyListCreateWithData (kCFAllocatorDefault, data,
                                                     kCFPropertyListImmutable, nullptr, &error);
    CFRelease (data);
    if (error != nullptr)
        CFRelease (error);
    return plist;
}

#endif // JUCE_MAC

} // namespace

bool ComponentIdentity::isComplete() const noexcept
{
    return type != 0 && subtype != 0 && manufacturer != 0;
}

juce::String ComponentIdentity::toDisplayString() const
{
    return fourCCText (type) + "," + fourCCText (subtype) + "," + fourCCText (manufacturer);
}

bool componentIdentityFromPluginDescription (const juce::PluginDescription& description,
                                             ComponentIdentity& identity,
                                             juce::String& error)
{
    identity = {};
    if (! description.pluginFormatName.equalsIgnoreCase ("AudioUnit"))
    {
        error = "PluginDescription is not an AudioUnit.";
        return false;
    }

    constexpr auto prefix = "AudioUnit:";
    const auto& identifier = description.fileOrIdentifier;
    if (! identifier.startsWithIgnoreCase (prefix))
    {
        error = "AudioUnit PluginDescription has no JUCE AudioUnit: identifier.";
        return false;
    }

    const auto identityStart = juce::jmax (identifier.lastIndexOfChar (':'), identifier.lastIndexOfChar ('/')) + 1;
    juce::StringArray tokens;
    tokens.addTokens (identifier.substring (identityStart), ",", "");
    tokens.removeEmptyStrings();
    if (tokens.size() != 3 || ! isPrintableFourCC (tokens[0]) || ! isPrintableFourCC (tokens[1]) || ! isPrintableFourCC (tokens[2]))
    {
        error = "AudioUnit PluginDescription identifier must contain exactly three printable four-character numeric identity fields.";
        return false;
    }

    identity = { parseFourCC (tokens[0]), parseFourCC (tokens[1]), parseFourCC (tokens[2]) };
    return true;
}

NativeAUPresetValidation validateNativeAUPreset (const juce::MemoryBlock& nativePlistBytes,
                                                 const ComponentIdentity& expected,
                                                 std::size_t maximumPlistBytes)
{
    NativeAUPresetValidation result;
    if (! expected.isComplete())
    {
        result.error = "Expected AudioComponentDescription identity is incomplete.";
        return result;
    }

    if (nativePlistBytes.getSize() == 0)
    {
        result.error = "Native Audio Unit ClassInfo plist is empty.";
        return result;
    }

    if (nativePlistBytes.getSize() > maximumPlistBytes)
    {
        result.error = "Native Audio Unit ClassInfo plist exceeds the configured size limit.";
        return result;
    }

   #if JUCE_MAC
    const auto plist = readNativePropertyList (nativePlistBytes);
    if (plist == nullptr)
    {
        result.error = "Native Audio Unit ClassInfo bytes are not a readable property list.";
        return result;
    }

    result = validateClassInfoDictionary (plist, expected);
    CFRelease (plist);
    return result;
   #else
    juce::ignoreUnused (expected, maximumPlistBytes);
    result.error = "Native Audio Unit property-list validation is available only on macOS.";
    return result;
   #endif
}

NativeAUPresetResult captureNativeAUPreset (juce::AudioPluginInstance& hostedInstance,
                                            const juce::PluginDescription& description,
                                            const NativeAUPresetCaptureOptions& options)
{
    // JUCE 8.0.12's AudioUnitPluginInstanceHeadless returns its real AudioUnit
    // here (juce_AudioUnitPluginFormatImpl.h:1185). Do not substitute an opaque
    // getStateInformation block or fabricate a native handle.
    return captureNativeAUPresetFromAudioUnit (hostedInstance.getPlatformSpecificData(), description, options);
}

NativeAUPresetResult captureNativeAUPresetFromAudioUnit (void* nativeAudioUnit,
                                                         const juce::PluginDescription& description,
                                                         const NativeAUPresetCaptureOptions& options)
{
   #if JUCE_MAC
    juce::String threadError;
    if (! isMessageThreadForNativeState (threadError))
        return failed (NativeAUPresetError::notOnMessageThread, threadError);

    const auto audioUnit = reinterpret_cast<AudioUnit> (nativeAudioUnit);
    ComponentIdentity liveIdentity;
    auto verified = verifyAudioUnitAndDescription (audioUnit, description, liveIdentity);
    if (! verified.succeeded())
        return verified;

    auto result = captureFromVerifiedAudioUnit (audioUnit, liveIdentity, options);
    if (result.succeeded())
        result.identity = liveIdentity;
    return result;
   #else
    juce::ignoreUnused (nativeAudioUnit, description, options);
    return failed (NativeAUPresetError::unsupportedPlatform, "Native Audio Unit ClassInfo capture is available only on macOS.");
   #endif
}

NativeAUPresetResult restoreToExactAU (void* nativeAudioUnit,
                                       const juce::PluginDescription& description,
                                       const juce::MemoryBlock& nativePlistBytes,
                                       std::size_t maximumPlistBytes)
{
   #if JUCE_MAC
    juce::String threadError;
    if (! isMessageThreadForNativeState (threadError))
        return failed (NativeAUPresetError::notOnMessageThread, threadError);

    const auto audioUnit = reinterpret_cast<AudioUnit> (nativeAudioUnit);
    ComponentIdentity liveIdentity;
    auto verified = verifyAudioUnitAndDescription (audioUnit, description, liveIdentity);
    if (! verified.succeeded())
        return verified;

    const auto validation = validateNativeAUPreset (nativePlistBytes, liveIdentity, maximumPlistBytes);
    if (! validation.valid)
        return failed (nativePlistBytes.getSize() > maximumPlistBytes ? NativeAUPresetError::oversizedClassInfo
                                                                        : NativeAUPresetError::invalidClassInfo,
                       validation.error);

    const auto plist = readNativePropertyList (nativePlistBytes);
    if (plist == nullptr)
        return failed (NativeAUPresetError::invalidClassInfo, "Native Audio Unit ClassInfo bytes cannot be re-read as a property list.");

    const auto status = AudioUnitSetProperty (audioUnit, kAudioUnitProperty_ClassInfo,
                                              kAudioUnitScope_Global, 0, &plist, sizeof (plist));
    CFRelease (plist);
    if (status != noErr)
        return failed (NativeAUPresetError::setClassInfoFailed,
                       "AudioUnitSetProperty(ClassInfo) failed on the exact target AU (OSStatus " + juce::String (static_cast<int> (status)) + ").");

    NativeAUPresetResult result;
    result.identity = liveIdentity;
    result.nativePlistBytes = nativePlistBytes;
    result.nativePlistSHA256 = juce::SHA256 (nativePlistBytes).toHexString();
    result.classInfoIsExactNativeState = true;

    AudioUnitParameter changed {};
    changed.mAudioUnit = audioUnit;
    changed.mParameterID = kAUParameterListener_AnyParameter;
    changed.mScope = kAudioUnitScope_Global;
    changed.mElement = 0;
    if (AUParameterListenerNotify (nullptr, nullptr, &changed) != noErr)
        result.warnings.add ("ClassInfo restore succeeded, but AUParameterListenerNotify reported an error.");
    return result;
   #else
    juce::ignoreUnused (nativeAudioUnit, description, nativePlistBytes, maximumPlistBytes);
    return failed (NativeAUPresetError::unsupportedPlatform, "Native Audio Unit ClassInfo restore is available only on macOS.");
   #endif
}

} // namespace prism::transfer
