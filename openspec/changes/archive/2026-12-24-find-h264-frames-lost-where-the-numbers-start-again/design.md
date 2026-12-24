# Design

## Context

ADR 0085 follows the frame numbers, and ADR 0610 reads the mark after which they start again.

## Goals / Non-Goals

Find the frames lost around such a start. A stream that allows gaps in its numbers stays unchecked.

## Decisions

- `FrameNumbers` remembers whether the picture read last has the mark and counts on from 0 at the next picture.
- A field left alone is reported before a gap, as its message says more.

ADR 0619 has the options and the reasons.

## Risks / Trade-offs

A stream that goes back to 0 against the standard gets no verdict.
