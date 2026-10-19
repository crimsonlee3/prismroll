#include "timing/CountInPhase.h"

#include <cmath>
#include <cstdlib>
#include <iostream>
#include <stdexcept>
#include <type_traits>

namespace {

constexpr double epsilon = 1.0e-12;

void check(bool condition, const char* message)
{
    if (!condition)
        throw std::runtime_error(message);
}

bool near(double actual, double expected, double tolerance = epsilon)
{
    return std::abs(actual - expected) <= tolerance;
}

void requireStart(double hostPpq, double framesPerBeat,
                  double elapsed, double firstHostBeat, const char* message)
{
    const auto start = prism::timing::alignCountInStart(hostPpq, true, framesPerBeat);
    check(near(start.elapsedBeats, elapsed) && near(start.firstHostBeat, firstHostBeat), message);
}

void testLocalAndInvalidHostStartAtZero()
{
    const auto local = prism::timing::alignCountInStart(123.375, false, 24000.0);
    check(near(local.elapsedBeats, 0.0) && near(local.firstHostBeat, 0.0),
          "No host position must retain the local zero-based count-in");

    const auto nan = prism::timing::alignCountInStart(NAN, true, 24000.0);
    check(near(nan.elapsedBeats, 0.0) && near(nan.firstHostBeat, 0.0),
          "A non-finite host PPQ must not make a speculative phase");
}

void testExactAndJitteredDownbeatsDoNotPauseOneBeat()
{
    constexpr double framesPerBeat = 24000.0;
    constexpr double jitter = 1.5 / framesPerBeat; // within the documented two-frame tolerance

    requireStart(0.0, framesPerBeat, 0.0, 0.0,
                 "Exact PPQ zero introduced an extra one-beat pause");
    requireStart(8.0, framesPerBeat, 0.0, 8.0,
                 "Exact nonzero downbeat introduced an extra one-beat pause");
    requireStart(+jitter, framesPerBeat, 0.0, 0.0,
                 "Positive PPQ jitter around zero delayed the count-in");
    requireStart(-jitter, framesPerBeat, 0.0, 0.0,
                 "Negative PPQ jitter around zero delayed the count-in");
    requireStart(12.0 + jitter, framesPerBeat, 0.0, 12.0,
                 "Positive downbeat jitter delayed the count-in");
    requireStart(12.0 - jitter, framesPerBeat, 0.0, 12.0,
                 "Negative downbeat jitter moved the count-in backwards");
}

void testMidbeatStartsWaitForTheNextHostGrid()
{
    requireStart(0.375, 24000.0, -0.625, 1.0,
                 "PPQ 0.375 did not wait for host PPQ one");
    requireStart(5.25, 24000.0, -0.75, 6.0,
                 "A nonzero mid-beat start did not wait for its next host grid");
    requireStart(-0.25, 24000.0, -0.25, 0.0,
                 "A pre-zero mid-beat start did not align to host PPQ zero");

    // Just outside two frames is a genuine mid-beat start, rather than a
    // rounding residue. It must wait until the next integer grid line.
    constexpr double framesPerBeat = 24000.0;
    const auto outsideTolerance = 2.01 / framesPerBeat;
    requireStart(3.0 + outsideTolerance, framesPerBeat,
                 -(1.0 - outsideTolerance), 4.0,
                 "A real post-downbeat start was incorrectly rounded backwards");
}

void testRestartAndTempoBufferVarianceHaveNoHiddenState()
{
    // The helper is a pure start calculation: rearming at a different Logic
    // PPQ must never retain the preceding take's phase.
    const auto firstTake = prism::timing::alignCountInStart(0.375, true, 24000.0);
    const auto restartedTake = prism::timing::alignCountInStart(29.625, true, 28800.0);
    check(near(firstTake.firstHostBeat, 1.0) && near(firstTake.elapsedBeats, -0.625),
          "Initial mid-beat start phase is incorrect");
    check(near(restartedTake.firstHostBeat, 30.0) && near(restartedTake.elapsedBeats, -0.375),
          "Stop/restart inherited phase from the previous count-in");

    // At any BPM/buffer size, elapsed count beats advance in the same PPQ
    // units. Capture after N count beats is exactly firstHostBeat + N.
    for (const auto framesPerBeat : { 12000.0, 24000.0, 28800.0, 44100.0 }) {
        const auto start = prism::timing::alignCountInStart(7.375, true, framesPerBeat);
        for (const auto countBeats : { 4.0, 8.0 }) {
            const auto capturePpq = 7.375 + (countBeats - start.elapsedBeats);
            check(near(capturePpq, start.firstHostBeat + countBeats),
                  "Frame/PPQ conversion changed the target count-in boundary");
        }
    }
}

void testHostBarAccentUsesAbsolutePpqPhase()
{
    // 4/4: a count begun at PPQ five has weak clicks on five, six and seven;
    // the first strong click is the actual Logic downbeat at eight.
    check(!prism::timing::countInAccent(5.0, 4.0), "PPQ five was incorrectly accented as count click one");
    check(!prism::timing::countInAccent(6.0, 4.0), "PPQ six was incorrectly accented in 4/4");
    check(!prism::timing::countInAccent(7.0, 4.0), "PPQ seven was incorrectly accented in 4/4");
    check(prism::timing::countInAccent(8.0, 4.0), "PPQ eight was not accented as the 4/4 downbeat");
    check(prism::timing::countInAccent(-4.0, 4.0), "Negative host downbeat was not accented");

    // Host 3/4 metadata uses three host quarter beats per bar, independent of
    // the user-selected four/eight quarter-note count duration.
    check(prism::timing::countInAccent(9.0, 3.0), "PPQ nine was not accented as the 3/4 downbeat");
    check(!prism::timing::countInAccent(10.0, 3.0), "PPQ ten was incorrectly accented in 3/4");
    check(!prism::timing::countInAccent(11.0, 3.0), "PPQ eleven was incorrectly accented in 3/4");
    check(!prism::timing::countInAccent(10.25, 3.0), "A non-integer PPQ was incorrectly treated as a click");
    check(!prism::timing::countInAccent(12.0, 0.0), "Invalid metre was incorrectly treated as an accent");
}

static_assert(std::is_trivially_copyable_v<prism::timing::CountInPhaseStart>);

} // namespace

int main()
{
    try {
        testLocalAndInvalidHostStartAtZero();
        testExactAndJitteredDownbeatsDoNotPauseOneBeat();
        testMidbeatStartsWaitForTheNextHostGrid();
        testRestartAndTempoBufferVarianceHaveNoHiddenState();
        testHostBarAccentUsesAbsolutePpqPhase();
        std::cout << "CountInPhaseTests: local/host starts, two-frame jitter, PPQ alignment, restart, metre accents, and 4/8 capture targets passed\n";
        return EXIT_SUCCESS;
    } catch (const std::exception& error) {
        std::cerr << "CountInPhaseTests FAILED: " << error.what() << '\n';
        return EXIT_FAILURE;
    }
}
