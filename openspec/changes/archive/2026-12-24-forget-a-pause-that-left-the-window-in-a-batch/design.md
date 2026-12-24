# Design

## Context

A pixel's history holds its runs of the last frames and one mark, which says that the oldest of them
started after a pause. A batch reads earlier frames from the history of its last frame. For blocks
without older runs it cut the runs to the window of the earlier frame, but kept the mark.

## Goals / Non-Goals

Give the same result in batches as frame by frame. No reading changes.

## Decisions

The mark counts only when the window cuts off no run of the history. This is one comparison
for a pixel that passes the first check of the count.

## Risks / Trade-offs

None known. The paths for blocks with older runs already checked this.
