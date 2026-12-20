# Design

## Context

The pattern check measures periods along four directions in one unit, the pixel of the frame it
gets, and the flash windows and the tiles scale with that frame's size. ADR 0365 already gives
the analysis the picture turned as shown by moving whole pixels.

## Goals / Non-Goals

Give every rule the shape of the picture as shown, without changing a sample. A pixel shape that
changes within a video, and resampling as a particular player does, are out of scope.

## Decisions

Make the pixels square by repeating whole columns or rows, each pixel of the square picture
being the stored pixel under its centre, and then turn it, in the one pass that already turns
it. Read the shape with `av_guess_sample_aspect_ratio`. Refuse a shape further than 4 times from
square. ADR 0436 records the options and their reasons.

## Risks / Trade-offs

The analysis of HDV reads a third more pixels and of DVCPRO HD half more. A stripe's edge can
move by one pixel as shown where a column is repeated; the mean period is exact. The shape of
the first frame holds for the whole video.
