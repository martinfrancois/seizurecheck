## Approach

`stream_facts` in `crates/seizurecheck-decode/src/ffi/mod.rs` reads the rate the codec parameters
state next to FFmpeg's average rate. `approximated_codec_rate` returns the codec's rate when the
container's reader is known to state an approximation of it:

- Matroska stores the duration of one frame in whole nanoseconds, which FFmpeg's writer cuts off
  (`mkv_write_default_duration` in `libavformat/matroskaenc.c`). The reader states one second over
  that duration as a fraction with no term above 30,000 (`mkv_parse_video` in
  `libavformat/matroskadec.c`). The decoder computes the duration of one frame at the codec's rate,
  cut off and rounded up, reduces each with FFmpeg's `av_reduce` and the same limit, and takes the
  codec's rate when one of them is the stated rate.
- MXF states an edit rate, which FFmpeg's reader makes the stream's time base. For H.264 it sets
  no average, and `avformat_find_stream_info` rounds its guess to a common rate within 1%
  (`get_std_framerate` in `libavformat/demux.c`). The decoder takes the codec's rate when it is the
  edit rate and the stated rate is not twice the edit rate, which FFmpeg states for a track of one
  field per edit unit.

The codec's rate then serves both as the stated rate and as the grid of the frame slots.

## Fixtures

`crates/seizurecheck-decode/tests/fixtures/generate.sh` writes 16 clips of 64 by 36 pixels at 100,
120,000/1,001 and 120 frames per second: H.264 and HEVC in MP4 and Matroska, ProRes 422 Proxy in
MOV, and H.264 in MXF at 120,000/1,001 only, since each frame takes about 1 KB there. Each clip
holds two bursts of seven full-frame changes between black and white. The first burst spreads
them over more than a second and the second within one, so every rule set fails at the seventh
change of the second burst.
