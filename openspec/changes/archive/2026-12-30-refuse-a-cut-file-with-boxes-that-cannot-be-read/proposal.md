# Proposal

## Why

[Issue 1246](https://github.com/martinfrancois/seizurecheck/issues/1246): in a cut MP4 file whose edit list
seizurecheck could not read, `--to` gave a verdict on other pictures than the file shows in the range. A strobe in the
range passed all six rule sets.

## What Changes

- A cut file with a box seizurecheck cannot read gets no verdict, also with a time range that ends before the cut.
- The message names the box that cannot be read and the cut.
- A fragmented file with an edit list that is cut inside a fragment's header gets no verdict for a range before the cut.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on cut files with boxes that cannot be read.

## Impact

The opening of a file whose container shows a cut. A cut file whose boxes can be read keeps its verdict for a range
before the cut.
