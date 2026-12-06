# Proposal

## Why

FFmpeg's readers of H.264, HEVC and MPEG-4 Part 2 elementary streams state 25 frames per second
for every stream, and seizurecheck took that rate. The clock uses it for a frame without any time and
to place a frame whose time repeats or steps back, so in a stream of 30 or 50 frames per second it
worked with a frame of 40 ms. An H.264 or HEVC stream whose headers state no rate got frame times
FFmpeg made up at 25 frames per second.

Issue: [An H.264, HEVC or MPEG-4 Part 2 elementary stream states 25 frames per second whatever its
rate](https://github.com/martinfrancois/seizurecheck/issues/196).

## What Changes

- An H.264 or HEVC elementary stream has the frame rate its timing information states, read by
  FFmpeg's decoder while FFmpeg opens the file. The grid of the frame slots is that rate too.
- An H.264 or HEVC elementary stream that states no rate is refused with a message that says how
  to put it in a container at its rate.
- An MPEG-4 Part 2 elementary stream has the fixed rate of its video object layer header, or no
  rate when the header states no fixed rate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the frame rate of an elementary stream, the refusal of one without a rate, and the
  grid of its frame slots.

## Impact

- `crates/seizurecheck-decode/src/ffi/mod.rs`, `mpeg4.rs`, `video_file.rs`, `error.rs`
- Four new fixtures and their digests
- ADR 0208, the note in ADR 0206, `docs/README.md`, `docs/reading-the-output.md`, the rows of
  issues 204 and 206 in `docs/what-a-pass-does-not-cover.md`
