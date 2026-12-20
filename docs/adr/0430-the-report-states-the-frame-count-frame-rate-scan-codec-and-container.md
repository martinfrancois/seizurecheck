---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent, under martinfrancois's full send for the 0.4.0 milestone issues of 2026-12-20]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report states the frame count, frame rate, scan, codec and container

## Context and Problem Statement

`docs/reading-the-output.md` and the row "Frames missing from a file that decodes without an
error" of `docs/what-a-pass-does-not-cover.md` tell the user to check the frame count in the
report against what they expect. Until this record the report held no frame count. Its `video`
object gave the size, the duration, the colour description and two notes, and the HTML report's
"About this report" box gave the same. A delivery QC record states the format, such as 1080i25
MPEG-2 4:2:2 in MXF, and the frame count, so it can be matched against the delivery spec and the
edit ([issue 409](https://github.com/martinfrancois/seizurecheck/issues/409)).

The decoder knows FFmpeg's names for the codec and the container and the index of the stream it
decodes, and the analysis counts the frames it measures. Two facts need a choice: which frame
rate to give, since FFmpeg states two for most streams and a variable-rate file has none, and
where the summary shows these facts, which
[ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md) keeps to the
answer, one row per rule set and a short footer. What does the report state, and how?

## Decision Drivers

* A frame rate in the report must be one the frames follow. A user divides by it to turn a time
  into a frame number, and the next change of the report
  ([issue 408](https://github.com/martinfrancois/seizurecheck/issues/408)) builds timecodes on it.
* The number must not depend on the platform or on how many threads decode.
* The JSON, the HTML report and the summary give the same facts in the same words where they
  overlap.
* The summary stays on one screen for a pass.

## Considered Options

* The rate on whose grid every frame sits, else null; a Video line in the summary
* FFmpeg's average frame rate, always
* FFmpeg's `r_frame_rate`, always
* The new facts in the reports only, none in the summary

## Decision Outcome

Chosen option: "The rate on whose grid every frame sits, else null; a Video line in
the summary", because it is the only option whose rate the frames are known to follow, and the
summary line is what makes the frame count visible where the user reads the verdict.

What the report states, in `video` of the JSON report and in the HTML report's "About this
report" box under "Video" and "Format":

- `frames`: how many frames the analysis measured. For a check of the whole file that is every
  frame the file shows. For a time range it is the frames of the range and its margins, and for a
  looping animated image every pass the analysis measured. Under `presentation`, `source_video`
  gives the number of source pictures.
- `frame_rate`: the first of two rates on whose grid every frame read sits: FFmpeg's
  `r_frame_rate` of the stream (the rate of
  [ADR 0206](0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md), or the rate the
  headers of an elementary stream state as
  [ADR 0208](0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md) says), then the
  rate the file states, FFmpeg's `avg_frame_rate`. A frame sits on a grid by the test of ADR 0206:
  every step a whole number of frame durations, within one tick of the stream, and more than half
  of the steps exactly one. A lost frame leaves a slot empty and keeps the rate. The step over an
  MP4 edit boundary counts too: an edit that shows a frame in part, as ADR 0308 allows, and so
  makes that step no whole number of frame durations leaves the frames with no rate, while the
  empty slots leave that step out as before. The second rate
  matters where FFmpeg gives twice the rate of the frames as `r_frame_rate`: `ffprobe` 8.1.3
  gives 50 and an average of 25 for 70 of the decoder's fixtures at 25 frames per second, among
  them the MPEG-1 and MPEG-2 elementary streams such as `accepted-zeros-for-the-last-picture.m1v`
  and H.264 in FLV. Every step of their frames spans two slots of the grid of 50. An animated
  image has no rate: its frames last as long as each states. Frames that sit on neither grid, as a phone's variable-rate
  recording does, give null.
- `scan`: progressive, top field first, bottom field first, or mixed, as the decoded pictures
  state it: the field order of the first picture, and mixed when any later picture states
  another.
- `codec`, `container` and `stream`: FFmpeg's names and the stream's index, as `VideoInfo` holds
  them.

The summary gets one more footer line, labelled "Video", above the notes, for example
`25 frames over 0:01.00, 100×64, 25 fps, top field first, mpeg2video in mxf`. The words come from
`Video::in_brief_words` in the report crate, so the summary and the HTML report say the same. For
a time range the line reads "frames measured, file 0:11.00 long", because the frames measured
are those of the range and its margins while the length is the file's. A pass now takes 16
lines. This narrows ADR 0362, whose footer had no such line.

### Consequences

* Good, because a user compares the frame count and the format with the delivery spec without
  probing the file with another tool.
* Good, because a rate in the report is one the frames follow, so a time divided by the frame
  duration gives the frame.
* Bad, because a variable-rate recording shows "no constant frame rate" where FFmpeg would state
  an average.
* Bad, because `frames` of a time range or of a looping image is not the number of frames in the
  file. The JSON description says what it counts.
* Neutral, because the JSON report's new fields are additions, so `schema_version` goes from 1.0 to
  1.1 under [ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md). The
  Rust types `Video` and `Notes` gain public fields, a breaking change for a program that builds
  them.

### Confirmation

`crates/seizurecheck-cli/tests/reports.rs`:
`the_reports_state_the_frame_count_and_format_of_an_interlaced_mxf_file`,
`the_reports_give_no_frame_rate_for_frames_off_the_grid_of_every_stated_rate`,
`the_reports_give_a_fractional_frame_rate_exactly`,
`a_frame_missing_from_a_constant_rate_keeps_the_frame_rate` and
`the_summary_of_a_pass_starts_with_the_answer_and_fits_one_screen`. The unit tests
`frames_hold_the_rate_whose_grid_they_sit_on` and
`frames_off_the_grid_or_on_every_other_slot_do_not_hold_the_rate` in
`crates/seizurecheck-decode/src/frame_slots.rs` pin the grid test. `Notes::frame_rate_held` and
`report::Video` point here.

## Pros and Cons of the Options

### The rate on whose grid every frame sits, else null; a Video line in the summary

The decoder keeps the grid of ADR 0206 for `r_frame_rate` and a second grid for the stated rate
when it differs, and the report gives the first rate whose grid every frame sits on. The summary
gives the facts on one labelled line.

* Good, because the rate is one the frames follow, checked on every frame time read.
* Good, because the check reuses the grid and tolerance ADR 0206 settled, so the report never
  names empty slots of a grid it calls off the rate.
* Bad, because the decoder does one more integer check per frame for a file whose two rates
  differ.

### FFmpeg's average frame rate, always

The report gives `avg_frame_rate`, which is what `VideoInfo::frame_rate` holds and what most
tools print.

* Good, because it matches `ffprobe`'s `avg_frame_rate` for every file.
* Bad, because a variable-rate file gets a rate such as 29.87 that no frame follows, and a
  timecode built on it would point at the wrong frame.
* Bad, because a file that lost a frame gets an average a little below its true rate.

### FFmpeg's `r_frame_rate`, always

The report gives the rate of the grid ADR 0206 uses for empty slots.

* Good, because it is the grid seizurecheck already checks.
* Bad, because FFmpeg gives 50 for MPEG-1 and MPEG-2 elementary streams and H.264 in FLV at 25
  frames per second, twice the rate of their frames.
* Bad, because FFmpeg guesses it from the first timestamps of a variable-rate file.

### The new facts in the reports only, none in the summary

The JSON and HTML reports get the facts and the summary stays as ADR 0362 left it.

* Good, because the summary keeps 15 lines for a pass.
* Bad, because the issue asks for the frame count and the format in the summary, and the docs tell
  a user who reads only the summary to check a frame count it would not show.
