## Why

At 71fcb9ed, full-frame dots of diameter 1.5 pixels at pitch 3 and -23 degrees
produce no stationary failure at either phase reported in issue 246. The detector
recognizes their lattice but its coherence check breaks the rows into smaller areas.

## What Changes

- Correct the projection of fine dot rows and pin both reported phases through Analyzer.
- Preserve noise, checkerboard and partial-area behavior.
- Record the sampling decision in ADR 0245 and update the measured coverage.
- Raise the analysis versions of the four pattern rule sets.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: count the reported fine dot rows at both phases.

## Impact

The change affects dot-row geometry, the core's pattern regressions, analysis versions
and their pinned tests, and the pattern model documentation.
