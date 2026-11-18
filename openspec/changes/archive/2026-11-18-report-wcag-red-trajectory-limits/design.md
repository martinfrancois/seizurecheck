# Design

## Context

See proposal.md for the reporting gap. `flash/red.rs` compares exact chromaticity endpoints
within the shared lookback. It skips pairs whose saturation flags match and derives direction
from the current flag. WCAG luminance's scalar extrema tracker cannot choose extrema of an
arbitrary colour path without another interpretation.

## Goals / Non-Goals

Explain the current WCAG red detector on both passing and failing results. Do not change
endpoint selection, duration, counting, photometry or other standards. The trajectory design
remains open under issue 181 and ADR 0015.

## Decisions

Expand `RED_TRANSITION_WITHIN_66_MS.summary` and link it to ADR 0252. Keep its identifier,
applied reading and lenient classification. This adds context about the same retained detector,
without inventing an evaluated alternative or changing failure dependencies. The CLI maps
the summary into the report's interpretation title for both JSON and HTML.

ADR 0252 records why one scalar extreme or one endpoint chosen by distance loses necessary
comparisons. It also states the reference-set work still required before selecting a new policy.

## Risks / Trade-offs

- Slow red changes still escape detection. The report states the retained restriction and the
  uncomputed alternative; disclosure does not repair it.
- An always-present note is not a per-video alternative verdict. Keep that distinction explicit.
- Longer report text costs space, but hiding these restrictions behind the decision link would
  leave the report misleading.

## Migration Plan

Keep WCAG analysis version 12 and existing result digests because no counted event or verdict
changes. The existing interpretation ID and applied-reading string remain stable. No data
migration is needed. Reverting the metadata reverts the disclosure alone.
