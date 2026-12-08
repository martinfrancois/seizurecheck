---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The Trace 2024 rule set admits transitions through a synchrony gate

## Context and Problem Statement

The Trace 2024 proposal counts transitions whose summed area reaches 25% of a 416 x 416 CSS-pixel
window, where areas are summed when they transition in the same direction within 20 ms of each
other. This differs from the other standards, which speak of the area of concurrent flashes. The
proposal does not say where the count lives: with the screen, with a window or with a pixel. How
does seizurecheck evaluate the proposal's area condition?

## Decision Drivers

* Trace's synchrony, area-combination and interference sets state the expected behaviour.
* The proposal's own numbers decide: 20 ms, 25%, 416 x 416, "equals or exceeds".
* Where the sets are silent, the stricter reading applies.

## Considered Options

* The per-pixel model of the other rule sets, without a gate
* Frame-wide events gated by synchronised area
* Per-pixel counts of transitions admitted by a synchrony gate

## Decision Outcome

Chosen option: "Per-pixel counts of transitions admitted by a synchrony gate", because it gives
the listed result for 172 of 176 Trace definitions, and the four others are errors in the media.

For each frame, kind and direction, `S` is the set of pixels that make such a transition within
20 ms of the frame. A pixel's transition is admitted when some window that contains the pixel has
at least 25% of its pixels in `S`. Only admitted transitions are counted, per pixel, and the rule
set fails when any pixel has more than 6 runs in a second. The 416 x 416 window applies to this
rule set only.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1b (Trace's synchrony and interference sets); the stricter reading for a small area where two large
areas overlap, which no Trace video tests.

### Consequences

* Good, because two sub-areas that reach the threshold only together fail in step and pass one
  frame out of step, as `trace24_30fps_sync01` expects.
* Bad, because at 50 frames per second and above the gate looks up to 20 ms ahead, so a frame's
  result is final one or two frames later.
* Bad, because a small area where two different large areas overlap fails under this rule set and
  passes under the others. No Trace definition tests that case; seizurecheck must add one.

### Confirmation

`trace24_30fps_sync01`, `trace24_30fps_area_combo01` and `trace24_30fps_inf01` must agree with
their lists after the corrections named in
[Trace test media](../research/trace-test-media.md). Tests must hold a synchronised area of
exactly 25% of a window and one pixel less.

## Pros and Cons of the Options

### The per-pixel model of the other rule sets, without a gate

Every transition counts at its pixel, and the area of pixels above the limit is compared with the
threshold.

* Good, because it shares all state with the other rule sets.
* Bad, because it ignores the 20 ms condition and gets 4 of the 8 synchrony videos wrong. It
  agrees with 170 of 176.

### Frame-wide events gated by synchronised area

A transition counts once for the frame when some window reaches the threshold.

* Good, because it is the most literal reading of the proposal's main sentence.
* Bad, because it sums transitions of unrelated areas. It gets 5 of 16 interference videos wrong
  and agrees with 169 of 176.

### Per-pixel counts of transitions admitted by a synchrony gate

The gate decides which transitions count. The count stays with the pixel.

* Good, because it agrees with the most definitions.
* Good, because a pixel far from any dense area is not counted along with it.
* Bad, because it is the most work per frame: two integral images per direction and kind whenever
  transitions occur.

## More Information

Whether the pixels above the limit must themselves cover the threshold area is not answered by the
proposal or by its test sets. seizurecheck does not ask for it, which is the stricter reading. This is
a point to put to the proposal's authors once martinfrancois agrees to contact them.
