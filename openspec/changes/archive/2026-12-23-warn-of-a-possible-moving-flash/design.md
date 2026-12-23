# Design

## Context

The verdict counts the transitions of each pixel where it is on the screen (ADR 0045). A batch of
frames goes through several fast paths, and the analysis of a two-hour film has a speed limit in
`docs/performance-baseline.toml`.

## Goals / Non-Goals

Point at the videos and times where a moving object may flash. A verdict on such a flash is
issue 300 and is out of scope, and so is saying which object it is.

## Decisions

Measure the lit area of the frame: the pixels that turned up less those that turned down. Count its
swings over an area limit within the counting window. ADR 0463 records the methods that lost and
the numbers.

The stage reads the decoded frame at one pixel per cell of a grid, at least 2,048 for a frame
that has as many, and keeps its own state. It shares nothing with the fast paths but the frame, the
photometer and the clock, so every path commits a frame to it in the same way, and no counting
stage changes.

## Risks / Trade-offs

Areas lit in turn with a dark moment between them look the same as a moving flash and draw the
warning, so its words name both. A flash over less than the area limit of the whole frame, or one
whose lit area another movement balances, draws none.
