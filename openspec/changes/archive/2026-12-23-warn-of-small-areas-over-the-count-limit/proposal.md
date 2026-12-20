# Proposal

## Why

[Issue 444](https://github.com/martinfrancois/seizurecheck/issues/444): a frame was near the limit
only when its pixels with four or more runs covered more than the area limit. Flashing over the
count limit on less than a quarter of the frame passes, and never drew the extended-flashing warning
however long it lasted. Harding FPA and PEAT both warn on that case.

## What Changes

- A frame is also near the limit for a kind of flash when its pixels over the count limit of that
  kind cover more than 1.5% of the frame.
- No verdict changes, so no analysis version rises. The report's format stays as it is.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement that says when a frame is near the limit gains the share over
  the count limit.
- `report`: the area of a warning can be within its area limit, for extended flashing alone.

## Impact

`ExtendedFlashing` gains the share over the count limit. The batched paths measure the area near the
limit whenever the frame may be near it under the smaller share.
