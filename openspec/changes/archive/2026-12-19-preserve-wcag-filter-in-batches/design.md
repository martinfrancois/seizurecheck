# Design

## Context

The packed fine-pattern filter uses a four-pixel block and a six-pixel balance box.
At 1280 × 720 the default viewing condition calls for three and four. The batch
planner accepts those dimensions for the fixed filter.

## Goals / Non-Goals

Preserve the count timeline, failures and verdict when work is shared. Keep the
fine-pattern interpretation and the existing general filter.

## Decisions

Check the dimensions before selecting the packed filter for either kind of flash.
Keep the existing fallback for every other pair of dimensions.

## Risks / Trade-offs

The general filter does more work on some videos. Check that the fast path still
runs with its supported dimensions and compare the real clips with the pins.
