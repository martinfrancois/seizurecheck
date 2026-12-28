---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report marks the pixels over the limit from a second count

Narrowed by [ADR 0675](0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md): when a parallel replay
reads stretches again for the patterns, the second count starts as soon as one of its workers has ended.

Narrowed by [ADR 0676](0676-pixels-are-marked-when-the-second-count-is-within-2-percent.md): the marks are also used
when the flash area of the second count is up to 2% from the one of the check, and the share of failures without
marks given here is too low for longer footage.

## Context and Problem Statement

A still frame outlines the smallest rectangle around the flash area of a whole failure. When two
corners of the picture flash, that rectangle is the whole picture, and the reader cannot tell
which pixels were counted. [Issue 457](https://github.com/martinfrancois/seizurecheck/issues/457)
asks for a still that shows them. The analysis counts them and keeps only their number and their
rectangle. Where does the report get the pixels, for which failures, and how does it show them
without misleading the reader or showing a flash?

## Decision Drivers

* The picture must show what the analysis counted, or say that it does not.
* The check must not get slower for a video without a failure or a run without an HTML report, and
  a feature film must stay within its time.
* Memory must not grow with the number of failures.
* The page never shows motion or a flash
  ([ADR 0062](0062-html-report-is-one-templated-file-with-stills-from-the-caller.md)), and it must
  be readable without colour and with a screen reader
  ([ADR 0028](0028-html-report-follows-the-owners-ui-standards.md)).

## Considered Options

* A second count of the frames before a failure
* Keep the pixels while the analysis runs
* Mark the pixels that differ between two frames
* No marks

## Decision Outcome

Chosen option: "A second count of the frames before a failure", because the check itself does not
change, the work is bounded for each rule set whatever the length of the video, and the result can
be compared with what the check measured.

**Where the pixels come from.** After the analysis, and only when an HTML report is written, the
CLI decodes the frames before the failure, as far back as the limit it breaks looks and, where
transitions run between turning points, one second more
([`ToMark::margins`](../../crates/seizurecheck-core/src/analysis/marking.rs)). It counts them with a
`Marker`, the same analysis with one addition: at the failure's first frame it keeps which pixels
are over the limit. The stretch starts with the frame on screen at that time, which can have come on
long before it: the change from a held picture is a transition too. The `Marker` leaves out what
marks no pixel: patterns, scene changes, flashes that move, warnings, and the readings of gradual
red changes of a rule set where red decides none of the failures to mark.

The count of a frame can depend on frames further back. So the marks are used only when the flash
area of the second count equals the one the check recorded for that frame (`Failure::at_start`): the
same area and the same rectangle around it. Otherwise the report says that it could not count the
frames again with the same result.

The area compared is the one the failure reports. That is the count of the whole frame, except under
WCAG, which measures its area limit in a window: there it is the number of pixels in the window that
holds the most, so a difference outside that window and inside the rectangle goes unnoticed. The
check has the count of the whole frame too, but its batches hand on only the window's. Where two
readings of a rule set fail at one frame, the larger area is compared, with the rectangle around
both.

**How far the decoder reads.** It seeks to a keyframe before the stretch and decodes at most 1,000
pictures from there. Where it cannot seek or gets no further, it reads the file from the start, for
failures up to frame 1,000. A failure beyond that has no marks.

**What is marked.** The pixels over the limit at the failure's first frame. For the relaxed limits
of NHK/JBA these are the pixels over the relaxed limit that failed. The mark covers all of the
frame, also where the area limit is measured in a window. The caption gives the number of pixels,
their share of the frame and the fewest transitions each has.

**What is not marked, and the sentence the report shows in its place:**

| Failure | Why |
| --- | --- |
| Scene changes | They are counted over the whole picture. |
| A flash that moves ([ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)) | Each of its changes is on other pixels. The pixels of one frame would show a part as if it were all. |
| A pattern | The check keeps the rectangle around a pattern, not its pixels. |
| A synchronized red flash | It is an area that changes together, not a count for each pixel. |
| A failure found in the fields | The second count reads frames as decoded. |
| Any failure of a file measured on several displays | The second count measures one display. |
| The fourth and later failures of a rule set that could be marked | The bound on the extra work. |

**How it looks.** The marked picture is a third picture between the first and the last frame, never a
tint on a still, so the still keeps showing what a viewer sees. The frame is drawn in dark grey
and the marked pixels in white. The brightest grey is `#595959`, which white exceeds by 7:1, so a
marked pixel stands out from every ground without colour. The failure's outline is on it as on
the stills. Where the picture is scaled down, a pixel is white when any pixel it stands for is
marked. The caption is the picture's text alternative, as with a still.

### Consequences

* Good, because the reader sees which part of the picture to change.
* Good, because the marks agree with the area the check measured, or are not shown.
* Bad, because under WCAG the comparison covers the count in the densest window and the rectangle,
  not each pixel outside that window.
* Good, because the engine that decides the verdict is unchanged, apart from recording the flash
  area of a failure's first frame.
* Bad, because about one failure in eleven gets a reason in place of marks on broadcast footage. Its
  count depends on frames before the stretch.
* Bad, because a report with failures decodes and counts up to three short stretches per rule set
  again. Stretches that overlap are counted once.
* Bad, because later failures of a rule set have no marks.
* Bad, because a flashing area made of stripes gives a still picture with stripes. It does not
  flash, and it is no wider than the still beside it.

### Confirmation

`crates/seizurecheck-core/tests/flash/marking.rs` marks known areas under every rule set and
checks them pixel by pixel. The tests of `crates/seizurecheck-cli/src/marks.rs` check the
stretches. `crates/seizurecheck-cli/tests/reports.rs` checks the marked picture of a real file,
the first three failures and the reasons. A test in `crates/seizurecheck-report/src/html/palette.rs`
holds the contrast at 7:1 or more, and `crates/seizurecheck-report/tests/html.rs` checks the
captions and that a page with marks has no animation.

## Pros and Cons of the Options

### A second count of the frames before a failure

A `Marker` analyses the frames of one stretch with the failure's rule set and keeps one bit per
pixel for the frames where a failure to mark starts.

* Good, because the work depends on the number of rule sets that fail, not on the film's length.
* Good, because the comparison with the first count catches a count that depends on earlier frames.
* Bad, because the decoder must reach the stretch. Where it cannot seek, or keyframes are more than
  1,000 frames apart, a failure after the first 1,000 frames has no marks.

### Keep the pixels while the analysis runs

The engine copies the pixels over the limit when a failure starts.

* Good, because nothing is counted again.
* Bad, because the engine counts in batches and merges blocks whose pixels share a history, and
  every rule set and limit would need its own copy at a start that a later stretch can still
  move. The code that decides verdicts would carry the report's needs.
* Bad, because the bound on memory would need a second rule for which starts to drop.

### Mark the pixels that differ between two frames

The report compares the first frame with the one before it.

* Good, because it needs two frames.
* Bad, because a difference is one change, not the count that failed. A pixel over the limit may
  rest at that frame, and a moving object would be marked without being counted.

### No marks

The outline and the numbers stay the only account of the flash area.

* Good, because it costs nothing.
* Bad, because the outline of two flashing corners is the whole picture.

## More Information

Measured on 2026-12-23 on the file of 5,350 frames and 87 failures that
[ADR 0454](0454-a-failure-shows-its-first-and-its-last-frame.md) describes. The first three failures
of the six rule sets start close together, so three stretches cover all 18 marked pictures: 238
frames counted again and 790 pictures decoded again, most of them between a keyframe and the start of
a stretch. The whole run took 99.4 s of processor time, against 91.8 s before the change, each the
mean of four runs that alternated. That cost does not grow with the length of the video. A video
without a failure decoded the same pictures as before.

Those numbers were taken before the stretch started with the frame on screen, which adds one frame to
each of the three stretches, and while flashes that move were still counted.

The first version counted every reading of the rule sets and looked back up to five seconds. It took
67 ms of processor time per frame on that file. Leaving out the gradual red readings where red
decides nothing made a frame about 4.5 times cheaper.

How often the second count agrees was tried on 20 broadcast recordings, one run for each length of
the look back. Runs longer than 25 s were stopped, so the sets of files differ a little. Looking back
as far as a time range does, 83% of the failures to mark got the same area. One more second made that
92%, and two or three more seconds 93%, so the stretch starts one second earlier. In the final build
it was 155 of 170 failures. Trace looks back a fixed time and always agreed.

Look at this again when a reader needs the marks of more failures, when the pattern check keeps the
pixels of a pattern, or when the batches hand on WCAG's count of the whole frame, which can then
be compared too.
