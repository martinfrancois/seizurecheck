## Context

The lattice test accepts both reported frames, but the scan-normal coherence neighbour
crosses their fine rows. The failing public-Analyzer test records zero stationary failures
for both phases.

## Goals / Non-Goals

The change detects the two reported phases and preserves the existing texture and area
controls. Partial, shaded and nonsquare arrangements retain ordinary scan behavior.

## Decisions

Carry the verified integer row displacement from dot_rows through the detector to the frame
map. Try it when the ordinary coherence neighbour fails, retaining strong-chain, polarity, coherence
share and checkerboard requirements. ADR 0245 records the alternatives and evidence.

## Risks / Trade-offs

The integer pitch approximates the true displacement. Boundary pixels lose their neighbour
when the translated site is outside the frame. Nearby pitches, opposite polarity and the
existing held-out angle and phase combinations check the resulting coverage.

## Migration Plan

Raise the four pattern analysis versions, update their pins and measured coverage, validate
and archive the specification. The coordinator integrates the change and runs full CI.

## Open Questions

None for the bounded implementation.
