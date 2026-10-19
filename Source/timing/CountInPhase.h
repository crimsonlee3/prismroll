#pragma once

#include <cmath>

namespace prism::timing {

/**
    Phase of an armed count-in relative to the host quarter-note clock.

    `elapsedBeats` is deliberately allowed to be negative: when recording is
    armed during a host beat, it represents the fractional lead-in until the
    next quarter-note grid point. A caller which completes a N-quarter-note
    count when elapsedBeats reaches N will therefore begin capture at
    firstHostBeat + N, not at an arbitrary callback boundary.
*/
struct CountInPhaseStart {
    double elapsedBeats = 0.0;
    double firstHostBeat = 0.0;
};

/**
    Choose the count-in origin from a host PPQ (quarter-note) position.

    With a valid host position, a count armed mid-beat waits for the next
    quarter-note grid line. Positions within roughly two audio frames of a
    grid line are treated as that line, avoiding a one-beat delay caused by
    normal PPQ/frame conversion jitter. `framesPerBeat` must be positive to
    enable that tolerance; an invalid or non-positive value simply uses exact
    integer comparison. With no usable host position, local timing starts at
    zero and no speculative phase is invented.

    This function operates only in quarter-note units. It deliberately has no
    time-signature denominator parameter and must not be used to reinterpret
    4/8 as bars or to synthesize subdivisions for unsupported metres.
*/
[[nodiscard]] inline CountInPhaseStart alignCountInStart(
    double hostQuarterBeat, bool validHost, double framesPerBeat) noexcept
{
    if (!validHost || !std::isfinite(hostQuarterBeat))
        return {};

    const auto nearestGrid = std::round(hostQuarterBeat);
    const auto tolerance = framesPerBeat > 0.0 && std::isfinite(framesPerBeat)
        ? 2.0 / framesPerBeat
        : 0.0;

    // Never turn a true downbeat into an extra beat of silence merely because
    // of a tiny host PPQ/frame-conversion residual.
    if (std::abs(hostQuarterBeat - nearestGrid) <= tolerance)
        hostQuarterBeat = nearestGrid;

    const auto firstGrid = std::ceil(hostQuarterBeat);
    const auto lead = firstGrid - hostQuarterBeat;
    return { -lead, firstGrid };
}

/**
    Return whether an integer host quarter-note click is a bar accent.

    The result is based on the absolute host clock, not on the count-in's
    relative click index. Thus a count begun on host PPQ 5 in 4/4 accents
    PPQ 8 rather than incorrectly accenting PPQ 5. `beatsPerBar` is expressed
    in host quarter notes; callers should supply it only for supported
    quarter-note count-in modes (for example, the 4 or 8 beats selected by
    this plug-in), not convert an arbitrary 6/8 subdivision here.
*/
[[nodiscard]] inline bool countInAccent(double hostClickBeat,
                                        double beatsPerBar) noexcept
{
    if (!std::isfinite(hostClickBeat) || !std::isfinite(beatsPerBar)
        || beatsPerBar <= 0.0)
        return false;

    const auto click = std::round(hostClickBeat);
    // A click scheduler normally calls this at integral PPQ. This tolerance
    // only absorbs a numerical residual; a non-grid PPQ is never a click.
    constexpr double gridTolerance = 1.0e-9;
    if (std::abs(hostClickBeat - click) > gridTolerance)
        return false;

    const auto barPhase = std::fmod(click, beatsPerBar);
    return std::abs(barPhase) <= gridTolerance
        || std::abs(std::abs(barPhase) - beatsPerBar) <= gridTolerance;
}

} // namespace prism::timing
