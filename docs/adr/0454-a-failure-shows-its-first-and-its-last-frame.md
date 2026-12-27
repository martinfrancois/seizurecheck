---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A failure shows its first and its last frame

Narrowed by [ADR 0671](0671-the-replay-hands-out-the-last-frame-of-a-pattern-failure.md): the replay of the patterns hands out the last frame of a pattern failure, and the second reading stays for a frame that is still missing.

## Context and Problem Statement

The HTML report showed one still per failure, its first frame
([ADR 0108](0108-still-frames-come-from-a-second-pass-over-the-file.md)). For a failure that lasts
several seconds, an editor sees where it starts, not where it ends or what the picture looks like
by then. Harding FPA's certificate shows the first and the last image of each failed sequence, as
[issue 457](https://github.com/martinfrancois/seizurecheck/issues/457) records. Which frames does
a failure show, how does the report tell them apart, and where does the last frame come from
without a long file being read twice?

## Decision Drivers

* A still must show the frame the analysis read at that time, never another (ADR 0108).
* Memory during the analysis must not grow with the length of the video.
* A video without a failure, and a run without an HTML report, must cost nothing extra.
* The report crate's interface for stills should not change for callers that pass one still.
* The caption must say which frame a still is, in text, since the image alone cannot.

## Considered Options

* The last frame kept while the analysis runs, when a failure closes
* The last frame read after the analysis
* The first frame only

## Decision Outcome

Chosen option: "The last frame kept while the analysis runs, when a failure closes", because the
analysis already holds its 32 most recent frames for the first stills, and a failure's last frame
is still among them when the failure closes. No frame is copied, scaled or decoded for it before
that.

* A failure whose last frame is another frame than its first shows two stills, the first frame
  and then the last frame. A failure of one frame shows that frame once. The last frame is the
  frame at the failure's end time, the `end` of the failure in the JSON report.
* A flash failure's last frame goes the way of its first
  ([ADR 0393](0393-keep-thumbnails-for-the-html-report.md)): when the failure closes, or at the
  end of the frames for one that is still open, the frame is handed to the thumbnail workers.
  The same limit on the kept thumbnails holds for both.
* A pattern's last frame, and any other still no thumbnail holds, comes from the second reading,
  which seeks to it where the gap allows
  ([ADR 0397](0397-keyframe-seeking-replay-and-still-capture.md)). The pattern check settles the
  end of a pattern after its frames have left the recent ones.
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

### Consequences

* Good, because the report shows where a failure ends and what is on screen then, without
  opening the video.
* Good, because the last frame of a flash failure needs no second reading of the file.
* Good, because the JSON report keeps its fields.
* Bad, because the HTML report holds up to twice as many still frames, and each takes the time to
  scale and encode it.
* Bad, because a file with a pattern failure is read again near the pattern's last frame.
* Neutral, because a caller that passes a still at a failure's end time gets the caption "Last
  frame" whether it meant one or not.

### Confirmation

`feed_with_arc_pictures_hands_out_the_first_and_the_last_frame_of_each_flash_failure` in
`crates/seizurecheck-core/src/analysis/parallel.rs` checks that the analysis hands out both frames
and few others. `a_failure_longer_than_a_second_shows_its_first_and_its_last_frame` in
`crates/seizurecheck-cli/tests/reports.rs` checks both stills, their captions and that the last
one is the frame at the failure's end. `names_the_first_and_the_last_frame_of_a_failure` and
`calls_the_still_of_a_failure_of_one_frame_a_frame` in `crates/seizurecheck-report/tests/html.rs`
and `presentation_html_names_the_source_of_the_first_and_the_last_still` in
`crates/seizurecheck-report/tests/presentation.rs` check the captions and the source of a field
failure's last still. `a_failure_shows_its_first_frame_and_its_last_when_that_is_another` in
`crates/seizurecheck-cli/src/run.rs` checks which frames the CLI asks for.

## Pros and Cons of the Options

### The last frame kept while the analysis runs, when a failure closes

The analysis looks at the failures that are open or closed last after each frame, as it did for
their starts, and hands out the frame at a new end.

* Good, because the frame is already in memory, so it costs a shared reference.
* Good, because the kept pictures stay within the bound ADR 0393 set.
* Bad, because the analysis looks for ends as well as starts. That is a comparison of two frame
  numbers per limit and frame, and only when stills are wanted.

### The last frame read after the analysis

The CLI asks the second reading of ADR 0108 for every last frame.

* Good, because the core does not change.
* Bad, because no thumbnail holds a last frame, so every file with a failure of more than one
  frame is read again. Measurements of this option are under "More Information".

### The first frame only

The report stays as ADR 0108 left it.

* Good, because it costs nothing.
* Bad, because the editor who must cut the shot does not see where the failure ends.

## More Information

Measured on 2026-12-23 with a generated file of 5,350 frames at 1280 by 720 and 87 failures under
the six rule sets, the last one near the end of the file. The table counts work, since other work
on the machine moved the times by a third and more.

| Build | Pictures decoded | Still frames in the report | PNG images encoded |
| --- | ---: | ---: | ---: |
| First frame only | 5,349 | 87 | 32 |
| Last frame read after the analysis | 6,307 | 174 | 54 |
| Last frame kept during the analysis | 5,349 | 174 | 54 |

The third row is the measured build less the marked pictures of
[ADR 0511](0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md), whose 790
decoded and 18 encoded pictures that record counts. An earlier measurement of the second row, on
a quieter machine, found 9.9% and 12.2% more elapsed time than the first.
[Performance](../performance.md#pictures-of-the-html-report) has the commands.
