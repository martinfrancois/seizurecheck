# Proposal

## Why

[Issue 278](https://github.com/martinfrancois/seizurecheck/issues/278) shows that the first-column
stripe-level lookup reads two rows back before rotating its buffers. Scanner-generated maps
reproduce 200 cd/m² in a dark stripe whose correct level is0.

## What Changes

- Rotate cached rows before reading or skipping the first pixel of a new row.
- Preserve stripe matching, level arithmetic and pulse thresholds.
- Pin scanner and cache-boundary regressions and record the bounded public comparison.
- Raise the four pattern analysis versions and their version pins; preserve measured records and digest hashes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: cached stripe levels use the matched preceding scan sample at row boundaries.

## Impact

The core stripe-level cache, its tests and analysis-version declarations change. ADR 0272 records
the correction and qualification limits. No new API, dependency or interpretation threshold.
