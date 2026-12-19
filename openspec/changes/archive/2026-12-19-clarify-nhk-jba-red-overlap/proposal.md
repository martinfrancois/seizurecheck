# Proposal

## Why

A red transition inside the NHK/JBA luminance flash area rules out the relaxed tier. The
scenario for flashing between grey and red still promises a warning, and the shared flash
requirements omit the effect of the second red test on that tier.

## What Changes

- Specify when the same pixels cause both a luminance failure and a red failure.
- Cover gradual red transitions and the one-second window of each frame in a batch.
- State what happens to the warning and the finding under each red test.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `nhk-jba-guideline` specifies the results of overlapping luminance and red transitions.
- `flash-analysis` applies the same rule to a whole use of the tier and to the BT.709 red test.

## Impact

The change concerns NHK/JBA rule 1, the glossary, the analysis model and the guides to the
results. The other rule sets retain their existing counts and verdicts.
