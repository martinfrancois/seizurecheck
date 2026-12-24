# Proposal

## Why

[Issue 941](https://github.com/martinfrancois/seizurecheck/issues/941): interlaced video whose picture size or
colours change partway, such as a recording of a channel that goes from 576i to 1080i, gets no verdict, although
players show it.

## What Changes

- The frames of such a video are enlarged and converted as those of progressive video are.
- Its fields are taken from each picture as it is stored, and then enlarged and converted each on its own.
- The fields are read once in each colour description and in each way to show another shape, as the frames are.
- The field model still stops where the field order changes, such as at the first progressive picture.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: interlaced pictures no longer end the decoding where the size or the colours change.
- `field-presentation`: the size and the colours of the pictures may change.
- `command-line`: the fields of such a video are measured.

## Impact

`crates/seizurecheck-decode/src/video_file.rs`, `presentation.rs` and `picture_colours.rs`, the adapter in
`crates/seizurecheck-core/src/presentation.rs`, and the field measurement in `crates/seizurecheck-cli/src/run.rs`.
