# Design

## Where the rate comes from

`Syntax` in `crates/seizurecheck-decode/src/mpeg_video.rs` already reads the first sequence header of
an elementary stream from the decoder configuration FFmpeg hands on. `frame_rate` maps its
`frame_rate_code` to the eight rates of the standards, and the rounded rates a time code counts
in `stuffing.rs` now come from the same table. `Source::open` puts the rate in the stream's facts
when the container is FFmpeg's `mpegvideo` reader, before the clock is made, so the clock's stated
frame duration is the stream's own.

## Where the times come from

`Source::frame_duration_in_place_of_made_up_times` gives one period of the rate seizurecheck read, in
ticks of the stream, for an elementary stream whose first sequence header has no sequence
extension. `VideoFile::stored_time` then gives the clock no presentation time, no best-effort
time and that period as the frame's duration. The clock places the frame as it places any frame
without a stored time (ADR 0077): the first at 0, each next one after the duration of the one
before. The duration also gives the last frame its end. The period comes from the header
seizurecheck read, not from the clock's stated rate, because a recording cut out of a longer stream
can open with no header where FFmpeg looks, and then the clock has FFmpeg's 25 frames per second.

## What stays

MPEG-2 video carries `low_delay` in its sequence extension, so FFmpeg knows from the first packet
whether I and P pictures are shown late, and its times are one period apart. MPEG-1 video in AVI
keeps FFmpeg's times, because an AVI file's time base need not be one frame (issue 195).
