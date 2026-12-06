# Proposal

## Why

Ordinary MP4 files made from HLS segments get no verdict and exit code 2, because the frame after
a key frame repeats or steps back to an earlier time, although FFmpeg decodes every frame of them
and players show them. HLS is how a large share of online video is delivered, so a common kind of
file could not be checked at all.

Issue:
[Files whose frame times repeat or step back get no verdict, though FFmpeg decodes them](https://github.com/martinfrancois/seizurecheck/issues/63).

## What Changes

- A frame whose stored time is not later than the time of the frame before takes the decoding
  time FFmpeg gives it, when the file states a frame rate the time base holds, that decoding time
  is exactly one frame after the frame before, and the next frame is exactly one frame after it.
- Every other frame time that does not rise still ends the decoding, with a message that says
  when the frame is shown is unclear. A frame after a placed one that is not one frame later ends
  it too.
- The decoder counts the placed frames and gives the times of the first and the last, and every
  verdict lists them as an interpretation.
- A gap in the times, and a time one tick after the frame before, stay as stored.
- No analysis version changes: every file this affects got no verdict before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the requirement on timestamps that rise, and two new ones on placed frames.
- `command-line`: the list of what the decoder decided.

## Impact

`crates/seizurecheck-decode` (the clock, the notes and the errors), `crates/seizurecheck-cli/src/decoder.rs`,
eight fixtures and their digests, ADR 0169, which supersedes ADR 0077, and
`docs/reading-the-output.md`.
