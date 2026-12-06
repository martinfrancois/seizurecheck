## Context

`av_probe_input_buffer2` in FFmpeg 9.0.2 reads 2,048 bytes first and settles on a reader as soon
as one scores above 25. `png_probe` in `libavformat/img2dec.c` gives `png_pipe` 99 for the PNG signature alone.
`apng_probe` gives `apng` 100, but only when every chunk before the first `IDAT` fits the bytes it
was given, and 0 otherwise. A larger probe size changes nothing, since `png_pipe` already scores
99 on the first 2,048 bytes.

## Goals / Non-Goals

**Goals:** read an animated PNG as FFmpeg's APNG reader reads it, whatever the length of its
chunks before the first frame.

**Non-Goals:** other choices of FFmpeg's probe; a separate default image that is not part of the
animation ([issue 333](https://github.com/martinfrancois/seizurecheck/issues/333)).

## Decisions

- `apng::is_animated` runs the test of `apng_probe` over the whole file: the signature, an `IHDR`
  chunk of 13 bytes with a size FFmpeg takes, an `acTL` chunk of 8 bytes after it that states at
  least one frame (or, as in `apng_probe`, a second such `IHDR` chunk), and every chunk whole up
  to the first `IDAT` chunk. It reads only a regular file, so no byte of a pipe is lost.
- `open_input` passes FFmpeg's `apng` reader to `avformat_open_input` for a file that passes, and
  no reader otherwise, so FFmpeg's own choice stands for every other file. The list of containers
  still applies.

## Risks / Trade-offs

Every regular file opened is read once more, a PNG file up to its first `IDAT` chunk, passing
over the data of the chunks before it, and any other file only to its eighth byte. A file that passes and is damaged gets the errors of the APNG reader and of
ADR 0304 where it got a still picture before.
[ADR 0313](../../../../docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md)
has the measurements.
