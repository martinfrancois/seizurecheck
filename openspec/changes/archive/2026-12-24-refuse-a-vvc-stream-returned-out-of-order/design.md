# Design

## Context

The decoder already holds the frames of an HEVC stream against their picture order counts and knows the packet of
each frame.

## Goals / Non-Goals

Find a wrong order for each reason it can have. Pictures that FFmpeg leaves out are not a goal.

## Decisions

- `vvc.rs` finds where a sequence starts and hands the count FFmpeg logs to the check in `return_order.rs`.

ADR 0620 has the options and the reasons.

## Risks / Trade-offs

A stream with a wrong header gets no verdict, also where a player shows it in the right order.
