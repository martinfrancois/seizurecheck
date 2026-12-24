# Proposal

## Why

[Issue 946](https://github.com/martinfrancois/seizurecheck/issues/946): a video whose pictures hold an ICC profile was
measured as one without colour tags, and the report said that the file states no colours.

## What Changes

- A profile of sRGB or Display P3 in the pictures of a Motion JPEG, JPEG 2000 or TIFF video gives the primaries and
  the transfer function. The `jp2h` box of a Motion JPEG 2000 track, and a copy of it in the header of
  the stream, count too.
- Any other profile, one that changes partway and one that is not whole get no verdict.
- The analysis version of every rule set goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on a video whose pictures hold an ICC profile.

## Impact

The reading of Motion JPEG, JPEG 2000 and TIFF pictures in the decoder. A video without a profile is measured as
before.
