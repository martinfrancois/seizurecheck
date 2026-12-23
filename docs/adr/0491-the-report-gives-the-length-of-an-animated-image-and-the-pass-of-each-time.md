---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's request of 2026-12-23 to finish the 0.5.0 milestone issues"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report gives the length of an animated image and the pass of each time

## Context and Problem Statement

An animated image is analysed as a loop that runs 5 s past its first pass
([ADR 0078](0078-animated-images-are-analysed-as-loops.md)). The report gave the end of that loop as the
length of the video, so a GIF of 10 s was "15 s long". Someone who compares the length in the report with
the file, as `docs/reading-the-output.md` advises, found a mismatch without a reason. A failure at 0:01.00
to 0:01.40 in a GIF of 0.9 s did not say which frames of the file it falls on
([issue 412](https://github.com/martinfrancois/seizurecheck/issues/412)).

Which length does the report give, and how does a time in the loop lead back to the file?

## Decision Drivers

* The length in the report must be one a reader can compare with the file.
* The reader must still see how long seizurecheck analysed the image, because the count of frames
  measured and the chart cover the whole loop.
* A failure in a repeated pass must lead to the frames of the file that cause it.
* A time stays one count from the first frame, so that spans, `--from` and `--to` and the chart agree.

## Considered Options

* The file's length in `video.duration`, the loop's in a new field, and the pass beside each time
* The loop's length in `video.duration` as before, and the file's length in a new field
* Times on the file's clock alone

## Decision Outcome

Chosen option: "The file's length in `video.duration`, the loop's in a new field, and the pass beside each
time", because `duration` then means the same for every file, and no time in the report changes.

- `video.duration` is the length of one pass, with each frame shown as long as browsers show it
  ([ADR 0224](0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md)). So a GIF with
  delays of 0 can be longer in the report than in a tool that adds up the delays the file states.
- `video.loop_duration` is the time from the first frame to the end of the last frame measured, over every
  pass. It is null for a file that does not loop and when decoding stopped after a time range.
- Each time gains `pass`: the number of the pass, counted from 1, and the time from the start of that pass
  as a number and an exact fraction. A time at which one pass ends and the next starts is the start of the
  next. It is null for a file that does not loop, for lengths and margins, and when a time range ended
  before the first pass did, because the length of a pass is not known then.
- The summary's "Video" line reads "0:04.08 long, analysed as a loop over 0:09.12, 76 frames measured".
  The HTML report's reads the same facts.
- A failure or a warning that ends in the second pass or later says where it lies, such as "in the second
  pass, 0:00.10 to 0:00.50 of the file". One in the first pass says nothing more, because its times are the
  file's.
- `schema_version` goes to 3.0. A field changes its meaning, and
  [ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md) raises the major number
  for that. The descriptions of the two lengths say so.

### Consequences

* Good, because the length of a GIF in the report agrees with other tools, save for delays that browsers
  lengthen.
* Good, because the reader of a failure at the seam finds its frames in the file.
* Bad, because a program that read the analysed length from `video.duration` gets the shorter one. It has
  to read `video.loop_duration`, and the new major version tells it to look.
* Bad, because every time in the JSON report grows by a field, which is null for most files.
* Neutral, because no verdict, failure or time changes.

### Confirmation

`a_looping_gif_gives_its_own_length_and_the_pass_of_a_failure`,
`a_time_range_of_a_looping_gif_gives_the_length_of_the_file_once_a_whole_pass_was_read` and
`a_video_has_no_length_of_a_loop_and_its_times_no_pass` in `crates/seizurecheck-cli/tests/reports.rs`,
`a_time_in_a_loop_gives_its_pass_and_its_time_in_the_file` in `crates/seizurecheck-report/tests/json.rs`, and
the unit tests of `crates/seizurecheck-report/src/html/brief.rs`.

## Pros and Cons of the Options

### The file's length in `video.duration`, the loop's in a new field, and the pass beside each time

One pass is the file's length, and the loop has a field of its own.

* Good, because `duration` says the length of the file for every kind of file.
* Good, because the pass sits beside the time, so no reader has to divide.
* Bad, because it changes what a field means.

### The loop's length in `video.duration` as before, and the file's length in a new field

`duration` stays, and a field such as `pass_duration` holds the length of the file.

* Good, because it is an addition to the schema and breaks no reader.
* Bad, because a reader who looks at `duration` still finds a length the file does not have, which is the
  problem of issue 412.

### Times on the file's clock alone

A failure in the second pass would get the times of the frames in the file and nothing else.

* Good, because each time is one a player shows for the file.
* Bad, because a failure across the seam would end before it starts, and spans in different passes would
  overlap.
