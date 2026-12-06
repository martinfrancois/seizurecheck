---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# MPEG-1 video in an AVI file shows each frame one frame period after the one before

Narrowed by
[ADR 0221](0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md): the
check of each packet against the index holds for every codec in an AVI file, and a file whose
two indexes list different chunks of the video, or whose index VLC reads at other chunks than
FFmpeg, gets no verdict.

## Context and Problem Statement

An AVI file stores the order of the frames and no presentation times. FFmpeg's reader gives each
packet a decoding time, one step of the stream's time base per chunk, and FFmpeg makes up the
presentation times in `compute_pkt_fields` of `libavformat/demux.c`, as it does for an elementary
stream. For MPEG-1 video it learns that I and P pictures are shown one picture late only when its
parser meets the first B picture or its decoder has run, so the packets it timed before that hold
the first frame for two frame periods or more
([issue 195, MPEG-1 video in an AVI file gets one frame period too many at its
start](https://github.com/martinfrancois/seizurecheck/issues/195)):

| File, at 25 frames per second | Times seizurecheck gave the first frames, in frame periods |
| --- | --- |
| MPEG-1 in AVI with B pictures | 0, 2, 3, 4 |
| MPEG-1 in AVI without B pictures | 0, 2, 3, 4 |
| An MPEG-1 clip at 30,000/1,001 copied into AVI, first group open | 0, 4, 5, 6 |

[ADR 0203](0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md)
places each frame of an MPEG-1 elementary stream one period of its sequence header's rate after
the one before, and left AVI out, because an AVI file times its frames by its own steps, which
need not match the sequence header:

* The steps follow the AVI file's frame duration, in whole ticks of its time base. The ffmpeg
  program copies MPEG-1 video from a program or elementary stream into AVI with a time base of
  1/600 s. At 25 frames per second the step is 24 ticks, one period. At 24,000/1,001 it is 25
  ticks, 1/24 s, though a period is 25.025 ticks, and the clip of the last row steps by 20 or
  21 ticks.
* An AVI file can state another rate than the sequence header: a file that steps by 1/30 s can
  hold video whose sequence header states 25 frames per second. ffplay shows the frames at the
  AVI file's steps; a decoder that goes by the sequence header shows them at its rate.
* An AVI file can leave a frame out with an empty chunk. FFmpeg's reader skips the chunk and
  moves the next decoding time on by one more step (`libavformat/avidec.c` lines 1371 to 1378
  and 1692 to 1697 at FFmpeg 9.0.2). A player shows the frame before for longer there, and which
  picture that is depends on the order the pictures are shown in.
* An AVI file can also leave a chunk out of its index, or list one it does not store. FFmpeg
  reads the chunks in the order they are stored and shows a chunk the index leaves out; a reader
  that goes by the index, such as GStreamer's, skips it and shows every later frame one period
  earlier, or where an entry gives another chunk, other pictures. While it reads, FFmpeg adds an
  entry to its index for each chunk past the last one listed, or moves the entry with that
  decoding time to the chunk (`libavformat/avidec.c` lines 1388 to 1394 and `libavformat/seek.c`
  lines 94 to 115).

Which times does the decoder give the frames of MPEG-1 video in an AVI file?

## Decision Drivers

* The analysis must never see less flashing than a player shows
  ([ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md)).
* seizurecheck refuses a file whose times it cannot be sure of rather than guess
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).
* A frame whose time seizurecheck works out itself is counted, and the report says how many
  ([ADR 0111](0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md)).
* Every pinned fixture and the real footage keep their frames.

## Considered Options

* Each frame one period on, and no verdict where a decoding step differs
* Each frame one decoding step after the one before
* Each I or P picture at the decoding time of the next one, each B picture at its own
* FFmpeg's times, as ffplay and mpv show them

## Decision Outcome

Chosen option: "Each frame one period on, and no verdict where a decoding step differs", because
where the AVI file's steps and the sequence header agree, every player and decoder shows the
frames one period apart, and where they disagree no rule seizurecheck has says which of the two a
viewer sees.

* The frames of MPEG-1 video in an AVI file get no stored time. The clock places the first at 0
  and each next one a period of the rate of the first sequence header seizurecheck reads after the
  one before, in ticks of the stream, as ADR 0203 does for an elementary stream.
  `Notes::estimated_timestamps` counts every frame, and each verdict lists the interpretation
  `frames-without-a-stored-time`.
* Each packet's decoding time must be one period after the one before. A packet without a
  decoding time, a period that is not a whole number of ticks, or a decoding time a step of
  another length on ends the decoding: seizurecheck does not read the layout of the video there, and
  there is no verdict. That covers a file that leaves a frame out, a file at another rate than
  its sequence header, and a copy whose time base rounds the period.
* Where the file has an index, each packet must also be the next entry of the index as FFmpeg
  read it before it read the first packet, at the same decoding time and chunk, and the last
  packet must be the last entry. Where either fails, the index leaves a chunk out, gives another
  one or lists one more, and the decoding ends the same way. A file without an index is read as
  every reader reads it, chunk by chunk, and a file FFmpeg reads by its index, as it does when
  the chunks are not stored in order, follows FFmpeg's copy of the index anyway.
* MPEG-2 video in AVI keeps FFmpeg's times: FFmpeg's parser reads `low_delay` from the sequence
  extension before the first packet is timed (`libavcodec/mpegvideo_parser.c` line 164).

Each rule set's analysis version goes up by one, because MPEG-1 video in an AVI file can get
another verdict ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because transitions on the two sides of the frame FFmpeg held are counted as close as a
  decoder shows them.
* Good, because no pinned fixture other than the twelve new ones changes. No file of the real
  footage is an AVI file.
* Bad, because ffplay and mpv show FFmpeg's times, which hold the first frame longer. A pattern
  or a run of flashing can last one period longer there than seizurecheck measured and cross a limit
  of time. [What a pass does not cover](../what-a-pass-does-not-cover.md) lists this in the row
  of ADR 0203.
* Bad, because the check holds the packets against the index as FFmpeg reads it. Where the old
  index `idx1` and the OpenDML index disagree, or where FFmpeg takes the offsets of `idx1` from
  another start than other readers, those readers can show other pictures, and the file still
  gets a verdict
  ([issue 213](https://github.com/martinfrancois/seizurecheck/issues/213)).
* Bad, because MPEG-1 video at 24,000/1,001 or 30,000/1,001 frames per second that the ffmpeg
  program copied into AVI from a program or elementary stream gets no verdict, nor does a file
  that leaves a frame out, from its chunks or from its index.

### Confirmation

`mpeg_1_video_in_avi_shows_each_frame_one_frame_period_after_the_one_before` in
`crates/seizurecheck-decode/tests/decode/times.rs` checks the time base, every time, the end and the
count of `mpeg1-in-avi.avi`, `mpeg1-in-avi-without-b-pictures.avi`,
`mpeg1-in-avi-starting-with-an-open-group.avi`,
`mpeg1-in-avi-copied-from-a-program-stream.avi`, the two in ticks of 1/600 s, and
`mpeg1-in-avi-without-an-index.avi`.
`mpeg_1_video_in_avi_whose_decoding_times_step_otherwise_is_not_read` checks the refusal and the
frames before it of `mpeg1-in-avi-leaving-out-a-frame.avi`,
`mpeg1-in-avi-at-24000-over-1001-in-ticks-of-1-600.avi` and
`mpeg1-in-avi-at-another-rate-than-its-sequence-header.avi`, and
`mpeg_1_video_in_avi_whose_index_lists_other_chunks_than_ffmpeg_reads_is_not_read` those of
`mpeg1-in-avi-leaving-a-chunk-out-of-its-index.avi`,
`mpeg1-in-avi-leaving-its-last-chunk-out-of-its-index.avi`,
`mpeg1-in-avi-indexing-a-chunk-twice.avi` and
`mpeg1-in-avi-indexing-a-chunk-it-does-not-store.avi`. `tests/fixtures/generate.sh` writes the
twelve fixtures, and `tests/fixtures/digests.txt` pins them.

## Pros and Cons of the Options

### Each frame one period on, and no verdict where a decoding step differs

The decoder drops FFmpeg's made-up times, lets the clock place every frame one period apart and
checks each decoding time against that period.

* Good, because it is the placement of ADR 0203 with one more check.
* Bad, because it refuses NTSC-rate copies into ticks of 1/600 s, where the steps are a rounding
  of the period.
* Bad, because it reads the index of every such file through FFmpeg's.

### Each frame one decoding step after the one before

The decoder would place the frames by the step between the first two decoding times.

* Good, because it gives a verdict for a copy whose steps are all 25 ticks of 1/600 s.
* Bad, because where the AVI file's rate and the sequence header's differ it takes the AVI
  file's, which can be the slower: a file that steps by 1/25 s with a sequence header of 30
  frames per second would pass where the elementary stream of the same pictures fails.
* Bad, because steps of 20 and 21 ticks have no one step to take.

### Each I or P picture at the decoding time of the next one, each B picture at its own

The decoder would hold each I or P picture until the next one is read and give it that picture's
decoding time, FFmpeg's own rule once it knows the stream has B pictures.

* Good, because the times would follow the decoding times also where a step differs.
* Bad, because where a frame is left out the picture it gives the longer time to is a guess about
  the encoder, which no field of the file states.
* Bad, because where every step is one period it gives the same times as the chosen option, with
  a queue of packets more.

### FFmpeg's times, as ffplay and mpv show them

The decoder would keep the presentation times FFmpeg makes up from the decoding times.

* Good, because the analysis sees the frames when the two players show them.
* Bad, because the frames on the two sides of the held frame are a period further apart than a
  decoder that follows the standard shows them, so a window of one second can hold one
  transition less.

## More Information

The FFmpeg source read is tag `n9.0.2`, the version seizurecheck links. The fixtures come from
FFmpeg 8.1.3 in the image `tests/fixtures/generate.sh` names; the table's times are those of
issue 195, measured on `main` at 4d2e17f, and `mpeg1-in-avi.avi` gave 0, 2, 3, 4, 5, 6, 7, 8, 9
periods on `main` at c2affbf.

Look at this again when FFmpeg's pinned version changes, or when a file of MPEG-1 video in AVI
from another program than ffmpeg turns up.
