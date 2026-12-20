## Context

The report stores both the visible rectangle and the pixel count used to calculate the share.

## Goals / Non-Goals

Correct the label in the summary and HTML. Preserve the counts, position, percentage and limit.

## Decisions

Compare the area of the visible rectangle with the stored pixel count. Use the stored
count when naming the full window. Its dimensions cannot be recovered from the count alone.

## Risks / Trade-offs

The extra words are needed only when the window extends beyond the picture.
