# Proposal

## Why

On the 1280 × 720 reference clip `bird-720p.webm`, the first WCAG luminance count
starts a frame late when four threads analyse all six rule sets. With one thread
or WCAG alone it starts at 3003/30000 s, as the reference report records. On alternating
three-pixel stripes, the difference changes the WCAG verdict from fail to pass.

## What Changes

Use the fine-pattern dimensions for the viewing condition on every frame,
including frames analysed together. Check both luminance and red transitions.
Raise the WCAG analysis version from 1 to 2 because this fix changes a verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis` requires the same WCAG result across thread counts and selections.

## Impact

The change affects the core's batched WCAG filter. The command, report schema and
viewing conditions stay the same.
