## Why

Full-frame equal-width gratings at pitch 3 and -23 degrees return no stationary failure
at both phases reported in issue 255. The perpendicular neighbour of a diagonal scan
lies two scan lines away and crosses too much of these fine stripes.

## What Changes

- Count coherence separately on each of the two adjacent diagonal scan lines.
- Keep a single neighbour choice for the tile's agreement threshold.
- Pin both reported phases and retain texture, dot-row and area controls.
- Record the geometric choice in ADR 0247 and update measured coverage.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: detect the two fine-grating cases between scan directions.

## Impact

The change affects the frame map's coherence counts, public-Analyzer regressions and
coverage documentation. It shares the pending pattern-correctness analysis versions
26 for ITU-R, Ofcom and provisional ISO, and 25 for NHK/JBA.
