# Design

## Context

The search for stripes compares luminance in 16 bits, which leaves out the lowest 8 bits of the exact
level. Where two levels lie exactly the critical difference apart there, it asks for the exact
luminance of the samples before. A shortcut answered "edge" from the lowest bits of the current sample
alone. That holds only if this sample is the darkest or the brightest one so far. Before the first
edge of a line, the search also asks for samples between these two.

## Goals / Non-Goals

Find the edges of the exact luminance in every row, column and diagonal. Leave the limits, the search
of eight lines at a time and the exact check as they are.

## Decisions

Remove the shortcut. The search of the samples before already gives the right answer for every sample.

## Risks / Trade-offs

The exact luminance is asked for a little more often, only where two levels look just the critical
difference apart.
