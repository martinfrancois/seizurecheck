## Context

The existing ASF reader follows payload lengths independently of packet padding. Its object
count is invalid for codecs whose FFmpeg parser joins headers to the next picture.

## Goals / Non-Goals

Count pictures inside complete media objects with bounded memory. Preserve stream selection,
whole-packet limits and existing not-read errors. Do not decode ASF independently or infer
missing pictures from a global duration.

## Decisions

Reuse the existing packet walker and Annex B splitting and bit readers. Assemble only the
selected stream's current media object, checking consecutive fragment offsets. Count first
slices for H.264 and HEVC and picture start codes for MPEG video. Header-only objects count
zero. Bound packet and object allocations, and retain the documented no-count fallback for
unreadable layouts. ADR 0243 records this choice.

## Risks / Trade-offs

A coded-picture count depends on its supported syntax. Unsupported layouts must not be
presented as independently verified. Counting payloads requires another sequential file read.

## Migration Plan

No report schema or option changes. Archive after focused decoder tests and static checks.

## Open Questions

None.
