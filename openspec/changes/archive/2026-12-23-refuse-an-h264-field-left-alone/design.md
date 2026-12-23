# Design

## Context

The reader of the H.264 slice headers already finds which pictures are fields, to count the leading
pictures of a recording as frames.

## Goals / Non-Goals

Find a lost field wherever it stands. Reading a stream that never had the other field is out of scope,
because FFmpeg does not show its frames.

## Decisions

Pair each field with the picture right before it, and end the decoding at the first field left alone or
at the end of the stream. The messages about missing references at a recovery point no longer wait for a
second field, as the stream is refused in that case.

## Risks / Trade-offs

A legal stream with a non-paired field is refused, and so is a recording that stops between two fields.
