---
status: accepted
date: 2026-11-19
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers]
---

# Resolve two Trace kind disagreements with endpoint controls

Narrowed by [ADR 0287](0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md),
which resolves the two broadcast kind-only videos and the six broadcast timing videos this record
left unresolved.

## Context and Problem Statement

The original CSV lists `trace24_30fps_combo01/f005_001fl` and `f012_002fl` as failures for
luminance alone. The analysis also finds red failures. Their overall verdict agrees, but
[ADR 0256](0256-evidence-backed-reference-acceptance.md) requires a resolution for the extra kind.
[Issue 181](https://github.com/martinfrancois/seizurecheck/issues/181) tracks this interpretation.
Does source evidence explain the extra red failure independently of the analyzer, and does a
control that removes its proposed cause remove red while retaining luminance failure?

## Decision Drivers

* Preserve original expectations and every literal agreement count.
* Distinguish the two Trace proposal cases from broadcast-rule applicability.
* Verify both the original and the proposed control through the public analysis API.
* Avoid changing a detector to force agreement with an unexplained reference answer.

## Considered Options

* Accept the two Trace kind dispositions from source evidence and controls
* Leave the two cases unresolved until publisher adjudication
* Make luminance and red failures mutually exclusive

## Decision Outcome

Chosen option: "Accept the two Trace kind dispositions from source evidence and controls",
because the pinned proposal permits a transition to count for both kinds, allows different
color states across flashes, and applies its qualifying duration to color changes. The
[independent event evidence](../research/trace-kind-only-evidence.md) identifies the older-red
endpoints that cross the chromaticity threshold. The first-changed timing established for Trace
in [ADR 0266](0266-resolve-six-trace-timing-disagreements-from-source-evidence.md) admits them.

Accept only these two additional Trace kind dispositions under ADR 0256. Preserve the original
luminance-only CSV answers and actual luminance-plus-red outcomes separately. This is a project
disposition, not a publisher-confirmed erratum. Detector behavior, analysis versions, original
inputs, pins and recordings stay unchanged. The two broadcast kind-only videos, covering six
rule/video pairs, remain unresolved; the proposal does not settle broadcast duration semantics.
The six broadcast overall timing videos also stay unresolved. Neither issue 181 nor the release
reference gate is closed.

For each original, a single-row control replaces an older red by the next row's red, in an
in-memory copy only. The public API confirms that both originals have red failure starting at
frame 40 and that each control removes red failure while preserving luminance failure. This
isolates the endpoint mechanism without an exclusive-kind classifier or a threshold change.

### Consequences

* Good, because the extra red kind has both source evidence and a targeted behavioral control.
* Good, because original reference answers remain visible and cannot be silently relabeled.
* Bad, because two broadcast kind-only cases still need a standards-specific decision.
* Neutral, because the overall agreement totals do not change.

### Confirmation

`the_two_trace_kind_only_cases_keep_luminance_when_the_red_endpoint_is_removed` in
`crates/seizurecheck-core/tests/flash/trace.rs` checks both original CSV kinds, original red failure
frame and count, and both control outcomes. It directly analyzes the two original definitions
and two in-memory variants, without initializing the full catalog. Existing exact overall and
kind ledgers and actual-result pins remain unchanged.

## Pros and Cons of the Options

### Accept the two Trace kind dispositions from source evidence and controls

Keep both measured kinds, record why the red endpoint qualifies, and preserve the original
luminance-only expectation as a disagreement.

* Good, because the proposed cause survives a public-API original-versus-control check.
* Bad, because the disagreement remains in literal counts and needs its evidence page.

### Leave the two cases unresolved until publisher adjudication

Wait for the publisher to explain or correct the original kind labels.

* Good, because a response could establish the original author's intent.
* Bad, because intent is not needed to verify the published rule against these exact samples.

### Make luminance and red failures mutually exclusive

Suppress one kind whenever the same event qualifies for the other.

* Good, because the two overall verdicts would remain fail.
* Bad, because the proposal explicitly permits both kinds and the red endpoint evidence would be hidden.

## More Information

The [pinned Trace proposal](https://github.com/traceRERC/pseGuidelines/blob/48d0c20f22a3333f64f444159b52c8c9eb097c71/pseGuidelines.md)
defines Counts, Red transition, Critical transition difference and Qualifying duration.
The evidence page records original source rows, exact run frames, masks and the two controls.
The separate numeric question about the paper's 60 ms figure caption and 66 ms proposal remains
outside these 30 fps examples; both bounds admit their 33.333... ms first-changed durations.
