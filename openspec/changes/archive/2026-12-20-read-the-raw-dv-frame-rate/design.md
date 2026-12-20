## Approach

`stream_facts` in `crates/seizurecheck-decode/src/ffi/mod.rs` picks the stated rate by reader. For
the raw DV reader it takes FFmpeg's `r_frame_rate` as both the stated rate and the grid of the
frame slots, as it already does for the grid of every reader without a rate of its own.

FFmpeg's raw DV reader sets the stream's time base to 1/60,000 s for both DV systems and sets
`avg_frame_rate` to its inverse (`dv_extract_video_info` in `libavformat/dv.c`, with
`DV_TIMESCALE_VIDEO` in `libavcodec/dv.h`). Each packet lasts one frame of the system, 2,400 ticks
at 25 frames per second and 2,002 at 30,000/1,001, and `avformat_find_stream_info` gives
`r_frame_rate` from that.

## What the rate changes

- The memory estimate of the command, which adds memory for each frame per second above 60.
- The parallel analysis reserve, which takes the same estimate.
- The expected frame count of a time range, which drives the progress display.
- The frame duration of the decoder's clock, which goes from 1 tick to 2,400 or 2,002. A raw DV
  file stores a time on every frame and never repeats one, so no frame time changes.
