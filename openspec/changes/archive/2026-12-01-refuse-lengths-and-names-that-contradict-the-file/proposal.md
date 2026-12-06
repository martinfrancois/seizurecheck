## Why

FFmpeg reads past some damage in AVI and MXF files without an error: a chunk named for no stream,
a `JUNK` chunk that holds a picture, and a chunk or item whose length runs past the end of the
file. A decoder that meets a feature FFmpeg does not implement, such as H.264 data partitioning,
logs a warning and decodes on without that part. seizurecheck gave a verdict on the pictures FFmpeg
showed ([issue 371](https://github.com/martinfrancois/seizurecheck/issues/371),
[issue 328](https://github.com/martinfrancois/seizurecheck/issues/328)). FFmpeg also reads a GIF
behind other bytes, which Chromium does not show, and seizurecheck timed it in two ways
([issue 347](https://github.com/martinfrancois/seizurecheck/issues/347)).

## What Changes

- An AVI chunk named for no stream, a `JUNK` chunk that holds a whole chunk of the video, and an
  AVI chunk or its header that the file ends inside are refused, with the byte of the chunk.
- An MXF file that ends inside an item, its key or its length, after the last packet FFmpeg
  read, is refused with the byte of the item.
- A warning that a decoder for the video does not implement a feature is an error.
- A GIF that does not start with its signature is refused with the byte where the signature is.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: four refusals of lengths, names and features that contradict the file, and the
  refusal of a GIF behind other bytes in place of its trailer check from a later signature.

## Impact

`crates/seizurecheck-decode/src/avi_indexes.rs`, `mxf.rs`, `plays.rs`, `ffi/mod.rs` and
`ffi/log.rs`, eleven new decoder fixtures and two removed, the fixtures README, ADR 0319 and
ADR 0320, ADR 0312 marked as superseded, `docs/README.md` and the limits page. No analysis rule, analysis
version or reference verdict changes.
