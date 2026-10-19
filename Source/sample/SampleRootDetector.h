#pragma once

#include <span>

namespace prism::sample {

/**
 * Outcome of bounded waveform-only root analysis. A result is a suggestion,
 * not metadata and not a tuning transformation.
 */
enum class SampleRootDetectionStatus {
    detected,
    noSignal,
    insufficientAudio,
    noStablePitch,
    invalidInput,
};

/**
 * A conservative root-pitch suggestion for a stereo or mono PCM source.
 *
 * midiNote is -1 unless status is detected. cents is the signed distance of
 * frequencyHz from that rounded MIDI note. stableStartSeconds and
 * stableDurationSeconds locate the duration-supported region used for the
 * estimate; they are zero when no root is suggested.
 */
struct SampleRootDetectionResult {
    SampleRootDetectionStatus status { SampleRootDetectionStatus::invalidInput };
    double confidence { 0.0 }; // [0, 1], meaningful only as a suggestion strength
    int midiNote { -1 };
    double frequencyHz { 0.0 };
    double cents { 0.0 };
    double stableStartSeconds { 0.0 };
    double stableDurationSeconds { 0.0 };

    [[nodiscard]] constexpr bool hasSuggestedRoot() const noexcept
    {
        return status == SampleRootDetectionStatus::detected
            && midiNote >= 0 && midiNote <= 127 && frequencyHz > 0.0;
    }
};

/**
 * Analyze an unchanged PCM view and, when a duration-supported tonal body is
 * found, suggest its numeric MIDI root. The detector inspects at most the
 * earliest four seconds (and 384000 source frames) of one strongest channel,
 * low-pass/downsamples only its private analysis copy, and supports 20-2000 Hz
 * where the source sample rate permits it.
 *
 * No result is a promise of universal pitch-recognition accuracy. Silence,
 * broadband/percussive material, changing-pitch material, malformed inputs,
 * and bodies too short to establish stability deliberately produce no MIDI
 * suggestion.
 */
[[nodiscard]] SampleRootDetectionResult analyzeRoot(std::span<const float> left,
                                                     std::span<const float> right,
                                                     double sampleRate);

} // namespace prism::sample
