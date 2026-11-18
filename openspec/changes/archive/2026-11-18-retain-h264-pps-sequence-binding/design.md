## Context

FFmpeg binds PPS to SPS objects. The reader stores only a number and resolves it too late.

## Goals / Non-Goals

Retain the fields needed by the slice reader per PPS. Do not change the other issue 27 cases,
full PPS validation, conservative count restarts or analysis rules.

## Decisions

Copy the small `Sequence` value and retain the SPS identifier at PPS parsing, as ADR 0258
describes. The identifier preserves count resets when equal descriptions have different IDs. Keep one map of current
SPS values and a separate map of resolved PPS values. A missing sequence removes the unresolved
PPS entry under the existing conservative validation policy.

## Risks / Trade-offs

Packet-header tests are not complete encoded files. Existing public decoder fixtures and
unchanged digests cover ordinary files. The fixed reader mismatch is not evidence of a
whole-file hazardous miss. A PPS stores more fields, bounded by the existing PPS ID limit.
