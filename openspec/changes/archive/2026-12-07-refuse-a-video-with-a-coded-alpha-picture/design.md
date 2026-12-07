## Context

FFmpeg's Matroska reader hands a block addition on as packet side data of the type "Matroska
block additional", with the addition's number in the first eight bytes
(`matroska_parse_block_additional` in `libavformat/matroskadec.c`). Its VP8 and VP9 decoders
ignore that side data. FFmpeg's wrapper of libvpx, which the built-in FFmpeg does not have,
decodes the bytes of addition 1 with a second decoder and returns the luma as the alpha plane.

## Goals / Non-Goals

**Goals:** no verdict on the opaque pictures of a video that stores transparency, with a reason
that names the transparency, in a change of a few lines.

**Non-Goals:** decoding the second picture
([issue 492](https://github.com/martinfrancois/seizurecheck/issues/492)). Other block additions.
HEVC with an alpha layer, which FFmpeg's decoder returns with its alpha plane.

## Decisions

- `Source::hold_next` checks every packet of the chosen video stream, after the checks for a
  corrupt and an empty packet, and ends with the error for something seizurecheck does not read.
  The check uses `Packet::side_data` of `ffmpeg-next`, so it adds no unsafe code.
- The check counts the addition only for VP8 and VP9, the codecs that make it an alpha picture,
  and does not look at the track's `AlphaMode`. ADR 0331 says why.

## Risks / Trade-offs

A transparent WebM gets no verdict until issue 492 is done. The message says what the file has,
so its author can check a copy with the transparency flattened onto the page colour.
