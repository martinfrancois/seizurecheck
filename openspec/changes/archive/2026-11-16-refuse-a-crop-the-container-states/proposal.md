# Proposal

## Why

A container can ask a player to show only part of the stored picture. seizurecheck analysed the whole
stored picture and did not report the crop, so a flash in a hidden border could fail and a flash
in the shown part could pass because it covers a smaller share of the larger picture.

Issue: [Report the cropping a container
states](https://github.com/martinfrancois/seizurecheck/issues/17).

## What Changes

- The decoder reads the crop FFmpeg hands on from Matroska's `PixelCrop` elements and an MP4
  clean aperture, and reports it as `VideoInfo::container_crop`. The frames stay as stored.
- The command gives no verdict for a file whose container states a crop, and names the crop:
  ffplay shows the stored picture, the ffmpeg program the cropped one, and mpv the cropped one of
  a Matroska file only.
- No verdict and no analysis version changes, and the JSON schema stays as it is: no report is
  written for a file without a verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the facts of a file include the crop its container states.
- `command-line`: a file whose container states a crop gets no verdict.

## Impact

- `crates/seizurecheck-decode/src/ffi/mod.rs`, `info.rs`, `lib.rs`, `video_file.rs`
- `crates/seizurecheck-cli/src/decoder.rs`, `run.rs`
- four fixtures, ADR 0204, a note in ADR 0081, the page of what a pass does not cover
