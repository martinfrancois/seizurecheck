# Design

## Context

`Chromaticity::of_tristimulus` in `crates/seizurecheck-core/src/photometry.rs` divided `4X` and `9Y` by
`X + 15Y + 3Z` and rounded each to 1/65,536. `ChromaticityDistance::is_reached` in
`crates/seizurecheck-core/src/rule_set.rs` compared the squared distance of the rounded points with
the limit. Red detection (`flash/red.rs`) asks for the chromaticity of a pixel only where its
saturated-red flag differs from an earlier frame, so the comparison runs rarely. See proposal.md
for the pairs the rounding passed.

## Goals / Non-Goals

- Goal: no rounding of u' and v' decides which side of a rule set's limit a pair of colours is on.
- Goal: integers only, the same on every platform.
- Non-goal: the rounding of the lookup tables and of the matrix, which every platform shares and
  which moves a distance of the test pairs by at most 0.000003.
- Non-goal: the luminance comparisons. ADR 0210 records which way their rounding errs.

## Decisions

- `ExactChromaticity` holds `4X`, `9Y` and `X + 15Y + 3Z` as `u64`. Each is below 2^51: a table
  entry is at most `MAX_LIGHT`, 2^30, and the matrix entries weigh less than 2^21 in the
  denominator. Every primary has u' and v' below 1, so each numerator is below the denominator.
- Two colours are compared over the common denominator `d1 * d2`, below 2^102. The differences
  of the numerators over it are below it, so the sum of their squares, `n`, is below 2^205.
  `n * denominator^2` against `(numerator * d1 * d2)^2` stays below 2^238 with 16-bit terms.
- `u128::carrying_mul`, stable in the pinned Rust 1.99.1, gives the 256-bit products; a pair of
  `u128` as high and low halves compares as the number. No crate is added.
- `Chromaticity` keeps the rounded u' and v' as `PixelPhotometry` gives them, for reading.
  `ExactChromaticity::rounded` derives it, and `From<Chromaticity>` gives the exact point at its
  units, which the tests use to state points on the diagram.
- `ChromaticityDistance::numerator` and `denominator` become `u16`, which keeps the comparison in
  256 bits. Every rule set's limit is 1/5.
- The analysis version of every rule set rises by one, by ADR 0032: all six count red flashes.

## Risks / Trade-offs

- A test can no longer set a limit exactly at the distance of two colours of a video, since that
  distance is a fraction with a denominator near 2^100. The two comparisons at the limit itself
  are checked on points at whole units in `tests/rule_set.rs`, and the video test brackets the
  pair's distance.
- Cost: a few 128-bit multiplications per pixel and earlier frame where two 128-bit divisions per
  colour were. In 33 alternating pairs of `analysis_speed` runs on flashing red content, against
  `main`, the change was faster in 30, and the 95% confidence interval of the median difference
  by the sign test is -7.8% to -4.9%, under martinfrancois's limit of 2%. ADR 0210 has the runs.
