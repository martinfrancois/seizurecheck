# Proposal

## Why

[Issue 1124](https://github.com/martinfrancois/seizurecheck/issues/1124): a complete MP4 or MOV file with an edit list
got no verdict when a few bytes that are no box followed its last box. The same bytes changed nothing in a file
without an edit list.

## What Changes

- Bytes after the last box of a file without fragments no longer cost it its verdict.
- A file without fragments that is cut in the sound after its last picture gets no verdict, with an edit list or
  without one. Without an edit list it got one before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: new requirements on the bytes after the last box and on a cut inside the media data.

## Impact

The reading of the top-level boxes in the decoder. A fragmented file is read as before.
