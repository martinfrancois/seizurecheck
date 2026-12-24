# Proposal

## Why

[Issue 931](https://github.com/martinfrancois/seizurecheck/issues/931): at a width that is a
multiple of 64, and with fewer than 24 frames in a second, a batch did not measure a part of the
picture that got near the limit inside the batch. When no other part was near the limit, the check
stopped with an internal error. When another one was, the warning of extended flashing could give
a smaller area and place than the same frames analysed one at a time.

## What Changes

- A batch measures every part of the picture that is near the limit, at every width.
- A video that stopped the check for this reason gets its verdicts.
- No verdict changes. The area and the place of a warning can.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement on the frames that a warning of extended flashing covers gains
  a scenario for a part that is near the limit at some frames only.

## Impact

`analysis::batch_all6` in `crates/seizurecheck-core`. It can change a warning of ITU-R BT.1702-3,
Ofcom, ISO 9241-391 or NHK/JBA when all six rule sets are checked together. The analysis versions
of these rule sets cover this change, because no release has them yet.
