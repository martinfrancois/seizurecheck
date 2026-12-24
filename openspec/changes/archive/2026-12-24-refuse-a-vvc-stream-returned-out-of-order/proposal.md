# Proposal

## Why

[Issue 945](https://github.com/martinfrancois/seizurecheck/issues/945): FFmpeg returns the pictures of a VVC stream
in the wrong order where the stream states too few pictures out of order. A transport stream with one time was
analysed that way without a word.

## What Changes

- A VVC stream whose pictures FFmpeg returns in another order than they are shown in gets no verdict.
- In a container that gives each picture a time, such a file already got none. Its message now names the reason.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on the order of the pictures of a VVC stream.

## Impact

The reading of VVC packets and frames in the decoder, and of FFmpeg's log. A stream with right headers keeps its
verdict.
