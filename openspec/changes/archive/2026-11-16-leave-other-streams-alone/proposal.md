# Proposal

## Why

seizurecheck refuses a video as damaged when FFmpeg logs an error about its audio, although seizurecheck
analyses the pictures alone. While a file opens, FFmpeg decodes the first packets of every
stream to learn what the container does not state. A recording cut out of a longer stream
usually starts its audio inside an audio frame, the MPEG audio decoder logs "Header missing" at
error level, and ADR 0080 ends the decoding at any such message.

Issue: [An audio track that starts inside a frame refuses the whole
video](https://github.com/martinfrancois/seizurecheck/issues/134).

## What Changes

- A message from one of FFmpeg's own decoders for an audio, a subtitle or an attached stream no
  longer ends the decoding. Every other message does, as before: those of the video decoders,
  of the demuxer, and any that names no stream.
- Once the video stream is picked, the decoder tells FFmpeg to leave out the packets of every
  other stream, also of a stream the container adds later.
- FFmpeg looks at the file as before. Leaving the other streams out before it looks changed the
  frame rate or frame times it found for some files, so it was dropped.
- No analysis version changes: every file this affects got no verdict before, and the frames,
  times and verdicts of every other file stay the same.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: an error about a stream that is never the video is no damage, and the decoder reads
  only the stream it decodes once it is picked.

## Impact

`crates/seizurecheck-decode/src/ffi/log.rs` (where a message goes),
`crates/seizurecheck-decode/src/ffi/mod.rs` (the streams left out), three new fixtures from
`generate.sh`, ADR 0191, which narrows ADR 0080, and the fixtures' README.
