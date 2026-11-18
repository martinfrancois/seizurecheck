# Proposal

## Why

Issue 186 records a passing burst whose first change continues an earlier run. Reports already
name first-member run dating but omit this consequence and the fact that the stricter
window-local reading is not evaluated.

## What Changes

Explain that consequence in the existing run-dating interpretation, in both JSON and HTML.
Distinguish the uncomputed stricter reading from the evaluated direction-never-expires lenient
reading. Disclose the rule on every report without claiming a measured dependence of a pass.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: disclose first-member dating and the limits of alternative-reading evaluation.

## Impact

One interpretation summary, public report regressions, ADR0263 and the existing limits page.
Run dating, verdicts, analysis versions, schema fields and original reference expectations stay
unchanged. The smoke report pin changes only if actual generated output demonstrates it must.
