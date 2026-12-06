---
status: accepted
date: 2026-11-16
decision-makers: ["orchestrating and implementing coding agents, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A cut at a frame boundary of a stream that states no length is named

Narrowed by
[ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md):
an AVI, IVF, FLV, ASF, Ogg or NUT file that falls short of the length its container states is
refused, one of those whose writer left the length out gets the note too, and the note speaks of
the file rather than its format.

Narrowed by [ADR 0236](0236-fragmented-mp4-box-sizes-show-cuts.md): fragmented MP4 gets the
note even with a movie-wide duration. The note describes whether the length of the selected
video stream has been verified.

Narrowed by [ADR 0304](0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md): a GIF without its trailer and an animated PNG without its `IEND`
chunk are refused as cut.

## Context and Problem Statement

A file cut off must end in an error, and seizurecheck finds a cut inside a frame through FFmpeg's
messages, a cut in MP4 through its index and a cut in Matroska through the stated size of its
segment ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)). An H.264, HEVC, AV1,
MPEG-1, MPEG-2 or MPEG-4 Part 2 elementary stream, and an MPEG transport or program stream, state
neither the length of the video nor its number of frames. Cut at a frame boundary, such a file
decodes without an error as a shorter, complete video
([issue 13](https://github.com/martinfrancois/seizurecheck/issues/13)), and a pass then says nothing
about the frames that are gone.

The diagnosis in issue 13 found two things in these streams:

* An end marker, such as the end of stream unit of H.264 or the sequence end code of MPEG video,
  is optional, and none of the streams that x264, x265 and FFmpeg's MPEG-2 encoder wrote with
  FFmpeg 8.1.3 has one. A missing marker proves nothing.
* A stream with B pictures codes a picture ahead of pictures shown before it. Cut after such a
  picture and before the pictures it skips, the stream leaves a hole in the order its pictures are
  shown in, which nothing in the stream fills. Of the 60 places where 2 s at 30 frames per second
  could be cut between frames, 41 left a hole in the picture order counts of x264, 43 in those of
  x265 and 39 in the temporal references of FFmpeg's MPEG-2 encoder (`-bf 2 -g 12`). A stream
  without B pictures, as many cameras and screen recorders write, never leaves one.

FFmpeg shows the pictures before the cut one frame period apart, so the pictures after the hole
come earlier than the stream meant: the 17 frames left of a 24-frame x264 stream cut that way
last 0.68 s at 25 frames per second. A player shows the file the same way.

What should seizurecheck say about such files, and what should it do with a hole in the display
order?

## Decision Drivers

* A pass must not be read as covering frames the file lacks
  ([ADR 0206](0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md)).
* A note that comes up on complete files teaches readers to skip it.
* The verdicts rest on the frames the file has, as a player shows them.
* A file that states its length must not get a sentence about one that does not.

## Considered Options

* Name the limit of the format, and the pictures a hole near the end leaves out
* Refuse a stream whose display order shows a hole
* Keep the row on the page of what a pass does not cover alone
* Let the user give the expected number of frames
* Refuse every format that states no length

## Decision Outcome

Chosen option: "Name the limit of the format, and the pictures a hole near the end leaves out",
because it tells the reader of every such file what a pass does not cover, and says more where the
stream itself shows that it was cut, without taking away a verdict on the frames a player shows.

* `LENGTH_UNSTATED` in `crates/seizurecheck-decode/src/ffi/mod.rs` lists FFmpeg's readers of the
  formats: `h264`, `hevc`, `obu`, `mpegvideo`, `m4v`, `mpegts` and `mpeg`. A file read by one of
  them gets `Notes::unstated_length`, the JSON report `video.unstated_length` (schema 2.7), and
  the summary and the HTML report a sentence that a file cut at a frame boundary looks complete.
* Once the decoding reaches the end of an H.264, HEVC, MPEG-1 or MPEG-2 video stream, seizurecheck
  sorts the places its pictures are shown at: the picture order count of H.264 (8.2.1.1) and HEVC
  (8.3.1), and the temporal reference of MPEG video within each group of pictures, which counts
  from 0. It reads them where it already reads the slice headers and the picture headers, and
  leaves out the pictures FFmpeg does not decode. The sentence then names how many pictures a hole
  in the last coded video sequence or group leaves out.
* A hole counts only where the steps of display order are even everywhere else: each step before the
  last 16 of the last sequence, and every step of the sequences before it, is the smallest step of
  the stream, and at least two even steps come before the first hole. 16 is the most pictures the
  decoded picture buffer of H.264 (A.3.1) and HEVC (A.4.2) holds, and MPEG video holds back one, so
  a picture is shown at most that many pictures after pictures decoded later. Every earlier group
  of MPEG video must hold its picture at temporal reference 0, where a group starts. A stream whose
  steps are uneven, or one with fields, a picture order count of the cycle type, or a header
  seizurecheck cannot read, gets the sentence about the format only.
* MPEG video takes its places into the same `DisplayOrder` as H.264 and HEVC, not from `Shown`
  in `stuffing.rs`, which follows the temporal references to decide whether zero bytes hide a
  picture. One rule then finds the hole for all three codecs, and taking it from `Shown` would
  give MPEG video a rule of its own.
* No verdict and no analysis version changes.

### Consequences

* Good, because every file of these formats says that a pass covers only the frames it has.
* Good, because of the trial cuts of issue 13 that left a hole, 39 of 41 for x264, 40 of 43 for
  x265 and 37 of 39 for MPEG-2 got the count, missing only cuts within the first few pictures. The
  complete streams and every fixture without missing pictures got none, and the fixtures that
  lost pictures, the MPEG recordings cut inside their last picture and the stream whose last
  picture zeros overwrote, got it too.
* Bad, because a stream cut within its first few pictures, or after a picture that skips none,
  shows no hole, and so does every AV1 and MPEG-4 Part 2 stream and every stream of a transport or
  program stream that is not MPEG video, H.264 or HEVC. AV1 hides frames that later headers show,
  and following them needs more of each frame header than seizurecheck reads.
* Bad, because a unit of H.264 that marks every earlier picture as unused starts the count again
  deep in the slice header, where seizurecheck does not read. The steps after it most often look
  uneven, and the stream gets the sentence about the format only. Where the count of the picture
  after it gains a turn instead, its step is a whole number of steps, and in the last 16 pictures
  of a stream that reads as a hole. No encoder in the trials wrote such a unit.
* Neutral, because the frames after a hole keep the times FFmpeg and players give them, one frame
  period after the frame before.

### Confirmation

`crates/seizurecheck-decode/src/display_order.rs` has unit tests of the steps. In
`crates/seizurecheck-decode/tests/decode/unstated_length.rs`,
`a_stream_cut_after_a_picture_shown_later_names_the_pictures_it_skips` reads the four
`cut-after-a-picture-shown-later` fixtures, one of them past two wraps of the count, and
`a_complete_stream_with_b_pictures_names_no_hole` reads `h264-b-pictures.h264`,
`hevc-b-pictures.hevc`, `mpeg2-b-pictures.m2v`, `h264-open-groups.h264`,
`starts-with-an-open-group.m2v` and other complete streams.
`an_mpeg_recording_that_lost_its_last_picture_names_it` reads the fixtures cut inside their last
picture. `crates/seizurecheck-cli/tests/cli.rs` checks both sentences, the JSON field, and that a
check with `--to` names no hole.

## Pros and Cons of the Options

### Name the limit of the format, and the pictures a hole near the end leaves out

seizurecheck names the limit for every file of these formats, and the hole where the display order
shows one.

* Good, because the reader learns where a pass stops, on every such file.
* Good, because the verdicts stay those of the frames a player shows.
* Bad, because the sentence about the format comes with every broadcast recording, also complete
  ones.

### Refuse a stream whose display order shows a hole

seizurecheck would end with an error, as it does for a frame number that skips one
([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).

* Good, because no verdict is given for a file known to be cut.
* Bad, because the frames before the cut get no verdict either, although a player shows them as
  seizurecheck analyses them.

### Keep the row on the page of what a pass does not cover alone

seizurecheck would say nothing in the report, and the page would stay the only place that names the
limit.

* Good, because nothing changes.
* Bad, because the report of such a file does not say so.

### Let the user give the expected number of frames

An option such as `--frames` would make a shortfall an error.

* Good, because any cut is found where the user knows the length.
* Bad, because it is a new part of the command line, and a user seldom knows the number.

### Refuse every format that states no length

seizurecheck would end with an error for every file of these formats.

* Good, because no pass covers a cut file of these formats.
* Bad, because it refuses every broadcast recording in a transport stream.

## More Information

The trial streams of issue 13 and the probe that read each cut through the decoder were scratch
files and are not in the repository. The question of issue 13 about the frame counts and durations
that AVI, IVF, FLV and ASF state stays open, and so do other formats that state no length: Ogg,
whose last page must carry a flag that ends the stream, GIF and NUT. They get no note.
