---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois chose the strict side for this issue, and the exact comparison if it cost under 2% of the benchmark, on 2026-11-16"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Red distances are compared on the exact fractions

## Context and Problem Statement

A red transition needs two colours more than 0.2 apart on the CIE 1976 u'v' diagram (0.2 or more
under the Trace Center 2024 proposal). Photometry computed `u' = 4X / (X + 15Y + 3Z)` and
`v' = 9Y / (X + 15Y + 3Z)` from the integer tristimulus values, rounded each to 1/65,536, and
compared the squared distance of the rounded points with the limit
([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)). Each rounded
coordinate is off by up to half a unit, so a distance moved by up to about 1.4 units, 0.000022.
[Issue 173](https://github.com/martinfrancois/seizurecheck/issues/173) found pairs that are more
than 0.2 apart and passed: on 8-bit BT.709 video, (210, 25, 29) and (173, 105, 144) on a BT.1886
display, and (129, 16, 16) and (111, 63, 92) on Ofcom's table. The test pair of PQ content in
BT.2020 primaries that was meant to sit under the limit, (600, 300, 300) and (554, 460, 408), is
0.2000082 apart and passed for the same reason. How does the analysis compare a distance with the
limit, so that no rounding of u' and v' decides a verdict?

## Decision Drivers

* martinfrancois decided the issue for the strict side: a change more than 0.2 apart must count.
* Identical results on every platform, so integers only
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* martinfrancois's bound on cost: the exact comparison only if it costs under 2% on the benchmark.
* No new dependency for a few lines of arithmetic that the standard library covers.

## Considered Options

* Exact fractions, compared in 256 bits with the standard library
* Exact fractions, compared with a big-integer crate
* Rounded coordinates against 0.2 minus the bound of the rounding error
* Rounded coordinates, with the error accepted in a record

## Decision Outcome

Chosen option: "Exact fractions, compared in 256 bits with the standard library", because it
removes the rounding from the comparison, needs no new crate, and measured faster than the
rounded comparison, well inside martinfrancois's limit of 2% (see More Information).

* `ExactChromaticity` holds the numerators `4X` and `9Y` and the denominator `X + 15Y + 3Z` of a
  colour. A table entry is at most 2^30 and the matrix entries weigh less than 2^21 in the
  denominator, so each of the three is below 2^51.
* Two colours are compared over their common denominator `d1 * d2`, below 2^102. The two
  differences of the numerators are below it too, so the sum of their squares stays below 2^205.
  `distance^2 = n / (d1 * d2)^2` against `(numerator / denominator)^2` becomes
  `n * denominator^2` against `(numerator * d1 * d2)^2`, both below 2^238. `u128::carrying_mul`
  gives the 256-bit products.
* The limit's numerator and denominator are 16-bit numbers, so the comparison stays within 256
  bits. The limit of every rule set is 1/5.
* `Chromaticity` keeps u' and v' rounded to 1/65,536 for reading, as `PixelPhotometry` gives
  them. No comparison uses it.
* "More than 0.2" and "0.2 or more" now differ only for two colours exactly 0.2 apart. With the
  rounded points no pair could be, because 2^32 is not a multiple of 25. With exact fractions it
  takes a pair whose distance is a fraction with a denominator near 2^100 that happens to equal
  1/5. Each rule set keeps its own comparison, as
  [ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md) asks.
* The analysis version of every rule set rises: all six count red flashes with this distance.

### Consequences

* Good, because the only rounding left before the comparison is that of the lookup tables and of
  the matrix, which the integers of every platform share. On the pairs of the tests this moves a
  distance by up to 0.0000031, against up to 0.000022 for the rounded points.
* Good, because the test pair of PQ content now fails as the text asks. The tests hold new pairs
  nearer the limit, at 0.20000012 and 0.19999989. The pair that was meant to sit over the limit,
  (600, 300, 300) and (554, 468, 184), is 0.2000126 apart and still fails.
* Neutral, because a red transition costs a few 128-bit multiplications per pixel and earlier
  frame where it needed two 128-bit divisions per colour. Only pixels whose saturated-red flag
  differs from an earlier frame reach it, and the analysis measured 6.3% faster in the median on
  flashing red content.
* Bad, because `ChromaticityDistance` takes 16-bit terms where it took 32-bit ones, and a test
  can no longer set a limit exactly at the distance of two colours of a video. The tests check
  the two comparisons at the limit itself on points at whole units, in `tests/rule_set.rs`.

### Confirmation

`a_distance_just_over_0_2_fails_after_the_rounding` in
`crates/seizurecheck-core/tests/flash/red_video.rs`,
`a_pq_red_flash_just_over_0_2_fails_where_rounding_would_pass_it` in
`crates/seizurecheck-core/tests/flash/hdr.rs`,
`a_red_transition_needs_a_distance_of_0_2_compared_as_each_text_words_it` and
`a_chromaticity_distance_holds_for_the_largest_values` in `crates/seizurecheck-core/tests/rule_set.rs`,
and the 256-bit helpers' unit tests in `crates/seizurecheck-core/src/photometry.rs`. Tests run in
debug builds, where an overflow of the 128-bit steps would stop them.

## Pros and Cons of the Options

### Exact fractions, compared in 256 bits with the standard library

Photometry hands over the integer numerators and denominator of u' and v', and the rule set
cross-multiplies them, with `u128::carrying_mul` for the two products that need 256 bits.

* Good, because no rounding of u' and v' reaches a verdict.
* Good, because `carrying_mul` is in the standard library of Rust 1.99, the pinned toolchain.
* Bad, because a reader has to follow two helpers of 256-bit arithmetic, each a few lines.

### Exact fractions, compared with a big-integer crate

The same comparison, with a crate such as `crypto-bigint`, `bnum` or `ruint` for the 256-bit
numbers.

* Good, because the arithmetic would come from a maintained library.
* Bad, because it adds a dependency, with its licence and its updates, for one multiplication and
  one addition with carry that the standard library already gives.

### Rounded coordinates against 0.2 minus the bound of the rounding error

Keep the rounded points and count a distance as far enough from 0.2 minus 1.5 units of 1/65,536
on.

* Good, because the code changes little and every pair more than 0.2 apart fails.
* Bad, because pairs up to 0.000022 under 0.2 fail too, which no text asks for. martinfrancois's
  brief names it the fallback if the exact comparison costs 2% or more.

### Rounded coordinates, with the error accepted in a record

Keep the comparison and record the error and its bound, as ADR 0053 does for luminance.

* Good, because nothing changes.
* Bad, because it keeps passes for red flashes the texts fail, the side martinfrancois ruled out.

## More Information

### Cost

`analysis_speed` of `seizurecheck-core` on the flashing red content of all five kinds of colour
(sRGB, SDR video at 8 and 10 bits, PQ, HLG), all six rule sets and one thread, before and with
this change, in alternating pairs, each run pinned to processors 0 to 7 at plain priority. The
machine, 24 processors, was shared with other builds on 2026-11-16, at a one-minute load of 3 to
55. User plus system CPU time, with this change against without, per pair:

| Runs | Pairs | Load | Median | Faster in |
| --- | --- | --- | --- | --- |
| 30 frames each | 7 | 22 to 55 | -5.2% | 7 pairs |
| 30 frames each | 7 | 11 to 51 | -6.7% | 6 pairs |
| 8 frames each | 12 | 7 to 20 | -7.4% | 11 pairs |
| 30 frames each | 7 | 3 to 25 | -6.3% | 6 pairs |

Over all 33 pairs the median difference is -6.3%, and this change was faster in 30. By the sign
test the 95% confidence interval of the median runs from the 11th to the 23rd smallest of the 33
differences: from -7.8% to -4.9%. Its upper end is under the limit of 2%. Wall time gives the same
interval. Single pairs spread from -43.9% to +9.4%, because the load moved within a pair.

### Distances of the test pairs

Distances of the pairs in the tests, from the integer tristimulus values in exact fractions, and
from the rounded points (the tables and the matrix as the code builds them):

| Pair | Model | Exact | Rounded points |
| --- | --- | --- | --- |
| (210, 25, 29), (173, 105, 144) | BT.1886, 8-bit BT.709 | 0.200016600 | 0.199999007 |
| (129, 16, 16), (111, 63, 92) | Ofcom's table, 8-bit BT.709 | 0.200018878 | 0.199999916 |
| (600, 300, 300), (554, 460, 408) | PQ, 10-bit BT.2020 | 0.200008224 | 0.199999484 |
| (600, 300, 300), (544, 457, 311) | PQ, 10-bit BT.2020 | 0.200000119 | 0.199996245 |
| (600, 300, 300), (552, 466, 211) | PQ, 10-bit BT.2020 | 0.199999893 | 0.199998331 |
| (94, 39, 35), (56, 32, 57) | BT.1886, 8-bit BT.709 | 0.200000115 | 0.200000001 |
| (231, 22, 20), (166, 83, 144) | BT.1886, 8-bit BT.709 | 0.199995809 | 0.199999998 |

Without any rounding, from the transfer functions and WCAG's seven-decimal matrix in 60-digit
arithmetic, issue 173 gives 0.2000196 and 0.2000220 for the first two pairs.

### Which way the luminance rounding of ADR 0053 errs

With this decision martinfrancois asked which way the accepted rounding of luminance errs, and for a
fix only if it errs on the passing side by more than its stated bound. ADR 0053 states its bound
as one unit of 1/65,536 cd/m2: a true value within that distance of a limit can land on the
other side. Measured against 50-digit arithmetic on every
entry of the sRGB, BT.1886 and Ofcom tables at 8 and 10 bits (16-bit sRGB every 61st entry) and
the PQ table at 10 bits:

* A table entry is within 0.4999 units of the curve, on both sides.
* A luminance, the weighted mean of three entries rounded half up, is within 0.98 units of the
  same mean of the exact curve, on both sides: from -0.98 to +0.97 units over 20,000 random
  colours per table.

The bound also holds by construction: each entry is within half a unit, the weights of a
luminance add up to one, and the sum is rounded once more, so a luminance is less than one unit
off. A comparison such as `hi - lo >= 20 * 65,536` takes the difference of two luminances, each
within that bound, so the difference is less than two units off, both ways; the random colours
reached 1.95. That is 0.00003 cd/m2, more than 1,000 times smaller than the closest case in
Trace's media. No luminance errs by more than the bound ADR 0053 states, on either side, so the
rounding needs no fix. Two larger
deviations have records of their own: the 16-bit luminance weights differ from the printed
four-decimal ones by up to 86 units on one SDR luminance of BT.709 primaries, from -86 to +85
units on the same colours, on both sides
([ADR 0057](0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md)
states 69 units for sRGB), and the system gamma of HLG is interpolated within 8 units, and within
1.01 units above 1 cd/m2
([ADR 0090](0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md)).
