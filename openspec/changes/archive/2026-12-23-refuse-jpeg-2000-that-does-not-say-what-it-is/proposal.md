# Proposal

## Why

JPEG 2000 with three components of one size outside MXF was read as R'G'B' where the file did not say
what they are. A flash of Y'CbCr 4:4:4 passed all six rule sets
([issue 898](https://github.com/martinfrancois/seizurecheck/issues/898)).

## What Changes

- **BREAKING** Such a file gets no verdict unless a JP2 header or the matrix of R'G'B' says what the
  samples are.
- **BREAKING** Neither does JPEG 2000 with a palette, with another order of the channels in its JP2 header,
  or in a track with two sample descriptions and no header in its packets.
- Y'CbCr 4:4:4 whose JP2 header stands in the sample description of a MOV or MP4 file, as GStreamer
  writes it, is read as Y'CbCr.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: what the samples of JPEG 2000 outside MXF are.

## Impact

`crates/seizurecheck-decode`, its fixtures and the documentation. The report formats stay the same.
