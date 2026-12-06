# Proposal

## Why

ISO/IEC 11172-2 and ISO/IEC 13818-2 end every video sequence with the sequence end code
`00 00 01 B7`. seizurecheck refuses MPEG-1 and MPEG-2 streams that end with it, or join two sequences
with it, with exit code 2: FFmpeg's parser puts the code into the packet of the last picture, and
FFmpeg's decoder, with the error detection `bitstream` that seizurecheck sets, counts its 32 bits
among the bits left after the last macroblock and reports `end mismatch`.

Issue:
[MPEG-1 and MPEG-2 streams that end with their sequence end code get no
verdict](https://github.com/martinfrancois/seizurecheck/issues/99).

## What Changes

- Before FFmpeg reads a packet of an MPEG-1 or MPEG-2 video stream that ends in a sequence end
  code after a slice, the decoder holds it back and leaves the code out when the stream ends
  after it, or when a new sequence follows that repeats the last sequence header and sequence
  extensions set before the code, wherever they stood, starts with an I picture of a whole frame
  and has no B picture right after that frame.
- Every other such code refuses the file with a message that says why: anything but a sequence
  header after the code, other parameters, a new sequence that does not start with an I
  picture, a first I picture coded as fields, and a B picture right after that I picture.
  seizurecheck refuses these itself, as a code sent to FFmpeg can hide a missing last row (#106).
- In MPEG-1, zero stuffing before the code is left out only where the groups of pictures show
  that no picture is missing, as for any other stuffing.
- No interpretation is listed and no analysis version changes: the code is part of the syntax,
  and every file this affects got no verdict before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a requirement that a sequence end code after the last slice of a picture is no
  damage where the stream after it does not depend on the pictures before it.

## Impact

`crates/seizurecheck-decode/src/stuffing.rs`, the packet loop in `crates/seizurecheck-decode/src/ffi`,
eighteen new fixtures from `generate.sh`, ADR 0174 and the fixtures' README.
