# Design

## Context

The analysis finds the transitions of each pixel once per photometric model, critical difference and lookback, and
counts them per pixel. Three paths do this: one frame at a time, a batch of frames, and a fused batch for all six
rule sets.

## Goals / Non-Goals

Fail a flash on a moving object under every rule set, on the transitions the analysis already has. Red flashes,
the strength and duration limits of the NHK/JBA relaxed tier, and taking motion out of the count per pixel are out
of scope.

## Decisions

- Each path adds up the transitions of a frame in cells of 8 by 8 pixels, rising and falling apart. The batch paths
  already hold them as one bit a pixel, so a row of 64 pixels adds to eight cells at once.
- One state per rule set and reading of luminance transitions takes those cells in frame order, on the thread that
  joins the bands. So the result does not depend on the threads or on the path.
- A frame is looked at further only when what changes one way is over the area limit. Changes are linked only once
  enough of them, in turn, lie in the window. Most frames stop at the first test.
- The state keeps the changes of the counting window, and those of the second before that one of them may go on from.
  That is the span a time range already reads before it.
- A change that is the last one in its direction moved on, with nothing changing back since, is the edge of something
  that moves, and no row goes through it. The edges of a picture that pans would otherwise be linked by a movement they do not make.
- Centres and movements are whole numbers in units of 1/256 of a cell. No floating point is used.

ADR 0465 records the options and the numbers.

## Risks / Trade-offs

A window is measured on whole cells, so an area just over the limit of a window can be missed. A change is linked to
the 64 newest it overlaps at most, up to 1,024 changes back, so the memory grows with the frame rate and not with its
square.
