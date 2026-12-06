# Proposal

## Why

A gradual red flash that changes two RGB components at once passes WCAG 2.3.1. At 120 frames per second a full frame that goes from sRGB (255, 0, 0) to (255, 60, 225) and back in legs of 16 frames flashes 3.75 times a second between colours 0.2074 apart, and no comparison within 66 ms reaches 0.2. The reading of ADR 0280 follows one component and finds no leg.

## What Changes

- WCAG also counts the red transitions between turning points of each pixel's red share R/(R + G + B), without a limit of time and whichever components change.
- A reversal of the share makes a turning point only when it is a red transition. The colour farthest back since an extreme is a turning point too, once a later colour is a red transition from it.
- The single-component reading of ADR 0280, its count over a common area and the sampled count stay as they are. Each frame reports the largest of the three counts.
- WCAG's analysis version rises from 15 to 16.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `wcag-2-3-1`: a red reading between turning points of the red share, with its count, beside the single-component reading.
- `flash-analysis`: one requirement names both counts.

## Impact

WCAG red-flash analysis in `seizurecheck-core` (`flash/red.rs`, `analysis.rs`, `analysis/red_cohorts.rs`), the text of the `red-transition-within-66-ms` interpretation, the WCAG part of the real-footage recordings, and the pages that describe the red reading.
