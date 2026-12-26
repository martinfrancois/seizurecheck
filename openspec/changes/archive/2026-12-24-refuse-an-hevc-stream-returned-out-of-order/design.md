# Design

## Context

The decoder already reads the picture order count of each HEVC picture and knows the packet of each frame.

## Goals / Non-Goals

Find a wrong order for each reason it can have. Putting the frames back in order is not a goal.

## Decisions

- `return_order.rs` keeps the count of each picture sent to FFmpeg and holds each frame against the one before.

ADR 0616 has the options and the reasons.

## Risks / Trade-offs

A stream with a wrong header gets no verdict, also where a player shows it in the right order.
