# Proposal

## Why

FFmpeg applies the crop an H.264, HEVC, VVC or Theora stream states, but without
`AV_CODEC_FLAG_UNALIGNED` it moves the left edge of the crop left until every plane starts on 32
bytes. A left crop of fewer than 64 pixels of 8-bit 4:2:0 video was dropped, so seizurecheck analysed
columns the stream crops off: a flash there counted, and the other flashes covered a smaller share
of the frame.

Issue: [A left crop of fewer than 64 pixels that an H.264 or HEVC stream states is not
applied](https://github.com/martinfrancois/seizurecheck/issues/199).

## What Changes

- Every decoder seizurecheck opens has `AV_CODEC_FLAG_UNALIGNED`, so FFmpeg applies the crop at the
  exact column.
- No other decoded sample changes; only frames of streams that crop at the left get narrower.
- Every rule set's analysis version goes up by one, because such a file can get another verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the crop a stream states is applied exactly.

## Impact

- `crates/seizurecheck-decode/src/ffi/mod.rs`
- One new fixture and its digest
- The analysis version of every rule set, and the tests and results that pin it
- ADR 0212, the notes in ADR 0081 and ADR 0204, `docs/README.md`, the row of
  `docs/what-a-pass-does-not-cover.md`
