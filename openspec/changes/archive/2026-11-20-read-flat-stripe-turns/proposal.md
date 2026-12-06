# Proposal

## Why

[Issue 137](https://github.com/martinfrancois/seizurecheck/issues/137) reproduces four Pass verdicts on a 1008×720 diagonal grating that changes direction. The tile classifier counts at most 458,258 mature changing pixels. Independent measurements of its sampled edges support more than a quarter of the frame.

## What Changes

- Count a stripe intersection as changing when observed flat plateaus turn on both its row and column and both boundaries of each reading stripe have moved.
- Preserve the existing tile reading elsewhere and the native exposure, components and pair thresholds.
- Raise the analysis versions of the four rule sets with a pattern rule.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis` adds an interpretation for an exactly sampled flat grating.

## Impact

The four-second reproduction fails all four pattern rule sets. A wider reproduction begins failing earlier during genuine motion. The historical moving spans and the stopped suffix have separate assertions. External reference expectations stay in force.
