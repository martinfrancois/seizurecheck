# Design

## Context

A pixel's ring holds no more runs than the verdict needs. Its count stops at one more than the limit.

## Goals / Non-Goals

Give the highest count of a failure and of the count chart. Counting past the limit for scene
changes, for flashes that move and for the synchronized readings of red flashes is a non-goal.

## Decisions

- A tally beside the ring counts the runs that start within the counting window, for bands of rows
  with a pixel near the limit, while the count of a rule set is near it.
- The verdict comes from the ring alone.
- A counter with unpacked rings writes down the starts it drops inside the window, so a tally counts
  the same from whichever frame it begins.

ADR 0532 records the options and the reasons.

## Risks / Trade-offs

A video that flashes near the limit all the time takes longer. Its share is measured in the pull
request.
