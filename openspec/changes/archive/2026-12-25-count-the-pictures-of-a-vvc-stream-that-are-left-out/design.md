# Design

## Context

The decoder knows the packet of each VVC frame and finds where a sequence starts. For HEVC, `sequence_starts.rs`
counts the pictures that do not come back.

## Goals / Non-Goals

Name each picture that is missing. To tell which of them the stream marks as not to be shown is not a goal.

## Decisions

- `vvc.rs` hands its pictures to `sequence_starts.rs`, which counts those of the start of the stream as a place of
  their own.

ADR 0625 has the options and the reasons.

## Risks / Trade-offs

A stream with pictures that are not to be shown gets a note that says little.
