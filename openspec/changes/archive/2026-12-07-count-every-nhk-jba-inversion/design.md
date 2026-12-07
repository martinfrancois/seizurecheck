## Context

`SceneChanges::record` in `flash/scene.rs` counts, for each frame, how many pixels rose and how
many fell by more than the strength limit. It keeps the runs of scene changes in a `Counter` for
a frame of one pixel, which merges successive transitions of one direction that come less than a
second apart.

## Goals / Non-Goals

**Goals:** an inversion over at least 80% of the frame counts every time, whatever share of the
frame goes each way; a change in steps in one direction stays one scene change; no failure of
the tests or of Trace's scene set turns into a pass.

**Non-Goals:** counting an inversion on less than 80% of the frame, which stays a documented
limit; a count per pixel for rule 2.

## Decisions

- The direction is rising or falling when the pixels of that direction alone break the rule's
  area limit, which at least 80% of the frame do, and those of the other direction do not. It
  is none otherwise. No new number.
- The counter keeps merging by direction. A scene change that continues the one before is handed
  over with that one's direction, and every other one with the opposite direction, so the counter
  starts a run for it. The expiry of a direction after one second stays the counter's.

## Risks / Trade-offs

A change in steps in which more than 20% of the frame goes against the rest now counts at each
step. ADR 0338 weighs it: the guideline's words limit such changes, and the alternative needs a
value per pixel.
