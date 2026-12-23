# Proposal

## Why

[Issue 897](https://github.com/martinfrancois/seizurecheck/issues/897): NHK/JBA allows gentle
flashing for 2 seconds. Analysed in batches, a video whose width is not a multiple of 64, such as
720 or 854, could fail with less than that, while the same frames analysed one at a time passed.

## What Changes

- A batch counts gentle flashing from its first change unless a pixel had more changes than the
  counter of NHK/JBA keeps, at every width.
- A video that failed NHK/JBA for this alone passes. Its result no longer lists
  `relaxed-duration-from-the-start-of-the-second` where that reading decided nothing.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `nhk-jba-guideline`: the requirement on pixels with more transitions than the analysis keeps
  gains a scenario for batches.

## Impact

`Counter::over_snapshot_at_frame_band_with_cnt` takes the number of runs from its caller. The
analysis version 6 of NHK/JBA covers this change, because no release has it yet.
