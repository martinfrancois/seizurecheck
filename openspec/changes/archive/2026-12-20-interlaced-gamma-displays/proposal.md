# Proposal

## Why

With transfer code 4 or 5, identical interlaced frames can hide a flash that only one
of the two displays shows between fields. The frame checks cannot catch that flash.

## What Changes

- Run the field model on the same distinct displays as the frame checks.
- Keep the source field and display of each failure, including under the stated-display reading.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line` measures interlaced fields on both displays when their models differ.
- `report` combines field results across displays.

## Impact

This changes the verdicts of some interlaced files under ITU-R, WCAG, NHK/JBA and the
Trace proposal. Their analysis versions in the 0.4.0 batch already differ from 0.3.0.
The JSON fields and the command syntax stay the same.
