# Proposal

## Why

FFmpeg decoded with frame threads, one per processor, and a thread that finds damage logs it at
a time of its own. So the frame and the byte a refusal names depended on the number of
processors and on timing, and a check of a time range that ends before damaged frames got a
verdict in one run and none in the next.

Issues: [The frame number in the message for a damaged FFV1 file differs from run to
run](https://github.com/martinfrancois/seizurecheck/issues/177) and [Four FFmpeg conformance samples
give a different frame count or refusal position from run to
run](https://github.com/martinfrancois/seizurecheck/issues/188).

## What Changes

- The decoder runs on one thread.
- A file gets the same frames, and a refused file the same error at the same frame and byte, in
  every run and on any number of processors.
- Damage after the margin after a time range no longer takes the verdict away on a computer with
  many processors.
- FFmpeg's VVC decoder runs with low delay, so that it keeps one frame in decoding whatever the
  number of processors.
- A Theora header among the packets of the frames, as two chained Theora streams bring it, is
  refused as not read: on one thread FFmpeg reads it and can keep the colour tags of the header
  before.
- No analysis version changes: the frames are the same, so no verdict that a check gave changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the outcome of a decoding is the same in every run, and a Theora header among the
  packets of the frames is refused.
- `command-line`: a time range that ends before damaged frames gets the same verdict in every run.

## Impact

`crates/seizurecheck-decode/src/ffi/mod.rs`, two new fixtures from `generate.sh`, ADR 0200 and notes
in ADRs 0083, 0125 and 0196, `docs/README.md`, `docs/reading-the-output.md`,
`docs/what-a-pass-does-not-cover.md`, `docs/agents/testing.md`, the fixtures' README.
