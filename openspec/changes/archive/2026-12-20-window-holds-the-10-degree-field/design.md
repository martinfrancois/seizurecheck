# Design

## Context

The analysis tests a window of whole pixels at every position with integral images and several
fast paths that sum whole pixels. The window stood for a 10 degree field whose sides are rarely
whole numbers of pixels, and it was the field rounded down.

## Goals / Non-Goals

Miss no placement of the field that breaks the limit, and keep the field's own limit. Weighing
the pixels at the window's edges by the part the field covers is out of scope.

## Decisions

Compute the field's sides and area as exact fractions of whole numbers, and round each side up
for the window. Compare a window's whole flashing pixels with the share
of the field's area, rounded to whole pixels by the comparison the rule names. The kernels keep
their sums; only the region the limit is a share of changes. ADR 0444 records the options.

## Risks / Trade-offs

A flash spread to the window's edges can fail early by up to one partial row and column. A
report's limit in a window is no longer a round share where the field covers part of a pixel.
