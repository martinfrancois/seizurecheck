## Why

FFmpeg reads a GIF from the first GIF signature in the file and passes over any bytes before it,
such as an ID3 tag. seizurecheck's check for the trailer read the blocks from the start of the file
and gave no answer for such a file, so a GIF behind an ID3 tag that was cut before its trailer
got a verdict on part of the animation
([issue 341](https://github.com/martinfrancois/seizurecheck/issues/341)).

## What Changes

- The trailer check reads the blocks of a GIF from the first `GIF87a` or `GIF89a` in the file,
  where FFmpeg's GIF reader starts, and refuses a GIF behind other bytes that ends without its
  trailer as damaged.
- Nothing else changes for such a file: its frames, their times and the play count stay as they
  were.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a GIF behind other bytes is checked for its trailer from its first signature.

## Impact

`crates/seizurecheck-decode/src/plays.rs`, two new decoder fixtures, the fixtures README and
ADR 0312. No analysis rule, analysis version or reference verdict changes.
