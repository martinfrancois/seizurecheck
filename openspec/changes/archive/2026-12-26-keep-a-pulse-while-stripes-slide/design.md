# Design

## Context

The motion stage follows the level of each pixel's stripe from frame to frame. Up to a shift of
two samples it needs no neighbour. Above that, a pan over steady stripes of different levels can
show the same path as a pulse, so the neighbours decide.

## Goals / Non-Goals

Keep the pulse of stripes with unequal widths and of encoded stripes. Keep the pass of steady
stripes that pan, also when their levels differ little. Leave the area, the window and the matches
up to two samples as they are.

## Decisions

- `shifted_from` looks in the frame before at the middle of the current stripe and at the two
  stripes that touch the one found there. The nearest of the same polarity, below half a period
  and with a width within one sample, is the stripe followed.
- `next_alike` steps from edge to edge to the next stripe of the same polarity on each side.
- `compared_level` is the mean of up to eight samples inside a stripe, so the work for a pixel
  doesn't grow with the width.
- `step_from` gives the critical difference without the limit on the darker level that some rule
  sets have, so all rule sets find the same neighbours.
- A larger shift marks the track, also one that starts with it. The mark outlives a step, because a
  way up or down in a pan by parts of a pixel can have moves of two samples or fewer. A step in a
  frame in which both ends stay where they were ends it.
- What `moved_from` and `earlier_level_in_view` find is the same for each pixel of a stripe.
  `StripeMemo` keeps it for the last stripe of each line, so it is found once per line.
- `earlier_level_in_view` runs only when a step back on a marked track would count. It looks at up
  to 15 stripes on each side. It is left out for the step ADR 0455 counted already: in the frame of
  a larger shift, with neighbours of exactly the same level and stripes as wide as their gaps.

## Risks / Trade-offs

Stripes below seven samples, neighbours that pulse in opposite phase and stripes at the side of a
pattern still lose the pulse above a shift of two samples.
