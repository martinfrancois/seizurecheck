# Proposal

## Why

A file gets no verdict when the frame after a placed repeated time stores the place that repeat
was given, and its decoding time is one frame after that place. The command exits with code 2,
although FFmpeg decodes every frame and the frame after them confirms where both belong.

Issue:
[The frame after a placed repeated time gets no verdict when it carries that
place](https://github.com/martinfrancois/seizurecheck/issues/124).

## What Changes

- After a frame placed because it repeats the stored time of the frame before, the next frame is
  placed one frame later too, when it stores that place or an earlier time and its decoding time
  is exactly one frame after the place.
- The frame after these two must carry, as its own stored time, exactly one frame after the
  second, or the decoding ends with the error it gives today. A third frame in a row is never
  placed.
- After a placed step back nothing changes: the next frame must carry the next frame time
  itself.
- No analysis version changes: every file this affects got no verdict before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement for the frame after a placed repeat, and changes to the
  requirement on frame times that do not rise and the one that counts the placed frames.

## Impact

`crates/seizurecheck-decode/src/timing.rs`, three new fixtures and their digests, ADR 0168, which
supersedes ADR 0171, `docs/reading-the-output.md` and the fixtures' README.
