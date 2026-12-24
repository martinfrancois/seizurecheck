# Proposal

## Why

[Issue 932](https://github.com/martinfrancois/seizurecheck/issues/932): FFmpeg returns the pictures of an HEVC
stream in the wrong order where the stream states too few pictures out of order, or where FFmpeg overlooks the
end of a sequence. A bare stream was analysed that way without a word.

## What Changes

- An HEVC stream whose pictures FFmpeg returns in another order than they are shown in gets no verdict.
- In a container such a file already got none. Its message now names the reason.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on the order of the pictures of an HEVC stream. A stream with an end of a sequence
  that FFmpeg overlooks gets no verdict.

## Impact

The reading of HEVC packets and frames in the decoder. A stream with right headers keeps its verdict.
