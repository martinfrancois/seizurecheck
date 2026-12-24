# Design

## Context

The count of a flash that moves links the changes of the whole frame. It knows for each change how many pixels of each
cell of 8 by 8 pixels take part. The strength of a transition, the duration of a use of the tier and the dates of red
transitions are known per pixel only, in the count per pixel.

## Goals / Non-Goals

Apply every condition of rule 1 (3) to a flash that moves, with the same result frame by frame and in batches. Red
flashes that move are no part of this change.

## Decisions

- The limit of the count becomes the flash limit of the rule. The tier says what a row over it may still do.
- A change over the area limit notes whether its strong pixels are over the area limit too. The cells with strong
  pixels are built only for a frame that has such a change. In a batch they come from the bits that the tier per pixel
  already computes.
- The count returns the changes that lead to the rows over the limit. Their first frame starts the use of the tier, and
  their cells are compared with the newest red date of each cell.
- The red dates by cell are taken when a frame is judged and not when a batch measures it, because the dates per pixel
  run ahead of the frames in a batch.

## Risks / Trade-offs

- [More work on frames that change over a quarter of the picture] → the strength is read only there, once per rule set
  with a tier.
