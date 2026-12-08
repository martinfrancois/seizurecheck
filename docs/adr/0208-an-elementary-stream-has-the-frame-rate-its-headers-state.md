---
status: accepted
date: 2026-11-16
decision-makers: ["orchestrating and implementing coding agents, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An elementary stream has the frame rate its headers state

Narrowed by [ADR 0216](0216-every-header-of-an-elementary-stream-states-its-frame-rate.md): AV1
in the low overhead bitstream format is treated as H.264 and HEVC are here, and a stream with a
header that states no frame rate gets no verdict, also where an earlier or a later one states one.

## Context and Problem Statement

An H.264, HEVC or MPEG-4 Part 2 elementary stream has no container around it. FFmpeg's readers
of such streams set the stream's average frame rate to their `framerate` option, 25 by default
(`ff_raw_video_read_header` in `libavformat/rawdec.c` at FFmpeg 9.0.2), and
`VideoInfo::frame_rate` came from that average
([issue 196](https://github.com/martinfrancois/seizurecheck/issues/196)). The frame times were right
where the stream states its rate: FFmpeg's parser times an H.264 or HEVC frame by the rate the
parameter sets state, and an MPEG-4 Part 2 picture states its own time. The clock of seizurecheck
uses the stated rate for a frame without any time and to place a frame whose time repeats or
steps back ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md),
[ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md)),
so in such a stream it worked with a frame of 40 ms instead of 1/30 or 1/50 s.

A trial with FFmpeg 8.1.3, x264, x265, Xvid and FFmpeg's MPEG-4 encoder wrote each codec at 30
and at 50 frames per second:

| Stream | What its headers state | Rate FFmpeg's decoder reads | Frame times |
| --- | --- | --- | --- |
| H.264 from x264 | the timing information of the sequence parameter set | 30 and 50 | 1/30 and 1/50 s apart |
| HEVC from x265 | the timing information of the parameter sets | 30 and 50 | 1/30 and 1/50 s apart |
| HEVC from x265 with `vui-timing-info=0` | no rate | none | 1/25 s apart, made up |
| MPEG-4 Part 2 from FFmpeg's encoder | `vop_time_increment_resolution` 30 or 50, no fixed rate | 30 and 50 | each picture's own time |
| MPEG-4 Part 2 from FFmpeg's encoder at 30,000/1,001 | `vop_time_increment_resolution` 30,000, no fixed rate | 30,000 | 1,001/30,000 s apart, each picture's own time |
| MPEG-4 Part 2 from Xvid at 30,000/1,001 | resolution 30,000 and `fixed_vop_time_increment` 1001 | 30,000/1,001 | 1,001/30,000 s apart |

FFmpeg's `r_frame_rate` of the H.264 streams was 60 and 100: FFmpeg doubles the rate for a codec
whose frames can be fields. For an MPEG-4 Part 2 stream without a fixed rate, FFmpeg's decoder
takes the time resolution as the rate, which counts ticks and not frames.

Which frame rate should seizurecheck take for an elementary stream, and what should it do with one
whose headers state none?

## Decision Drivers

* A frame time seizurecheck uses must be one the file gives, not one a reader makes up
  ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)).
* A stream timed at a lower rate than its own spreads its flashes apart, the side where a pass
  can be wrong.
* seizurecheck has no option to give a frame rate, and adding one is a choice for martinfrancois.
* The rate the clock uses should be the one FFmpeg timed the frames by, so that the two agree.

## Considered Options

* Take the rate the headers state, and give an H.264 or HEVC stream without one no verdict
* Keep FFmpeg's rate of 25
* Take FFmpeg's `r_frame_rate`
* Take the time resolution of MPEG-4 Part 2 as its rate
* Add an option that gives the frame rate

## Decision Outcome

Chosen option: "Take the rate the headers state, and give an H.264 or HEVC stream without one no
verdict", because it is the rate FFmpeg times the frames by, and a stream without one would get
times FFmpeg made up.

