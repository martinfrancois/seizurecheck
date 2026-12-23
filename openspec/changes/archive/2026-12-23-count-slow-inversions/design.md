# Design

## Context

Rule 2 reads transitions within 66 ms (ADR 0325) and counts frames in which at least 80% of the
pixels have a strong one (ADR 0050), each inversion apart (ADR 0338).

## Goals / Non-Goals

Count an inversion made over a longer time. Counting slow scene changes is a non-goal, and so is any
change to the strength, the share of the frame or the limit.

## Decisions

- The stage reads the transitions between turning points of the flash rules as well. A frame on which
  at least 80% of the pixels have a strong one holds a slow change of the picture.
- The stage keeps the direction of each pixel in the last such change and compares the next one with
  it, 64 pixels at a time.
- The slow inversions join the scene changes in one count. A second count holds the scene changes
  alone, for the lenient reading, and breaks the limit as before.
- A scene change within a slow change that has not paused for 66 ms stays one change with it. After
  such a pause it is a change of its own.
- A batch hands over the directions per band, and only for bands with a strong transition.

ADR 0530 records the options and the reasons.

## Risks / Trade-offs

A swap whose parts pass the strength at different frames is not found.
