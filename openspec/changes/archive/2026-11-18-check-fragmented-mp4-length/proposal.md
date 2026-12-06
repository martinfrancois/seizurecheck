# Proposal

## Why

FFmpeg returned the video before a cut or a broken media data size in a fragmented MP4.
seizurecheck passed those frames without saying that the result covered only a prefix.
A cut that keeps a nonzero movie-wide duration also passes without a note.
[Issue 240](https://github.com/martinfrancois/seizurecheck/issues/240),
[issue 247](https://github.com/martinfrancois/seizurecheck/issues/247)

## What Changes

- Use the unstated-length note for fragmented MP4 when the selected video length is unverified.
- Refuse a fragmented MP4 whose box sizes are inconsistent with the file.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding` covers the note and the box size check.
- `report` describes unverified length for the selected video stream.

## Impact

The change affects the decoder, its fixtures and the existing `video.unstated_length` field.
