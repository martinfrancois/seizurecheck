## Context

The report gives `video.frame_rate`, the rate on whose grid every frame sits (ADR 0430), so a
frame number and a timecode follow from a time without probing the file again. FFmpeg hands out
the start timecode as a tag: of the video stream or of a timecode track in MOV, of the file in
MXF, and of the first decoded frame for MPEG-2 video with a group of pictures header.

## Goals / Non-goals

Give the frame and the timecode of each time in the JSON, the HTML report and the summary, and
take timecodes and frames in `--from` and `--to`. The offset of the first frame from the start
of the file, which martinfrancois's second comment on the issue also asks for, is not part of this
change: ADR 0437 says why.

## Decisions

- The frame of a time is its slot on the grid of `video.frame_rate` from the first frame: the
  slot of the frame shown at the time, a quarter of a frame allowed for a rounded stored time,
  so that a field names its frame. ADR 0437.
- `--from` and `--to` given as a frame number or a timecode take in the times the report gives
  those frames, from a quarter of a frame before the first slot to just before three quarters
  after the last, where the next frame's times begin.
- The start timecode comes from the container, else from the first frame of the stream.
- A timecode counts at a whole rate, or at 24, 30 or 60 for the rates slowed by 1000/1001, with
  drop frame only at 29.97 and 59.94; otherwise no time has a timecode.
- `--from` and `--to` resolve a timecode or a frame number with the rate the file states once
  the file is open, and give no verdict when the frames then do not keep that rate.

## Risks / Trade-offs

A frame number after a lost frame differs from a count of decoded frames. A timecode in VITC or
in H.264 picture timing is not read. The fixtures were encoded with FFmpeg 8.1.2, where
`generate.sh` pins 8.1.4; the weekly regeneration compares their bytes.
