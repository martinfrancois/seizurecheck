# Proposal

## Why

[Issue 986](https://github.com/martinfrancois/seizurecheck/issues/986): interlaced Motion JPEG was called progressive.
Its fields were not measured, and the report did not name flashes between them as not checked.

## What Changes

- A Motion JPEG file whose frames are woven from two fields is interlaced.
- The field model measures it in AVI, MP4 and MOV files, in the order in which the fields are coded.
- A file of which FFmpeg loses a picture or a field without an error gets no verdict.
- The analysis version of every rule set goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `field-presentation`: a new requirement on Motion JPEG.

## Impact

The reading of Motion JPEG packets in the decoder. Motion JPEG with one picture a frame is measured as before.
