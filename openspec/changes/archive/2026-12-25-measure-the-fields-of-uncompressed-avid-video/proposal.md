# Proposal

## Why

[Issue 991](https://github.com/martinfrancois/seizurecheck/issues/991): interlaced video in Avid's uncompressed codecs
was called progressive. Its fields were not measured, and the report did not name flashes between them as not checked.

## What Changes

- An `AVRn` or `AVUI` file whose pictures store two fields is interlaced.
- The field model measures it in AVI and MOV files, in the order in which the fields are stored.
- Such a file with an odd number of rows gets no verdict, because FFmpeg leaves the last row out.
- The analysis version of every rule set goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `field-presentation`: a new requirement on uncompressed Avid video.

## Impact

The reading of the configuration of the two codecs in the decoder. Files of whole pictures are measured as before.
