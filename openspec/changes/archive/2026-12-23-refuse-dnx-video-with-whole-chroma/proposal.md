# Proposal

## Why

[Issue 588](https://github.com/martinfrancois/seizurecheck/issues/588) asks for tests of DNxHD and
DNxHR. FFmpeg 9.0.3 can take the Y'CbCr of a file with 4:4:4 chroma for R'G'B' and the reverse, and
flashes in two such files passed all six rule sets.

## What Changes

- **BREAKING** DNxHD and DNxHR video with 4:4:4 chroma gets no verdict, and the message says why and
  what to do.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: refuses DNxHD and DNxHR with 4:4:4 chroma.

## Impact

`crates/seizurecheck-decode`, its fixtures and the documentation. The report formats stay the same.
