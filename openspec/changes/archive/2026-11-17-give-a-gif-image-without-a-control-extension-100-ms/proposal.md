# Proposal

## Why

FFmpeg gives a GIF image without a graphic control extension the delay of the image before it.
Firefox and Chromium give it a delay of 0 and show it for 100 ms. A frame analysed for longer
than browsers show it can hide a flash rate a viewer sees.

Issue: [A GIF frame without a graphic control extension keeps the delay of the frame before
it](https://github.com/martinfrancois/seizurecheck/issues/229).

## What Changes

- A GIF image without a graphic control extension lasts 100 ms and is counted with the delays
  shown for 100 ms. Where FFmpeg may split the file into other frames than its images, the
  frames keep FFmpeg's times.
- A graphic control extension longer than 4 bytes states its delay in its first 4.
- Every rule set's analysis version goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the delay of a GIF image without a graphic control extension.

## Impact

- `crates/seizurecheck-decode/src/plays.rs`, `apng.rs`, `video_file.rs`, `error.rs`, `info.rs`
- The analysis versions in `crates/seizurecheck-core/src/rule_set/`
- Fixture `gif-without-a-graphic-control-extension-before-the-second-image.gif`
- ADR 0227, ADR 0224, `docs/README.md`, `CONTEXT.md`, `docs/what-a-pass-does-not-cover.md`
