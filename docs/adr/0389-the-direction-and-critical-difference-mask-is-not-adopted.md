---
status: accepted
date: 2026-12-11
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Measure a direction and critical-difference mask without adopting it

## Context and Problem Statement

[Issue 680](https://github.com/martinfrancois/seizurecheck/issues/680) follows the performance work of
[issue 584](https://github.com/martinfrancois/seizurecheck/issues/584). The adjacent-extrema
detector in `crates/seizurecheck-core/src/flash/detection.rs` calls `Extrema::advance` for every
changed pixel. A candidate mask by direction and critical difference could avoid the calls for
pixels that reversed too little to move the turning point. How many scalar updates remain after
that mask, and does counting them show a gain worth a production change?

## Decision Drivers

* A change must keep ties at the current extreme, reversals at the critical difference, gradual
  origins, frame dates and the photometric rounding order.
* A change that removes a transition a later frame needs is incorrect.
* Keep a performance change only when a measurement shows its gain.
* The prototype times in the issue do not establish a speedup, and the control varied by more than
  the difference between the builds.

## Considered Options

* Measure the mask against the scalar oracle and keep the scalar advance
* Apply the direction and critical-difference mask in the production band loop
* Replace the update with a branchless form

## Decision Outcome

Chosen option: "Measure the mask against the scalar oracle and keep the scalar advance", because the
test shows the mask only skips a comparison that `Extrema::advance` already makes before it writes
anything. Counting fewer candidate calls therefore does not remove arithmetic from the loop, and
the issue recorded no end-to-end gain.

### Consequences

* Good, because the production detector keeps one path and the same state per pixel.
* Good, because the measurement stays as a test that proves the mask never skips a needed update.
* Bad, because the test does not measure the issue's film clips, so it cannot show what the mask
  would cost or save on that footage.
* Neutral, because the mask definition remains available in the test module for a later experiment.

### Confirmation

Run `cargo test -p seizurecheck-core flash::detection::short_lookback_tests --lib -- --nocapture`.
The test `direction_and_critical_difference_mask_measures_remaining_scalar_updates` checks the
masked copy against `Extrema::advance` after every frame and prints the counts for the dense and
sparse sequences. The test `the_mask_keeps_ties_and_the_threshold_reversal` checks the tie and the
reversal at the critical difference.

## Pros and Cons of the Options

### Measure the mask against the scalar oracle and keep the scalar advance

The test derives the direction and critical-difference candidates from the scalar state, advances a
masked copy only for those candidates, and compares its transitions, origins and state with the
scalar oracle after every frame.

* Good, because it measures the candidate count without changing the detector's result.
* Good, because a skipped sample is proven to leave the turning point as it was.
* Bad, because a count on generated sequences does not establish the cost on real footage.

### Apply the direction and critical-difference mask in the production band loop

The band loop would ask the mask before it calls `Extrema::advance`, and a rejected pixel would
keep its state untouched.

* Good, because the loop would call `advance` only for candidates.
* Bad, because the mask repeats the critical-difference comparison that `advance` already makes,
  adding a branch without removing the comparable work.
* Bad, because the issue's clips showed no established end-to-end gain.

### Replace the update with a branchless form

The turning-point update would compute both extremes and select the next state without matching the
direction.

* Good, because the loop would have fewer branches.
* Bad, because the issue measured 8.044 s against a control of 7.838 to 8.147 s, which does not
  establish a gain.

## More Information

The test on 2026-12-11 used 131 pixels over 24 frames. It built one dense sequence, where most
pixels change every frame, and one sparse sequence, where every pixel rises in the second frame and
only a few change after that. The critical difference was 20 cd/m2 with the darker state below
160 cd/m2. The rows with "contrast" also require a Michelson contrast of 1/17 or more.

| Sequence | Critical difference | Changed samples | Masked candidates | Turning points that changed |
| --- | --- | --- | --- | --- |
| dense | absolute | 3013 | 1805 | 1286 |
| sparse | absolute | 672 | 394 | 357 |
| dense | contrast | 3013 | 1949 | 1753 |
| sparse | contrast | 672 | 394 | 357 |

The mask kept every transition and origin, and the masked state equalled the scalar state after
every frame. The issue's Dominion clips were not measured in this change.
