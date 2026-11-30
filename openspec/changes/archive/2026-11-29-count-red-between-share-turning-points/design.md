# Design

## Context

`flash/red.rs` holds two readings of a red transition. The sampled one compares a frame with the
frames of the last 66 ms. The second, added by ADR 0280, follows one linear-light RGB component
per pixel from the start of a monotone leg, and `analysis/red_cohorts.rs` counts the pixels that
share the origins and dates of seven successive legs. A leg that changes two components at once
breaks that sequence.

## Goals / Non-Goals

**Goals:**

- A gradual red flash on a curved path fails WCAG when seven of its changes fit in a second.
- A hold, one fade, six changes, an excursion within 0.2 and drifts of a second each pass.
- Every flash that version 15 fails still fails.
- Every pinned verdict and result digest on Trace's media stays.
- The state per pixel has a fixed size.

**Non-Goals:**

- The single-component reading, its count over a common area, its coarse support and its
  window. ADR 0280 keeps them.
- The sampled reading and the other five rule sets.
- A comparison of every colour of one excursion with every colour of the next.

## Decisions

A third reading runs beside the two. Each pixel keeps two colours as code values and the last
frame that showed each: the extreme of its red share since its last red transition, and the
colour farthest back from that extreme since. Two shares are compared by cross-multiplying
linear-light components, so no division rounds. A sample at or beyond the extreme replaces it.
A sample back from it is a red transition when it is on the other side of the saturated-red
test and more than the rule's chromaticity distance from the extreme. The last frame of the
extreme is the origin of the transition. A sample that is a red transition from the colour
farthest back, and not from the extreme, is a transition in the direction of the last one and
starts the pixel's sequence again. Before the first transition the two colours are the lowest
share and the saturated red of highest share. A held colour changes no state: the last frame
of a kept colour is set at the change away from it. A frame without light clears the pixel.

Each gradual reading has a detection stage and a count of its own, and
`analysis/red_cohorts.rs` reads both through one trait. A frame reports the largest of the
sampled count and the two gradual counts.

Two alternatives lost. A turning point at every reversal of the share dropped flashes with a
small dip inside a leg in the offline test. The share reading in place of the single-component
one passed a flash that version 15 fails. ADR 0291 has the numbers of both.

## Risks / Trade-offs

- A colour passed on the way to a turning point is not compared with the colours after it. Two
  tests pin such paths as a pass, one with a far red that is not the peak of the share and one
  whose share turns four times a cycle, and the page of what a pass does not cover lists both.
- A pixel carries two trackers, 44 bytes where version 15 had 16, and an area with gradual red
  changes two counts. ADR 0291 gives the measured cost.
- Five synthetic expectations that rested on the single-component leg or on the 66 ms limit turn
  from pass to fail under WCAG. None is a reference outcome.
