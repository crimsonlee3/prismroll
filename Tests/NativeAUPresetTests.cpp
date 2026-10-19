#include "transfer/NativeAUPreset.h"

#include <iostream>
#include <stdexcept>
#include <thread>

#if JUCE_MAC
 #include <AudioUnit/AudioUnit.h>
 #include <CoreFoundation/CoreFoundation.h>
#endif

using namespace prism::transfer;

namespace {

void check (bool condition, const char* message)
{
    if (! condition)
        throw std::runtime_error (message);
}

#if JUCE_MAC

juce::String fourCC (std::uint32_t value)
{
    const char text[] { static_cast<char> ((value >> 24) & 0xff),
                        static_cast<char> ((value >> 16) & 0xff),
                        static_cast<char> ((value >> 8) & 0xff),
                        static_cast<char> (value & 0xff), 0 };
    return juce::String::fromUTF8 (text, 4);
}

ComponentIdentity getIdentity (AudioUnit audioUnit)
{
    const auto component = AudioComponentInstanceGetComponent (audioUnit);
    check (component != nullptr, "DLS instance has no AudioComponent");
    AudioComponentDescription description {};
    check (AudioComponentGetDescription (component, &description) == noErr, "Cannot read DLS AudioComponentDescription");
    return { static_cast<std::uint32_t> (description.componentType),
             static_cast<std::uint32_t> (description.componentSubType),
             static_cast<std::uint32_t> (description.componentManufacturer) };
}

juce::PluginDescription descriptionFor (const ComponentIdentity& identity)
{
    juce::PluginDescription description;
    description.pluginFormatName = "AudioUnit";
    // The category is intentionally irrelevant: JUCE parses the three fields after
    // the final slash. The real numeric fields are taken from the live component.
    description.fileOrIdentifier = "AudioUnit:Synths/" + fourCC (identity.type) + ","
                                   + fourCC (identity.subtype) + "," + fourCC (identity.manufacturer);
    description.name = "Apple DLS Synth native ClassInfo test";
    return description;
}

class DlsFixture {
public:
    DlsFixture()
    {
        AudioComponentDescription wanted {};
        wanted.componentType = kAudioUnitType_MusicDevice;
        wanted.componentSubType = kAudioUnitSubType_DLSSynth;
        wanted.componentManufacturer = kAudioUnitManufacturer_Apple;
        const auto component = AudioComponentFindNext (nullptr, &wanted);
        check (component != nullptr, "Apple DLS Synth is unavailable on this macOS installation");
        check (AudioComponentInstanceNew (component, &source) == noErr && source != nullptr, "Cannot instantiate source DLS Synth");
        check (AudioComponentInstanceNew (component, &target) == noErr && target != nullptr, "Cannot instantiate independent target DLS Synth");
        identity = getIdentity (source);
        description = descriptionFor (identity);
    }

    ~DlsFixture()
    {
        if (target != nullptr) AudioComponentInstanceDispose (target);
        if (source != nullptr) AudioComponentInstanceDispose (source);
    }

    DlsFixture (const DlsFixture&) = delete;
    DlsFixture& operator= (const DlsFixture&) = delete;

