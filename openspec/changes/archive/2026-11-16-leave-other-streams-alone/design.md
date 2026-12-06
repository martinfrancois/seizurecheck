# Design

## Context

`avformat_find_stream_info` in FFmpeg's `libavformat/demux.c` opens a decoder context of its own
for every stream and decodes packets of each until it knows what the container does not state
(`try_decode_frame`). These contexts have no `opaque` pointer, so seizurecheck's log callback could
not tell them apart and counted their errors as damage of the file. See proposal.md.

## Goals / Non-Goals

- Goal: an error of an audio or a subtitle stream does not refuse the video.
- Goal: no message about the pictures is dropped, and FFmpeg finds the same facts about the
  video as before.
- Non-goal: telling the user that an audio or a subtitle stream is damaged. A verdict judges the
  pictures.

## Decisions

- The log callback drops a message when its context is a decoder context that seizurecheck did not
  open and whose `codec_type` is audio, subtitle or attachment. Such a context decodes one
  stream, and its parser logs through it too. One list, `NEVER_VIDEO` in `ffi/log.rs`, names
  the three kinds.
- Data streams stay with the file: FFmpeg's transport stream reader finds out by the content of
  some data streams that they hold video.
- After the pick, every other stream is marked `AVDISCARD_ALL`. `hold_next` marks a stream the
  container adds later at its first packet.
- Marking the audio, subtitle and attached streams before `avformat_find_stream_info` was built
  and measured on 223 files with audio, subtitles or data. It changed the frame rate, the frame
  times or the outcome of 8, so the file opens as before. ADR 0191 lists them.

## Risks / Trade-offs

- [FFmpeg still decodes the start of every audio stream while it looks at the file] → the
  alternatives change what it finds out about the video.
- [An error of a second video stream while FFmpeg looks at the file refuses it] → FFmpeg's
  decoder contexts do not say which stream they decode.
