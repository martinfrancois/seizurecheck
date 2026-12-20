# Design

## Context

A frame is near the limit for a kind of flash when its pixels with four or more runs of that kind
cover more than the rule set's area limit (ADR 0051 and ADR 0448).

## Goals / Non-Goals

Count flashing over the count limit on a small area toward the warning. Change no verdict. Settling
whether the share should follow the viewing condition is a non-goal: issues 448 and 555 decide that
in one record.

## Decisions

- A frame is also near the limit when its pixels over the count limit are over 1.5% of the frame.
  The warning's area is the pixels with four or more runs.
- Where the batched paths decide whether to measure the area near the limit, they use the smaller
  of the area limit and the 1.5%, so every frame that can be near the limit has its area.

ADR 0472 records the options and the reasons.

## Risks / Trade-offs

More frames have their area near the limit measured in the batched paths. A small flash that moves
draws no warning, because its runs are counted on each pixel.
