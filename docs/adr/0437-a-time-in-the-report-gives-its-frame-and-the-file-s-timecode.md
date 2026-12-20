---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, under martinfrancois's full send for the 0.4.0 milestone issues of 2026-12-20"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A time in the report gives its frame and the file's timecode

## Context and Problem Statement

A broadcast QC operator finds a failure in an edit by its timecode, and compares the frames a
failure spans with a certificate from another analyser. seizurecheck gave every time only as
seconds from the first frame, such as `0:03.76`, and ignored the start timecode the file states,
so the operator had to work out by hand that `0:03.76` in a file that starts at 10:00:00:00 at 25
frames a second is 10:00:03:19. `--from` and `--to` took seconds only, so the operator could not
ask for a range that a failure list from another analyser gives by timecode ([issue 408](https://github.com/martinfrancois/seizurecheck/issues/408)).

Which frame does a time name, which timecode does it have, where does the start timecode come
from, and how do `--from` and `--to` take timecodes and frames?

## Decision Drivers

* A timecode in the report must be the one an editor shows for that frame. One wrong frame rate,
  25 against 29.97 in drop frame, sends the editor to another shot.
* The report must not make up a timecode where the frames keep no constant rate.
* The JSON, the HTML report and the summary give the same timecodes and frames.
* A time the report gave before keeps its seconds and its exact fraction.

## Considered Options

* Frames counted on the grid of the rate the frames hold; the container's timecode, else the
  stream's
* Frames counted as the decoder hands them out
* The container's timecode only

## Decision Outcome

Chosen option: "Frames counted on the grid of the rate the frames hold; the container's
timecode, else the stream's", because it gives the frame and the timecode an editor shows,
also for a file that lost a frame or a check of a time range, and states none where the frames
keep no rate.

- The frame of a time is its place on the grid of `video.frame_rate`, the rate the frames hold
  as [ADR 0430](0430-the-report-states-the-frame-count-frame-rate-scan-codec-and-container.md)
  decides it, counted from 0 at the first frame: the slot of the frame shown at the time. For
  the time a frame or a field starts at, a quarter of a frame duration absorbs the rounding of a
  stored time, and the second field of an interlaced frame, half a frame duration in, names its
  frame. For a time a user states or the end of the video, the slot is the one that has started
  by then. A frame lost from the grid leaves its number unused,
  so the numbers after it stay those of the clock and the timecode. A video without a frame rate
  gives no frame. A length, such as a margin of a time range, has none either.
- The start timecode comes from the container where it states one: FFmpeg's `timecode` tag of
  the video stream, else of the file, else of a data stream such as a MOV `tmcd` track. FFmpeg's
  MXF reader tags the file with the timecode of the material package; its MOV reader tags the
  video stream and the timecode track. Else it comes from the video stream. For MPEG-1 and
  MPEG-2 video that is the time code of the group of pictures header in the first packet read,
  when that packet's picture is the first its group shows. FFmpeg's decoder gives a frame the
  time code of the last group header it read, and in a stream with a header before every frame,
  such as one of field pictures, that is the second group's by the time it gives the first frame.
  The time code goes with that picture: where an MP4 edit list leaves the picture out, it is
  left out too. Otherwise it is the first frame's `timecode` tag. The report says which in
  `video.timecode.source`. This is the order Clearcast's Online Flash Test states (container
  track first), without the picture's VITC, which seizurecheck does not read. Where the start of a
  recording was left out, the container's timecode is counted on to the first frame analysed
  ([ADR 0443](0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md)).
- A timecode counts frames at the frame rate where it is whole, and at the whole number above
  it for 23.976, 29.97 and 59.94 frames a second. `;` or `.` before the frames marks drop frame,
  which the report takes only at 29.97 and 59.94: two frame labels, or four, are left out at
  the start of each minute but every tenth. Any other rate, or a label that does not read, gives
  the start timecode with `frames_per_second` null and no timecode for any time.
- `--from` and `--to` also take a timecode, `hh:mm:ss:ff` or `hh:mm:ss;ff`, counted from the
  file's start timecode, and a frame number with `f` after it, such as `94f`. Both need the file,
  so the run turns them into times once it is open, with the frame rate the file states: from a
  quarter of a frame before the slot of `--from` to just before three quarters after the slot of
  `--to`, where the times of the next frame begin: the times the report gives those frames, so a
  frame whose stored time is rounded across its slot stays in, and no frame is in two adjacent
  ranges. The report states the range at these times, with the frames asked for; a `--from` in
  seconds keeps the frame shown at it. When the
  frames then turn out not to keep that rate, the run gives no verdict and asks for seconds. The
  `f` keeps a frame number apart from seconds, which `--from 94` already means.
- The summary adds to each failure and warning "timecode 10:00:01:19–10:00:02:24, frames 44–74
  (31 frames)", or the frames alone without a timecode, and gives the start timecode on its
  "Video" line. The HTML report writes each failure's and warning's span and each still's time
  as "10:00:01:19 (0:01.76, frame 44)" and adds the frames a failure spans to its heading.

### Consequences

* Good, because a failure, a warning and a still give the timecode an editor shows and the
  frames a certificate counts, and `--from 10:00:03:19` checks the range a failure list gives.
* Good, because a variable-rate recording, or a timecode in a rate no timecode counts in, gets
  no made-up timecode.
* Bad, because the frame numbers of a file whose frames are counted by another tool from the
  first decoded frame differ after a lost frame: seizurecheck leaves the lost frame's number
  unused, as the clock and the timecode do.
* Bad, because a frame number or a timecode in `--from` relies on the rate the container states
  until the frames are read, and a file that breaks it gets no verdict after the whole run.
* Bad, because a timecode in VITC, in ANC data or in H.264 picture timing messages is not read.
* Neutral, because `Time` gains `frame` and `timecode` and `video` gains `timecode`: additions to
  the schema, which stays at 1.1 because no release carries 1.1 without them, under
  [ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md). The Rust types
  `Time`, `Video` and `VideoInfo` gain public fields or methods, a breaking change for a program
  that builds `Video` or `VideoInfo` with a struct literal.

### Confirmation

`crates/seizurecheck-cli/tests/reports.rs`:
`a_failure_gives_the_timecode_and_frame_the_container_s_start_timecode_counts_to`,
`a_drop_frame_timecode_leaves_out_the_labels_at_the_turn_of_the_minute`,
`a_timecode_the_stream_states_counts_from_the_first_frame` and
`a_file_without_a_timecode_gives_frames_and_no_timecode`;
`crates/seizurecheck-cli/tests/time_range.rs`:
`a_range_given_by_timecode_or_frame_checks_the_same_frames`;
`crates/seizurecheck-decode/tests/decode/facts.rs`:
`a_file_states_the_timecode_of_its_first_frame_in_its_container_or_its_stream`; the unit tests of
`crates/seizurecheck-cli/src/timecode.rs`. The fixtures `timecode-*` hold a flash from 1 s and
the timecodes the tests name, which `ffprobe` 8.1.2 shows as tags.

## Pros and Cons of the Options

### Frames counted on the grid of the rate the frames hold; the container's timecode, else the stream's

A time names the frame of the grid of `video.frame_rate` shown at it, and the timecode counts
from the container's start timecode, else the stream's.

* Good, because the frame number, the clock and the timecode agree after a lost frame.
* Good, because a check of a time range gives the same frame numbers as a check of the whole
  file, although decoding seeks past the frames before the range.
* Bad, because a video without a constant rate has no frame numbers.

### Frames counted as the decoder hands them out

The analysis counts the frames it reads.

* Good, because every video, also a variable-rate one, gets a frame number.
* Bad, because a check of a time range seeks, so its count would not start at the file's first
  frame, and a lost frame would shift every timecode after it by one.

### The container's timecode only

The report reads the start timecode from the container's tag and from no stream.

* Good, because it is one place to read.
* Bad, because an MPEG transport stream or an elementary stream states its timecode only in the
  group of pictures headers, and broadcast deliveries come as transport streams.

## More Information

The comments on [issue 408](https://github.com/martinfrancois/seizurecheck/issues/408) give the formats of the commercial analysers: Harding FPA lists
failing frames by timecode and counts them, Tektronix Cerify writes `HH:MM:SS:FF frame n` and `;`
for drop frame, Clearcast's Online Flash Test reads the MXF timecode track, then VITC or ANC
timecode, then counts from 0. SMPTE ST 12-1 defines the timecode and its drop-frame labels.
martinfrancois's second comment of 2026-12-03 also proposes for "Done means" that a file whose video
starts after its audio gives each failure at the time a player's position bar shows, or that the
report states the offset of the first frame from the start of the file. This decision leaves it
out, as a question for a change of its own: where a file starts differs between containers, FFmpeg
opens MP4 files for seizurecheck without their edit lists
([ADR 0308](0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md)), so the
start of an audio track that an edit list delays is not known, and the offset needs a check
against how players count a file's start.
