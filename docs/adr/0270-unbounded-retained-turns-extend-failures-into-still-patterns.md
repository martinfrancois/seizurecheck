---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Unbounded retained turns extend failures into still patterns

## Context and Problem Statement

[ADR 0269](0269-retain-observed-turns-only-while-their-support-corresponds.md) retains an
observed reversal for one second while its stripe support continues to correspond. At revision
08a6608b02488b83f347f0af4d90b83e81b7452a, that detects the two- and three-second oscillations
measured for [issue 137](https://github.com/martinfrancois/seizurecheck/issues/137), but misses a
four-second cycle with the same half-pixel amplitude and 35%-area diagonal stripe patch.

Removing only the retained-turn age check detects that missed witness. Does continuous stripe
correspondence justify retaining a reversal without expiry?

## Decision Drivers

* Detect oscillation without extending its failures into stationary material.
* Separate an observed reversal from evidence that the pattern still changes.
* Preserve the measured miss and its reproduction instead of changing an expected verdict.

## Considered Options

* Keep finite retention while a replacement policy remains unverified
* Retain supported reversals without an age limit

## Decision Outcome

Chosen option: "Keep finite retention while a replacement policy remains unverified", because
the unbounded alternative reports changing-pattern failures after the input has become still.
This keeps ADR 0269's existing behavior. It does not establish one second as an optimum or
close issue 137.

The diagnostic alternative removed only `read_from(event.at, turn_from)` from the extra
retained-turn read in `MotionWindow`. It kept support correspondence, event creation and the
legacy motion conditions. The four-second oscillation then failed under all four pattern rule
sets, with 523,258 changing pixels against a 518,400-pixel threshold. The unchanged detector
counted at most 458,258 changing pixels and passed it.

A second input makes the cost visible through the public result. It uses a 1920 by 1080 frame
at 30 fps, 45-degree black and white stripes of period 120 pixels in a 1120 by 720 rectangle
starting at pixel 96, 96. The rectangle covers 38.89% of the frame, below the stationary limit.
The stripes oscillate half a pixel each way over a 120-frame cycle through frame 120, then hold
that exact image through frame 239. The renderer matches the existing generator at the sampled
frames, and the held suffix has no phase jump or pixel change.

The unchanged detector's changing failures end at frame 105. The alternative reports one
continuous changing failure from frame 90 through frame 239, including the still suffix. Its
changing area in that suffix is 588,032 pixels, above the threshold; the unchanged detector has
zero changing pixels after frame 131. Both whole clips already fail for their oscillating
prefix. The demonstrated regression is an incorrect extension of the failure span, not a new
whole-clip Fail verdict.

### Consequences

* Good, because a public regression protects the clearing of reversal history after motion stops.
* Bad, because the measured four-second oscillation miss remains open.
* Neutral, because this decision changes no threshold, analysis version or detector behavior.

### Confirmation

Run `observed_turns_expire_after_diagonal_oscillation_stops` in
`crates/seizurecheck-core/tests/pattern/oscillation.rs` through
`ci/run cargo test --release -p seizurecheck-core --test pattern` with that test-name filter.
It asserts all four pattern verdicts and the exact changing-failure spans. Bypassing only the
retained-turn read-age condition must fail that regression.

The expected endpoints protect the current interpretation. They are not a standard's statement
that every pattern becomes stationary within one second. A replacement policy needs continued
oscillation, stopped-motion and steady-drift controls, and must address variable timestamps and
range boundaries. Support identity alone is insufficient evidence of continuing motion.

## Pros and Cons of the Options

### Keep finite retention while a replacement policy remains unverified

Keep the current detector and expose its reproduced miss in the known limitations and issue.
Use the stopped-motion regression to evaluate later changes.

* Good, because it preserves the measured clearing of stale reversal evidence.
* Bad, because it still misses the four-second witness.

### Retain supported reversals without an age limit

Read an eligible retained reversal for as long as the stripe intervals correspond, regardless
of how long ago the reversal occurred.

* Good, because it detects the missed four-second witness.
* Bad, because unchanged stripe intervals also support a still image, so the measured failure
  persists throughout the held suffix.
