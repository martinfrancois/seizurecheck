# Proposal

## Why

An MPEG-1 clip of the real footage, `dog-cart-1947-4x3.mpg`, gets no verdict today. FFmpeg's
decoder, with the error detection `bitstream` that seizurecheck sets, reports the zero bits after the
last slice of three of its pictures as damage. ISO/IEC 11172-2 allows any number of zero bytes
before a start code, so the bits are stuffing, not damage. A picture overwritten with zeros looks
the same to FFmpeg's parser, so the stream must show that no picture is missing.

Issue:
[An MPEG-1 clip that FFmpeg plays gets no verdict](https://github.com/martinfrancois/seizurecheck/issues/38).

## What Changes

- Before FFmpeg reads a packet of an MPEG-1 video stream, the decoder leaves out the zero bytes
  at its end when there are at least 3 of them and the last start code before them is a slice's.
  It keeps the first of them when the byte before ends in a set bit.
- The decoder shortens the packet only when its group of pictures holds the temporal references
  0 to n - 1 in the order the pictures are shown, the next group's time code is n pictures
  later, and the packet after the zeros starts with a picture or a sequence header. It holds the
  packet back until the group ends.
  A group it cannot show complete, among them the last group of a stream, goes to FFmpeg
  whole, and FFmpeg's own check reads it.
- Every verdict on such a file lists, as an interpretation, how many pictures lost their stuffing
  and the byte where the packet of the first starts.
- FFmpeg's check stays on and covers what is left: a set bit after the last macroblock, or more
  than 8 bits there, still ends the decoding.
- The clip gets a verdict, and the real-footage results and findings say what it is.
- MPEG-2 stays as it is: issue 98 holds the measurement that it is refused too.
- No analysis version changes: every file this affects got no verdict before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a requirement that zero stuffing after the last slice of an MPEG-1 picture is no
  damage where the groups of pictures show that no picture is missing.
- `command-line`: a requirement that each verdict lists the stuffing left out.

## Impact

`crates/seizurecheck-decode/src/stuffing.rs`, the packet loop in `crates/seizurecheck-decode/src/ffi`,
`crates/seizurecheck-cli/src/decoder.rs`, twenty-one new fixtures from `generate.sh`, ADR 0172 and
the real-footage documents.
