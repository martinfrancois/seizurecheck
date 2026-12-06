# Proposal

## Why

FFmpeg reads the frame delays of an animated PNG in ticks of 1/100,000 s and rounds each one, so
a file at 30 frames per second reaches the analysis at about 30.003 frames per second, and frame
300 starts at 9.999 s instead of 10 s. A count at the edge of one second can then change a
verdict.

Issue:
[Animated PNG frame delays reach the analysis rounded to 1/100,000 s](https://github.com/martinfrancois/seizurecheck/issues/36).

## What Changes

- The decoder reads the delay of every frame of an APNG file at the fraction the file states and
  gives the frames their exact times, in a time base that holds every delay.
- It checks each frame's exact time against FFmpeg's rounded time for it, and ends the decoding
  when they do not belong to the same frame.
- A file whose delays FFmpeg reads exactly keeps its times.
- A file whose delays no time base of 32 bits holds keeps FFmpeg's rounded times, and every
  verdict lists that as an interpretation.
- The command tests write animated PNG inputs with delays of exactly one frame.
- Every rule set's analysis version goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on the delays of an animated PNG.
- `command-line`: a new requirement that each verdict lists rounded delays.

## Impact

`crates/seizurecheck-decode` (a new reader of the delays, the frame times of APNG files, the notes and
the errors), `crates/seizurecheck-cli/src/decoder.rs`, the command tests' APNG writer, one fixture
and its digest, the analysis versions of every rule set, and ADR 0170.
