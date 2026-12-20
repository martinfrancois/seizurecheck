---
status: accepted
date: 2026-12-20
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# ISO counts short bursts and merges fast flashes

## Context and Problem Statement

In [issue 429](https://github.com/martinfrancois/seizurecheck/issues/429), two bursts of
five flashes at 72 Hz occupy part of one second. The merge in
[ADR 0047](0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md) can leave fewer
than seven runs. Yet the second contains ten flashes. What does the upper bound in
ISO 9241-391:2016 clauses 5.2.1 c) and 5.2.3 c) apply to?

## Decision Drivers

* A short burst can exceed the lower limit without reaching the upper one.
* A burst can also hide three slower flashes in the same second.
* The text gives a count in a second. It gives no procedure for mixing rates or areas.

## Considered Options

* Test both counts separately
* Merge nearby runs alone
* Count every run with both bounds
* Drop the upper bound

## Decision Outcome

Chosen option: "Test both counts separately", because the plain count catches short bursts
and the merged count still finds slower changes beside a long burst.

At each presentation time, count runs per pixel in the half-open second of
[ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md).
One area contains pixels with seven through 129 runs. A second contains pixels with seven
or more runs after merging. Seven is the first count over three pairs, and 130 makes
65 pairs. Compare each area with one quarter of the frame. Report the larger area,
keeping its bounds. Never add the two areas. Apply this to red and luminance separately.

For gradual red transitions, use the crossing dates for the upper bound. The seven
qualifying legs still need their origins in the second. Requiring the first origin of
all 130 legs to fit could turn continuous alternation at 130 fps into 129 legs forever.

The onset counts even if later windows contain 65 or more flashes. A still second before
alternation gives a complete rolling second with four flashes before the next flash
arrives. Extending the recording cannot erase that interval. The
[ballot checklist](https://github.com/martinfrancois/seizurecheck/issues/821) asks for
worked examples in F8 through F13.

A held picture can also begin to fail when the oldest change leaves the second and the
count drops from 130 to 129. The reading that ignores a start after a pause can make
the same difference. Test both bounds again for that reading.

### Consequences

* Good, because both the burst and the mixed-rate cases have a test.
* Bad, because after unpacking the counter we retain more dates for the upper bound.
  One bit per pixel per frame costs about 36 MiB for 144 full masks at 1920 by 1080.
* Bad, because gradual red transitions keep one more mask, about 253 KiB at 1920 by 1080, for
  each distinct area that qualifies, until its oldest change leaves the second. Fast red
  flicker whose area changes on every frame keeps the most of them.
* Bad, because fast flicker over a large part of a high-rate video takes longer to check. With ISO
  alone on four threads at 1920 by 1080, three seconds of a white area that flickers and moves at
  144 frames a second took 27 to 29 s of processor time, up from 16 to 19 s, and 1.3 GB, up from
  1.2 GB. For 2.5 seconds of a red one at 240 frames a second it was 93 to 97 s, up from 64 to 66 s,
  and 3.0 GB, up from 2.5 GB. A video without flicker at 25 frames a second took the same time and
  memory within the spread of the runs.
* Bad, because the plain count reads each pixel. The count of a flash that moves
  ([ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)) still merges, so a
  short burst of fast flashes passes under ISO when its object moves on before any pixel has
  seen seven changes. Over a quarter of the frame it draws the warning of
  [ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md).
* A report restricted to the steady part of a fast sequence can pass even if its onset fails.

### Confirmation

Run `ci/run cargo test -p seizurecheck-core --test flash fast_flashes`. Check the last
failing frame at 130 fps, the two short bursts and the staggered patches. Run the red
cohort tests for gradual changes. `a_fast_burst_that_moves_draws_the_warning_of_iso` in
`crates/seizurecheck-core/tests/flash/moving_flashes.rs` holds the case of the object that moves.

## Pros and Cons of the Options

### Test both counts separately

Choose the larger of two independently measured areas.

* Good, because neither reading erases a failure under the other.
* Bad, because a checker applying only one reading may disagree.

### Merge nearby runs alone

Refresh the earlier run whenever a new run in that direction falls within 1/65 s of it.

* Good, because a fast burst contributes to the count of slower changes around it.
* Bad, because the ten flashes in the example can pass.

### Count every run with both bounds

Ignore a pixel once it reaches 130 runs in the second.

* Good, because this follows the numeric limits directly.
* Bad, because a pixel with six slow changes followed by 140 fast ones stops contributing
  even though the merge still counts eight.

### Drop the upper bound

Count every pixel with at least seven runs.

* Good, because the seven newest dates suffice.
* Bad, because two separate 20% patches starting a second apart at 144 fps reach 40%
  together. With the bound they reach only 20% at a time.
