#include "SampleRootDetector.h"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

namespace prism::sample {
namespace {

constexpr double kMinimumFrequencyHz = 20.0;
constexpr double kMaximumFrequencyHz = 2000.0;
constexpr double kMaximumAnalysisRate = 8000.0;
constexpr double kMaximumInputSeconds = 4.0;
constexpr std::size_t kMaximumInputFrames = 384000;
constexpr double kSilenceRms = 1.0e-4;
constexpr double kWindowSeconds = 0.50;
constexpr double kHopSeconds = 0.125;
constexpr double kMinimumStableDurationSeconds = 0.75;
constexpr double kMinimumPeriodicity = 0.72;
constexpr double kMaximumStableSpreadCents = 18.0;
constexpr double kMaximumStableSlopeCentsPerSecond = 8.0;

struct ChannelEnergy {
    double rms { 0.0 };
    bool hasFiniteSample { false };
};

struct WindowEstimate {
    std::size_t startFrame {};
    std::size_t endFrame {};
    double frequencyHz {};
    double periodicity {};
};

struct StableSegment {
    std::size_t first {};
    std::size_t last {};
    double durationSeconds {};
    double meanPitchCents {};
    double meanPeriodicity {};
    double pitchSpreadCents {};
    double slopeCentsPerSecond {};
    double score {};
};

[[nodiscard]] double clamp01(double value)
{
    return std::clamp(value, 0.0, 1.0);
}

[[nodiscard]] double pitchCents(double frequencyHz)
{
    return 1200.0 * std::log2(frequencyHz / 440.0);
}

[[nodiscard]] ChannelEnergy channelEnergy(std::span<const float> channel, std::size_t frames)
{
    const std::size_t count = std::min(channel.size(), frames);
    if (count == 0)
        return {};

    double sumSquares = 0.0;
    std::size_t finiteCount = 0;
    for (std::size_t index = 0; index < count; ++index) {
        const double value = static_cast<double>(channel[index]);
        if (!std::isfinite(value))
            continue;
        sumSquares += value * value;
        ++finiteCount;
    }

    if (finiteCount == 0)
        return {};

    return { std::sqrt(sumSquares / static_cast<double>(count)), true };
}

[[nodiscard]] std::vector<float> lowPassAndDownsample(std::span<const float> channel,
                                                        std::size_t sourceFrames,
                                                        std::size_t decimation)
{
    std::vector<float> analysis;
    analysis.reserve((sourceFrames + decimation - 1) / decimation);

    for (std::size_t start = 0; start < sourceFrames; start += decimation) {
        const std::size_t end = std::min(sourceFrames, start + decimation);
        double sum = 0.0;
        for (std::size_t index = start; index < end; ++index) {
            const double value = static_cast<double>(channel[index]);
            // A malformed individual sample cannot poison the full analysis.
            if (std::isfinite(value))
                sum += value;
        }
        // Block averaging is a small low-pass filter before decimation. The
        // source spans are never written to or otherwise transformed.
        analysis.push_back(static_cast<float>(sum / static_cast<double>(end - start)));
    }

    return analysis;
}

[[nodiscard]] std::optional<WindowEstimate> estimateWindow(std::span<const float> signal,
                                                             std::size_t startFrame,
                                                             std::size_t windowFrames,
                                                             double analysisRate,
                                                             double activeRms)
{
    double sum = 0.0;
    double sumSquares = 0.0;
    for (std::size_t offset = 0; offset < windowFrames; ++offset) {
        const double value = static_cast<double>(signal[startFrame + offset]);
        sum += value;
        sumSquares += value * value;
    }

    const double count = static_cast<double>(windowFrames);
    const double rms = std::sqrt(sumSquares / count);
    if (rms < activeRms)
        return std::nullopt;

    const double mean = sum / count;
    const double centeredEnergy = sumSquares - (sum * sum / count);
    if (!(centeredEnergy > 1.0e-12))
        return std::nullopt;

    const double maximumFrequency = std::min(kMaximumFrequencyHz, analysisRate * 0.40);
    if (maximumFrequency <= kMinimumFrequencyHz)
        return std::nullopt;

    const std::size_t lowerLag = std::max<std::size_t>(2,
        static_cast<std::size_t>(std::floor(analysisRate / maximumFrequency)));
    const std::size_t upperLag = std::min<std::size_t>(windowFrames / 2,
        static_cast<std::size_t>(std::ceil(analysisRate / kMinimumFrequencyHz)));
    if (upperLag <= lowerLag + 1)
        return std::nullopt;

    // Normalized autocorrelation is calculated across plausible periods, not
    // from a largest spectral bin. The first strong recurrence represents the
    // waveform period and therefore favors a present fundamental over a louder
    // overtone whose half-period does not reproduce the whole waveform.
    std::vector<double> correlation(upperLag + 2, 0.0);
    for (std::size_t lag = lowerLag - 1; lag <= upperLag + 1; ++lag) {
        double cross = 0.0;
        double earlierEnergy = 0.0;
        double laterEnergy = 0.0;
        const std::size_t compared = windowFrames - lag;
        for (std::size_t index = 0; index < compared; ++index) {
            const double earlier = static_cast<double>(signal[startFrame + index]) - mean;
            const double later = static_cast<double>(signal[startFrame + index + lag]) - mean;
            cross += earlier * later;
            earlierEnergy += earlier * earlier;
            laterEnergy += later * later;
        }
        const double denominator = std::sqrt(earlierEnergy * laterEnergy);
        correlation[lag] = denominator > 1.0e-18 ? cross / denominator : 0.0;
    }

    for (std::size_t lag = lowerLag; lag <= upperLag; ++lag) {
        const double current = correlation[lag];
        if (current < kMinimumPeriodicity
            || current < correlation[lag - 1]
            || current < correlation[lag + 1])
            continue;

        const double curvature = correlation[lag - 1] - 2.0 * current + correlation[lag + 1];
        double fraction = 0.0;
        if (curvature < -1.0e-12)
            fraction = 0.5 * (correlation[lag - 1] - correlation[lag + 1]) / curvature;
        fraction = std::clamp(fraction, -0.5, 0.5);

        const double period = static_cast<double>(lag) + fraction;
        const double frequency = analysisRate / period;
        // Integer lags at the advertised endpoints can interpolate a few
        // hundredths of a hertz beyond the nominal boundary (for example,
        // 20 Hz at a 7.35 kHz analysis rate). Do not reject that grid error.
        constexpr double boundaryTolerance = 0.005;
        if (frequency < kMinimumFrequencyHz * (1.0 - boundaryTolerance)
            || frequency > maximumFrequency * (1.0 + boundaryTolerance))
            continue;

        return WindowEstimate { startFrame, startFrame + windowFrames, frequency, current };
    }

    return std::nullopt;
}

[[nodiscard]] double regressionSlopeCentsPerSecond(const std::vector<WindowEstimate>& estimates,
                                                    std::size_t first,
                                                    std::size_t last,
                                                    double analysisRate)
{
    const std::size_t count = last - first + 1;
    if (count < 2)
        return 0.0;

    double sumTime = 0.0;
    double sumPitch = 0.0;
    double sumTimeSquared = 0.0;
    double sumTimePitch = 0.0;
    for (std::size_t index = first; index <= last; ++index) {
        const double time = (static_cast<double>(estimates[index].startFrame)
                             + static_cast<double>(estimates[index].endFrame))
            / (2.0 * analysisRate);
        const double pitch = pitchCents(estimates[index].frequencyHz);
        sumTime += time;
        sumPitch += pitch;
        sumTimeSquared += time * time;
        sumTimePitch += time * pitch;
    }

    const double sampleCount = static_cast<double>(count);
    const double denominator = sampleCount * sumTimeSquared - sumTime * sumTime;
    if (std::abs(denominator) < 1.0e-12)
        return 0.0;
    return (sampleCount * sumTimePitch - sumTime * sumPitch) / denominator;
}

[[nodiscard]] std::optional<StableSegment> findStableSegment(const std::vector<WindowEstimate>& estimates,
                                                               double analysisRate,
                                                               std::size_t hopFrames)
{
    std::optional<StableSegment> best;

    for (std::size_t first = 0; first < estimates.size(); ++first) {
        double lowestPitch = std::numeric_limits<double>::infinity();
        double highestPitch = -std::numeric_limits<double>::infinity();
        double pitchSum = 0.0;
        double periodicitySum = 0.0;

        for (std::size_t last = first; last < estimates.size(); ++last) {
            if (last > first
                && estimates[last].startFrame > estimates[last - 1].startFrame + hopFrames + 1)
                break; // a quiet/non-tonal window interrupts a stable body

            const double pitch = pitchCents(estimates[last].frequencyHz);
            lowestPitch = std::min(lowestPitch, pitch);
            highestPitch = std::max(highestPitch, pitch);
            pitchSum += pitch;
            periodicitySum += estimates[last].periodicity;

            const double spread = highestPitch - lowestPitch;
            if (spread > kMaximumStableSpreadCents)
                break;

            const double duration = static_cast<double>(estimates[last].endFrame
                                                         - estimates[first].startFrame)
                / analysisRate;
            if (duration < kMinimumStableDurationSeconds)
                continue;

            const double slope = regressionSlopeCentsPerSecond(estimates, first, last, analysisRate);
            if (std::abs(slope) > kMaximumStableSlopeCentsPerSecond)
                continue;

            const double averagePeriodicity = periodicitySum
                / static_cast<double>(last - first + 1);
            // Duration is the primary policy, then periodicity. This avoids
            // selecting a short, well-pitched attack over the sustained body.
            const double score = duration * (0.25 + 0.75 * averagePeriodicity);
            if (!best || score > best->score) {
                best = StableSegment {
                    first,
                    last,
                    duration,
                    pitchSum / static_cast<double>(last - first + 1),
                    averagePeriodicity,
                    spread,
                    slope,
                    score,
                };
            }
        }
    }

    return best;
}

[[nodiscard]] SampleRootDetectionResult noSuggestion(SampleRootDetectionStatus status,
                                                       double confidence = 0.0)
{
    SampleRootDetectionResult result;
    result.status = status;
    result.confidence = clamp01(confidence);
    return result;
}

} // namespace

SampleRootDetectionResult analyzeRoot(std::span<const float> left,
                                      std::span<const float> right,
                                      double sampleRate)
{
    if (!std::isfinite(sampleRate) || sampleRate <= 0.0 || (left.empty() && right.empty()))
        return noSuggestion(SampleRootDetectionStatus::invalidInput);

    const double frameLimitAsDouble = std::min(sampleRate * kMaximumInputSeconds,
                                                static_cast<double>(kMaximumInputFrames));
    if (!std::isfinite(frameLimitAsDouble) || frameLimitAsDouble < 1.0)
        return noSuggestion(SampleRootDetectionStatus::invalidInput);
    const std::size_t frameLimit = static_cast<std::size_t>(std::floor(frameLimitAsDouble));

    const ChannelEnergy leftEnergy = channelEnergy(left, frameLimit);
    const ChannelEnergy rightEnergy = channelEnergy(right, frameLimit);
    if (!leftEnergy.hasFiniteSample && !rightEnergy.hasFiniteSample)
        return noSuggestion(SampleRootDetectionStatus::invalidInput);

    const bool useLeft = leftEnergy.rms >= rightEnergy.rms;
    const std::span<const float> channel = useLeft ? left : right;
    const std::size_t sourceFrames = std::min(channel.size(), frameLimit);
    const double sourceRms = useLeft ? leftEnergy.rms : rightEnergy.rms;
    if (sourceFrames == 0 || sourceRms < kSilenceRms)
        return noSuggestion(SampleRootDetectionStatus::noSignal);

    const std::size_t decimation = std::max<std::size_t>(1,
        static_cast<std::size_t>(std::ceil(sampleRate / kMaximumAnalysisRate)));
    const double analysisRate = sampleRate / static_cast<double>(decimation);
    std::vector<float> analysis = lowPassAndDownsample(channel, sourceFrames, decimation);

    const std::size_t windowFrames = std::max<std::size_t>(1,
        static_cast<std::size_t>(std::ceil(analysisRate * kWindowSeconds)));
    const std::size_t hopFrames = std::max<std::size_t>(1,
        static_cast<std::size_t>(std::ceil(analysisRate * kHopSeconds)));
    if (analysisRate <= 2.0 * kMinimumFrequencyHz
        || analysis.size() < windowFrames
        || static_cast<double>(analysis.size()) / analysisRate < kMinimumStableDurationSeconds)
        return noSuggestion(SampleRootDetectionStatus::insufficientAudio);

    double analysisSumSquares = 0.0;
    for (const float sample : analysis)
        analysisSumSquares += static_cast<double>(sample) * static_cast<double>(sample);
    const double analysisRms = std::sqrt(analysisSumSquares / static_cast<double>(analysis.size()));
    if (analysisRms < kSilenceRms)
        return noSuggestion(SampleRootDetectionStatus::noSignal);
    const double activeRms = std::max(kSilenceRms, analysisRms * 0.015);

    std::vector<std::size_t> starts;
    const std::size_t finalStart = analysis.size() - windowFrames;
    for (std::size_t start = 0; start <= finalStart; start += hopFrames) {
        starts.push_back(start);
        if (finalStart - start < hopFrames)
            break;
    }
    if (starts.empty() || starts.back() != finalStart)
        starts.push_back(finalStart);

    std::vector<WindowEstimate> estimates;
    estimates.reserve(starts.size());
    double strongestPeriodicity = 0.0;
    for (const std::size_t start : starts) {
        const auto estimate = estimateWindow(analysis, start, windowFrames, analysisRate, activeRms);
        if (!estimate)
            continue;
        strongestPeriodicity = std::max(strongestPeriodicity, estimate->periodicity);
        estimates.push_back(*estimate);
    }

    const auto stable = findStableSegment(estimates, analysisRate, hopFrames);
    if (!stable) {
        // Individual recurrence can be high on a sweep. It is deliberately a
        // low-confidence non-suggestion unless it survives the body test.
        return noSuggestion(SampleRootDetectionStatus::noStablePitch,
                            std::min(0.25, strongestPeriodicity * 0.25));
    }

    const double frequency = 440.0 * std::exp2(stable->meanPitchCents / 1200.0);
    const double exactMidi = 69.0 + 12.0 * std::log2(frequency / 440.0);
    const long roundedMidi = std::lround(exactMidi);
    if (roundedMidi < 0 || roundedMidi > 127 || !std::isfinite(frequency))
        return noSuggestion(SampleRootDetectionStatus::noStablePitch);

    const double periodicityScore = clamp01((stable->meanPeriodicity - kMinimumPeriodicity)
                                            / (1.0 - kMinimumPeriodicity));
    const double spreadScore = clamp01(1.0 - stable->pitchSpreadCents / kMaximumStableSpreadCents);
    const double slopeScore = clamp01(1.0 - std::abs(stable->slopeCentsPerSecond)
                                      / kMaximumStableSlopeCentsPerSecond);
    const double durationScore = clamp01((stable->durationSeconds - kMinimumStableDurationSeconds)
                                         / 0.75);

    SampleRootDetectionResult result;
    result.status = SampleRootDetectionStatus::detected;
    // This remains a bounded suggestion-strength score, not a claim that an
    // arbitrary real-world sample has a universally correct root.
    result.confidence = std::min(0.98, 0.40 + 0.30 * periodicityScore + 0.14 * spreadScore
                                           + 0.08 * slopeScore + 0.08 * durationScore);
    result.midiNote = static_cast<int>(roundedMidi);
    result.frequencyHz = frequency;
    result.cents = (exactMidi - static_cast<double>(roundedMidi)) * 100.0;
    result.stableStartSeconds = static_cast<double>(estimates[stable->first].startFrame) / analysisRate;
    result.stableDurationSeconds = stable->durationSeconds;
    return result;
}

} // namespace prism::sample
