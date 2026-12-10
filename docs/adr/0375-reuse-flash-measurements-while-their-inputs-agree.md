---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Reuse flash measurements while their inputs agree

## Context and Problem Statement

A held picture still has a new timestamp. A counting window can lose an old transition
during the hold, and two standards that agreed on the first frames can disagree when a
brighter pixel appears. Which parts of the analysis can share work across frames, pixels
and rule sets?

## Decision Drivers

* The frame times, verdicts, readings, reported areas and their bounds must match the
  results of analysing each selected rule set separately.
* A video containing one still picture or a patch of a single colour should use less
  processing time. A video of changing pixels must still fit in memory.
* The complete tests must exercise the same inputs and assertions.
  [Issue 323 tracks the time to verify a change.](https://github.com/martinfrancois/seizurecheck/issues/323)

## Considered Options

* Share measurements after comparing their inputs
* Recompute each plane and ring independently

## Decision Outcome

Chosen option: "Share measurements after comparing their inputs", because equality of the
input samples or transition histories proves which results a frame can reuse.

When the converted code values equal those of the preceding frame, the frame gets its own
number in the photometry history and shares the previous planes. A counting stage reuses
its area and window measurements while its run rings and the start of its counting window
stay the same.

Within a band, groups of up to 64 consecutive pixels start with identical empty run rings.
While every pixel in the group receives the same transition, recording one ring gives the
values for them all. The first different transition makes the rest of that group's updates
individual. Blocks stop at band boundaries, including on frames with an odd width.

Two detection stages may share a detector while their critical differences agree on all
the luminance values seen so far. The comparison includes the minimum value above their
darker-state cutoff and the highest value seen. When these values allow disagreement,
the second stage takes its own state before it processes that frame.

### Consequences

* Good, because repeated pictures share their luminance and red planes throughout the
  lookback while every timestamp still advances the analysis.
* Bad, because the counting stage keeps one extra flag per group. A group whose histories
  have diverged keeps paying for that flag.

### Confirmation

Run `ci/run cargo test -p seizurecheck-core`. The flash tests pin the report digests,
the history test checks repeated frame numbers across expiry, and
`identical_rings_split_when_one_pixel_changes_direction` compares grouped and individual
rings across a change at a block or row boundary. The critical-difference tests compare
the shortcut with direct evaluation of the thresholds.

## Pros and Cons of the Options

### Share measurements after comparing their inputs

A comparison costs an extra read. On a hit it avoids converting samples, filling a
history plane, recording individual transitions or counting a flash area again.

* Good, because the software checks equality before reusing a result.
* Bad, because the grouping and cache invalidation rules require regression tests.

### Recompute each plane and ring independently

Every frame gets its own planes. Every changed pixel updates its own ring.

* Good, because this requires no comparison before a pixel changes.
* Bad, because all the pixels in a solid region repeat the same ring update.
