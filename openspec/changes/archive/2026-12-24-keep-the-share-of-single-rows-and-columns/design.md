# Design

## Context

The analysis adds up areas in pixels of the picture as shown, 64 at a time and in many places. The decoder
decides which stored row or column each of these pixels shows. The pattern check reads a plane of luminance.

## Goals / Non-Goals

Keep the share of an area in single rows or columns, without a second reading of the video, and find patterns as
before.

## Decisions

- The choice of the repeated lines is made once for a frame's rows and once for its columns, in whole numbers.
  ADR 0612 has the rule and the numbers it was chosen by.
- A frame with repeated lines carries `StripeLines`, the row and the column of the frame at each place of the
  picture for the pattern check. The analysis puts the luminance in that order before it looks for patterns.
- The shortened pass does not read such frames. It asks for the full analysis at the first of them, and the
  command starts with the full analysis when the first frame is one.

## Risks / Trade-offs

Progressive video whose pixels are not square takes longer. Interlaced video already took the full analysis.
