# Proposal

## Why

Two gaps in the extended-flashing warning of ITU-R BT.1702-3, Ofcom and ISO 9241-391:

- [Issue 556](https://github.com/martinfrancois/seizurecheck/issues/556): the warning counted
  luminance runs only. Five seconds of red flashing near the limit, between a saturated red and a
  grey as bright, drew no warning, while the same pattern in luminance did.
- [Issue 444](https://github.com/martinfrancois/seizurecheck/issues/444): a frame was near the
  limit only when its pixels with four or more runs covered more than the area limit. Flashing
  over the count limit on less than a quarter of the frame passes, and never drew the warning
  however long it lasted. Harding FPA and PEAT both warn on that case.

## What Changes

- Red flashes are near the limit on their own, as luminance flashes are, with the same numbers.
  The warnings of the two kinds whose frames overlap or touch are one warning.
- A frame is also near the limit for a kind of flash when its pixels over the count limit of that
  kind cover more than 1.5% of the frame.
- No verdict changes, so no analysis version rises. The report's format stays as it is.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement that extended flashing draws a warning says when a frame is
  near the limit for each kind of flash.

## Impact

`ExtendedFlashing` gains the share over the count limit. Each rule state keeps one
extended-flashing state per kind of flash, and the counting stages of red transitions are asked
about the runs that put a pixel near the limit. The batched paths measure the area near the limit
for those stages too, and whenever the frame may be near the limit under the smaller share.
