# Proposal

## Why

[Issue 1023](https://github.com/martinfrancois/seizurecheck/issues/1023): interlaced video in Apple Intermediate Codec,
SpeedHQ, MagicYUV and Canopus HQ, HQA or HQX was called progressive, and its fields were not measured. Except for Canopus
video, the report did not name flashes between them as not checked where the container did not state the fields.

## What Changes

- A picture in these codecs that says it holds two fields is interlaced.
- The field model measures Canopus HQ, HQA and HQX in AVI, MP4 and MOV files, in the order each picture states.
- The report has a new scan, `interlaced`, for pictures whose field order nothing in the file states.
- The analysis version of every rule set goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `field-presentation`: a new requirement on pictures that say themselves that they hold two fields.

## Impact

The reading of the picture headers of these codecs in the decoder, and one more value of `video.scan` in the JSON
report. Pictures that say they are whole are measured as before.
