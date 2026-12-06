---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An MPEG-1 elementary stream shows each frame one frame period after the one before

Narrowed by
[ADR 0213](0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md):
MPEG-1 video in an AVI file no longer keeps FFmpeg's times. Each frame is shown one period of
the sequence header's rate after the one before, and a file whose decoding times step by another
length, or whose index lists other chunks than it stores, is not read.

## Context and Problem Statement

An MPEG-1 or MPEG-2 elementary stream stores no frame times. FFmpeg makes them up while it reads
the packets, in `compute_pkt_fields` of `libavformat/demux.c`, and seizurecheck took each frame's time
as FFmpeg gave it ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)).
For MPEG-1 video those times hold one frame for two frame periods or more
([issue 189, an MPEG-1 elementary stream gets one frame period too many near its
start](https://github.com/martinfrancois/seizurecheck/issues/189)):

| Stream, at 25 frames per second | FFmpeg's times of the first frames, in frame periods |
| --- | --- |
| MPEG-1 with B pictures | 0, 2, 3, 4 |
| MPEG-1 without B pictures | 0, 1, 2, 3, 5, 6 |
| MPEG-1 that starts with an open group | 0, 3, 4, 5 |
| MPEG-2 with or without B pictures, MPEG-1 in a program stream | one period apart |

FFmpeg times an I or P picture one picture later than its decoding time only once it knows that
the stream has B pictures (`has_b_frames`). An MPEG-2 sequence extension says so before the first
packet (`low_delay`, read in `libavcodec/mpegvideo_parser.c` line 164 of FFmpeg 9.0.2). MPEG-1 has
no such field: FFmpeg sets `has_b_frames` when its parser meets the first B picture
(`libavformat/demux.c` line 1025) or when its decoder has run on the first frames
(`libavcodec/mpeg12dec.c` line 943). The packets it timed before that keep a presentation time
equal to their decoding time, and the next I or P picture comes one period late.

FFmpeg's reader of elementary streams also states 25 frames per second for every stream
(`libavformat/rawdec.c` line 88, its `framerate` option), and the clock took that rate. An MPEG-1
stream with B pictures at any other rate was refused after its second or third frame: its made-up
time stepped back, and the slot of
[ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md), one
frame at 25 frames per second, did not hold it.

ffplay 8.1.3 and mpv 0.41.0 show FFmpeg's made-up times. mpv warns that FFmpeg marks the format as
having no timestamps and will likely make up broken ones. An MPEG-1 decoder shows each picture for
one picture period, at the rate of the sequence header (`picture_rate`, clause 2.4.3.2 of
ISO/IEC 11172-2, the MPEG-1 video standard, numbered as in its Draft International Standard).

Which times does the decoder give the frames of an MPEG-1 elementary stream?

## Decision Drivers

* The analysis must never see less flashing than a player shows
  ([ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md)).
* seizurecheck reads the headers of every MPEG picture itself
  ([ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md)), so it
  knows the stream's rate and which version of the standard it is before it yields the first
  frame.
* A frame time is exact integer arithmetic
  ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)).
* A frame whose time seizurecheck works out itself is counted, and the report says how many
  ([ADR 0111](0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md)).
* Every pinned fixture and the real footage keep their frames.

## Considered Options

* Each frame one frame period after the one before, at the rate of the sequence header
* FFmpeg's times, as ffplay and mpv show them
* FFmpeg's times without the extra period, where seizurecheck finds it

## Decision Outcome

Chosen option: "Each frame one frame period after the one before, at the rate of the sequence
header", because it is how the stream is meant to be shown, it needs nothing FFmpeg does not
state, and in any span of frames it holds every transition FFmpeg's times hold.

* An MPEG-1 or MPEG-2 elementary stream states the frame rate of its first sequence header, from
  `frame_rate_code`, in place of FFmpeg's 25. Each of the eight rates is a whole number of
  FFmpeg's ticks of 1/1,200,000 s. A recording cut out of a longer stream can have no sequence
  header in the part FFmpeg reads when it opens the stream; it then keeps FFmpeg's 25 as its
  stated rate.
* The frames of an MPEG-1 elementary stream, one whose first sequence header has no sequence
  extension, get no stored time. The clock places the first at 0 and each next one period of
  the rate of that sequence header after the one before, as ADR 0077 places a frame without a
  stored time. seizurecheck reads that header before the first frame, so a cut recording gets its
  own rate too. The last frame ends one period after it starts. `Notes::estimated_timestamps` counts
  every frame, and each verdict lists the interpretation `frames-without-a-stored-time`.
* MPEG-2 elementary streams keep FFmpeg's times, which are one period apart, and so does MPEG-1
  video in a container that stores times, such as a program or transport stream.
