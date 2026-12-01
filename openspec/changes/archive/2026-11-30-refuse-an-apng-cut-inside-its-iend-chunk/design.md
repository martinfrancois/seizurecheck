## Context

`apng::chunks` reads the chunks of a PNG and ended at the 8 bytes of length and type of the
`IEND` chunk. FFmpeg's APNG demuxer stops there too, so a cut inside the rest of the chunk shows
neither in FFmpeg's reading nor in this check.

## Goals / Non-Goals

**Goals:** count an `IEND` chunk only when the file holds all of it, and only when it states no
data, as the PNG specification requires (Third Edition, W3C Recommendation of 24 June 2025,
section 11.2.4). A chunk named `IEND` that states data has a damaged length or type, for example
a data chunk whose type was damaged: after the first `fcTL` chunk FFmpeg stops at it and does
not read its data, and before it FFmpeg copies the chunk into the header it decodes first.

**Non-Goals:** checking the CRC of other chunks.

## Decisions

- At a chunk named `IEND`, the reader counts the mark when the chunk states no data and the 4
  bytes after its type are the CRC of an `IEND` chunk, `AE 42 60 82`, the same in every PNG file.
  Otherwise the file does not reach its mark. A chunk whose type alone was damaged into `IEND`
  keeps the CRC of its old type, so it does not count, and after the first `fcTL` chunk FFmpeg
  stops at it before the frames after it.

## Risks / Trade-offs

A writer that leaves out the CRC of the last chunk, or writes another, would have its files
refused. FFmpeg's writer writes it; the survey of ADR 0304 looked for the mark, not for its CRC.
