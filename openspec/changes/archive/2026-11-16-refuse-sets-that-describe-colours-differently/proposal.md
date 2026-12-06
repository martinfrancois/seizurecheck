# Proposal

## Why

FFmpeg does not give each H.264 or HEVC frame the colour tags of its own sequence parameter
set. A frame whose set describes no colours takes the tags its decoder context holds, which can
come from a later set, so a stream that joins a part whose sets state no colours and a part
whose sets state them decodes to frames that all carry the second part's tags. seizurecheck gave
such a stream a verdict on colours its frames do not have.

Issue: [H.264 frames without a colour description take the tags of a later sequence parameter
set](https://github.com/martinfrancois/seizurecheck/issues/113).

## What Changes

- The decoder reads the colour description each sequence parameter set of an H.264 or HEVC
  stream states, and refuses the stream as not read when two sets describe the colours
  differently.
- The H.264 reader of frame numbers reads each set further, to its video usability information.
  A new reader finds the sets of an HEVC stream.
- No analysis version changes: no verdict that stands is altered, as a stream this refuses was
  read with wrong tags or refused already.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a stream whose sequence parameter sets describe the colours differently is not
  read, and the scenario of tags that change moves to AV1.

## Impact

`crates/seizurecheck-decode/src/colour_descriptions.rs` and `hevc.rs` (new), `h264.rs`,
`ffi/mod.rs`, eight new fixtures from `generate.sh`, ADR 0192 and a note in ADR 0075, the
fixtures' README, the list of cases without a verdict in `docs/reading-the-output.md`, the colour
rows of `docs/what-a-pass-does-not-cover.md`, and the term "not read" in `CONTEXT.md`.
