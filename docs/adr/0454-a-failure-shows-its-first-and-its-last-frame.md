---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A failure shows its first and its last frame

## Context and Problem Statement

The HTML report showed one still per failure, its first frame
([ADR 0108](0108-still-frames-come-from-a-second-pass-over-the-file.md)). For a failure that lasts
several seconds, an editor sees where it starts, not where it ends or what the picture looks like
by then. Harding FPA's certificate shows the first and the last image of each failed sequence, as
[issue 457](https://github.com/martinfrancois/seizurecheck/issues/457) records. Which frames does
a failure show, how does the report tell them apart, and what does reading the last frame cost?

## Decision Drivers

* A still must show the frame the analysis read at that time, never another (ADR 0108).
* Memory during the analysis must not grow with the length of the video.
* The report crate's interface for stills should not change for callers that pass one still.
* The caption must say which frame a still is, in text, since the image alone cannot.

## Considered Options

* The last frame as a second still, read after the analysis
* The last frame kept while the analysis runs
* The first frame only

## Decision Outcome

Chosen option: "The last frame as a second still, read after the analysis", because it needs no
memory during the analysis and no change to the core, and its cost is decoding with `--html`
alone.

* A failure whose last frame is another frame than its first shows two stills, the first frame
  and then the last frame. A failure of one frame shows that frame once. The last frame is the
  frame at the failure's end time, the `end` of the failure in the JSON report.
* Both stills outline the same rectangle: the display focus, the window, the flash area or the
  pattern of the failure. That rectangle belongs to the failure. The flash area holds the flash
  area of every frame of the span, and the display focus stays where it is while the failure goes
  on ([ADR 0253](0253-trace-focus-shows-the-first-reported-failing-frame.md)).
* The report crate names a still by its time: "First frame at" when the time is the failure's
  start, "Last frame at" when it is the failure's end, and "Frame at" for a failure of one frame
  or a still at any other time. Callers pass stills as before, and the CLI passes the first
  before the last.
* For a failure found in the fields, the last still's caption names the source picture, field
  and presentation sample of the failure's `last` sample. A still at neither the `still` sample
  nor the `last` sample is refused, as a still at another time was before.
* The thumbnails the analysis keeps cover flash and pattern starts
  ([ADR 0393](0393-keep-thumbnails-for-the-html-report.md)), so every last frame comes from the
  second reading, which seeks to it where the gap allows
  ([ADR 0397](0397-keyframe-seeking-replay-and-still-capture.md)).
* The optional tint of the pixels over the count, which issue 457 also proposes, is not part of
  this decision. It needs a mask from the core at the first frame of every rule set and has its
  own contrast and caption questions.

### Consequences

* Good, because the report shows where a failure ends and what is on screen then, without
  opening the video.
* Good, because no caller of the report crate changes and the JSON report keeps its fields.
* Bad, because a file whose failures all start at cached thumbnails is now read a second time
  with `--html`, up to the last frame of its last failure.
* Bad, because the HTML report holds up to twice as many images, so it is larger.
* Neutral, because a caller that passes a still at a failure's end time gets the caption "Last
  frame" whether it meant one or not.

### Confirmation

`a_failure_longer_than_a_second_shows_its_first_and_its_last_frame` in
`crates/seizurecheck-cli/tests/reports.rs` checks both stills, their captions and that the last
one is the frame at the failure's end. `names_the_first_and_the_last_frame_of_a_failure` and
`calls_the_still_of_a_failure_of_one_frame_a_frame` in `crates/seizurecheck-report/tests/html.rs`
and `presentation_html_names_the_source_of_the_first_and_the_last_still` in
`crates/seizurecheck-report/tests/presentation.rs` check the captions and the source of a field
failure's last still. `a_failure_shows_its_first_frame_and_its_last_when_that_is_another` in
`crates/seizurecheck-cli/src/run.rs` checks which frames the CLI asks for.

## Pros and Cons of the Options

### The last frame as a second still, read after the analysis

`wanted_stills` in `crates/seizurecheck-cli/src/run.rs` asks for the failure's end frame next to
its first frame, and the existing second reading supplies it.

* Good, because it reuses the reading that already checks each frame's timestamp.
* Good, because memory during the analysis stays as it was.
* Bad, because the second reading now always reaches the end of the last failure.

### The last frame kept while the analysis runs

The analysis scales and keeps a thumbnail of each frame that may turn out to end a failure.

* Bad, because a failure's last frame is known only after the frames that follow it, so every
  frame of an open failure would have to be scaled and kept until the failure closes.
* Bad, because scaling costs time for every picture, also those later dropped, as ADR 0393 found
  for the first frames.

### The first frame only

The report stays as ADR 0108 left it.

* Good, because it costs nothing.
* Bad, because the editor who must cut the shot does not see where the failure ends.

## More Information

MEASUREMENT
