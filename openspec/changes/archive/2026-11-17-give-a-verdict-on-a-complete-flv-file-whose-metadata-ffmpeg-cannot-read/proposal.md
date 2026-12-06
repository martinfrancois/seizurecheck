# Proposal

## Why

seizurecheck refused as damaged a complete FLV file that GStreamer's `flvmux` writes to a file,
because FFmpeg's reader logs an error on a string in its metadata, and a complete NUT file
written without its index.

Issues: [A complete FLV file from GStreamer, or from FFmpeg with a keyframe index to a pipe, is
refused as damaged](https://github.com/martinfrancois/seizurecheck/issues/218) and [A complete NUT
file without an index is refused as damaged](https://github.com/martinfrancois/seizurecheck/issues/219).

## What Changes

- seizurecheck reads the metadata of an FLV file itself where FFmpeg logs that the string is too long
  and nothing else. Where the metadata reads whole and states the size the file has, the error
  does not end the decoding.
- An FLV file of FFmpeg's writer to a pipe with a keyframe index, and a NUT file without an
  index, stay refused as damaged: each looks like a file cut short.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a complete file whose opening FFmpeg logs an error for.

## Impact

- `crates/seizurecheck-decode/src/flv_metadata.rs`, `ffi/log.rs`, `ffi/mod.rs`, `stated_length.rs`
- Fixtures `flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv`, which `generate.sh`
  writes with GStreamer, `damaged-flvmux-cut-at-a-frame-boundary.flv` and
  `written-without-an-index.nut`
- ADR 0234, `docs/README.md`, `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md`
