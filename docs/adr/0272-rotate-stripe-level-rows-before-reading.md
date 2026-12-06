---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Rotate stripe-level rows before reading the predecessor

## Context and Problem Statement

At 5208e44c6352f98b6ab433ae1ebc409c46e430c8, `Levels::of` reads its predecessor before
rotating the two cached rows. At column zero, the map comparison uses the preceding row
but its cached level comes from two rows earlier. [Issue 278](https://github.com/martinfrancois/seizurecheck/issues/278)
records the defect. A scanner-generated horizontal dark stripe reads 200 cd/m² instead of
0 at its second sample. How should the cache preserve the stripe's actual level?

## Decision Drivers

* Reused levels must belong to the matched stripe and preceding scan sample.
* Preserve the existing stripe-level and pulse interpretations and their thresholds.
* Keep repeated interior summation out of the per-pixel path.
* Distinguish confirmed internal errors from demonstrated public verdict changes.

## Considered Options

* Rotate cached rows before lookup
* Remove stripe-level reuse

## Decision Outcome

Chosen option: "Rotate cached rows before lookup", because the regression identifies a row-order
error and moving that operation preserves reuse with the correct predecessor.

`Levels::of` advances the row before reading its stripe level. `skip` advances it before recording
an unavailable level. Each band starts with empty buffers. The stripe match, level arithmetic,
pulse thresholds and pattern interpretation remain unchanged. This corrects the implementation
of [ADR 0239](0239-follow-pulsing-stripes-two-samples.md); it adds no interpretation threshold.

The corrected level feeds pulse detection, so the four pattern analysis versions rise under
[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md): ITU-R, Ofcom and ISO from 28
to 29, NHK/JBA from 27 to 28. WCAG stays 13 and Trace stays 12. This is conservative versioning for
a calculation that could alter a verdict, not a claim that the bounded probe found one.

### Consequences

* Good, because first-column reads use the preceding row's level and skipped pixels cannot reuse an older row's entry.
* Good, because stripe interiors remain summed once along a line in a band.
* Bad, because the affected analysis versions need new qualification even where prior recorded verdicts agree.

### Confirmation

Run `cargo test --release -p seizurecheck-core --lib pattern::level` and the motion tests.
`scanner_stripe_at_first_column_reads_the_previous_row` establishes admission and direction
through the real scanner before asserting 0 at the dark stripe's first and second samples.
`scanner_levels_match_stripe_samples_across_band_starts_and_skipped_pixels` checks more than 7,000
admitted samples. `diagonal_and_vertical_reads_use_the_preceding_row_or_recompute_after_a_skip`
covers both diagonals, vertical stripes, skipped predecessors and independent band starts.
The literal analysis-version test and result-digest version tuples must match the rule sets.

## Pros and Cons of the Options

### Rotate cached rows before lookup

Advance the two row buffers before the first read or skip in a new row, then store the current
pixel's level in the current-row buffer.

* Good, because it fixes the scanner-generated mismatch without changing level arithmetic.
* Good, because it keeps existing reuse and band isolation.
* Bad, because the row-order invariant still requires explicit boundary regressions.

### Remove stripe-level reuse

Compute the level from the matched stripe's samples for every pixel, with no cached rows.

* Good, because there is no cached-row association to maintain.
* Bad, because every pixel repeats work over the same stripe interior.
* Bad, because it changes more of the execution path than the confirmed ordering defect requires; no performance comparison was run for this option.

## More Information

The scanner regression uses a 64×128 luminance plane with alternating four-sample horizontal
stripes at 200 and 0 cd/m². The admitted Columns-primary samples at column 0, rows 4/5, have distances
from the stripe start of 0/1. Before the fix row 5 returns 13107200 luminance units, exactly 200 cd/m²,
instead of 0. Five level tests and 43 motion tests pass after the fix.

A bounded public-API comparison used six 60-frame 128×128 sRGB fixtures at 30 fps. Horizontal
period-eight stripes occupy columns 0..47 over background code 128, with light 255 and dark 20.
Still, pulsing and monotonic-drift cases each use phases 0/1. Pulses lower the light code by
12 times the smaller of frame modulo 10 and 10 minus that value. Drift advances one sample every
three frames. All four pattern rules run. Complete Analysis debug records were identical
before/after: still and drift Pass, pulse Fail. This establishes no public change on those six
fixtures, not universal output equivalence. The comparison preceded the version bump.

Recorded footage results retain their measured prior analysis versions until a new actual run.
This change does not relabel those records, alter expected verdicts or replace digest hashes to
obtain agreement. Release-candidate evidence remains subject to the
[release acceptance gate in issue 245](https://github.com/martinfrancois/seizurecheck/issues/245).
