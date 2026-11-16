# Design

## Context

FFmpeg 9.0.2's MP4 and Matroska demuxers put a container's crop into the stream's side data
`AV_PKT_DATA_FRAME_CROPPING`; libavcodec does not apply it. Players differ: see ADR 0204.

## Goals / Non-Goals

- Goal: no verdict rests on a picture that a common player does not show, and the crop is
  reported.
- Non-goal: applying the crop. ADR 0204 lists the measurements that show neither picture gives
  the stricter verdict for every file.
- Non-goal: the crop a codec states, which FFmpeg applies (ADR 0081, issue 199).

## Decisions

- `ffi::container_crop` reads the four little-endian numbers of the side data through the same
  helper that reads the display matrix, and `VideoInfo::container_crop` carries them as a
  `Crop`.
- The command checks `VideoInfo::container_crop` right after it opens the file, before any
  analysis, and gives no verdict with a message that names the crop. The decoder itself refuses
  nothing for it, so a caller of the library can read the crop and decide.

## Risks / Trade-offs

- A file with a crop gets no verdict at all. A copy written by the ffmpeg program, which crops by
  default, can be checked.