    AudioUnit source = nullptr;
    AudioUnit target = nullptr;
    ComponentIdentity identity;
    juce::PluginDescription description;
};

juce::MemoryBlock tamperTypeIdentity (const juce::MemoryBlock& original)
{
    const auto input = CFDataCreate (kCFAllocatorDefault, static_cast<const UInt8*> (original.getData()),
                                     static_cast<CFIndex> (original.getSize()));
    check (input != nullptr, "Cannot make plist tamper input");
    CFErrorRef readError = nullptr;
    const auto plist = CFPropertyListCreateWithData (kCFAllocatorDefault, input,
                                                     kCFPropertyListMutableContainersAndLeaves, nullptr, &readError);
    CFRelease (input);
    if (readError != nullptr) CFRelease (readError);
    check (plist != nullptr && CFGetTypeID (plist) == CFDictionaryGetTypeID(), "Captured ClassInfo is not mutable dictionary plist");
    const auto mutablePlist = CFDictionaryCreateMutableCopy (kCFAllocatorDefault, 0,
                                                              static_cast<CFDictionaryRef> (plist));
    CFRelease (plist);
    check (mutablePlist != nullptr, "Cannot make mutable ClassInfo tamper copy");

    const std::int32_t tampered = 0x01020304;
    const auto number = CFNumberCreate (kCFAllocatorDefault, kCFNumberSInt32Type, &tampered);
    check (number != nullptr, "Cannot make tampered identity number");
    CFDictionarySetValue (mutablePlist, CFSTR ("type"), number);
    CFRelease (number);

    CFErrorRef writeError = nullptr;
    const auto output = CFPropertyListCreateData (kCFAllocatorDefault, mutablePlist,
                                                  kCFPropertyListBinaryFormat_v1_0, 0, &writeError);
    CFRelease (mutablePlist);
    if (writeError != nullptr) CFRelease (writeError);
    check (output != nullptr, "Cannot serialize identity-tampered ClassInfo");

    juce::MemoryBlock bytes (CFDataGetBytePtr (output), static_cast<std::size_t> (CFDataGetLength (output)));
    CFRelease (output);
    return bytes;
}

NativeAUPresetCaptureOptions namedCaptureOptions()
{
    NativeAUPresetCaptureOptions options;
    options.userPresetName = "PrismRoll Native AU Test";
    options.userInitiated = true;
    options.presentPresetPolicy = NegativePresentPresetPolicy::explicitUserInitiatedNegativeUserPreset;
    return options;
}

void testValidCaptureIdentityAndRoundTrip (DlsFixture& fixture, NativeAUPresetResult& captured)
{
    captured = captureNativeAUPresetFromAudioUnit (reinterpret_cast<void*> (fixture.source), fixture.description, namedCaptureOptions());
    check (captured.succeeded(), "DLS Synth ClassInfo capture failed");
    check (captured.classInfoIsExactNativeState && captured.presentPresetWasRetagged && captured.canBeSavedAsStandaloneCustomPreset,
           "Capture did not report direct native state and documented negative PresentPreset retagging");
    check (captured.identity == fixture.identity && captured.nativePlistBytes.getSize() > 0
           && captured.nativePlistSHA256.length() == 64, "Capture lost live numeric identity or native plist hash");
    check (! captured.warnings.isEmpty() && captured.warnings.joinIntoString (" ").containsIgnoreCase ("not restored"),
           "Capture did not make the no-factory-restore safety policy explicit");

    const auto validation = validateNativeAUPreset (captured.nativePlistBytes, fixture.identity);
    check (validation.valid && validation.identity == fixture.identity, "Captured native plist does not retain live numeric type/subtype/manufacturer");

    const auto restore = restoreToExactAU (reinterpret_cast<void*> (fixture.target), fixture.description, captured.nativePlistBytes);
    check (restore.succeeded() && restore.identity == fixture.identity && restore.classInfoIsExactNativeState,
           "Captured ClassInfo did not restore to a different instance of the exact DLS AU");
}

void testNegativeCases (DlsFixture& fixture, const NativeAUPresetResult& captured)
{
    auto nonAU = fixture.description;
    nonAU.pluginFormatName = "VST3";
    const auto nonAUResult = captureNativeAUPresetFromAudioUnit (reinterpret_cast<void*> (fixture.source), nonAU, namedCaptureOptions());
    check (! nonAUResult.succeeded() && nonAUResult.error == NativeAUPresetError::notAnAudioUnitPlugin,
           "A non-AU PluginDescription was accepted for native AU capture");

    const auto tampered = tamperTypeIdentity (captured.nativePlistBytes);
    const auto tamperedValidation = validateNativeAUPreset (tampered, fixture.identity);
    check (! tamperedValidation.valid, "ClassInfo with a tampered numeric type identity was accepted");
    const auto tamperedRestore = restoreToExactAU (reinterpret_cast<void*> (fixture.target), fixture.description, tampered);
    check (! tamperedRestore.succeeded(), "Identity-tampered ClassInfo was applied to the target AU");

    const juce::MemoryBlock nonPlist ("not-a-plist", 11);
    const auto nonPlistValidation = validateNativeAUPreset (nonPlist, fixture.identity);
    check (! nonPlistValidation.valid, "Non-plist bytes were accepted as ClassInfo");

    const auto oversized = validateNativeAUPreset (captured.nativePlistBytes, fixture.identity, 1);
    check (! oversized.valid && oversized.error.containsIgnoreCase ("size limit"), "Oversized ClassInfo was accepted");
}

void testPresentPresetPolicy (DlsFixture& fixture)
{
    auto notExplicit = namedCaptureOptions();
    notExplicit.userInitiated = false;
    const auto blocked = captureNativeAUPresetFromAudioUnit (reinterpret_cast<void*> (fixture.source), fixture.description, notExplicit);
    check (! blocked.succeeded() && blocked.error == NativeAUPresetError::presentPresetPolicyBlocked,
           "An unattended capture was allowed to retag PresentPreset");

    NativeAUPresetCaptureOptions readOnly;
    readOnly.presentPresetPolicy = NegativePresentPresetPolicy::readOnlyClassInfo;
    const auto capturedReadOnly = captureNativeAUPresetFromAudioUnit (reinterpret_cast<void*> (fixture.source), fixture.description, readOnly);
    check (capturedReadOnly.succeeded() && capturedReadOnly.classInfoIsExactNativeState
           && capturedReadOnly.capturedReadOnlyClassInfo && ! capturedReadOnly.canBeSavedAsStandaloneCustomPreset
           && ! capturedReadOnly.presentPresetWasRetagged,
           "Read-only ClassInfo capture was misrepresented as a standalone custom preset");
}

void testThreadSafetyGate (DlsFixture& fixture)
{
    NativeAUPresetResult workerResult;
    std::thread worker ([&]
    {
        workerResult = captureNativeAUPresetFromAudioUnit (reinterpret_cast<void*> (fixture.source), fixture.description, namedCaptureOptions());
    });
    worker.join();
    check (! workerResult.succeeded() && workerResult.error == NativeAUPresetError::notOnMessageThread
           && workerResult.message.containsIgnoreCase ("audio callbacks"),
           "Capture did not explicitly reject a non-message-thread/callback-equivalent invocation");
}

#endif

} // namespace

int main()
{
   #if JUCE_MAC
    try
    {
        juce::ScopedJuceInitialiser_GUI juceInitialiser;
        DlsFixture fixture;
        NativeAUPresetResult captured;
        testValidCaptureIdentityAndRoundTrip (fixture, captured);
        testNegativeCases (fixture, captured);
        testPresentPresetPolicy (fixture);
        testThreadSafetyGate (fixture);
        std::cout << "NativeAUPresetTests: live DLS ClassInfo capture, numeric identity validation, exact-AU restore, rejection, and message-thread safety passed\n";
        return 0;
    }
    catch (const std::exception& error)
    {
        std::cerr << "NativeAUPresetTests FAILED: " << error.what() << '\n';
        return 1;
    }
   #else
    std::cout << "NativeAUPresetTests is macOS-only (requires Apple DLS Synth and AudioUnit APIs).\n";
    return 0;
   #endif
}
