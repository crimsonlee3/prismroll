# Performance tickets

Tickets found by other teams that belong to this programme, ranked and unstaffed. Each carries
the diagnosis so it can be picked up cold. `docs/PERF-STEP0.md` and `docs/PERF-STEP1.md` are the
programme's own work; these are the handoffs.

## PERF-1 — A counted-work assertion for the analysis path (machine-independent)

Found by the engine-timing order (2026-11-23). **Unstaffed.**

### Why it exists

`prowave-engine`'s `analysis::tests::the_work_is_bounded` used to be a wall-clock bound (ten
minutes of audio in under 40 s). That made the suite machine-dependent: it passed alone in
18.3 s and failed at 48.4 s on a box running twenty-four other CPU-bound processes, which is how
QC's pass on build 45 failed it. It is now a **growth** assertion — four times the material
takes about four times as long (ratio of two runs, median of five pairs) — which is
load-independent by construction and still catches unbounded work (an injected quadratic stage
made it fail at 12.1× growth).

What the ratio cannot catch, by definition, is a **uniform constant-factor slowdown**: if every
stage became 3× slower, the ratio stays 4 and the suite stays green. That was the one thing the
old wall-clock bound did catch. The phase delivery lead decided (2026-11-23) not to put that
guard back: a constant-factor regression is this programme's subject, measured on Traven's real
projects, not a test that fails when the build box is busy. The old bound survives as
`analysis::tests::ten_minutes_analyse_in_seconds`, `#[ignore]`d, runnable deliberately on an
idle machine.

This ticket is the load-independent way to get the constant-factor guard back **if** the analysis
path turns out to be where the cycles go.

### The shape

Count the work instead of timing it. The analysis is a fixed sequence of passes over data whose
size is known exactly, so the multiply-add count is deterministic for a given input length —
identical on every machine, every load, every build profile.

The hot loops, all in `crates/prowave-engine/src/analysis.rs`:

| Loop | Where | Iterations |
|---|---|---|
| ACF (the dominant one) | `estimate_tempo`'s `acf` closure: the `x[..n].iter().zip(&x[lag..])` multiply-add-sum chain (`analysis.rs:255–268`) | `flux.len() - lag`, per call |
| ACF lag sweep | `(min_lag..=max_lag).map(score)` (`analysis.rs:270–278`) | `281` lags (`lag_of(MAX_BPM)=120 ..= lag_of(MIN_BPM)=400`), each calling `acf` three times (`lag`, `2·lag`, `4·lag`) |
| Beat tracking | `track_beats`' inner `for (prev, earlier) in score[first..=t - lo_gap]` (`analysis.rs:108–122`) | about `hi_gap - lo_gap` ≈ 200 at 120 BPM, per block |
| Onset picking | `pick_onsets`' running sum and peak scan (`analysis.rs:215–241`) | one pass, `flux.len()` |
| Envelope | `Analyzer::push` (`analysis.rs:174–189`) | one step per sample: `44_100` samples per second vs `RATE = 400` blocks per second |

Each of the 281 lags calls `acf` three times (`lag`, `2·lag`, `4·lag`) and each call is about
`n` multiply-adds long for `n` blocks, so the sweep is ≈ `843 · n` — the dominant cost, and
linear in the material, which is exactly why the ratio test sees 4 when the material is 4×.

So per block the count is ≈ `110` (push at 44.1 kHz) `+ 843` (the ACF sweep) `+ 200` (beat
tracking at 120 BPM) `+ 2` (onset picking) ≈ **1 150 multiply-adds**, and a ten-minute analysis
(240 000 blocks) is ≈ `280 × 10⁶` — which is why the debug build takes ~18 s.

### How to instrument without paying for it

Do **not** increment per multiply-add: an atomic per multiply-add would cost more than the work
and would ruin the timing test it is meant to complement. Add the **loop length** once per loop:

- behind `#[cfg(test)]` — a `static STEPS: AtomicU64` in a small `#[cfg(test)] mod work` inside
  `analysis.rs`, or
- a returned `Work { multiply_adds: u64 }` behind a `#[cfg(any(test, feature = "work-count"))]`
  feature, if this programme wants to read the number in release too.

Accumulate into a plain local inside each function and publish it once per analysis (a single
atomic add, or the field set before returning). Counting then costs a few thousand integer adds
for a ten-minute analysis instead of 250 million atomic ones, so the counted run stays as fast as
the uncounted one and the ratio test can sit beside it. The production `process` path is
untouched either way.

### The assertions it enables

In the same test, next to the ratio (keep the ratio; it is the growth guard that works today):

1. **Growth, exactly:** `work(4N) / work(N) == 4` (± rounding), where `N` is the number of
   blocks analysed. Deterministic — no tolerance for load at all.
2. **A constant per block:** `work(N) / N < LIMIT`, with `LIMIT` set from a measured value with
   headroom. This is the constant-factor guard the wall-clock bound used to be, and it is stable
   across machines because the input is the same.
3. Optionally an absolute count for a ten-minute analysis, as a regression tripwire for the
   `MAX_SECONDS` path.

Violations are readable: "analysing 40 s took 16.0× the work of 10 s" or "1 480 multiply-adds
per block, was about 1 150".

### Acceptance

- `cargo test -p prowave-engine --offline` stays green on a loaded box (it must not reintroduce a
  clock).
- A deliberately injected constant-factor slowdown (e.g. call `acf` twice per lag) makes it fail —
  the same way the quadratic injection was shown to fail the ratio test (`12.1×`, 2026-11-23).
- No change to release behaviour when the counter is test-only.

### Depends on

Nothing. It is additive to the test module and (if the counted value is test-only) to nothing
else. If it is decided that this belongs to `lead-performance`'s programme rather than this
phase's, the ticket moves with its branch; the diagnosis does not change.