* MPEG-1 video in AVI keeps FFmpeg's times too
  ([issue 195, MPEG-1 video in an AVI file gets one frame period too many at its
  start](https://github.com/martinfrancois/seizurecheck/issues/195)). An AVI file's time base
  need not be one frame: an MPEG-1 clip copied to AVI by the ffmpeg program states 600 frames per
  second, so one stated frame duration after the frame before would show it 20 times too fast.

Each rule set's analysis version goes up by one, because an MPEG-1 elementary stream can get
another verdict ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because an MPEG-1 elementary stream at 24,000/1,001, 24, 30,000/1,001, 30, 50,
  60,000/1,001 or 60 frames per second with B pictures gets a verdict, where it was refused.
* Good, because transitions on the two sides of the frame FFmpeg held for two periods are counted
  as close as a decoder shows them. Any span of frames is as long as or shorter than with FFmpeg's
  times, so a window of one second holds every transition it holds in ffplay or mpv.
* Good, because every pinned fixture keeps its frames and samples. The times of 22 MPEG-1
  fixtures change, and so do the pinned digests of the 12 among them that decode to their end.
  No file of the real footage is an elementary stream, so no result moves there. A copy of its
  one MPEG-1 clip as an elementary stream now gets the times that the clip's program stream
  stores.
* Bad, because seizurecheck shows the frames one frame period earlier than ffplay and mpv from the
  frame FFmpeg holds on. A pattern, a flashing sequence or a run of flashing whose length is just
  over a limit in a player, such as the 0.5 s of a pattern rule, the 2 s of the NHK/JBA relaxed
  tier or the 5 s of extended flashing, can be one frame period shorter here and stay under it.
  [What a pass does not cover](../what-a-pass-does-not-cover.md) lists this.
* Bad, because the stream's packets no longer say where a frame goes: a picture that FFmpeg
  leaves out, such as a B picture of an open first group, leaves no gap. The stream stores no
  time that could show one either.

### Confirmation

`an_mpeg_1_elementary_stream_shows_each_frame_one_frame_period_after_the_one_before` in
`crates/seizurecheck-decode/tests/decode/times.rs` decodes `mpeg1.m1v`,
`mpeg1-without-b-pictures.m1v`, `mpeg1-starting-with-an-open-group.m1v` and
`mpeg1-at-24000-over-1001.m1v` and checks every time, the end and the count.
`a_cut_mpeg_1_elementary_stream_takes_the_rate_of_its_first_sequence_header` does the same for
`mpeg1-at-30-cut-before-a-long-group.m1v`, a stream at 30 frames per second whose first sequence
header FFmpeg does not find when it opens it.
`mpeg_video_with_stored_times_or_of_mpeg_2_keeps_ffmpegs_times` checks two program streams and
three MPEG-2 elementary streams, with B pictures, without and at 24,000/1,001 frames per second,
and `an_mpeg_elementary_stream_states_the_frame_rate_of_its_sequence_header` the rate of four
streams. `tests/fixtures/generate.sh` writes the seven new fixtures, and
`tests/fixtures/digests.txt` pins them. The unit tests
`each_frame_rate_code_has_the_rate_of_the_tables` and
`a_stream_states_the_frame_rate_of_its_first_sequence_header_and_whether_it_is_mpeg_1` in
`crates/seizurecheck-decode/src/mpeg_video.rs` hold the table.

## Pros and Cons of the Options

### Each frame one frame period after the one before, at the rate of the sequence header

The decoder drops FFmpeg's made-up times and lets the clock place every frame.

* Good, because the times follow the stream's own rate, read by seizurecheck.
* Good, because the clock already places frames this way, so no new kind of time enters the
  analysis.
* Bad, because the times differ from what ffplay and mpv show, by one frame period after the
  frame FFmpeg holds.

### FFmpeg's times, as ffplay and mpv show them

seizurecheck would keep the times it had and give the stream the rate of its sequence header only.

* Good, because the analysis sees the frames when the two players show them.
* Bad, because the two sides of the held frame are 40 ms further apart at 25 frames per second
  than a decoder that follows the standard shows them, so a window of one second can hold one
  transition less.
* Bad, because which frame FFmpeg holds depends on how many packets it reads before it meets a B
  picture or runs its decoder, which no file states.

### FFmpeg's times without the extra period, where seizurecheck finds it

seizurecheck would look for the place where FFmpeg's times jump by two periods and move every frame
after it one period earlier.

* Good, because a stream that FFmpeg times right keeps its times.
* Bad, because a jump of two periods can also be a picture the stream leaves out, and an
  elementary stream does not say which.
* Bad, because the rule copies FFmpeg's reading order, which can change with any FFmpeg version.

## More Information

The FFmpeg source read is tag `n9.0.2`, the version seizurecheck links. The times in the table come
from streams that FFmpeg 8.1.3 encoded, read through FFmpeg 9.0.2. The players are the Alpine
3.24.4 packages `ffplay` 8.1.3 and `mpv` 0.41.0, with FFmpeg's `showinfo` filter and mpv's verbose
log printing the time of each frame. Without B pictures FFmpeg holds the fourth frame at 24, 25
and 30 frames per second and the eighth at 50 and 60, which is when its decoder in
`avformat_find_stream_info` has run.

[ADR 0208](0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md) gives H.264, HEVC
and MPEG-4 Part 2 elementary streams the rate their headers state in place of the same 25.

Look at this again when FFmpeg's pinned version changes.
