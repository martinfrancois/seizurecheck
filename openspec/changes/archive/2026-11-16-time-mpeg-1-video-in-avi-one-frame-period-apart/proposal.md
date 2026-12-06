# Proposal

## Why

An AVI file stores no presentation times, and the times FFmpeg makes up for MPEG-1 video in it
hold the first frame for two frame periods or more. Transitions on the two sides of that frame
are counted further apart than a decoder shows them, so a window of one second can hold one
transition less.

Issue:
[MPEG-1 video in an AVI file gets one frame period too many at its start](https://github.com/martinfrancois/seizurecheck/issues/195).

## What Changes

- The frames of MPEG-1 video in an AVI file take no time from FFmpeg: each starts one period of
  the sequence header's rate after the one before, and the decoder counts them as frames without
  a stored time.
- Such a file whose decoding times do not all step by one period, as where it leaves a frame
  out, states another rate or rounds the period to its time base, gets no verdict, and so does
  one whose index lists other chunks than it stores.
- Every rule set's analysis version goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: new requirements on the frame times of MPEG-1 video in an AVI file and on its
  index.

## Impact

`crates/seizurecheck-decode` (`Source::feed` and `Source::frame_duration_in_place_of_made_up_times`
in `ffi/mod.rs`), twelve fixtures and their digests, the analysis versions of every rule set, the
real-footage results, ADR 0213, the note on ADR 0203, and the page of what a pass does not cover.
