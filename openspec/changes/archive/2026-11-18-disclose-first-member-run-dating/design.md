# Design

## Context

The accepted ADR0157 keeps first-member dating. Its interpretation is always listed. CLI mapping
copies its summary to JSON's interpretation title, and HTML prints that title. The existing
lenient-reading evaluator tests whether the last direction never expires, which is a different
comparison from counting each window from its own transitions.

## Goals / Non-Goals

Make the prior-transition effect and uncomputed stricter reading visible through existing public
report fields. Do not change the counting algorithm or add a pass-dependence claim, alternative
stage, schema field or analysis-version change.

## Decisions

Extend the existing summary. This uses the existing mapping and template with no new report
state. Unconditional disclosure explains a property of the applied reading; detecting whether a
particular pass depends on it would require an independent area-qualified counting comparison.
ADR0263 records that boundary.

## Risks / Trade-offs

The longer summary appears even when the case does not occur. It must say that case-specific
dependence is not determined and keep the meaning of the existing evaluated lenient reading
clear. Animated CLI fixtures need long holds around the reset so their loop does not create a
second burst that changes the intended control verdicts.
