# Proposal

## Why

FFmpeg read 41 of the 50 frames of an ASF file from GStreamer's `asfmux` without an error, and
seizurecheck passed the file on those 41. The frames left out may be the ones that flash.

Issue: [A GStreamer ASF file passes with 41 of its 50 frames
read](https://github.com/martinfrancois/seizurecheck/issues/220).

## What Changes

- seizurecheck counts the frames of the video that the data packets of an ASF file hold. Where FFmpeg
  hands on fewer once it has read the last packet, the file gets no verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: an ASF file whose data packets hold more frames of the video than FFmpeg reads.

## Impact

- `crates/seizurecheck-decode/src/asf.rs`, `ffi/mod.rs`, `stated_length.rs`
- Fixture `asfmux-packet-length-without-its-padding.asf`, which `generate.sh` writes with
  GStreamer
- ADR 0230, `docs/README.md`, `docs/what-a-pass-does-not-cover.md`
