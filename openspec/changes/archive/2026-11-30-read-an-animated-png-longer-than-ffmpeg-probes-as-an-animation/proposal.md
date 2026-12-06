## Why

FFmpeg chooses the reader of a file from its first 2,048 bytes. Its probe for animated PNG walks
the chunks up to the first `IDAT` chunk and gives up on a chunk that does not fit those bytes,
while its probe for still PNG pictures takes the file from the signature alone. So an animated
PNG with a large chunk before its first frame, such as a text or ICC profile chunk, was read as
one still picture: seizurecheck refused it, and the same file written twice got a verdict on its two
default images, without frames 2 and 3 of the animation
([issue 329](https://github.com/martinfrancois/seizurecheck/issues/329)).

## What Changes

- Before FFmpeg opens a file, the decoder runs the test of FFmpeg's APNG probe on the whole file.
  Where the file passes, FFmpeg opens it with its APNG reader, which reads the animation.
- Such a file now gets the frames, times and play count of the animation, and a verdict on them.
- Every rule set's analysis version goes up by one, since a verdict can change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: an animated PNG is read as an animation also where its chunks before the first frame
  do not fit FFmpeg's first probe.

## Impact

`crates/seizurecheck-decode/src/apng.rs` and `ffi/mod.rs`, two new decoder fixtures, the analysis
versions of every rule set and the pins that name them, and ADR 0313.
