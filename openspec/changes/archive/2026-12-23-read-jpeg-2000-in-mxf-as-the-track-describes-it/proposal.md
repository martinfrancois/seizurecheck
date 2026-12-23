# Proposal

## Why

[Issue 589](https://github.com/martinfrancois/seizurecheck/issues/589) asks for tests of what an IMF
package holds. The first files showed wrong results. JPEG 2000 of Y'CbCr 4:4:4 in MXF was read as
R'G'B', and a PQ flash passed all six rule sets. R'G'B' in narrow range was read as full range. Of a
packet with two fields only the first was analysed. The composition playlist of a package got the
message of a damaged file.

## What Changes

- **BREAKING** JPEG 2000 in MXF is read as the descriptor of its track says, Y'CbCr or R'G'B', and
  R'G'B' in MXF has the range of its reference levels.
- **BREAKING** JPEG 2000 of three components of one size gets no verdict where the header of an MXF
  file does not say what they are, or another container states a matrix of Y'CbCr. Neither does JPEG
  2000 with a picture for each field, nor with samples FFmpeg does not scale to their format.
- A composition playlist gets a message that names it and says what to check instead.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: reads JPEG 2000 in MXF as described, refuses a picture for each field, and names a
  composition playlist.

## Impact

`crates/seizurecheck-decode` and its fixtures, the command's tests and the documentation. The report
formats stay the same.
