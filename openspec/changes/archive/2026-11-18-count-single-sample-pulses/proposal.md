# Proposal

## Why

Single-pixel light lines that pulse in place pass under the stationary-pattern limit even when
covering more than a quarter of the frame. The frame map provides no pulse level for their
single sample. A separate softened reproduction needs a frame-map trace before attributing it
to the same cause. [Issue 241](https://github.com/martinfrancois/seizurecheck/issues/241)

## What changes

- Recognize stationary single-sample pulses without reading fractional-pixel drift as pulsing.
- Preserve the critical-difference gate on two-sample stripes and the existing drift controls.
- Test the hard and softened reproductions separately through the public analysis API.

## Capabilities

### Modified capabilities

- `pattern-analysis`: pulse evidence for a stripe with no interior sample.

## Impact

The change affects the four pattern rule sets. ADR 0244 records the evidence and chosen rule.
