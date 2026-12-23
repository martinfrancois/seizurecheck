# Design

## Context

While the pixels of NHK/JBA's counter have the same runs as those of the counter it was split
from, a batch reads the runs of that other counter. It keeps 7 runs per pixel, NHK/JBA's own 11.
At widths that are not a multiple of 64 the snapshot asked the counter it read how many runs are
the most it keeps, so 7 runs counted as more than the analysis keeps.

## Goals / Non-Goals

Give the same result in batches as frame by frame. The interpretation of ADR 0086 stays.

## Decisions

The snapshot takes the number of runs from its task, which carries the number of the counter the
question is about. The bit-sliced counters, which other widths use, already did so.

## Risks / Trade-offs

None known. The runs a batch reads reach back over its whole window, so none is missing.
