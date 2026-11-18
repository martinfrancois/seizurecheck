# Proposal

## Why

Literal agreement with an inconsistent reference answer is not evidence of correct hazard detection.
The current requirement also conflates documented timing interpretations with demonstrated source
conflicts. Release acceptance needs a case decision for every disagreement without rewriting the
original expected data.

## What Changes

Adopt ADR 0256's four gates, superseding ADR 0019 and narrowly qualifying ADR 0015. Preserve the
threshold, documented-broadcast and identical-three-platform gates. Record the nine demonstrated
source-conflict cases separately from twelve unresolved timing cases and four additional kind-only
cases. Keep literal original expectations, observed outcomes and agreement counts unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: require exact disagreement accounting and evidence-backed release resolution.

## Impact

Acceptance documentation, the existing flash-analysis requirement and reference evidence only.
No runtime, test expectations, analysis versions, schemas, source media or result pins change.
