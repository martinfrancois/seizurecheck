# Proposal

## Why

A capture of a broadcast starts and stops where the recorder did. Its MPEG-1 or MPEG-2 video
starts inside a picture or with pictures that predict from ones before the cut, and stops inside
its last picture. seizurecheck refused every such file. Of the 23 files with MPEG-2 video in
FFmpeg's test suite, 5 had a verdict.

Issue:
[MPEG recordings cut out of a longer stream get no
verdict](https://github.com/martinfrancois/seizurecheck/issues/133).

## What Changes

- A stream whose first packet starts inside a sequence is read from its first packet that holds
  a sequence header. The packets before it are left out and counted. A file whose first
  sequence header cannot start the stream stays refused, and so does one with a sequence
  extension or a sequence display extension before that header.
- A first packet without a sequence header is read with the decoder configuration only when
  the container stores one. FFmpeg takes the configuration of any other stream from a later
  packet, whose quantiser matrices may differ.
- The last packet of an MPEG-2 stream is left out when its picture has no slice for its last
  macroblock row and no sequence end code follows. The same picture inside a stream, or before
  a sequence end code, stays damage.
- The zero bytes of the last packet of a stream end the stream whatever the pictures left show.
  They count as stuffing only when the pictures' numbers follow. Zero bytes before a last
  picture that is left out are decided by the headers of that picture first.
- The B pictures that FFmpeg leaves out at the start of a stream in an open group are counted.
- Errors that only FFmpeg's own video decoders log while a file opens do not end the decoding
  when the stream starts inside a sequence.
- Three interpretations name what was left out: `start-of-a-cut-recording-left-out`,
  `b-pictures-before-the-first-i-picture-left-out` and `cut-last-picture-left-out`.
- Not changed: a cut inside the slice of the last row, inside the headers of the last picture,
  or inside an MPEG-1 picture, and a transport stream that stops inside a packet which states
  its length.
  [An MPEG recording that stops inside the last slice or the headers of a picture gets no
  verdict](https://github.com/martinfrancois/seizurecheck/issues/175) is about them.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: an MPEG recording cut out of a longer stream is decoded between its cuts; zero
  bytes in the last packet end the stream; the B pictures left out at the start are counted.
- `command-line`: three interpretations name what was left out.

## Impact

`crates/seizurecheck-decode/src/stuffing.rs`, `mpeg_video.rs`, `ffi/mod.rs`, `ffi/log.rs`, `info.rs`,
`video_file.rs`; `crates/seizurecheck-cli/src/decoder.rs`; the decoder's fixtures and their tests;
`docs/what-a-pass-does-not-cover.md`; ADR 0198, a sentence each in ADR 0080, ADR 0183 and
ADR 0186.
