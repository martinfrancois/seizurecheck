# Design

## Context

The count of a flash that moves takes the luminance transitions of a frame in one direction, summed in cells of 8 by 8
pixels. The red transitions of a frame are known per pixel and direction for each red test, in every path of the
analysis.

## Goals / Non-Goals

Link the sampled red transitions by the same steps, with the same result frame by frame and in batches. Red changes that
only the gradual readings find, and the warning for a possible flash on a moving object, are no part of this change.

## Decisions

- A rule set holds two counts, one for luminance flashes and one for red flashes, in the order of its kinds. The code of
  the count stays one.
- A red test is linked once in each field, by the state that also has its gradual readings.
- A batch sums the red transitions of a band by cell only where the band has some. A frame without red costs nothing.
- The red count has no relaxed tier.

## Risks / Trade-offs

- [Red objects that move could fail] → a slide turns as much red as it turns back, which the count leaves out. Real
  footage is compared before and after.
