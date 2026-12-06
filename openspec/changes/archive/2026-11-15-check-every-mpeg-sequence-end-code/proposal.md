# Proposal

## Why

seizurecheck checks a sequence end code `00 00 01 B7` only where it ends a packet right after the last
slice of a picture. FFmpeg reads past a code anywhere else: after user data or a
`sequence_error_code`, at the start of a packet or alone in one, as a Matroska file can store it.
It then reads the next sequence header as a repeat of the sequence before and keeps settings the
new sequence does not set again, as it does for a sequence header that changes its values without
any code. An MPEG-1 sequence of flashing frames after an MPEG-2 sequence that uses other coding of
coefficients decodes white, and the file got exit 0.

Issue:
[MPEG video gets a verdict when FFmpeg reads past a sequence end code seizurecheck never
checks](https://github.com/martinfrancois/seizurecheck/issues/112).

## What Changes

- The decoder finds every sequence end code in an MPEG-1 or MPEG-2 video packet. It refuses the
  file when a code has bytes after it in its packet, and when a packet ends in a code that does
  not come right after a slice and another packet follows. At the end of the stream such a packet
  goes to FFmpeg whole, as before.
- It compares every sequence header with the stream's first: the same values but the quantiser
  matrices, a sequence extension right after it exactly when the first has one, and the same
  sequence, display and scalable extensions wherever they stand. Anything else refuses the file.
- It refuses a packet after the first that does not start with a start code or holds a slice or
  a picture's extension before its first picture header, and a packet that ends right after a
  sequence header or in a start code prefix: FFmpeg reads each packet of a Matroska, MP4 or AVI
  file on its own, misses a start code cut between two, and drops the slices of a packet whose
  picture header is in the packet before.
- It reads the decoder configuration the container stores as the stream's first sequence, as
  FFmpeg does, and refuses one that holds more than sequence headers, their extensions, group
  headers and user data.
- It refuses a packet with more than one frame, of which FFmpeg may drop all but the first with
  no more than a warning, and user data with the mark of the TMPGEnc encoder, which turns on a
  workaround in FFmpeg for every picture after it.
- Zero bytes before a start code are stuffing, not part of the header or extension before them.
- Each refusal names its reason. No interpretation is listed and no analysis version moves; ADR
  0032 does not say whether a file that loses its verdict counts, and ADR 0185 says so.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a requirement that a sequence end code FFmpeg reads past, and a sequence header
  that changes its values, refuse the file where the stream goes on.

## Impact

`crates/seizurecheck-decode/src/stuffing.rs`, the decoder's fixtures and their tests, ADR 0185, and a
sentence in ADR 0174.
