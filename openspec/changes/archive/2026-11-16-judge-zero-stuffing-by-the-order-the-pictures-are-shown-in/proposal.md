# Proposal

## Why

An encoder at a constant bit rate fills each picture up with zero bytes, which ISO/IEC 11172-2
and ISO/IEC 13818-2 allow before any start code. seizurecheck took such bytes for stuffing only in
an MPEG-1 stream, and only where the next group's time code counted the pictures of the group
they are in. Every MPEG-2 stream with stuffing got no verdict, and so did every MPEG-1 stream at
a constant bit rate, whose last group has stuffing that no later group counts. Of 21 files
FFmpeg's encoders wrote at a constant bit rate from moving content, 3 got a verdict.

Issue:
[Constant-bit-rate MPEG-2 with zero stuffing gets no
verdict](https://github.com/martinfrancois/seizurecheck/issues/98).

## What Changes

- 4 or more zero bytes after the last slice of an MPEG-1 or MPEG-2 picture count as stuffing
  when the pictures shown around them are numbered without a gap: each temporal reference, in
  the order a decoder shows the pictures, follows the one before, or is 0 after a group header.
- At the end of a group the next group's time code must count the group's pictures. Where the
  time code cannot be counted, the next group must show its I picture first. A bare group header
  after the zero bytes proves nothing, as before.
- At the end of the stream and at a sequence end code the pictures' numbers decide.
- The zero bytes stay in the packet. FFmpeg's MPEG-1 and MPEG-2 decoder runs without the error
  detection `bitstream` and with `compliant`. seizurecheck itself refuses a slice or user data
  with a set bit after 23 or more zero bits in a row, which FFmpeg does not read.
- 4 or more zero bytes after a header, an extension or user data are outside the set, with a
  message that names the element. Fewer than 4 zero bytes are stuffing anywhere; the limit was
  3 after a slice.
- Between two slices of a picture, as many zero bytes as the headers of a picture take are
  outside the set: 17 in MPEG-2 and 8 in MPEG-1. Zeros from the middle of one picture to the
  middle of the next decode as one picture with no error.
- The interpretation `zero-stuffing-left-out` becomes `zero-bytes-read-as-stuffing`, and
  `LeftOutStuffing` of the public notes becomes `ZeroStuffing`.
- **BREAKING** for files, not for the interface: a stream with 4 or more zero bytes after a
  header or an extension and none after a slice had a verdict and gets none now.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: zero bytes after the last slice of an MPEG picture are judged by the order the
  pictures are shown in, in MPEG-1 and MPEG-2; the bits after the last macroblock and zero
  bytes after a header have their own requirements.
- `command-line`: the interpretation says that the zero bytes were read as stuffing.

## Impact

`crates/seizurecheck-decode/src/stuffing.rs`, `mpeg_video.rs`, `ffi/mod.rs`, `info.rs`;
`crates/seizurecheck-cli/src/decoder.rs`; the decoder's fixtures and their tests; the release
profile of `seizurecheck-decode` in `Cargo.toml`; ADR 0183, a sentence each in ADR 0172, ADR 0174 and
ADR 0186.
