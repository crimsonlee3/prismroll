#include "../Source/sample/SampleRootDetector.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <cstdint>
#include <iostream>
#include <stdexcept>
#include <string_view>
#include <utility>
#include <vector>

namespace {

constexpr double pi = 3.1415926535897932384626433832795;

void check(bool condition, std::string_view message)
{
    if (!condition)
        throw std::runtime_error(std::string(message));
}

[[nodiscard]] double midiFrequency(int midiNote)
{
    return 440.0 * std::exp2((static_cast<double>(midiNote) - 69.0) / 12.0);
}

[[nodiscard]] std::vector<float> sine(double sampleRate, double seconds, double frequency,
                                      double amplitude = 0.75)
{
    std::vector<float> output(static_cast<std::size_t>(std::llround(sampleRate * seconds)));
    for (std::size_t frame = 0; frame < output.size(); ++frame) {
        const double time = static_cast<double>(frame) / sampleRate;
        output[frame] = static_cast<float>(amplitude * std::sin(2.0 * pi * frequency * time));
    }
    return output;
}

void requireDetected(const prism::sample::SampleRootDetectionResult& result, int expectedMidi,
                     double expectedFrequency, std::string_view message)
{
    check(result.status == prism::sample::SampleRootDetectionStatus::detected,
          "expected a detected root");
    check(result.hasSuggestedRoot(), "detected status must expose a valid suggestion");
    check(result.midiNote == expectedMidi, message);
    check(std::abs(result.frequencyHz - expectedFrequency) < 1.5,
          "estimated frequency was outside deterministic tolerance");
    check(std::abs(result.cents) < 10.0, "estimated cents were outside deterministic tolerance");
    check(result.confidence >= 0.80, "steady tonal fixture should be a high-confidence suggestion");
    check(result.stableDurationSeconds >= 0.75,
          "a suggested root must identify a duration-supported stable body");
}

void testSteadySine()
{
    const auto left = sine(44100.0, 2.0, 440.0);
    const auto result = prism::sample::analyzeRoot(left, {}, 44100.0);
    requireDetected(result, 69, 440.0, "steady A4 sine was not mapped to MIDI 69");
}

void testHarmonicRichBassUsesFundamentalRatherThanLargestOvertone()
{
    constexpr double sampleRate = 48000.0;
    constexpr double root = 55.0;
    std::vector<float> bass(static_cast<std::size_t>(sampleRate * 2.0));
    for (std::size_t frame = 0; frame < bass.size(); ++frame) {
        const double time = static_cast<double>(frame) / sampleRate;
        // The second harmonic is intentionally louder than the fundamental.
        const double sample = 0.20 * std::sin(2.0 * pi * root * time)
            + 0.70 * std::sin(2.0 * pi * 2.0 * root * time)
            + 0.35 * std::sin(2.0 * pi * 3.0 * root * time);
        bass[frame] = static_cast<float>(sample);
    }

    const auto result = prism::sample::analyzeRoot(bass, {}, sampleRate);
    requireDetected(result, 33, root,
                    "harmonic-rich bass selected an octave/harmonic instead of the present fundamental");
}

void test808AttackChoosesStableBody()
{
    constexpr double sampleRate = 48000.0;
    constexpr double attackSeconds = 0.14;
    constexpr double bodyFrequency = 55.0;
    std::vector<float> sample(static_cast<std::size_t>(sampleRate * 2.25));
    for (std::size_t frame = 0; frame < sample.size(); ++frame) {
        const double time = static_cast<double>(frame) / sampleRate;
        if (time < attackSeconds) {
            sample[frame] = static_cast<float>(0.85 * std::sin(2.0 * pi * 180.0 * time));
        } else {
            const double bodyTime = time - attackSeconds;
            sample[frame] = static_cast<float>(0.70 * std::exp(-0.22 * bodyTime)
                * std::sin(2.0 * pi * bodyFrequency * bodyTime));
        }
    }

    const auto result = prism::sample::analyzeRoot(sample, {}, sampleRate);
    requireDetected(result, 33, bodyFrequency,
                    "808 transient pitch was chosen instead of its stable low body");
    check(result.stableStartSeconds >= 0.10,
          "stable-body timing incorrectly claims the high-pitched attack as the body");
}

void testPitchSweepDoesNotInventRoot()
{
    constexpr double sampleRate = 44100.0;
    constexpr double seconds = 3.0;
    constexpr double firstFrequency = 45.0;
    constexpr double lastFrequency = 180.0;
    std::vector<float> sweep(static_cast<std::size_t>(sampleRate * seconds));
    const double slope = (lastFrequency - firstFrequency) / seconds;
    for (std::size_t frame = 0; frame < sweep.size(); ++frame) {
        const double time = static_cast<double>(frame) / sampleRate;
        const double cycles = firstFrequency * time + 0.5 * slope * time * time;
        sweep[frame] = static_cast<float>(0.80 * std::sin(2.0 * pi * cycles));
    }

    const auto result = prism::sample::analyzeRoot(sweep, {}, sampleRate);
    check(!result.hasSuggestedRoot(), "continuous pitch sweep must not receive a stable root suggestion");
    check(result.status == prism::sample::SampleRootDetectionStatus::noStablePitch,
          "continuous pitch sweep must be classified as no stable pitch");
    check(result.confidence <= 0.25, "ambiguous sweep confidence must remain low");
}

void testSilenceAndBroadbandNoiseHaveNoSuggestion()
{
    constexpr double sampleRate = 44100.0;
    std::vector<float> silence(static_cast<std::size_t>(sampleRate * 1.5), 0.0f);
    const auto silent = prism::sample::analyzeRoot(silence, {}, sampleRate);
    check(silent.status == prism::sample::SampleRootDetectionStatus::noSignal,
          "silence was not classified as no signal");
    check(!silent.hasSuggestedRoot() && silent.midiNote == -1,
          "silence must never receive a MIDI suggestion");

    std::vector<float> noise(silence.size());
    std::uint32_t state = 0x72c1a4e5U;
    for (std::size_t frame = 0; frame < noise.size(); ++frame) {
        state = state * 1664525U + 1013904223U;
        const double uniform = static_cast<double>(state) / 4294967295.0;
        // A short, decaying random burst is a deterministic clap/hat-like case.
        const double envelope = std::exp(-7.0 * static_cast<double>(frame) / sampleRate);
        noise[frame] = static_cast<float>((2.0 * uniform - 1.0) * envelope);
    }
    const auto noisy = prism::sample::analyzeRoot(noise, {}, sampleRate);
    check(!noisy.hasSuggestedRoot() && noisy.midiNote == -1,
          "broadband percussive noise must not receive a MIDI suggestion");
    check(noisy.confidence <= 0.25, "broadband percussive noise confidence must remain low");
}

void testSampleRates()
{
    constexpr int expectedMidi = 50;
    const double frequency = midiFrequency(expectedMidi);
    for (const double sampleRate : { 22050.0, 44100.0, 48000.0, 96000.0 }) {
        const auto signal = sine(sampleRate, 1.40, frequency);
        const auto result = prism::sample::analyzeRoot(signal, {}, sampleRate);
        requireDetected(result, expectedMidi, frequency,
                        "same sine root was not stable across supported sample rates");
    }
}

void testLowEndRange()
{
    constexpr double sampleRate = 44100.0;
    const auto signal = sine(sampleRate, 1.6, 20.0);
    const auto result = prism::sample::analyzeRoot(signal, {}, sampleRate);
    check(result.hasSuggestedRoot(), "20 Hz tonal input was outside the advertised analysis range");
    check(result.midiNote == 15, "20 Hz was mapped to an unexpected MIDI root");
    check(std::abs(result.frequencyHz - 20.0) < 0.30,
          "20 Hz low-end estimate was outside deterministic tolerance");
}

void testOppositePhaseStereoUsesStrongChannelAndPreservesPcm()
{
    constexpr double sampleRate = 48000.0;
    auto left = sine(sampleRate, 1.8, 220.0);
    std::vector<float> right(left.size());
    std::transform(left.begin(), left.end(), right.begin(), [](float sample) { return -sample; });
    const auto leftBefore = left;
    const auto rightBefore = right;

    const auto result = prism::sample::analyzeRoot(left, right, sampleRate);
    requireDetected(result, 57, 220.0,
                    "opposite-phase stereo channels were cancelled instead of analyzing one channel");
    check(left == leftBefore && right == rightBefore,
          "root analysis changed PCM even though it accepts const sample spans");
}

} // namespace

int main()
{
    try {
        testSteadySine();
        testHarmonicRichBassUsesFundamentalRatherThanLargestOvertone();
        test808AttackChoosesStableBody();
        testPitchSweepDoesNotInventRoot();
        testSilenceAndBroadbandNoiseHaveNoSuggestion();
        testSampleRates();
        testLowEndRange();
        testOppositePhaseStereoUsesStrongChannelAndPreservesPcm();
        std::cout << "SampleRootDetectorTests: stable tonal bodies, harmonics, 808 transients, "
                     "sweeps, silence/noise, sample rates, and opposite-phase stereo passed\n";
        return EXIT_SUCCESS;
    } catch (const std::exception& error) {
        std::cerr << "SampleRootDetectorTests FAILED: " << error.what() << '\n';
        return EXIT_FAILURE;
    }
}
