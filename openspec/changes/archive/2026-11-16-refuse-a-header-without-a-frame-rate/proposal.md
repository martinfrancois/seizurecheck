# Proposal

## Why

FFmpeg times an AV1 stream in the low overhead bitstream format at 25 frames per second unless
its sequence header has timing information, and libaom and SVT-AV1 write none. In an H.264 or
HEVC elementary stream, FFmpeg times the frames of a parameter set without a rate 1/25 s apart
until a set states one, and seizurecheck checked only the rate FFmpeg read while it opened the file.

Issues: [AV1 OBU streams are timed at 25 frames per
second](https://github.com/martinfrancois/seizurecheck/issues/204) and [a stream whose first
parameter sets state no frame rate](https://github.com/martinfrancois/seizurecheck/issues/206).

## What Changes

- AV1 in the low overhead bitstream format has the rate its sequence headers state, and one that
  states none is refused, as H.264 and HEVC elementary streams are.
- In these three kinds of streams, a header that states no frame rate makes the stream one that
  seizurecheck does not read, wherever it stands.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the frame rate of an elementary stream, and its refusal.

## Impact

- `crates/seizurecheck-decode/src/stated_rates.rs`, `h264.rs`, `hevc.rs`, `av1.rs`, `ffi/mod.rs`,
  `error.rs`
- Three new fixtures, four AV1 fixtures with timing information, their digests
- ADR 0216, the note in ADR 0208, `docs/README.md`, two rows fewer in
  `docs/what-a-pass-does-not-cover.md`
