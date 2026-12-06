## Context

ADR 0304 refuses a GIF whose blocks run to the end of the file without the trailer. The blocks
were read only from a file that starts with a GIF signature. FFmpeg 9.0.2's GIF reader instead
looks for the first signature in the file (`resync` in `libavformat/gifdec.c`), and its probe
passes over ID3v2 tags, so FFmpeg plays a GIF behind a tag, and behind other bytes under a
`.gif` name, to the same frames.

## Goals / Non-Goals

**Goals:** refuse a cut GIF that FFmpeg reads after other bytes, as one without them is refused.

**Non-Goals:** the times and the play count of such a file, which Chromium does not show
([issue 347](https://github.com/martinfrancois/seizurecheck/issues/347)); the other image formats,
whose FFmpeg readers refuse a file with bytes before its signature.

## Decisions

- `plays::gif_statement` reads the file up to the end of the first `GIF87a` or `GIF89a` and reads
  the blocks from that signature with the reader it used before. FFmpeg searches the same way, so
  the check reads the bytes FFmpeg decodes, whether a tag, other bytes, or nothing stand before
  them.
- `plays::of_gif`, which reads the delays and the play count, still reads only a file that starts
  with its signature, so nothing but the trailer check changes.

## Risks / Trade-offs

A file without any signature is read to its end once more. FFmpeg does not open such a file as
GIF, so the GIF check does not run on it. A file whose bytes before the GIF hold a signature is
checked from there, where FFmpeg reads its frames from too.
[ADR 0312](../../../../docs/adr/0312-a-gif-behind-other-bytes-is-checked-for-its-trailer-from-its-signature.md)
has the measurements.
