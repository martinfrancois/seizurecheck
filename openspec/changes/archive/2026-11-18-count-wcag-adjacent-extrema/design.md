## Context

The shared 66 ms history implements the Trace proposal. WCAG instead names adjacent extrema.

## Goals / Non-Goals

Count WCAG luminance transitions from a turning point with bounded memory. Other standards and red chromaticity trajectories require separate decisions.

## Decisions

Store the preceding luminance, direction and turning point per pixel. Plateaus preserve direction. A reversal changes direction only after reaching the critical difference from the current extreme. Smaller reversals preserve the larger excursion. Reuse the existing critical-difference and admission checks. Keep bounded history for red and other rule sets. WCAG range analysis starts at the first input frame.

## Risks / Trade-offs

Filtering small reversals is an interpretation, tested against the existing small-dip control. Real-footage and Trace results must be recorded to expose resulting changes. Range analysis costs more CPU when a late range requests WCAG.
