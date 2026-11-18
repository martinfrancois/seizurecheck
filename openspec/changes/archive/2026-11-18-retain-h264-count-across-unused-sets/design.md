## Context

The reader currently clears `previous` when any parameter-set map entry changes. FFmpeg stores
PPS entries independently and resolves the active PPS/SPS at a slice. A generated public-file
regression demonstrates that an unused PPS hides the existing missing-frame diagnostic.

## Goals / Non-Goals

Keep frame-number continuity while the properties of the selected sequence remain comparable.
Preserve other parsing and refusal policies. Do not implement the remaining four parsing cases
or claim that the synthetic source contains a seizure hazard.

## Decisions

Store the preceding count's resolved Sequence alongside its number. Compare only the number
width and gaps flag when a slice resolves its description. Parameter-set storage no longer
resets the count. ADR 0265 narrows ADRs 0085 and 0258.

## Risks / Trade-offs

A stored Sequence adds a small copied value per reader. Existing whole-file changes of width,
IDR, unknown slices and wraparound controls guard against unnecessary refusal. The fixture
insertion must preserve every original byte and add only the documented unused PPS.
