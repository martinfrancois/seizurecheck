# Proposal

## Why

In [issue 299](https://github.com/martinfrancois/seizurecheck/issues/299), a regular pattern
covers 30.625% of the frame and its light stripes pulse. Moving it three pixels per frame makes
all four pattern checks miss the pulse at 15 frames per second.

## What Changes

Follow a displayed pulse across a larger displacement when the stripe and its neighbours
give a consistent match. A pan across differently lit panels can show the same pulse.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis` follows the levels of stripes during a pan.

## Impact

The four rule sets with a pattern rule can now fail a video that previously passed. The
report format and the limits on pattern area and duration stay the same.