* For FFmpeg's readers `h264` and `hevc`, the frame rate and the grid of the frame slots
  ([ADR 0206](0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md)) are the rate
  FFmpeg's decoder read from the timing information while FFmpeg opened the file
  (`AVCodecParameters::framerate`). FFmpeg's parser times each frame by the rate of the
  parameter set the frame uses, so the two agree while the parameter sets state one rate. Where
  they state several, the frame times follow each, and the stated rate is that of the last
  parameter set FFmpeg's decoder read while FFmpeg opened the file. A frame timed while no
  parameter set has stated a rate is 1/25 s after the one before
  ([issue 206](https://github.com/martinfrancois/seizurecheck/issues/206)).
* H.264 timing information states a tick, and FFmpeg takes half the tick rate as the frame rate
  whatever `fixed_frame_rate_flag` says (`h264_slice.c`). A stream whose frames last more than
  two ticks gets frame times closer together than a player shows, as it did before.
* An H.264 or HEVC elementary stream whose headers state no rate gets no verdict. The message
  says to put the stream in a container that stores the times, at the rate it was made at, and
  gives `mkvmerge -o checked.mkv --default-duration 0:30fps <stream>` as an example. In the trial,
  `mkvmerge` 99.0 wrapped the HEVC stream without a rate at 50 frames per second, and seizurecheck read
  its frames 20 ms apart. FFmpeg's own stream copy failed for Matroska on both streams tried,
  which have B frames, and for MP4 gave frame times that were not one frame apart or that
  seizurecheck refused.
* For FFmpeg's reader `m4v`, seizurecheck reads the first video object layer header of the stream's
  configuration. With `fixed_vop_rate` set, the rate is `vop_time_increment_resolution` over
  `fixed_vop_time_increment`, and the grid of the frame slots is that rate. Without it the stream
  states no rate: `VideoInfo::frame_rate` is `None`, and the grid stays FFmpeg's `r_frame_rate`.
  Each picture states its time, so the stream is analysed.
* Other containers and FFmpeg's other readers of elementary streams keep the rates FFmpeg gives.
  The MPEG-1 and MPEG-2 reader takes the rate of the stream's first sequence header
  ([ADR 0203](0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md)),
  and AV1 in the low overhead
  bitstream format, whose frame times FFmpeg makes up at 25 frames per second, of
  [issue 204](https://github.com/martinfrancois/seizurecheck/issues/204).

### Consequences

* Good, because the clock places a repeated or stepped back time one frame of the stream's own
  rate later, and a frame without any time follows by that rate.
* Neutral, because the frame slots of an H.264 elementary stream lie on the grid of its frame
  rate, not of twice that rate. FFmpeg times each frame of such a stream from the frame before,
  so a lost frame leaves no empty slot. A picture the stream shows twice (`pic_struct` frame
  doubling) now gets the note of
  [ADR 0206](0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md), which names that
  cause.
* Good, because a stream whose frame times FFmpeg would make up gets no verdict instead of one at
  times a player need not show.
* Bad, because an H.264 or HEVC elementary stream without timing information, which some
  encoders and cameras write, needs a second tool before seizurecheck checks it.
* Bad, because a stream whose first parameter sets state no rate and a later one does is
  analysed, and FFmpeg times its frames before that parameter set 1/25 s apart
  ([issue 206](https://github.com/martinfrancois/seizurecheck/issues/206)).
* Neutral, because an MPEG-4 Part 2 stream without a fixed rate has no rate in `VideoInfo`: a
  repeated time in it ends the decoding, as in any file that states no rate.

### Confirmation

`an_elementary_stream_states_the_frame_rate_its_headers_give`,
`an_elementary_stream_at_30_frames_per_second_has_frames_one_thirtieth_of_a_second_apart` and
`an_elementary_stream_that_states_no_frame_rate_is_refused` in
`crates/seizurecheck-decode/tests/decode/times.rs` read the fixtures `h264-at-30.h264`,
`hevc-at-50.hevc`, `mpeg4-at-30000-over-1001.m4v`, `mpeg4-bare.m4v` and
`hevc-without-a-frame-rate.hevc`. `crates/seizurecheck-decode/src/mpeg4.rs` has unit tests of the
video object layer header: with and without a fixed rate, with the optional fields, a studio
profile and a resolution of zero.

## Pros and Cons of the Options

### Take the rate the headers state, and give an H.264 or HEVC stream without one no verdict

seizurecheck takes the rate FFmpeg's decoder read from the H.264 or HEVC timing information, reads
the fixed rate of an MPEG-4 Part 2 video object layer itself, and refuses an H.264 or HEVC stream
that states no rate.

* Good, because the rate is the one the frame times come from.
* Good, because no frame time is made up.
* Bad, because a stream without timing information must be wrapped first.

### Keep FFmpeg's rate of 25

`VideoInfo::frame_rate` stays the average rate FFmpeg's reader sets.

* Good, because nothing changes.
* Bad, because the clock works with the wrong frame duration in any stream not made at 25.
* Bad, because a stream without timing information is analysed at times FFmpeg made up.

### Take FFmpeg's `r_frame_rate`

The frame rate would be the rate FFmpeg works out for the grid of the frame times.

* Good, because FFmpeg gives it for every stream.
* Bad, because it is twice the frame rate for H.264, and 1,200,000 for an HEVC stream without
  timing information, one per tick of FFmpeg's time base.
* Neutral, because for an MPEG-4 Part 2 stream without a fixed rate it is FFmpeg's guess from the
  first picture times, 30,000/1,001 in the trial, and the time resolution where the guess fails.
  The grid of the frame slots keeps it there: the note needs most steps to be one frame of the
  grid, so a wrong guess gives no note. The clock has no such check, so `VideoInfo::frame_rate`
  does not take it.

### Take the time resolution of MPEG-4 Part 2 as its rate

The rate of an MPEG-4 Part 2 stream without a fixed rate would be `vop_time_increment_resolution`
over 1, as FFmpeg's decoder takes it.

* Good, because FFmpeg reads it already.
* Bad, because it counts ticks: 30,000 for a stream of 30,000/1,001 frames per second, so a frame
  duration of the clock would be 1/30,000 s.

### Add an option that gives the frame rate

A command line option would give the rate of a stream that states none.

* Good, because a stream without timing information could be checked directly.
* Bad, because the frame times would then rest on what the user types rather than on the file.
* Bad, because it is a new part of the command line, which needs martinfrancois's decision and a
  record of its own.

## More Information

The trial streams and the scripts that made them were scratch files and are not in the
repository. The fixtures above come from `crates/seizurecheck-decode/tests/fixtures/generate.sh`.
