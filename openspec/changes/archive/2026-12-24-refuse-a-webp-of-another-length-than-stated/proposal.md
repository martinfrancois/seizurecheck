# Proposal

## Why

[Issue 937](https://github.com/martinfrancois/seizurecheck/issues/937): an animated WebP cut between two of its
frames got a verdict on what was left, although its header states how long the file is.

## What Changes

- An animated WebP that is shorter than its header states gets no verdict.
- One with frames after the stated end gets none either, as viewers do not agree on them.
- One whose writer left the length out gets the note about it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on the stated length of an animated WebP, which the list of files that state no
  length now names.

## Impact

The reading of a WebP header in the decoder. A whole file keeps its verdict.
