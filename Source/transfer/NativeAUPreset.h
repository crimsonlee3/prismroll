#pragma once

#include <juce_audio_processors/juce_audio_processors.h>

#include <cstddef>
#include <cstdint>

namespace prism::transfer {

/** The three numeric identifiers which uniquely select an installed AU component.
    Textual 4CCs are display metadata only; all acceptance decisions use these values. */
struct ComponentIdentity {
    std::uint32_t type = 0;
    std::uint32_t subtype = 0;
    std::uint32_t manufacturer = 0;

    [[nodiscard]] bool isComplete() const noexcept;
    [[nodiscard]] juce::String toDisplayString() const;
    [[nodiscard]] bool operator== (const ComponentIdentity&) const noexcept = default;
};

constexpr std::size_t defaultNativeAUPresetMaximumBytes = 64u * 1024u * 1024u;

/**
    Saving a user AU preset is a deliberate UI/export operation. It must never run
    from processBlock, an audio callback, a worker, or an unattended/background task.
    Capture and restore reject callers that are not on JUCE's message thread.
*/
enum class NativeAUPresetError {
    none,
    unsupportedPlatform,
    notOnMessageThread,
    notAnAudioUnitPlugin,
    nullAudioUnit,
    noLiveAudioComponent,
    badPluginDescriptionIdentifier,
    liveComponentDoesNotMatchPluginDescription,
    presentPresetPolicyBlocked,
    setNegativePresentPresetFailed,
    getClassInfoFailed,
    invalidClassInfo,
    classInfoIdentityDoesNotMatchLiveComponent,
    oversizedClassInfo,
    propertyListSerializationFailed,
    setClassInfoFailed
};

/**
    TN2157 requires a negative-numbered AUPreset before ClassInfo is saved as a
    custom user preset. The naming action is available only for an explicit user
    export. It only retags the currently live state; this implementation never
    "restores" an earlier factory preset, because doing so could reset audible
    parameter values. Read-only capture intentionally does not claim that its
    resulting ClassInfo is a standalone TN2157 custom preset.
*/
enum class NegativePresentPresetPolicy {
    explicitUserInitiatedNegativeUserPreset,
    requireAlreadyNegativeUserPreset,
    readOnlyClassInfo
};

struct NativeAUPresetCaptureOptions {
    /** Required when policy is explicitUserInitiatedNegativeUserPreset. */
    juce::String userPresetName;
    /** Must be set by the explicit UI/export action, never by an unattended flow. */
    bool userInitiated = false;
    NegativePresentPresetPolicy presentPresetPolicy = NegativePresentPresetPolicy::explicitUserInitiatedNegativeUserPreset;
    std::size_t maximumPlistBytes = defaultNativeAUPresetMaximumBytes;
};

struct NativeAUPresetValidation {
    bool valid = false;
    ComponentIdentity identity;
    juce::String error;
};

/**
    Successful nativePlistBytes are a direct binary property-list serialization of
    the ClassInfo dictionary returned by the live AU. There is no PrismRoll wrapper,
    no invented data key, and no VST3 conversion. nativePlistSHA256 is supplied so a
    parent transfer plan can bind the written file to the captured native bytes.
*/
struct NativeAUPresetResult {
    NativeAUPresetError error = NativeAUPresetError::none;
    juce::String message;
    ComponentIdentity identity;
    juce::MemoryBlock nativePlistBytes;
    juce::String nativePlistSHA256;
    juce::StringArray warnings;
    bool classInfoIsExactNativeState = false;
    bool presentPresetWasRetagged = false;
    /** True only when TN2157's negative PresentPreset precondition was met. */
    bool canBeSavedAsStandaloneCustomPreset = false;
    /** True when no PresentPreset mutation occurred; not an .aupreset save claim. */
    bool capturedReadOnlyClassInfo = false;

    [[nodiscard]] bool succeeded() const noexcept { return error == NativeAUPresetError::none; }
};

/** Parses JUCE's AudioUnit:<category>/type,subtype,manufacturer identifier without
    looking up a substitute component. Returns false for non-AU descriptions. */
bool componentIdentityFromPluginDescription (const juce::PluginDescription& description,
                                             ComponentIdentity& identity,
                                             juce::String& error);

/**
    Parses a native plist and requires its root to be a dictionary whose numeric
    type/subtype/manufacturer values exactly equal expected. This is also suitable
    for receiver preflight before any AU is instantiated or modified.
*/
NativeAUPresetValidation validateNativeAUPreset (const juce::MemoryBlock& nativePlistBytes,
                                                 const ComponentIdentity& expected,
                                                 std::size_t maximumPlistBytes = defaultNativeAUPresetMaximumBytes);

/**
    Captures ClassInfo from an already-hosted JUCE AU. The AudioUnit is obtained
    only from AudioPluginInstance::getPlatformSpecificData(), matching JUCE 8.0.12's
    AU implementation; no native handle is guessed. This is macOS-only.
*/
NativeAUPresetResult captureNativeAUPreset (juce::AudioPluginInstance& hostedInstance,
                                            const juce::PluginDescription& description,
                                            const NativeAUPresetCaptureOptions& options = {});

/**
    Lower-level macOS entry point used by native tests and controlled live-AU
    bridges. nativeAudioUnit must be a real AudioUnit pointer obtained from an AU
    host or AudioComponentInstanceNew; arbitrary pointers are not supported.
*/
NativeAUPresetResult captureNativeAUPresetFromAudioUnit (void* nativeAudioUnit,
                                                         const juce::PluginDescription& description,
                                                         const NativeAUPresetCaptureOptions& options = {});

/**
    Validates both the target's live component identity and the supplied ClassInfo
    before setting kAudioUnitProperty_ClassInfo. The target must be a fresh or
    otherwise explicitly disposable exact same AU; this function never resolves by
    display name and never applies bytes to a mismatched component.
*/
NativeAUPresetResult restoreToExactAU (void* nativeAudioUnit,
                                       const juce::PluginDescription& description,
                                       const juce::MemoryBlock& nativePlistBytes,
                                       std::size_t maximumPlistBytes = defaultNativeAUPresetMaximumBytes);

} // namespace prism::transfer
