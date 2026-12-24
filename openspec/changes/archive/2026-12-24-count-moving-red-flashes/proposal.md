# Proposal

## Why

[Issue 858](https://github.com/martinfrancois/seizurecheck/issues/858): a flash between a saturated red and an equally
bright grey fails all six rule sets where it stands still and passes all six when it moves, because the count of a flash
that moves reads luminance alone.

## What Changes

- **BREAKING**: a red flash on an object that moves fails every rule set whose area and transition limits it breaks. A
  video that passed can now fail for a red flash.
- The report names such a failure a red flash with the limit `moving_flashes`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the count over the whole frame also links red transitions, in a count of their own.
- `report`: a failure for a flash that moves can be one for red flashes.

## Impact

The analysis paths of `crates/seizurecheck-core`, the mapping of `crates/seizurecheck-cli` and the consistency checks of
`crates/seizurecheck-report`. The analysis versions of all six rule sets rise. The report format keeps its fields.
