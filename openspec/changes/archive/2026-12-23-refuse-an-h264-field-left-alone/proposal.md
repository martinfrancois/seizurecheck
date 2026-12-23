# Proposal

## Why

FFmpeg leaves out a frame of an H.264 stream of field pictures that lost one of its two fields, and logs
nothing. A flash in that frame was not checked, and nothing said so
([issue 893](https://github.com/martinfrancois/seizurecheck/issues/893)).

## What Changes

- **BREAKING** An H.264 stream with a field picture that has no other field of its frame beside it gets
  no verdict, and the message says that a field is missing.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: refuses an H.264 field picture without the other field of its frame.

## Impact

`crates/seizurecheck-decode`, its fixtures and the documentation. The report formats stay the same.
