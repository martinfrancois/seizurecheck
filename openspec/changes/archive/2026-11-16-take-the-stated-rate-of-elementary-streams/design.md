# Design

## Approach

- `stream_facts` takes, for FFmpeg's readers `h264` and `hevc`, the rate in
  `AVCodecParameters::framerate`, which FFmpeg's decoder set from the timing information while
  FFmpeg opened the file. FFmpeg's parser times the frames by the same rate. It is both the frame
  rate and the grid of the frame slots, in place of `avg_frame_rate` and `r_frame_rate`.
- `StreamFacts::timed_by_the_frame_rate` marks those two readers. `clock_of` refuses such a stream
  without a rate with `DecodeError::NoFrameRate`.
- For FFmpeg's reader `m4v`, `mpeg4::fixed_frame_rate` reads the first video object layer header
  of the stream's configuration as `decode_vol_header` does, up to `fixed_vop_time_increment`.
  Without `fixed_vop_rate` the stream has no rate, and the grid of the frame slots stays
  `r_frame_rate`.

## Why not FFmpeg's rate for MPEG-4 Part 2

Without a fixed rate, FFmpeg's decoder takes the time resolution as the rate, which counts ticks.
ADR 0208 has the trial.
