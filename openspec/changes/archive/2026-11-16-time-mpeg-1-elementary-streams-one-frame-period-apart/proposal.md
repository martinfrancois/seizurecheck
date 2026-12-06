# Proposal

## Why

An MPEG-1 elementary stream stores no frame times, and the times FFmpeg makes up for it hold one
frame near the start for two frame periods or more. Transitions on the two sides of that frame
are counted further apart than a decoder shows them, so a window of one second can hold one
transition less. FFmpeg also states 25 frames per second for every elementary stream, and an
MPEG-1 stream with B pictures at any other rate was refused after its second or third frame.

Issue:
[An MPEG-1 elementary stream gets one frame period too many near its start](https://github.com/martinfrancois/seizurecheck/issues/189).

## What Changes

- An MPEG-1 or MPEG-2 elementary stream states the frame rate of its first sequence header.
- The frames of an MPEG-1 elementary stream take no time from FFmpeg: each starts one frame
  period after the one before, and the decoder counts them as frames without a stored time.
- MPEG-2 elementary streams and MPEG-1 video in other containers keep FFmpeg's times.
- Every rule set's analysis version goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: new requirements on the frame rate of an MPEG elementary stream and on the frame
  times of an MPEG-1 elementary stream.

## Impact

`crates/seizurecheck-decode` (the table of frame rates in `mpeg_video.rs`, the source's rate and its
check for MPEG-1 video in `ffi/mod.rs`, `VideoFile::stored_time`), seven fixtures and the digests
of the MPEG-1 fixtures, the analysis versions of every rule set, ADR 0203, and the page of what a
pass does not cover.
